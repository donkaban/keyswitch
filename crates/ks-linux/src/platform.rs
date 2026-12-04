//! What the process asks of the operating system directly: the local time of the log, the system description of its first
//! line, the signals that end a run without a window, and the sound of a correction (libcanberra, the display's bell, the
//! file chooser of its file).

#![expect(unsafe_code, reason = "calls into the Linux kernel and system libraries")]
use ks_cast::To as _;
use std::ffi::{CStr, CString, OsStr, c_char, c_int, c_void};
use std::os::unix::ffi::OsStrExt as _;
use std::path::Path;
use std::ptr::null_mut;
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gtk::gio;
use gtk::prelude::*;
use ks_config::logsetup::{self, LocalTime};

use crate::constants::{
    APP_ID, APP_NAME, CANBERRA_APPLICATION_ID, CANBERRA_APPLICATION_NAME, CANBERRA_EVENT_ID, CANBERRA_EVENT_ROLE, CANBERRA_LIBRARY, CANBERRA_MEDIA_FILENAME,
    CANBERRA_MEDIA_ROLE, CANBERRA_SOUND_ID, CANBERRA_THEME_NAME, SOUND_FILE_SUFFIXES,
};
use crate::gtk_app::SoundSystem;
use crate::sound::{Playing, SoundOutput, start_program};

/// The local time, broken down (Python's `time.localtime`).
fn local_time() -> LocalTime {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let seconds = now.as_secs().to::<libc::time_t>();
    // SAFETY: `tm` is a C struct of integers and one pointer (`tm_zone`); all-zero is a valid value of it.
    let mut broken: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both pointers refer to live values owned by this frame; `localtime_r` writes only into `broken`.
    let converted = unsafe { libc::localtime_r(&raw const seconds, &raw mut broken) };
    if converted.is_null() {
        return logsetup::utc_time(now.as_millis().low::<i64>());
    }
    LocalTime {
        year: broken.tm_year + 1900,
        month: (broken.tm_mon + 1).bits::<u32>(),
        day: broken.tm_mday.bits::<u32>(),
        hour: broken.tm_hour.bits::<u32>(),
        minute: broken.tm_min.bits::<u32>(),
        second: broken.tm_sec.bits::<u32>(),
        millisecond: now.subsec_millis(),
    }
}

fn field(bytes: &[c_char]) -> String {
    // SAFETY: `uname` fills each field with a NUL-terminated string that fits its array.
    unsafe { CStr::from_ptr(bytes.as_ptr()) }.to_string_lossy().into_owned()
}

/// `platform.platform()`: `Linux-<release>-<machine>-with-glibc<version>`.
#[must_use]
pub fn platform_description() -> String {
    // SAFETY: `utsname` is a C struct of byte arrays; all-zero is a valid value of it.
    let mut name: libc::utsname = unsafe { std::mem::zeroed() };
    // SAFETY: the pointer refers to a live `utsname` owned by this frame.
    if unsafe { libc::uname(&raw mut name) } != 0 {
        return "Linux".to_owned();
    }
    // SAFETY: returns a pointer to a static NUL-terminated string.
    let glibc = unsafe { CStr::from_ptr(libc::gnu_get_libc_version()) }.to_string_lossy().into_owned();
    format!("{}-{}-{}-with-glibc{glibc}", field(&name.sysname), field(&name.release), field(&name.machine))
}

/// Asks glibc to return the free pages of its heap to the system.
fn trim_heap() -> bool {
    // SAFETY: `malloc_trim` takes a pad size and touches only the allocator's own bookkeeping.
    unsafe { libc::malloc_trim(0) != 0 }
}

/// Fixes the size from which glibc maps a block of the heap on its own (`HEAP_MMAP_THRESHOLD_BYTES`): left to itself it
/// moves the threshold up while the models are read, and the heap of a running program stays larger.
fn fix_mmap_threshold() {
    // SAFETY: `mallopt` takes two integers and only sets a parameter of the allocator, under the allocator's own lock.
    unsafe { libc::mallopt(libc::M_MMAP_THRESHOLD, crate::constants::HEAP_MMAP_THRESHOLD_BYTES) };
}

/// GTK opens OpenGL together with the display, to choose the visual of its windows, though the program spends most of
/// its life with no window at all: on a desktop with the nvidia driver `gtk::init` alone took 15 MiB of private memory
/// and mapped 85 MiB of GL libraries. The windows are drawn by GTK's cairo renderer instead, unless the user switched
/// OpenGL themselves or chose a renderer that needs it.
fn keep_gtk_off_opengl() {
    use crate::constants::{GTK_GL_OFF, GTK_GL_OFF_BEFORE_SWITCH, GTK_GL_SWITCH_MINOR_VERSION, GTK_RENDERER_VARIABLE, GTK_RENDERER_WITHOUT_GL};
    let chosen = [GTK_GL_OFF.0, GTK_GL_OFF_BEFORE_SWITCH.0].iter().any(|name| std::env::var_os(name).is_some());
    let renderer_needs_gl = std::env::var(GTK_RENDERER_VARIABLE).is_ok_and(|renderer| renderer != GTK_RENDERER_WITHOUT_GL);
    if chosen || renderer_needs_gl {
        return;
    }
    let (name, value) = if gtk::minor_version() >= GTK_GL_SWITCH_MINOR_VERSION { GTK_GL_OFF } else { GTK_GL_OFF_BEFORE_SWITCH };
    // SAFETY: called from `install`, at the start of `main`, before the program starts a thread that could read the
    // environment.
    unsafe { std::env::set_var(name, value) };
}

/// The clock and system description of the log, the heap's mapping threshold and GTK's OpenGL.
pub fn install() {
    fix_mmap_threshold();
    keep_gtk_off_opengl();
    ks_config::memory_release::set_trim_hook(trim_heap);
    logsetup::set_local_clock(local_time);
    logsetup::set_platform_description(&platform_description());
}

/// Blocks SIGTERM and SIGINT in this thread, and so in every thread started after it, and returns the waiter for them:
/// it says whether one arrived within the time given. Must run before any other thread starts.
pub fn signal_waiter() -> impl Fn(Duration) -> bool {
    // SAFETY: `sigset_t` is plain data; the set is initialised by `sigemptyset` before use.
    let mut set: libc::sigset_t = unsafe { std::mem::zeroed() };
    // SAFETY: `set` is a live `sigset_t`; the signal numbers are valid; `pthread_sigmask` only changes this thread's mask.
    unsafe {
        libc::sigemptyset(&raw mut set);
        libc::sigaddset(&raw mut set, libc::SIGTERM);
        libc::sigaddset(&raw mut set, libc::SIGINT);
        libc::pthread_sigmask(libc::SIG_BLOCK, &raw const set, null_mut());
    }
    move |timeout| {
        let limit = libc::timespec { tv_sec: timeout.as_secs().to::<libc::time_t>(), tv_nsec: timeout.subsec_nanos().to::<libc::c_long>() };
        // SAFETY: `set` and `limit` are live for the call; a null `siginfo` is allowed.
        let signal = unsafe { libc::sigtimedwait(&raw const set, null_mut(), &raw const limit) };
        signal > 0
    }
}

/// The engine without a window, until SIGTERM or SIGINT.
#[must_use]
pub fn run_headless(no_engine: bool) -> i32 {
    let waiter = signal_waiter();
    crate::linux_app::run_headless_with(&waiter, no_engine)
}

// ---------------------------------------------------------------------------------------------- the correction sound

type CaContextCreate = unsafe extern "C" fn(*mut *mut c_void) -> c_int;
type CaContextDestroy = unsafe extern "C" fn(*mut c_void) -> c_int;
type CaProplistCreate = unsafe extern "C" fn(*mut *mut c_void) -> c_int;
type CaProplistDestroy = unsafe extern "C" fn(*mut c_void) -> c_int;
type CaProplistSets = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int;
type CaContextChangePropsFull = unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int;
type CaContextPlayFull = unsafe extern "C" fn(*mut c_void, u32, *mut c_void, *const c_void, *mut c_void) -> c_int;
type CaContextCancel = unsafe extern "C" fn(*mut c_void, u32) -> c_int;
type CaContextPlaying = unsafe extern "C" fn(*mut c_void, u32, *mut c_int) -> c_int;

/// A context of libcanberra, the library desktops play their event sounds with (KWin cannot be built without it). It is
/// opened from the library found at run time, so a system without it starts all the same and plays by the other ways.
struct Canberra {
    _library: libloading::Library,
    context: *mut c_void,
    destroy: CaContextDestroy,
    proplist_create: CaProplistCreate,
    proplist_destroy: CaProplistDestroy,
    proplist_sets: CaProplistSets,
    play_full: CaContextPlayFull,
    cancel: CaContextCancel,
    playing: CaContextPlaying,
}

impl Canberra {
    fn open() -> Option<Canberra> {
        // SAFETY: loading libcanberra runs no code of ours; its initialisers only set up the library itself.
        let library = unsafe { libloading::Library::new(CANBERRA_LIBRARY) }.ok()?;
        // SAFETY: each symbol is read with the signature `canberra.h` gives it, and the library stays loaded in
        // `_library` for as long as the pointers are used.
        unsafe {
            let create: CaContextCreate = *library.get(b"ca_context_create\0").ok()?;
            let destroy: CaContextDestroy = *library.get(b"ca_context_destroy\0").ok()?;
            let proplist_create: CaProplistCreate = *library.get(b"ca_proplist_create\0").ok()?;
            let proplist_destroy: CaProplistDestroy = *library.get(b"ca_proplist_destroy\0").ok()?;
            let proplist_sets: CaProplistSets = *library.get(b"ca_proplist_sets\0").ok()?;
            let change_props_full: CaContextChangePropsFull = *library.get(b"ca_context_change_props_full\0").ok()?;
            let play_full: CaContextPlayFull = *library.get(b"ca_context_play_full\0").ok()?;
            let cancel: CaContextCancel = *library.get(b"ca_context_cancel\0").ok()?;
            let playing: CaContextPlaying = *library.get(b"ca_context_playing\0").ok()?;
            let mut context: *mut c_void = null_mut();
            if create(&raw mut context) != 0 || context.is_null() {
                return None;
            }
            let canberra = Canberra { _library: library, context, destroy, proplist_create, proplist_destroy, proplist_sets, play_full, cancel, playing };
            if let Some(props) = canberra.proplist(&[(CANBERRA_APPLICATION_ID, &CString::new(APP_ID).unwrap_or_default()), (CANBERRA_APPLICATION_NAME, &CString::new(APP_NAME).unwrap_or_default())]) {
                let _ = change_props_full(canberra.context, props);
                let _ = (canberra.proplist_destroy)(props);
            }
            Some(canberra)
        }
    }

    /// A property list of `pairs`, for the caller to destroy; None when libcanberra could not make one.
    fn proplist(&self, pairs: &[(&CStr, &CStr)]) -> Option<*mut c_void> {
        let mut props: *mut c_void = null_mut();
        // SAFETY: `props` is a live pointer for the list to be written to; the strings outlive the calls, which copy them.
        unsafe {
            if (self.proplist_create)(&raw mut props) != 0 || props.is_null() {
                return None;
            }
            for (key, value) in pairs {
                let _ = (self.proplist_sets)(props, key.as_ptr(), value.as_ptr());
            }
        }
        Some(props)
    }

    /// Starts the sound `pairs` describe, under `CANBERRA_SOUND_ID`; whether it started.
    fn play(&self, pairs: &[(&CStr, &CStr)]) -> bool {
        let Some(props) = self.proplist(pairs) else { return false };
        // SAFETY: the context is live until `Drop`; the list is live until it is destroyed right after the call, which
        // copies what it needs; no callback is given.
        unsafe {
            let status = (self.play_full)(self.context, CANBERRA_SOUND_ID, props, std::ptr::null(), null_mut());
            let _ = (self.proplist_destroy)(props);
            status == 0
        }
    }
}

impl Drop for Canberra {
    fn drop(&mut self) {
        // SAFETY: the context was made by `ca_context_create` and is destroyed once, which also stops what it plays.
        unsafe { (self.destroy)(self.context) };
    }
}

/// A sound libcanberra plays.
struct CanberraSound(Rc<Canberra>);

impl Playing for CanberraSound {
    fn finished(&mut self) -> Option<bool> {
        let mut playing: c_int = 0;
        // SAFETY: the context is live while this `Rc` holds it; `playing` is written by the call.
        let status = unsafe { (self.0.playing)(self.0.context, CANBERRA_SOUND_ID, &raw mut playing) };
        // A driver that cannot tell is taken as still playing: the time limit or the next sound ends it.
        (status == 0 && playing == 0).then_some(true)
    }

    fn stop(&mut self) {
        // SAFETY: as above; cancelling a sound that has ended does nothing.
        unsafe { (self.0.cancel)(self.0.context, CANBERRA_SOUND_ID) };
    }
}

/// The sound of this system: libcanberra opened when it is first needed, the player programs, the display's bell. It is
/// made and used on the sound thread alone.
struct NativeSoundOutput {
    canberra: Option<Rc<Canberra>>,
    probed: bool,
}

impl NativeSoundOutput {
    fn canberra(&mut self) -> Option<Rc<Canberra>> {
        if !self.probed {
            self.probed = true;
            self.canberra = Canberra::open().map(Rc::new);
        }
        self.canberra.clone()
    }

    fn start(&mut self, pairs: &[(&CStr, &CStr)]) -> Option<Box<dyn Playing>> {
        let canberra = self.canberra()?;
        canberra.play(pairs).then(|| -> Box<dyn Playing> { Box::new(CanberraSound(canberra)) })
    }
}

impl SoundOutput for NativeSoundOutput {
    fn play_event(&mut self, event: &str, theme: &str) -> Option<Box<dyn Playing>> {
        let event = CString::new(event).ok()?;
        let theme = CString::new(theme).ok()?;
        let mut pairs = vec![(CANBERRA_EVENT_ID, event.as_c_str()), (CANBERRA_MEDIA_ROLE, CANBERRA_EVENT_ROLE)];
        if !theme.is_empty() {
            pairs.push((CANBERRA_THEME_NAME, theme.as_c_str()));
        }
        self.start(&pairs)
    }

    fn play_file(&mut self, path: &Path) -> Option<Box<dyn Playing>> {
        let file = CString::new(path.as_os_str().as_bytes()).ok()?;
        self.start(&[(CANBERRA_MEDIA_FILENAME, file.as_c_str()), (CANBERRA_MEDIA_ROLE, CANBERRA_EVENT_ROLE)])
    }

    fn run(&mut self, program: &str, arguments: &[&OsStr]) -> Option<Box<dyn Playing>> {
        start_program(program, arguments)
    }

    fn file_exists(&self, path: &Path) -> bool {
        path.is_file()
    }

    fn beep(&mut self) {
        gtk::glib::idle_add_once(|| crate::gtk_app::beep_on(gtk::gdk::Display::default()));
    }
}

/// Opens GTK's file chooser for `general.sound_file` and hands the file chosen to `chosen`; nothing when the user
/// cancels. Files of the kinds the players read come first; any file can be chosen.
fn choose_sound_file(parent: &adw::ApplicationWindow, chosen: fn(&Path)) {
    let sounds = gtk::FileFilter::new();
    sounds.set_name(Some("Звуковые файлы"));
    for suffix in SOUND_FILE_SUFFIXES {
        sounds.add_suffix(suffix);
    }
    let everything = gtk::FileFilter::new();
    everything.set_name(Some("Все файлы"));
    everything.add_pattern("*");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&sounds);
    filters.append(&everything);
    let dialog = gtk::FileDialog::builder().title("Выберите звуковой файл").modal(true).filters(&filters).default_filter(&sounds).build();
    dialog.open(Some(parent), gio::Cancellable::NONE, move |result| {
        if let Some(path) = result.ok().and_then(|file| file.path()) {
            chosen(&path);
        }
    });
}

/// The sound of this system and its file chooser, for the application.
#[must_use]
pub fn native_sound_system() -> SoundSystem {
    SoundSystem { output: Box::new(|| -> Box<dyn SoundOutput> { Box::new(NativeSoundOutput { canberra: None, probed: false }) }), choose_file: choose_sound_file }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn the_system_is_described_like_python() {
        let description = platform_description();
        assert!(description.starts_with("Linux-") && description.contains("-with-glibc"), "{description}");
    }

    #[test]
    fn the_local_time_is_a_real_date() {
        let time = local_time();
        assert!(time.year >= 2026 && (1..=12).contains(&time.month) && (1..=31).contains(&time.day) && time.hour < 24 && time.millisecond < 1000);
    }
}
