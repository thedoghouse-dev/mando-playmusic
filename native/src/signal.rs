//! Match the original 1024-sample Web Audio analyser window.
use std::{f32::consts::TAU, time::Instant};
pub fn byte(v: f32) -> u8 {
    (128. + v * 128.) as u8
}

pub fn window(pcm: &[f32], source: u32, rate: u32) -> Vec<f32> {
    let mut out = vec![0.; 2048];
    let frames = pcm.len() / 2;
    if frames == 0 || source == 0 || rate == 0 {
        return out;
    }
    for (i, pair) in out.rchunks_exact_mut(2).enumerate() {
        let pos = (frames - 1) as f64 - i as f64 * source as f64 / rate as f64;
        if pos < 0. {
            break;
        }
        let a = pos as usize;
        let b = (a + 1).min(frames - 1);
        for ch in 0..2 {
            let v = pcm[2 * a + ch];
            pair[ch] = v + (pcm[2 * b + ch] - v) * pos.fract() as f32;
        }
    }
    out
}

#[derive(Default)]
pub struct Detector {
    previous: f32,
    average: f32,
    last: Option<Instant>,
    beat: Option<Instant>,
}
impl Detector {
    pub fn update(&mut self, pcm: &[f32], rate: u32, sensitivity: f32, now: Instant) -> bool {
        let dt = self
            .last
            .replace(now)
            .map_or(0.033, |t| (now - t).as_secs_f32().clamp(0.001, 0.1));
        let mut rms = 0.;
        let mut signal = [0.; 1024];
        for (i, pair) in pcm.chunks_exact(2).take(1024).enumerate() {
            let mono = (pair[0] + pair[1]) * 0.5;
            rms += ((byte(mono) as f32 - 128.) / 128.).powi(2);
            let phase = TAU * i as f32 / 1024.;
            signal[i] = mono * (0.42 - 0.5 * phase.cos() + 0.08 * (phase * 2.).cos());
        }
        // Only the non-DC bins up to 300 Hz contribute to beat detection.
        let bins = (300 * 1024 / rate.max(1)).clamp(1, 511);
        let mut energy = 0.;
        for k in 1..=bins {
            let mut re = 0.;
            let mut im = 0.;
            for (i, x) in signal.iter().enumerate() {
                let (s, c) = (TAU * k as f32 * i as f32 / 1024.).sin_cos();
                re += x * c;
                im += x * s;
            }
            energy += re.hypot(im) / 1024.;
        }
        energy /= bins as f32;
        let hit = (rms / 1024.).sqrt() > 0.006
            && energy > 0.008
            && energy > self.average * 1.65 / sensitivity.max(0.25).sqrt()
            && energy > self.previous * 1.08
            && self.beat.is_none_or(|t| (now - t).as_secs_f32() > 0.2);
        self.average += (1. - (-dt / 0.7).exp()) * (energy - self.average);
        self.previous = energy;
        if hit {
            self.beat = Some(now)
        }
        hit
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn latest_stereo() {
        let samples = window(&[1., -1., 0., 0.], 24000, 48000);
        assert_eq!(&samples[2040..], &[0., 0., 1., -1., 0.5, -0.5, 0., 0.]);
        assert_eq!(window(&[], 44100, 48000), vec![0.; 2048]);
        assert_eq!(
            [byte(-2.), byte(-0.001), byte(0.), byte(1.)],
            [0, 127, 128, 255]
        );
    }
    #[test]
    fn bass_onset() {
        let mut d = Detector::default();
        let t = Instant::now();
        let tone = |k: f32| {
            (0..1024)
                .flat_map(|i| [(TAU * k * i as f32 / 1024.).sin(); 2])
                .collect::<Vec<_>>()
        };
        assert!(!d.update(&tone(40.), 48000, 1., t));
        assert!(d.update(&tone(2.), 48000, 1., t));
        assert!(!d.update(&tone(2.), 48000, 1., t));
    }
}
