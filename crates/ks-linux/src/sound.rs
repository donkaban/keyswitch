//! Correction sound playback on Linux: works from the background on Wayland (including KDE Plasma / KWin, which drops
//! windowless `Gdk.Display.beep()` requests from background apps) and supports a user-selected sound file.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use ks_cast::To as _;

/// Shown when `general.sound_file` is empty (system / built-in notification sound).
pub const DEFAULT_SOUND_LABEL: &str = "Системный звук";

/// Cached file name for the built-in synthesized chime WAV when neither libcanberra nor a system bell file is available.
pub const FALLBACK_WAV_FILE_NAME: &str = "keyswitch-chime.wav";

/// Standard desktop sound files tried before falling back to the built-in synthesized tone.
pub const SYSTEM_SOUND_CANDIDATES: [&str; 4] = [
    "/usr/share/sounds/freedesktop/stereo/bell.oga",
    "/usr/share/sounds/freedesktop/stereo/message.oga",
    "/usr/share/sounds/ocean/stereo/bell.oga",
    "/usr/share/sounds/oxygen/stereo/Oxygen-Sys-App-Message.ogg",
];

const WAV_SAMPLE_RATE: u32 = 22_050;
const WAV_DURATION_MS: u32 = 55;
const WAV_ATTACK_MS: u32 = 4;
const WAV_FREQUENCY_HZ: f64 = 880.0;
const WAV_AMPLITUDE: f64 = 12_000.0;
const WAV_HEADER_BYTES: u32 = 36;
const WAV_CHANNELS: u16 = 1;
const WAV_BITS_PER_SAMPLE: u16 = 16;

/// System audio boundary, substituted in unit tests.
pub trait SoundOutput: Send + 'static {
    /// Plays a desktop theme event sound (for example `"bell"` through `libcanberra`).
    fn play_event(&mut self, event_id: &str) -> bool;
    /// Plays an audio file at `path`.
    fn play_file(&mut self, path: &Path) -> bool;
    /// Whether a file exists on disk at `path`.
    fn file_exists(&self, path: &Path) -> bool;
    /// Writes `bytes` to a cache file once and returns its path, or `None` if no writable directory is available.
    fn ensure_fallback_wav(&mut self, bytes: &[u8]) -> Option<PathBuf>;
    /// Last-resort display bell when no direct audio path succeeded.
    fn beep(&mut self);
}

/// Label shown for `general.sound_file`: the file's basename, or `DEFAULT_SOUND_LABEL` when unset.
#[must_use]
pub fn sound_file_label(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return DEFAULT_SOUND_LABEL.to_owned();
    }
    Path::new(trimmed)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or(trimmed)
        .to_owned()
}

/// A short, soft 16-bit mono PCM WAV chime (55 ms, 880 Hz with linear fade-in and fade-out) used when no theme sound is found.
#[must_use]
pub fn synthesize_chime_wav() -> Vec<u8> {
    let sample_count = (WAV_SAMPLE_RATE * WAV_DURATION_MS / 1000).to::<usize>();
    let attack_samples = (WAV_SAMPLE_RATE * WAV_ATTACK_MS / 1000).to::<usize>().max(1);
    let data_bytes = (sample_count * usize::from(WAV_BITS_PER_SAMPLE / 8)).low::<u32>();
    let mut wav = Vec::with_capacity(44 + data_bytes.to::<usize>());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(WAV_HEADER_BYTES + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&WAV_CHANNELS.to_le_bytes());
    wav.extend_from_slice(&WAV_SAMPLE_RATE.to_le_bytes());
    let byte_rate = WAV_SAMPLE_RATE * u32::from(WAV_CHANNELS) * u32::from(WAV_BITS_PER_SAMPLE / 8);
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    let block_align = WAV_CHANNELS * (WAV_BITS_PER_SAMPLE / 8);
    wav.extend_from_slice(&block_align.to_le_bytes());
    wav.extend_from_slice(&WAV_BITS_PER_SAMPLE.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());

    let rate = f64::from(WAV_SAMPLE_RATE);
    let total = sample_count.to::<f64>();
    let attack = attack_samples.to::<f64>();
    for index in 0..sample_count {
        let step = index.to::<f64>();
        let envelope = if index < attack_samples {
            step / attack
        } else {
            ((total - step) / (total - attack)).max(0.0)
        };
        let phase = 2.0 * std::f64::consts::PI * WAV_FREQUENCY_HZ * step / rate;
        let sample = (phase.sin() * WAV_AMPLITUDE * envelope).round_ties_even().to::<i16>();
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    wav
}

/// Plays `sound_file` if set and playable, otherwise the desktop bell event, a standard system sound file, the built-in
/// chime WAV, or finally the display bell.
pub fn play_with(output: &mut dyn SoundOutput, sound_file: &str) {
    let trimmed = sound_file.trim();
    if !trimmed.is_empty() {
        let custom = Path::new(trimmed);
        if output.file_exists(custom) && output.play_file(custom) {
            return;
        }
    }
    if output.play_event("bell") {
        return;
    }
    for candidate in SYSTEM_SOUND_CANDIDATES {
        let path = Path::new(candidate);
        if output.file_exists(path) && output.play_file(path) {
            return;
        }
    }
    if let Some(fallback) = output.ensure_fallback_wav(&synthesize_chime_wav())
        && output.play_file(&fallback)
    {
        return;
    }
    output.beep();
}

/// Non-blocking single-worker player: coalesces overlapping triggers so playback never stalls GTK or piles up processes.
pub struct SoundPlayer {
    sender: Mutex<Option<SyncSender<String>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl SoundPlayer {
    #[must_use]
    pub fn new(mut output: Box<dyn SoundOutput>) -> SoundPlayer {
        let (sender, receiver) = mpsc::sync_channel::<String>(1);
        let worker = thread::Builder::new()
            .name("ks-sound".to_owned())
            .spawn(move || {
                while let Ok(sound_file) = receiver.recv() {
                    play_with(&mut *output, &sound_file);
                }
            })
            .ok();
        SoundPlayer { sender: Mutex::new(Some(sender)), worker: Mutex::new(worker) }
    }

    pub fn play(&self, sound_file: &str) {
        if let Some(sender) = self.sender.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
            let _ = sender.try_send(sound_file.to_owned());
        }
    }

    pub fn close(&self) {
        self.sender.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(handle) = self.worker.lock().unwrap_or_else(PoisonError::into_inner).take() {
            let _ = handle.join();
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
    use std::collections::HashSet;
    use std::sync::{Arc, Condvar};
    use std::time::Duration;

    #[derive(Default)]
    struct Script {
        event_ok: bool,
        existing: HashSet<PathBuf>,
        playable: HashSet<PathBuf>,
        fallback_path: Option<PathBuf>,
        events: Vec<String>,
        files: Vec<PathBuf>,
        beeps: usize,
    }

    struct FakeOutput {
        script: Arc<(Mutex<Script>, Condvar)>,
    }

    impl FakeOutput {
        fn new(script: Script) -> (FakeOutput, Arc<(Mutex<Script>, Condvar)>) {
            let shared = Arc::new((Mutex::new(script), Condvar::new()));
            (FakeOutput { script: shared.clone() }, shared)
        }
    }

    impl SoundOutput for FakeOutput {
        fn play_event(&mut self, event_id: &str) -> bool {
            let mut st = self.script.0.lock().unwrap();
            st.events.push(event_id.to_owned());
            let ok = st.event_ok;
            self.script.1.notify_all();
            ok
        }

        fn play_file(&mut self, path: &Path) -> bool {
            let mut st = self.script.0.lock().unwrap();
            st.files.push(path.to_path_buf());
            let ok = st.playable.contains(path);
            self.script.1.notify_all();
            ok
        }

        fn file_exists(&self, path: &Path) -> bool {
            self.script.0.lock().unwrap().existing.contains(path)
        }

        fn ensure_fallback_wav(&mut self, bytes: &[u8]) -> Option<PathBuf> {
            assert!(bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WAVE"));
            self.script.0.lock().unwrap().fallback_path.clone()
        }

        fn beep(&mut self) {
            let mut st = self.script.0.lock().unwrap();
            st.beeps += 1;
            self.script.1.notify_all();
        }
    }

    #[test]
    fn label_uses_basename_or_default() {
        assert_eq!(sound_file_label(""), DEFAULT_SOUND_LABEL);
        assert_eq!(sound_file_label("   "), DEFAULT_SOUND_LABEL);
        assert_eq!(sound_file_label("/home/user/click.wav"), "click.wav");
        assert_eq!(sound_file_label("/"), "/");
    }

    #[test]
    fn chime_wav_is_valid_pcm_and_non_silent() {
        let wav = synthesize_chime_wav();
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[36..40], b"data");
        let payload = &wav[44..];
        let samples: Vec<i16> = payload.as_chunks::<2>().0.iter().map(|&pair| i16::from_le_bytes(pair)).collect();
        assert_eq!(samples.len(), 1212);
        assert!(samples.iter().any(|sample| sample.abs() > 1000));
    }

    #[test]
    fn play_with_follows_fallback_chain() {
        // 1. Custom file exists and plays.
        let custom = PathBuf::from("/tmp/custom.wav");
        let (mut out, shared) = FakeOutput::new(Script {
            existing: HashSet::from([custom.clone()]),
            playable: HashSet::from([custom.clone()]),
            ..Script::default()
        });
        play_with(&mut out, "/tmp/custom.wav");
        {
            let st = shared.0.lock().unwrap();
            assert_eq!(st.files, vec![custom.clone()]);
            assert!(st.events.is_empty() && st.beeps == 0);
        }

        // 2. Custom file missing or fails -> libcanberra event plays.
        let (mut out, shared) = FakeOutput::new(Script { event_ok: true, ..Script::default() });
        play_with(&mut out, "/tmp/missing.wav");
        assert_eq!(shared.0.lock().unwrap().events, vec!["bell"]);

        let (mut out, shared) = FakeOutput::new(Script {
            event_ok: true,
            existing: HashSet::from([custom.clone()]),
            ..Script::default()
        });
        play_with(&mut out, "/tmp/custom.wav");
        assert_eq!(shared.0.lock().unwrap().events, vec!["bell"]);

        // 3. Event fails -> existing system candidate plays (after skipping one that exists but fails).
        let first = PathBuf::from(SYSTEM_SOUND_CANDIDATES[0]);
        let second = PathBuf::from(SYSTEM_SOUND_CANDIDATES[1]);
        let (mut out, shared) = FakeOutput::new(Script {
            existing: HashSet::from([first.clone(), second.clone()]),
            playable: HashSet::from([second.clone()]),
            ..Script::default()
        });
        play_with(&mut out, "");
        {
            let st = shared.0.lock().unwrap();
            assert_eq!(st.files, vec![first, second]);
            assert_eq!(st.beeps, 0);
        }

        // 4. No system sound -> synthesized chime WAV plays.
        let fallback = PathBuf::from("/tmp/keyswitch-chime.wav");
        let (mut out, shared) = FakeOutput::new(Script {
            playable: HashSet::from([fallback.clone()]),
            fallback_path: Some(fallback.clone()),
            ..Script::default()
        });
        play_with(&mut out, "");
        {
            let st = shared.0.lock().unwrap();
            assert_eq!(st.files, vec![fallback.clone()]);
            assert_eq!(st.beeps, 0);
        }

        // 5. Fallback WAV unplayable or unavailable -> beep.
        let (mut out, shared) = FakeOutput::new(Script { fallback_path: Some(fallback), ..Script::default() });
        play_with(&mut out, "");
        assert_eq!(shared.0.lock().unwrap().beeps, 1);

        let (mut out, shared) = FakeOutput::new(Script::default());
        play_with(&mut out, "");
        assert_eq!(shared.0.lock().unwrap().beeps, 1);
    }

    #[test]
    fn player_runs_asynchronously_and_stops_cleanly() {
        let (out, shared) = FakeOutput::new(Script { event_ok: true, ..Script::default() });
        let player = SoundPlayer::new(Box::new(out));
        player.play("");
        let (lock, cond) = &*shared;
        let guard = cond.wait_timeout_while(lock.lock().unwrap(), Duration::from_secs(2), |st| st.events.is_empty()).unwrap().0;
        assert_eq!(guard.events, vec!["bell"]);
        drop(guard);
        player.close();
        // Playing after close is a silent no-op.
        player.play("");
    }
}
