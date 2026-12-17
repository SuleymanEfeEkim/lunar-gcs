//! Sound and speech alerts via rodio (generated tones) and tts (speech synthesis).
//!
//! Tolerant to headless/no-audio environments: failures to open audio or TTS
//! devices are logged as warnings and do not crash the application.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// Callback signature for a custom platform speech backend `(text, bcp47_lang_tag)`.
pub type SpeechBackend = Box<dyn Fn(&str, &str) -> Result<(), String> + Send + Sync>;

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
static SPEECH_BACKEND: OnceLock<SpeechBackend> = OnceLock::new();

/// Registers a platform speech synthesis callback `(text, bcp47_lang_tag)`.
///
/// Returns `true` on the first registration and `false` if a backend was already set.
pub fn set_speech_backend(f: SpeechBackend) -> bool {
    SPEECH_BACKEND.set(f).is_ok()
}

/// Generated tone audio source implementing [`rodio::Source`].
pub struct ToneSource {
    freq: f32,
    sample_rate: u32,
    num_samples: usize,
    current_sample: usize,
    volume: f32,
}

impl ToneSource {
    /// Creates a new tone source of the given frequency, duration and volume factor (0.0 .. 1.0).
    /// If `freq <= 0.0`, silence is generated.
    pub fn new(freq: f32, duration: Duration, volume: f32) -> Self {
        let sample_rate = 44100;
        let num_samples = (duration.as_secs_f32() * sample_rate as f32) as usize;
        Self {
            freq,
            sample_rate,
            num_samples,
            current_sample: 0,
            volume: volume.clamp(0.0, 1.0),
        }
    }
}

impl Iterator for ToneSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.current_sample >= self.num_samples {
            return None;
        }

        let t = self.current_sample as f32 / self.sample_rate as f32;
        self.current_sample += 1;

        if self.freq <= 0.0 {
            return Some(0.0);
        }

        // 5ms smooth attack and release envelope to prevent audible clicks
        let ramp_len = (self.sample_rate as f32 * 0.005) as usize;
        let env = if self.current_sample < ramp_len {
            self.current_sample as f32 / ramp_len as f32
        } else if self.num_samples.saturating_sub(self.current_sample) < ramp_len {
            (self.num_samples - self.current_sample) as f32 / ramp_len as f32
        } else {
            1.0
        };

        let sample = (t * self.freq * 2.0 * std::f32::consts::PI).sin() * 0.25 * self.volume * env;
        Some(sample)
    }
}

impl rodio::Source for ToneSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        1
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_secs_f32(
            self.num_samples as f32 / self.sample_rate as f32,
        ))
    }
}

#[derive(Debug)]
enum SoundCmd {
    PlayCritical,
    PlayCaution,
    Speak(String),
    SetVolume(f32),
}

/// Thread-safe manager for generating alarm tones and speech.
#[derive(Clone)]
pub struct SoundManager {
    cmd_tx: tokio::sync::mpsc::UnboundedSender<SoundCmd>,
    volume: Arc<AtomicU32>,
    /// Session-only mute from the top bar; not persisted, so alarms are back after a restart.
    muted: Arc<AtomicBool>,
}

impl SoundManager {
    /// Creates a new sound manager and spawns its background playback thread.
    pub fn new() -> Self {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::unbounded_channel::<SoundCmd>();
        let volume = Arc::new(AtomicU32::new(100)); // Default 100%
        let vol_thread = Arc::clone(&volume);
        let muted = Arc::new(AtomicBool::new(false));
        let muted_thread = Arc::clone(&muted);

        // Tests and automated runs (LUNAR_MUTE set) must never use the speakers:
        // keep the channel but drop every command.
        if cfg!(test) || std::env::var_os("LUNAR_MUTE").is_some() {
            drop(cmd_rx);
            return Self {
                cmd_tx,
                volume,
                muted,
            };
        }

        std::thread::Builder::new()
            .name("lunar-sound-worker".to_string())
            .spawn(move || {
                // Try initializing rodio audio device
                let audio_state = match rodio::OutputStream::try_default() {
                    Ok((stream, stream_handle)) => Some((stream, stream_handle)),
                    Err(e) => {
                        tracing::warn!("Failed to initialize audio output device for alerts: {e}");
                        None
                    }
                };

                // Try initializing TTS engine
                let mut tts_engine = match speech::Tts::default() {
                    Ok(engine) => Some(engine),
                    Err(e) => {
                        tracing::warn!("Failed to initialize TTS engine: {e}");
                        None
                    }
                };

                while let Some(cmd) = cmd_rx.blocking_recv() {
                    let vol = if muted_thread.load(Ordering::Relaxed) {
                        0.0
                    } else {
                        vol_thread.load(Ordering::Relaxed) as f32 / 100.0
                    };
                    match cmd {
                        SoundCmd::PlayCritical => {
                            if vol <= 0.0 {
                                continue;
                            }
                            if let Some((_, handle)) = &audio_state {
                                match rodio::Sink::try_new(handle) {
                                    Ok(sink) => {
                                        // Two-tone chime (high-low, high-low)
                                        // High: 1100 Hz (160ms), Low: 750 Hz (160ms)
                                        sink.append(ToneSource::new(
                                            1100.0,
                                            Duration::from_millis(160),
                                            vol,
                                        ));
                                        sink.append(ToneSource::new(
                                            0.0,
                                            Duration::from_millis(40),
                                            0.0,
                                        ));
                                        sink.append(ToneSource::new(
                                            750.0,
                                            Duration::from_millis(160),
                                            vol,
                                        ));
                                        sink.append(ToneSource::new(
                                            0.0,
                                            Duration::from_millis(90),
                                            0.0,
                                        ));
                                        sink.append(ToneSource::new(
                                            1100.0,
                                            Duration::from_millis(160),
                                            vol,
                                        ));
                                        sink.append(ToneSource::new(
                                            0.0,
                                            Duration::from_millis(40),
                                            0.0,
                                        ));
                                        sink.append(ToneSource::new(
                                            750.0,
                                            Duration::from_millis(160),
                                            vol,
                                        ));
                                        sink.detach();
                                    }
                                    Err(e) => {
                                        tracing::warn!(
                                            "Failed to create audio sink for critical chime: {e}"
                                        );
                                    }
                                }
                            }
                        }
                        SoundCmd::PlayCaution => {
                            if vol <= 0.0 {
                                continue;
                            }
                            if let Some((_, handle)) = &audio_state {
                                match rodio::Sink::try_new(handle) {
                                    Ok(sink) => {
                                        // Single short beep (880 Hz, 120ms)
                                        sink.append(ToneSource::new(
                                            880.0,
                                            Duration::from_millis(120),
                                            vol,
                                        ));
                                        sink.detach();
                                    }
                                    Err(e) => {
                                        tracing::warn!(
                                            "Failed to create audio sink for caution beep: {e}"
                                        );
                                    }
                                }
                            }
                        }
                        SoundCmd::Speak(phrase) => {
                            if vol <= 0.0 {
                                continue;
                            }
                            if tts_engine.is_none() {
                                // Try re-initializing once if previously failed
                                tts_engine = speech::Tts::default().ok();
                            }
                            if let Some(engine) = &mut tts_engine
                                && let Err(e) = engine.speak(&phrase, false)
                            {
                                tracing::warn!("TTS speak failed for phrase '{phrase}': {e}");
                            }
                        }
                        SoundCmd::SetVolume(new_vol) => {
                            let clamped = (new_vol.clamp(0.0, 1.0) * 100.0).round() as u32;
                            vol_thread.store(clamped, Ordering::Relaxed);
                        }
                    }
                }
            })
            .ok();

        Self {
            cmd_tx,
            volume,
            muted,
        }
    }

    /// Triggers the two-tone critical chime.
    pub fn play_critical(&self) {
        let _ = self.cmd_tx.send(SoundCmd::PlayCritical);
    }

    /// Triggers the single caution beep.
    pub fn play_caution(&self) {
        let _ = self.cmd_tx.send(SoundCmd::PlayCaution);
    }

    /// Speaks a short message via TTS.
    pub fn speak(&self, phrase: impl Into<String>) {
        let _ = self.cmd_tx.send(SoundCmd::Speak(phrase.into()));
    }

    /// Sets the playback volume (0.0 to 1.0).
    pub fn set_volume(&self, vol: f32) {
        let clamped = (vol.clamp(0.0, 1.0) * 100.0).round() as u32;
        self.volume.store(clamped, Ordering::Relaxed);
        let _ = self.cmd_tx.send(SoundCmd::SetVolume(vol));
    }

    /// Gets the current volume (0.0 to 1.0).
    pub fn volume(&self) -> f32 {
        self.volume.load(Ordering::Relaxed) as f32 / 100.0
    }

    /// Mutes or unmutes all alarm tones and speech for this session (volume setting is kept).
    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Relaxed);
    }

    /// Whether alarms are muted for this session.
    pub fn is_muted(&self) -> bool {
        self.muted.load(Ordering::Relaxed)
    }
}

impl Default for SoundManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tone_source_generation() {
        let mut tone = ToneSource::new(440.0, Duration::from_millis(10), 1.0);
        let samples: Vec<f32> = tone.by_ref().collect();
        assert_eq!(samples.len(), 441);
        for s in samples {
            assert!(s.abs() <= 0.25);
        }
    }

    #[test]
    fn test_tone_source_silence() {
        let mut silence = ToneSource::new(0.0, Duration::from_millis(10), 1.0);
        let samples: Vec<f32> = silence.by_ref().collect();
        assert_eq!(samples.len(), 441);
        for s in samples {
            assert_eq!(s, 0.0);
        }
    }

    #[test]
    fn test_sound_manager_volume() {
        let sm = SoundManager::new();
        assert_eq!(sm.volume(), 1.0);
        sm.set_volume(0.5);
        assert!((sm.volume() - 0.5).abs() < 0.02);
        sm.set_volume(-0.5);
        assert_eq!(sm.volume(), 0.0);
        sm.set_volume(1.5);
        assert_eq!(sm.volume(), 1.0);
    }

    #[test]
    fn test_sound_manager_non_blocking_calls() {
        let sm = SoundManager::new();
        sm.play_critical();
        sm.play_caution();
        sm.speak("Test mesajı");
    }

    #[test]
    fn test_set_speech_backend_is_once_lock() {
        assert!(set_speech_backend(Box::new(|_text, _lang| Ok(()))));
        assert!(!set_speech_backend(Box::new(|_text, _lang| Ok(()))));
    }
}

/// Speech backend. On desktop, uses `tts::Tts`; on Android, delegates to the Java
/// `TextToSpeech` bridge registered via [`set_speech_backend`].
mod speech {
    #[cfg(not(target_os = "android"))]
    pub use tts::Tts;

    #[cfg(target_os = "android")]
    pub struct Tts;

    #[cfg(target_os = "android")]
    #[allow(clippy::should_implement_trait)]
    impl Tts {
        pub fn default() -> Result<Self, &'static str> {
            if super::SPEECH_BACKEND.get().is_some() {
                Ok(Self)
            } else {
                Err("speech backend is not registered")
            }
        }

        pub fn speak(&mut self, text: &str, _interrupt: bool) -> Result<(), String> {
            let Some(backend) = super::SPEECH_BACKEND.get() else {
                return Err("speech backend is not registered".to_string());
            };
            let lang = if lunar_core::lang::is_english() {
                "en-US"
            } else {
                "tr-TR"
            };
            backend(text, lang)
        }
    }
}
