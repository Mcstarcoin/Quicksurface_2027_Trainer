//! Little synthesized sound effects: soft chimes for ticks, a rising
//! arpeggio for a finished lesson, a fanfare for a level-up.
//!
//! Every sound is generated in code (no audio files), mixed on an audio
//! thread and played through the default output device with `cpal`.
//! Sound is available on Windows and macOS; elsewhere [`Sound`] is silent.

use std::f32::consts::TAU;

/// Something worth a sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sfx {
    /// Navigation and small buttons.
    Click,
    /// A step ticked; the combo raises the pitch.
    Step {
        combo: u32,
    },
    Uncheck,
    Correct,
    Wrong,
    LessonDone,
    LevelUp,
    Badge,
    /// Daily goal or perfect-lesson bonus.
    Bonus,
    /// Streak extended.
    Streak,
}

/// C major pentatonic, so any run of combo notes sounds good.
const PENTATONIC: [f32; 5] = [0.0, 2.0, 4.0, 7.0, 9.0];

fn midi(n: f32) -> f32 {
    440.0 * 2f32.powf((n - 69.0) / 12.0)
}

/// One plucked or bell-like note added into `out`.
struct Note {
    start: f32,
    freq: f32,
    len: f32,
    amp: f32,
    /// Overtones as (ratio, gain).
    partials: &'static [(f32, f32)],
    /// Seconds for the sound to fall by about 63%.
    decay: f32,
}

const SOFT: &[(f32, f32)] = &[(1.0, 1.0), (2.0, 0.25), (3.0, 0.08)];
const BELL: &[(f32, f32)] = &[(1.0, 1.0), (2.76, 0.35), (5.4, 0.12), (8.93, 0.05)];
const WARM: &[(f32, f32)] = &[(1.0, 1.0), (2.0, 0.4), (3.0, 0.2), (4.0, 0.1)];

fn render(notes: &[Note], rate: f32) -> Vec<f32> {
    let total = notes.iter().map(|n| n.start + n.len).fold(0.0, f32::max);
    let mut out = vec![0.0f32; (total * rate).ceil() as usize + 1];
    for n in notes {
        let s0 = (n.start * rate) as usize;
        let len = (n.len * rate) as usize;
        let attack = (0.006 * rate).max(1.0);
        for i in 0..len {
            let t = i as f32 / rate;
            let env = (i as f32 / attack).min(1.0) * (-t / n.decay).exp();
            // Short fade at the end so nothing clicks.
            let tail = ((len - i) as f32 / (0.01 * rate)).min(1.0);
            let mut v = 0.0;
            for (ratio, gain) in n.partials {
                v += gain * (TAU * n.freq * ratio * t).sin();
            }
            if let Some(o) = out.get_mut(s0 + i) {
                *o += v * env * tail * n.amp;
            }
        }
    }
    out
}

/// The samples (mono, -1..1) for a sound at a sample rate.
pub fn synth(sfx: Sfx, rate: f32) -> Vec<f32> {
    let note = |start: f32, m: f32, len: f32, amp: f32, partials, decay| Note {
        start,
        freq: midi(m),
        len,
        amp,
        partials,
        decay,
    };
    let notes: Vec<Note> = match sfx {
        Sfx::Click => vec![note(0.0, 96.0, 0.04, 0.12, SOFT, 0.012)],
        Sfx::Step { combo } => {
            let i = combo.saturating_sub(1).min(14) as usize;
            let m = 72.0 + 12.0 * (i / 5) as f32 + PENTATONIC[i % 5];
            vec![
                note(0.0, m, 0.35, 0.30, SOFT, 0.12),
                note(0.0, m + 12.0, 0.25, 0.08, SOFT, 0.06),
            ]
        }
        Sfx::Uncheck => vec![note(0.0, 64.0, 0.18, 0.18, SOFT, 0.06)],
        Sfx::Correct => vec![
            note(0.0, 76.0, 0.25, 0.28, SOFT, 0.10),
            note(0.09, 83.0, 0.45, 0.28, SOFT, 0.18),
        ],
        Sfx::Wrong => vec![
            note(0.0, 62.0, 0.22, 0.24, WARM, 0.09),
            note(0.12, 58.0, 0.35, 0.24, WARM, 0.12),
        ],
        Sfx::LessonDone => [72.0, 76.0, 79.0, 84.0]
            .iter()
            .enumerate()
            .map(|(k, m)| note(k as f32 * 0.085, *m, 0.8, 0.24, SOFT, 0.28))
            .chain([note(0.34, 88.0, 1.0, 0.10, BELL, 0.45)])
            .collect(),
        Sfx::LevelUp => {
            let mut v: Vec<Note> = [67.0, 72.0, 76.0, 79.0, 84.0]
                .iter()
                .enumerate()
                .map(|(k, m)| note(k as f32 * 0.07, *m, 0.6, 0.22, WARM, 0.2))
                .collect();
            for m in [72.0, 76.0, 79.0, 84.0] {
                v.push(note(0.4, m, 1.4, 0.13, SOFT, 0.6));
            }
            v.push(note(0.4, 96.0, 1.2, 0.05, BELL, 0.5));
            v
        }
        Sfx::Badge => vec![
            note(0.0, 84.0, 1.4, 0.20, BELL, 0.5),
            note(0.12, 91.0, 1.3, 0.16, BELL, 0.45),
            note(0.24, 96.0, 1.2, 0.12, BELL, 0.4),
        ],
        Sfx::Bonus => vec![
            note(0.0, 79.0, 0.3, 0.22, SOFT, 0.1),
            note(0.07, 84.0, 0.3, 0.22, SOFT, 0.1),
            note(0.14, 88.0, 0.6, 0.22, BELL, 0.25),
        ],
        Sfx::Streak => vec![
            note(0.0, 69.0, 0.4, 0.22, WARM, 0.14),
            note(0.1, 76.0, 0.6, 0.22, WARM, 0.2),
        ],
    };
    let mut out = render(&notes, rate);
    let peak = out.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if peak > 0.9 {
        let k = 0.9 / peak;
        out.iter_mut().for_each(|v| *v *= k);
    }
    out
}

/// The window's handle to the audio thread.
pub struct Sound {
    pub enabled: bool,
    /// 0..=1
    pub volume: f32,
    /// Every sound asked for, newest last (kept short; for tests and debugging).
    pub history: Vec<Sfx>,
    backend: Option<backend::Player>,
}

impl Default for Sound {
    fn default() -> Self {
        Self {
            enabled: true,
            volume: 0.7,
            history: Vec::new(),
            backend: None,
        }
    }
}

impl Sound {
    /// A handle with no device yet; call [`Sound::start`] to open one.
    pub fn new(enabled: bool, volume: f32) -> Self {
        Self {
            enabled,
            volume,
            ..Default::default()
        }
    }

    /// Open the default output device on a background thread. Without a
    /// device (or on Linux) sounds are silently skipped.
    pub fn start(&mut self) {
        if self.backend.is_none() {
            self.backend = backend::Player::start();
        }
    }

    pub fn is_live(&self) -> bool {
        self.backend.is_some()
    }

    pub fn play(&mut self, sfx: Sfx) {
        if !self.enabled || self.volume <= 0.0 {
            return;
        }
        self.history.push(sfx);
        if self.history.len() > 32 {
            self.history.remove(0);
        }
        if let Some(b) = &self.backend {
            b.play(sfx, self.volume);
        }
    }
}

#[cfg(any(windows, target_os = "macos"))]
mod backend {
    use super::{synth, Sfx};
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::sync::mpsc::{channel, Sender};
    use std::sync::{Arc, Mutex};

    struct Voice {
        samples: Arc<Vec<f32>>,
        pos: usize,
        gain: f32,
    }

    pub struct Player {
        tx: Sender<(Sfx, f32)>,
    }

    impl Player {
        pub fn start() -> Option<Self> {
            let (tx, rx) = channel::<(Sfx, f32)>();
            let (ready_tx, ready_rx) = channel::<bool>();
            std::thread::Builder::new()
                .name("qs-sound".into())
                .spawn(move || {
                    let voices: Arc<Mutex<Vec<Voice>>> = Arc::default();
                    let Some((stream, rate)) = open(voices.clone()) else {
                        let _ = ready_tx.send(false);
                        return;
                    };
                    let _ = ready_tx.send(true);
                    let mut cache: Vec<(Sfx, Arc<Vec<f32>>)> = Vec::new();
                    // The stream lives as long as this thread, which ends when
                    // the window drops its sender.
                    while let Ok((sfx, gain)) = rx.recv() {
                        let samples = match cache.iter().find(|(s, _)| *s == sfx) {
                            Some((_, buf)) => buf.clone(),
                            None => {
                                let buf = Arc::new(synth(sfx, rate));
                                cache.push((sfx, buf.clone()));
                                buf
                            }
                        };
                        if let Ok(mut v) = voices.lock() {
                            v.push(Voice {
                                samples,
                                pos: 0,
                                gain,
                            });
                        }
                    }
                    drop(stream);
                })
                .ok()?;
            match ready_rx.recv() {
                Ok(true) => Some(Self { tx }),
                _ => None,
            }
        }

        pub fn play(&self, sfx: Sfx, volume: f32) {
            let _ = self.tx.send((sfx, volume));
        }
    }

    fn open(voices: Arc<Mutex<Vec<Voice>>>) -> Option<(cpal::Stream, f32)> {
        let host = cpal::default_host();
        let device = host.default_output_device()?;
        let supported = device.default_output_config().ok()?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let channels = config.channels as usize;
        let rate = config.sample_rate as f32;
        let err = |_e| {};
        macro_rules! build {
            ($t:ty) => {
                device.build_output_stream(
                    config.clone(),
                    move |data: &mut [$t], _: &cpal::OutputCallbackInfo| {
                        mix(data, channels, &voices)
                    },
                    err,
                    None,
                )
            };
        }
        let stream = match format {
            cpal::SampleFormat::F32 => build!(f32),
            cpal::SampleFormat::I16 => build!(i16),
            cpal::SampleFormat::U16 => build!(u16),
            cpal::SampleFormat::I32 => build!(i32),
            _ => return None,
        }
        .ok()?;
        stream.play().ok()?;
        Some((stream, rate))
    }

    fn mix<T: cpal::Sample + cpal::FromSample<f32>>(
        out: &mut [T],
        channels: usize,
        voices: &Mutex<Vec<Voice>>,
    ) {
        let Ok(mut voices) = voices.try_lock() else {
            out.iter_mut().for_each(|s| *s = T::from_sample(0.0f32));
            return;
        };
        for frame in out.chunks_mut(channels.max(1)) {
            let mut v = 0.0f32;
            for voice in voices.iter_mut() {
                if let Some(s) = voice.samples.get(voice.pos) {
                    v += s * voice.gain;
                }
                voice.pos += 1;
            }
            let v = v.clamp(-1.0, 1.0);
            for s in frame.iter_mut() {
                *s = T::from_sample(v);
            }
        }
        voices.retain(|v| v.pos < v.samples.len());
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod backend {
    use super::Sfx;

    pub struct Player;

    impl Player {
        pub fn start() -> Option<Self> {
            None
        }
        pub fn play(&self, _sfx: Sfx, _volume: f32) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_short_loud_enough_and_never_clips() {
        let all = [
            Sfx::Click,
            Sfx::Step { combo: 1 },
            Sfx::Step { combo: 30 },
            Sfx::Uncheck,
            Sfx::Correct,
            Sfx::Wrong,
            Sfx::LessonDone,
            Sfx::LevelUp,
            Sfx::Badge,
            Sfx::Bonus,
            Sfx::Streak,
        ];
        for sfx in all {
            let s = synth(sfx, 48_000.0);
            let secs = s.len() as f32 / 48_000.0;
            assert!(secs > 0.02 && secs < 2.5, "{sfx:?} lasts {secs}s");
            let peak = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.03 && peak <= 0.9001, "{sfx:?} peak {peak}");
            assert!(s.iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn combo_climbs_in_pitch() {
        let pitch = |combo| {
            // Count zero crossings in the first 0.1 s.
            let s = synth(Sfx::Step { combo }, 48_000.0);
            s[..4800]
                .windows(2)
                .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
                .count()
        };
        assert!(pitch(1) < pitch(3));
        assert!(pitch(3) < pitch(6));
    }

    #[test]
    fn muted_sound_records_nothing() {
        let mut s = Sound::new(false, 0.7);
        s.play(Sfx::Click);
        assert!(s.history.is_empty());
        s.enabled = true;
        s.play(Sfx::Click);
        assert_eq!(s.history, vec![Sfx::Click]);
    }
}
