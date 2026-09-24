//! Short synthesised sound effects (no audio files to license).
//! Compiled out without the `sound` feature.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sfx {
    Move,
    Capture,
    Check,
    Notify,
    GameEnd,
}

#[cfg(feature = "sound")]
mod imp {
    use super::Sfx;
    use std::num::NonZero;

    const RATE: u32 = 44_100;

    pub struct Player {
        sink: Option<rodio::MixerDeviceSink>,
        failed: bool,
    }

    impl Player {
        pub fn new() -> Self {
            Player {
                sink: None,
                failed: false,
            }
        }

        pub fn play(&mut self, sfx: Sfx, volume: f32) {
            if self.failed || volume <= 0.0 {
                return;
            }
            if self.sink.is_none() {
                match rodio::DeviceSinkBuilder::open_default_sink() {
                    Ok(mut s) => {
                        s.log_on_drop(false);
                        self.sink = Some(s);
                    }
                    Err(e) => {
                        tracing::warn!("audio unavailable: {e}");
                        self.failed = true;
                        return;
                    }
                }
            }
            let samples: Vec<f32> = synth(sfx)
                .into_iter()
                .map(|s| s * volume.clamp(0.0, 1.0))
                .collect();
            let buf = rodio::buffer::SamplesBuffer::new(
                NonZero::new(1).unwrap(),
                NonZero::new(RATE).unwrap(),
                samples,
            );
            if let Some(s) = &self.sink {
                s.mixer().add(buf);
            }
        }
    }

    fn env(t: f32, attack: f32, decay: f32) -> f32 {
        if t < attack {
            t / attack
        } else {
            (-(t - attack) / decay).exp()
        }
    }

    /// Deterministic noise (no RNG needed).
    fn noise(i: usize) -> f32 {
        let mut x = (i as u32)
            .wrapping_mul(747_796_405)
            .wrapping_add(2_891_336_453);
        x = ((x >> ((x >> 28) + 4)) ^ x).wrapping_mul(277_803_737);
        ((x >> 22) ^ x) as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    fn tone(freqs: &[(f32, f32, f32)], len: f32) -> Vec<f32> {
        // (frequency, start, amplitude)
        let n = (len * RATE as f32) as usize;
        (0..n)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                freqs
                    .iter()
                    .map(|&(f, start, a)| {
                        if t < start {
                            0.0
                        } else {
                            let tt = t - start;
                            a * env(tt, 0.005, 0.18) * (std::f32::consts::TAU * f * tt).sin()
                        }
                    })
                    .sum::<f32>()
            })
            .collect()
    }

    pub fn synth(sfx: Sfx) -> Vec<f32> {
        match sfx {
            Sfx::Move | Sfx::Capture => {
                let (len, body, amp) = if sfx == Sfx::Move {
                    (0.09, 180.0, 0.55)
                } else {
                    (0.14, 120.0, 0.8)
                };
                let n = (len * RATE as f32) as usize;
                let mut lp = 0.0f32;
                (0..n)
                    .map(|i| {
                        let t = i as f32 / RATE as f32;
                        // Low-passed noise click + short wooden body resonance.
                        lp += 0.35 * (noise(i) - lp);
                        let click = lp * env(t, 0.001, 0.012);
                        let thump = (std::f32::consts::TAU * body * t).sin() * env(t, 0.002, 0.03);
                        amp * (0.8 * click + 0.6 * thump)
                    })
                    .collect()
            }
            Sfx::Check => tone(&[(660.0, 0.0, 0.25), (880.0, 0.07, 0.25)], 0.4),
            Sfx::Notify => tone(&[(784.0, 0.0, 0.22), (1175.0, 0.09, 0.18)], 0.45),
            Sfx::GameEnd => tone(
                &[(523.0, 0.0, 0.2), (659.0, 0.1, 0.18), (784.0, 0.2, 0.18)],
                0.7,
            ),
        }
    }
}

#[cfg(not(feature = "sound"))]
mod imp {
    use super::Sfx;
    pub struct Player;
    impl Player {
        pub fn new() -> Self {
            Player
        }
        pub fn play(&mut self, _sfx: Sfx, _volume: f32) {}
    }
}

pub use imp::Player;

impl Default for Player {
    fn default() -> Self {
        Player::new()
    }
}

#[cfg(all(test, feature = "sound"))]
mod tests {
    #[test]
    fn sounds_are_short_and_bounded() {
        for s in [
            super::Sfx::Move,
            super::Sfx::Capture,
            super::Sfx::Check,
            super::Sfx::Notify,
            super::Sfx::GameEnd,
        ] {
            let v = super::imp::synth(s);
            assert!(!v.is_empty() && v.len() < 44_100);
            assert!(v.iter().all(|x| x.abs() <= 1.0), "{s:?} clips");
        }
    }
}
