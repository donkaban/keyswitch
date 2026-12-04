//! The correction sound on Linux.
//!
//! On X11 the display's bell is the desktop's own sound: GNOME may show it as a flash instead, KDE plays the file of its
//! settings, so with no file chosen that bell rings as it always did. On Wayland a bell asked for without a window goes
//! nowhere on KDE Plasma (KWin rings it only for the client of the active window, and KeySwitch is in the background), so
//! there the sound is played directly: the `bell` of the user's sound theme through libcanberra, a file of a common sound
//! theme, the program's own chime, and the display's bell when nothing else plays. A file the user chose comes first, by
//! the player of PipeWire or PulseAudio or by libcanberra.
//!
//! One thread plays, one sound at a time: a sound plays for `CORRECTION_SOUND_LONGEST_SECONDS` at most, a new sound stops
//! the one before, and closing stops what plays, so a long file never holds back the next sound or the end of the program.

use std::ffi::OsStr;
use std::iter::once;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ks_cast::To as _;
use ks_ui::constants::CORRECTION_SOUND_LONGEST_SECONDS;
use ks_ui::windows_ui_model::{has_sound_file, sound_file_problem};

use crate::constants::{
    BITS_PER_BYTE, CHIME_AMPLITUDE, CHIME_ATTACK_MS, CHIME_DURATION_MS, CHIME_FILE_NAME, CHIME_PITCH_HZ, CHIME_PLAYER, CHIME_PLAYER_ARGUMENTS,
    CHIME_SAMPLE_RATE_HZ, MILLISECONDS_PER_SECOND, SOUND_CLOSE_WAIT_SECONDS, SOUND_FILE_FORMATS, SOUND_FILE_PLAYERS, SOUND_POLL_MS, SOUND_THEME_EVENT,
    SYSTEM_SOUND_FILES, WAV_BITS_PER_SAMPLE, WAV_CHANNELS, WAV_FMT_CHUNK_BYTES, WAV_FORMAT_PCM, WAV_HEADER_BYTES, WAV_RIFF_PREAMBLE_BYTES,
};
use crate::wayland_backend::join_within;

/// A sound asked for: on a correction, or by the button of the settings window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundRequest {
    /// `general.sound_file` as stored; blank for the desktop's sound.
    pub file: String,
    /// The display's bell is the desktop's own sound (X11): it stands for the default sound.
    pub display_bell: bool,
    /// The user's sound theme (`gtk-sound-theme-name`); empty when GTK names none.
    pub theme: String,
    /// Asked from the settings window: a file that does not play is reported.
    pub preview: bool,
}

/// A sound that has started: a player program, or a stream of libcanberra.
pub trait Playing {
    /// None while it plays; whether it played well once it has ended.
    fn finished(&mut self) -> Option<bool>;
    /// Stops it at once.
    fn stop(&mut self);
}

/// What plays sounds on this system; a test puts in its own.
pub trait SoundOutput {
    /// Starts `event` of the sound theme `theme` (the default theme when empty) through libcanberra.
    fn play_event(&mut self, event: &str, theme: &str) -> Option<Box<dyn Playing>>;
    /// Starts the sound file at `path` through libcanberra.
    fn play_file(&mut self, path: &Path) -> Option<Box<dyn Playing>>;
    /// Starts `program` with `arguments`; None when it cannot be started.
    fn run(&mut self, program: &str, arguments: &[&OsStr]) -> Option<Box<dyn Playing>>;
    /// Whether a file is at `path`.
    fn file_exists(&self, path: &Path) -> bool;
    /// Rings the display's bell.
    fn beep(&mut self);
}

/// Makes the output on the sound thread, which is the only one that uses it.
pub type MakeOutput = Box<dyn FnOnce() -> Box<dyn SoundOutput> + Send>;
/// Tells the user what came of a sound asked for from the settings window.
pub type Report = Box<dyn Fn(String) + Send>;

/// How long a sound may play, and how often the sound thread looks at it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundTiming {
    pub longest: Duration,
    pub poll: Duration,
}

impl Default for SoundTiming {
    fn default() -> SoundTiming {
        SoundTiming { longest: Duration::from_secs(CORRECTION_SOUND_LONGEST_SECONDS), poll: Duration::from_millis(SOUND_POLL_MS) }
    }
}

/// Whether the display's bell alone is the sound: no file chosen, and the bell is the desktop's (X11).
#[must_use]
pub fn bell_alone(file: &str, display_bell: bool) -> bool {
    display_bell && !has_sound_file(file)
}

/// The program's own chime: a 16-bit mono PCM WAV of `CHIME_DURATION_MS` at `CHIME_PITCH_HZ`, rising over
/// `CHIME_ATTACK_MS` and falling to silence over the rest.
#[must_use]
pub fn synthesize_chime_wav() -> Vec<u8> {
    let bytes_per_sample = (usize::from(WAV_BITS_PER_SAMPLE) / BITS_PER_BYTE).to::<u16>();
    let sample_count = (CHIME_SAMPLE_RATE_HZ * CHIME_DURATION_MS / MILLISECONDS_PER_SECOND).to::<usize>();
    let attack_samples = (CHIME_SAMPLE_RATE_HZ * CHIME_ATTACK_MS / MILLISECONDS_PER_SECOND).to::<usize>().max(1);
    let data_bytes = (sample_count * usize::from(bytes_per_sample)).to::<u32>();
    let mut wav = Vec::with_capacity((WAV_HEADER_BYTES + data_bytes).to::<usize>());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(WAV_HEADER_BYTES - WAV_RIFF_PREAMBLE_BYTES + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&WAV_FMT_CHUNK_BYTES.to_le_bytes());
    wav.extend_from_slice(&WAV_FORMAT_PCM.to_le_bytes());
    wav.extend_from_slice(&WAV_CHANNELS.to_le_bytes());
    wav.extend_from_slice(&CHIME_SAMPLE_RATE_HZ.to_le_bytes());
    let block_align = WAV_CHANNELS * bytes_per_sample;
    wav.extend_from_slice(&(CHIME_SAMPLE_RATE_HZ * u32::from(block_align)).to_le_bytes());
    wav.extend_from_slice(&block_align.to_le_bytes());
    wav.extend_from_slice(&WAV_BITS_PER_SAMPLE.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());

    let rate = f64::from(CHIME_SAMPLE_RATE_HZ);
    let total = sample_count.to::<f64>();
    let attack = attack_samples.to::<f64>();
    for index in 0..sample_count {
        let step = index.to::<f64>();
        let envelope = if index < attack_samples { step / attack } else { ((total - step) / (total - attack)).max(0.0) };
        let phase = std::f64::consts::TAU * CHIME_PITCH_HZ * step / rate;
        let sample = (phase.sin() * CHIME_AMPLITUDE * envelope).round_ties_even().to::<i16>();
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    wav
}

/// A player program started for a sound. Dropped, it is stopped: no player outlives the sound it was started for.
struct Program(Child);

impl Playing for Program {
    fn finished(&mut self) -> Option<bool> {
        // A program that can no longer be asked about has ended as far as this sound goes.
        self.0.try_wait().map_or(Some(false), |status| status.map(|status| status.success()))
    }

    fn stop(&mut self) {
        // An ended program is not signalled again, and waiting for it takes it out of the table of processes.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Starts `program` with `arguments`, with nothing to read and nowhere to write; None when it cannot be started (not
/// installed).
#[must_use]
pub fn start_program(program: &str, arguments: &[&OsStr]) -> Option<Box<dyn Playing>> {
    let child = Command::new(program).args(arguments).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()?;
    Some(Box::new(Program(child)))
}

/// Why a sound stopped before its time: a new one was asked for, or the player is closing.
enum Stop {
    Next(SoundRequest),
    Closed,
}

/// The sound thread's side.
struct Worker {
    output: Box<dyn SoundOutput>,
    inbox: Receiver<SoundRequest>,
    timing: SoundTiming,
    /// Where the chime is written: the program's data folder.
    chime_folder: PathBuf,
    report: Report,
}

impl Worker {
    fn run(&mut self) {
        let mut next = self.inbox.recv().ok();
        while let Some(request) = next {
            next = match self.play(&request) {
                Ok(()) => self.inbox.recv().ok(),
                Err(Stop::Next(request)) => Some(request),
                Err(Stop::Closed) => None,
            };
        }
    }

    /// Plays the first of the sounds `request` stands for that plays.
    fn play(&mut self, request: &SoundRequest) -> Result<(), Stop> {
        if has_sound_file(&request.file) {
            let file = Path::new(&request.file);
            let exists = self.output.file_exists(file);
            if exists && self.play_file(file, false)? {
                return Ok(());
            }
            if request.preview {
                (self.report)(sound_file_problem(&request.file, exists, SOUND_FILE_FORMATS));
            }
        }
        if request.display_bell {
            self.output.beep();
            return Ok(());
        }
        let started = self.output.play_event(SOUND_THEME_EVENT, &request.theme);
        if self.wait(started)? {
            return Ok(());
        }
        for candidate in SYSTEM_SOUND_FILES {
            let path = Path::new(candidate);
            if self.output.file_exists(path) && self.play_file(path, false)? {
                return Ok(());
            }
        }
        if let Some(chime) = self.chime()
            && self.play_file(&chime, true)?
        {
            return Ok(());
        }
        self.output.beep();
        Ok(())
    }

    /// Plays the file at `path` with the first player that plays it; ALSA's player only for the program's own chime.
    fn play_file(&mut self, path: &Path, chime: bool) -> Result<bool, Stop> {
        for program in SOUND_FILE_PLAYERS {
            let started = self.output.run(program, &[path.as_os_str()]);
            if self.wait(started)? {
                return Ok(true);
            }
        }
        let started = self.output.play_file(path);
        if self.wait(started)? {
            return Ok(true);
        }
        if !chime {
            return Ok(false);
        }
        let arguments: Vec<&OsStr> = CHIME_PLAYER_ARGUMENTS.iter().map(OsStr::new).chain(once(path.as_os_str())).collect();
        let started = self.output.run(CHIME_PLAYER, &arguments);
        self.wait(started)
    }

    /// Waits for a started sound: whether it played (cut off at `timing.longest`, it did); stopped when a new sound comes
    /// or the player closes. A sound that did not start did not play.
    fn wait(&mut self, started: Option<Box<dyn Playing>>) -> Result<bool, Stop> {
        let Some(mut playing) = started else { return Ok(false) };
        let deadline = Instant::now() + self.timing.longest;
        loop {
            if let Some(played) = playing.finished() {
                return Ok(played);
            }
            if Instant::now() >= deadline {
                playing.stop();
                return Ok(true);
            }
            match self.inbox.recv_timeout(self.timing.poll) {
                Ok(request) => {
                    playing.stop();
                    return Err(Stop::Next(request));
                }
                Err(RecvTimeoutError::Disconnected) => {
                    playing.stop();
                    return Err(Stop::Closed);
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    /// The chime's file, written when it is not there as it should be; None when it cannot be written.
    fn chime(&self) -> Option<PathBuf> {
        let path = self.chime_folder.join(CHIME_FILE_NAME);
        let bytes = synthesize_chime_wav();
        if std::fs::read(&path).ok().as_deref() != Some(bytes.as_slice()) {
            std::fs::create_dir_all(&self.chime_folder).ok()?;
            std::fs::write(&path, &bytes).ok()?;
        }
        Some(path)
    }
}

/// The correction sound's thread: `play` hands it a sound and returns at once, so the window and the engine never wait
/// for a sound; a sound asked for while the thread still takes the one before is dropped.
pub struct SoundPlayer {
    sender: Mutex<Option<SyncSender<SoundRequest>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl SoundPlayer {
    /// Starts the thread; `make_output` runs on it. The chime is written into `chime_folder`; `report` hears of a file
    /// the settings window asked for that did not play.
    #[must_use]
    pub fn new(make_output: MakeOutput, chime_folder: PathBuf, timing: SoundTiming, report: Report) -> SoundPlayer {
        let (sender, inbox) = mpsc::sync_channel::<SoundRequest>(1);
        let worker = thread::Builder::new()
            .name("ks-sound".to_owned())
            .spawn(move || Worker { output: make_output(), inbox, timing, chime_folder, report }.run())
            .ok();
        SoundPlayer { sender: Mutex::new(Some(sender)), worker: Mutex::new(worker) }
    }

    pub fn play(&self, request: SoundRequest) {
        if let Some(sender) = self.sender.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
            let _ = sender.try_send(request);
        }
    }

    /// Stops what plays and ends the thread, waiting for it `SOUND_CLOSE_WAIT_SECONDS` at most: a thread held in the
    /// sound library is left behind, so that closing the program never hangs on a sound.
    pub fn close(&self) {
        self.sender.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(handle) = self.worker.lock().unwrap_or_else(PoisonError::into_inner).take() {
            join_within(handle, SOUND_CLOSE_WAIT_SECONDS);
        }
    }
}

impl Drop for SoundPlayer {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Condvar};

    /// How a fake sound goes: it does not start, ends after some looks, or plays until it is stopped.
    #[derive(Clone, Copy)]
    enum Goes {
        NotStarted,
        Ends { looks: usize, well: bool },
        Forever,
    }

    #[derive(Default)]
    struct Log {
        said: Vec<String>,
    }

    type Shared = Arc<(Mutex<Log>, Condvar)>;

    fn say(log: &Shared, line: String) {
        log.0.lock().unwrap().said.push(line);
        log.1.notify_all();
    }

    fn said(log: &Shared) -> Vec<String> {
        log.0.lock().unwrap().said.clone()
    }

    /// Waits until the log has a line starting with `start`.
    fn wait_for(log: &Shared, start: &str) {
        let (lock, condition) = &**log;
        let guard = condition
            .wait_timeout_while(lock.lock().unwrap(), Duration::from_secs(10), |log| !log.said.iter().any(|line| line.starts_with(start)))
            .unwrap()
            .0;
        assert!(guard.said.iter().any(|line| line.starts_with(start)), "no {start:?} in {:?}", guard.said);
    }

    struct FakePlaying {
        name: String,
        goes: Goes,
        log: Shared,
    }

    impl Playing for FakePlaying {
        fn finished(&mut self) -> Option<bool> {
            match &mut self.goes {
                Goes::Ends { looks: 0, well } => Some(*well),
                Goes::Ends { looks, .. } => {
                    *looks -= 1;
                    None
                }
                Goes::NotStarted | Goes::Forever => None,
            }
        }

        fn stop(&mut self) {
            say(&self.log, format!("stop {}", self.name));
        }
    }

    /// Plays nothing: says what it was asked and answers as `goes` has it for that line (or does not start).
    struct FakeOutput {
        goes: HashMap<String, Goes>,
        existing: Vec<PathBuf>,
        log: Shared,
    }

    impl FakeOutput {
        fn start(&mut self, line: String) -> Option<Box<dyn Playing>> {
            say(&self.log, line.clone());
            match self.goes.get(&line).copied().unwrap_or(Goes::NotStarted) {
                Goes::NotStarted => None,
                goes @ (Goes::Ends { .. } | Goes::Forever) => Some(Box::new(FakePlaying { name: line, goes, log: self.log.clone() })),
            }
        }
    }

    impl SoundOutput for FakeOutput {
        fn play_event(&mut self, event: &str, theme: &str) -> Option<Box<dyn Playing>> {
            self.start(format!("event {event} {theme}"))
        }

        fn play_file(&mut self, path: &Path) -> Option<Box<dyn Playing>> {
            self.start(format!("canberra {}", path.display()))
        }

        fn run(&mut self, program: &str, arguments: &[&OsStr]) -> Option<Box<dyn Playing>> {
            let arguments: Vec<String> = arguments.iter().map(|argument| argument.to_string_lossy().into_owned()).collect();
            self.start(format!("run {program} {}", arguments.join(" ")))
        }

        fn file_exists(&self, path: &Path) -> bool {
            self.existing.iter().any(|existing| existing == path)
        }

        fn beep(&mut self) {
            say(&self.log, "beep".to_owned());
        }
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("ks-sound-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    const SHORT: SoundTiming = SoundTiming { longest: Duration::from_millis(60), poll: Duration::from_millis(2) };

    struct Setup {
        worker: Worker,
        sender: Option<SyncSender<SoundRequest>>,
        log: Shared,
        reports: Arc<Mutex<Vec<String>>>,
    }

    fn setup(goes: &[(&str, Goes)], existing: &[&str], chime_folder: PathBuf) -> Setup {
        let log: Shared = Arc::default();
        let output = FakeOutput {
            goes: goes.iter().map(|(line, goes)| ((*line).to_owned(), *goes)).collect(),
            existing: existing.iter().map(PathBuf::from).collect(),
            log: log.clone(),
        };
        let reports: Arc<Mutex<Vec<String>>> = Arc::default();
        let heard = reports.clone();
        let (sender, inbox) = mpsc::sync_channel(1);
        let report: Report = Box::new(move |message| heard.lock().unwrap().push(message));
        Setup { worker: Worker { output: Box::new(output), inbox, timing: SHORT, chime_folder, report }, sender: Some(sender), log, reports }
    }

    fn request(file: &str, display_bell: bool, preview: bool) -> SoundRequest {
        SoundRequest { file: file.to_owned(), display_bell, theme: "ocean".to_owned(), preview }
    }

    fn well(looks: usize) -> Goes {
        Goes::Ends { looks, well: true }
    }

    const BADLY: Goes = Goes::Ends { looks: 0, well: false };

    #[test]
    fn the_bell_alone_rings_for_no_file_on_x11() {
        assert!(bell_alone("", true) && bell_alone("  ", true));
        assert!(!bell_alone("/a.wav", true) && !bell_alone("", false));
        assert_eq!(SoundTiming::default(), SoundTiming { longest: Duration::from_secs(5), poll: Duration::from_millis(SOUND_POLL_MS) });
    }

    #[test]
    fn the_chime_is_a_valid_pcm_wav_and_not_silent() {
        let wav = synthesize_chime_wav();
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()).to::<usize>(), wav.len() - 8);
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 1, "one channel");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 22_050);
        assert_eq!(u32::from_le_bytes(wav[28..32].try_into().unwrap()), 44_100, "bytes a second");
        assert_eq!(&wav[36..40], b"data");
        let samples: Vec<i16> = wav[44..].as_chunks::<2>().0.iter().map(|&pair| i16::from_le_bytes(pair)).collect();
        assert_eq!(samples.len(), 1212);
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 2424);
        assert!(samples.iter().any(|sample| sample.abs() > 1000));
        assert_eq!(samples[0], 0);
    }

    #[test]
    fn a_chosen_file_plays_first_and_aplay_never_plays_it() {
        // PipeWire's player plays it.
        let mut it = setup(&[("run pw-play /s/a.wav", well(2))], &["/s/a.wav"], folder("unused"));
        assert!(it.worker.play(&request("/s/a.wav", true, true)).is_ok());
        assert_eq!(said(&it.log), ["run pw-play /s/a.wav"]);
        // PipeWire's is missing, PulseAudio's fails, libcanberra plays it.
        let mut it = setup(&[("run paplay /s/a.wav", BADLY), ("canberra /s/a.wav", well(0))], &["/s/a.wav"], folder("unused"));
        assert!(it.worker.play(&request("/s/a.wav", false, false)).is_ok());
        assert_eq!(said(&it.log), ["run pw-play /s/a.wav", "run paplay /s/a.wav", "canberra /s/a.wav"]);
        // Nothing plays it: the button hears why, and the default sound rings (here the display's bell).
        let mut it = setup(&[], &["/s/a.m4a"], folder("unused"));
        assert!(it.worker.play(&request("/s/a.m4a", true, true)).is_ok());
        assert_eq!(said(&it.log), ["run pw-play /s/a.m4a", "run paplay /s/a.m4a", "canberra /s/a.m4a", "beep"]);
        assert_eq!(*it.reports.lock().unwrap(), ["Файл «a.m4a» не удалось сыграть, звучит системный звук. Надёжнее всего файлы WAV и OGG."]);
        // A correction says nothing of it.
        let mut it = setup(&[], &["/s/a.m4a"], folder("unused"));
        assert!(it.worker.play(&request("/s/a.m4a", true, false)).is_ok());
        assert!(it.reports.lock().unwrap().is_empty());
        // A file that is not there is not tried.
        let mut it = setup(&[], &[], folder("unused"));
        assert!(it.worker.play(&request("/s/gone.wav", true, true)).is_ok());
        assert_eq!(said(&it.log), ["beep"]);
        assert_eq!(*it.reports.lock().unwrap(), ["Файл «gone.wav» не найден, звучит системный звук."]);
    }

    #[test]
    fn without_a_display_bell_the_theme_plays_then_the_files_then_the_chime() {
        // The theme's bell, in the user's theme.
        let mut it = setup(&[("event bell ocean", well(1))], &[], folder("unused"));
        assert!(it.worker.play(&request("", false, false)).is_ok());
        assert_eq!(said(&it.log), ["event bell ocean"]);
        // A file of a common theme: the first there is fails with every player, the second plays.
        let (first, second) = (SYSTEM_SOUND_FILES[0], SYSTEM_SOUND_FILES[2]);
        let mut it = setup(&[("event bell ocean", BADLY), (&format!("run pw-play {second}"), well(0))], &[first, second], folder("unused"));
        assert!(it.worker.play(&request("", false, false)).is_ok());
        assert_eq!(said(&it.log), ["event bell ocean".to_owned(), format!("run pw-play {first}"), format!("run paplay {first}"), format!("canberra {first}"), format!("run pw-play {second}")]);
        // No theme at all: the chime, written into the data folder, and ALSA's player for it alone.
        let chimes = folder("chime");
        let chime = chimes.join(CHIME_FILE_NAME).display().to_string();
        let mut it = setup(&[(&format!("run aplay -q -t wav {chime}"), well(0))], &[], chimes.clone());
        assert!(it.worker.play(&request("", false, false)).is_ok());
        assert_eq!(said(&it.log), ["event bell ocean".to_owned(), format!("run pw-play {chime}"), format!("run paplay {chime}"), format!("canberra {chime}"), format!("run aplay -q -t wav {chime}")]);
        assert_eq!(std::fs::read(&chime).unwrap(), synthesize_chime_wav());
        // Nothing plays even that: the display's bell.
        let mut it = setup(&[], &[], chimes.clone());
        assert!(it.worker.play(&request("", false, false)).is_ok());
        assert_eq!(said(&it.log).last().unwrap(), "beep");
        let _ = std::fs::remove_dir_all(&chimes);
    }

    #[test]
    fn the_chime_is_written_when_it_is_not_there_as_it_should_be() {
        let chimes = folder("written");
        let it = setup(&[], &[], chimes.join("deeper"));
        let path = it.worker.chime().unwrap();
        assert_eq!(path, chimes.join("deeper").join(CHIME_FILE_NAME));
        // Kept when right, written again when changed or gone.
        assert!(it.worker.chime().is_some());
        std::fs::write(&path, b"other").unwrap();
        assert_eq!(std::fs::read(it.worker.chime().unwrap()).unwrap(), synthesize_chime_wav());
        std::fs::remove_file(&path).unwrap();
        assert_eq!(std::fs::read(it.worker.chime().unwrap()).unwrap(), synthesize_chime_wav());
        // A folder in the way of the file, a file in the way of the folder: no chime, the display's bell.
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir_all(&path).unwrap();
        assert_eq!(it.worker.chime(), None);
        let mut blocked = setup(&[], &[], path.join("inside"));
        std::fs::remove_dir_all(&path).unwrap();
        std::fs::write(&path, b"a file").unwrap();
        assert_eq!(blocked.worker.chime(), None);
        assert!(blocked.worker.play(&request("", false, false)).is_ok());
        assert_eq!(said(&blocked.log), ["event bell ocean", "beep"]);
        let _ = std::fs::remove_dir_all(&chimes);
    }

    #[test]
    fn a_long_sound_is_cut_off_and_a_new_one_or_the_end_stops_it() {
        // Cut off at the longest time: that counts as played.
        let mut it = setup(&[("run pw-play /s/song.ogg", Goes::Forever)], &["/s/song.ogg"], folder("unused"));
        let started = Instant::now();
        assert!(it.worker.play(&request("/s/song.ogg", true, true)).is_ok());
        assert!(started.elapsed() >= SHORT.longest);
        assert_eq!(said(&it.log), ["run pw-play /s/song.ogg", "stop run pw-play /s/song.ogg"]);
        assert!(it.reports.lock().unwrap().is_empty());
        // A new sound stops it and is the one to play next.
        let mut it = setup(&[("run pw-play /s/song.ogg", Goes::Forever)], &["/s/song.ogg"], folder("unused"));
        it.sender.as_ref().unwrap().try_send(request("", true, false)).unwrap();
        assert!(matches!(it.worker.play(&request("/s/song.ogg", true, false)), Err(Stop::Next(next)) if next == request("", true, false)));
        assert_eq!(said(&it.log), ["run pw-play /s/song.ogg", "stop run pw-play /s/song.ogg"]);
        // The end of the player stops it too, wherever in the sounds it is: the theme's bell, libcanberra with the chosen
        // file, a file of a common theme, the chime.
        let chimes = folder("stopped");
        let chime = chimes.join(CHIME_FILE_NAME).display().to_string();
        let common = SYSTEM_SOUND_FILES[1];
        for (playing, existing, file) in [
            ("event bell ocean".to_owned(), vec![], ""),
            ("canberra /s/a.wav".to_owned(), vec!["/s/a.wav"], "/s/a.wav"),
            (format!("run paplay {common}"), vec![common], ""),
            (format!("run pw-play {chime}"), vec![], ""),
        ] {
            let mut it = setup(&[(playing.as_str(), Goes::Forever)], &existing, chimes.clone());
            it.sender.take();
            assert!(matches!(it.worker.play(&request(file, false, false)), Err(Stop::Closed)), "{playing}");
            assert_eq!(said(&it.log).last().unwrap(), &format!("stop {playing}"));
        }
        let _ = std::fs::remove_dir_all(&chimes);
    }

    #[test]
    fn the_thread_plays_in_the_background_and_closes_without_waiting_for_a_sound() {
        let log: Shared = Arc::default();
        let goes = HashMap::from([
            ("run pw-play /s/first.ogg".to_owned(), Goes::Forever),
            ("run pw-play /s/second.ogg".to_owned(), Goes::Forever),
            ("run pw-play /s/third.ogg".to_owned(), well(1)),
        ]);
        let existing = ["/s/first.ogg", "/s/second.ogg", "/s/third.ogg"].map(PathBuf::from).to_vec();
        let output = FakeOutput { goes, existing, log: log.clone() };
        let timing = SoundTiming { longest: Duration::from_secs(60), poll: Duration::from_millis(2) };
        let make: MakeOutput = Box::new(move || -> Box<dyn SoundOutput> { Box::new(output) });
        let player = SoundPlayer::new(make, folder("unused"), timing, Box::new(|_| {}));
        player.play(request("/s/third.ogg", true, false));
        wait_for(&log, "run pw-play /s/third.ogg");
        player.play(request("/s/first.ogg", true, false));
        wait_for(&log, "run pw-play /s/first.ogg");
        // The next sound stops the one that plays, and closing stops the last, long before it would end by itself.
        player.play(request("/s/second.ogg", true, false));
        wait_for(&log, "run pw-play /s/second.ogg");
        assert!(said(&log).contains(&"stop run pw-play /s/first.ogg".to_owned()));
        let closing = Instant::now();
        player.close();
        assert!(closing.elapsed() < Duration::from_secs(10));
        assert_eq!(said(&log).last().unwrap(), "stop run pw-play /s/second.ogg");
        // After the end nothing plays, and closing again does nothing.
        player.play(request("/s/third.ogg", true, false));
        player.close();
        assert_eq!(said(&log).iter().filter(|line| line.starts_with("run pw-play /s/third.ogg")).count(), 1);
    }

    /// An output held inside the sound library for a while, as libcanberra's PulseAudio driver is while it waits for the
    /// sound server; it says when it is inside.
    struct HeldOutput {
        entered: mpsc::Sender<()>,
    }

    impl SoundOutput for HeldOutput {
        fn play_event(&mut self, _event: &str, _theme: &str) -> Option<Box<dyn Playing>> {
            self.entered.send(()).unwrap();
            thread::sleep(Duration::from_secs(3));
            None
        }

        fn play_file(&mut self, _path: &Path) -> Option<Box<dyn Playing>> {
            None
        }

        fn run(&mut self, _program: &str, _arguments: &[&OsStr]) -> Option<Box<dyn Playing>> {
            None
        }

        fn file_exists(&self, _path: &Path) -> bool {
            false
        }

        fn beep(&mut self) {}
    }

    #[test]
    fn closing_leaves_behind_a_thread_held_in_the_sound_library() {
        let (entered, inside) = mpsc::channel();
        let make: MakeOutput = Box::new(move || -> Box<dyn SoundOutput> { Box::new(HeldOutput { entered }) });
        let player = SoundPlayer::new(make, folder("held"), SHORT, Box::new(|_| {}));
        player.play(request("", false, false));
        inside.recv_timeout(Duration::from_secs(10)).unwrap();
        let closing = Instant::now();
        player.close();
        let waited = closing.elapsed();
        assert!(waited >= Duration::from_secs_f64(SOUND_CLOSE_WAIT_SECONDS) && waited < Duration::from_secs(2), "{waited:?}");
    }

    #[test]
    fn a_player_program_is_watched_and_stopped() {
        let mut ends_well = start_program("true", &[]).unwrap();
        let mut ends_badly = start_program("false", &[]).unwrap();
        let ended = |playing: &mut Box<dyn Playing>| {
            let until = Instant::now() + Duration::from_secs(10);
            loop {
                if let Some(well) = playing.finished() {
                    return well;
                }
                assert!(Instant::now() < until, "the program did not end");
                thread::sleep(Duration::from_millis(5));
            }
        };
        assert!(ended(&mut ends_well));
        assert!(!ended(&mut ends_badly));
        // Stopping an ended program changes nothing.
        ends_well.stop();
        assert_eq!(ends_well.finished(), Some(true));
        let mut long = start_program("sleep", &[OsStr::new("30")]).unwrap();
        assert_eq!(long.finished(), None);
        long.stop();
        assert_eq!(long.finished(), Some(false), "killed, it did not end well");
        // Dropped while it runs, it is stopped.
        drop(start_program("sleep", &[OsStr::new("30")]).unwrap());
        assert!(start_program("no-such-player-of-sounds", &[]).is_none());
    }
}
