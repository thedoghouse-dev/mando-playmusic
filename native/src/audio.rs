use rodio::{source::SeekError, Source};
use std::{
    f32::consts::TAU,
    sync::{Arc, Mutex},
    time::Duration,
};

pub const HZ: [f32; 6] = [60., 200., 600., 2000., 6000., 14000.];
pub const PRESETS: [(&str, [i8; 6]); 6] = [
    ("Flat", [0; 6]),
    ("Bass boost", [6, 3, 0, 0, 0, 0]),
    ("Vocals", [-3, -1, 2, 4, 2, 0]),
    ("Bright", [-2, 0, 0, 1, 3, 5]),
    ("Rock", [4, 2, -2, 1, 3, 4]),
    ("Warm", [2, 3, 1, 0, -2, -3]),
];

#[derive(Default)]
pub struct Controls {
    pub gains: [i8; 6],
    pub wave: Vec<f32>,
    pub pcm: Vec<f32>,
    pub rate: u32,
}
pub type Shared = Arc<Mutex<Controls>>;

// Normalized RBJ low shelf, four peaking filters, and high shelf.
#[derive(Clone, Copy)]
struct Filter([f32; 5]);
impl Filter {
    fn new(i: usize, db: f32, rate: f32) -> Self {
        let a = 10f32.powf(db / 40.);
        let (s, c) = (TAU * (HZ[i] / rate).min(0.48)).sin_cos();
        let p = a + 1.;
        let m = a - 1.;
        let r = (2. * a).sqrt() * s;
        let [b0, b1, b2, a0, a1, a2] = match i {
            0 => [
                a * (p - m * c + r),
                2. * a * (m - p * c),
                a * (p - m * c - r),
                p + m * c + r,
                -2. * (m + p * c),
                p + m * c - r,
            ],
            5 => [
                a * (p + m * c + r),
                -2. * a * (m + p * c),
                a * (p + m * c - r),
                p - m * c + r,
                2. * (m - p * c),
                p - m * c - r,
            ],
            _ => [
                1. + s * a / 2.,
                -2. * c,
                1. - s * a / 2.,
                1. + s / (2. * a),
                -2. * c,
                1. - s / (2. * a),
            ],
        };
        Self([b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0])
    }
    fn run(self, x: f32, z: &mut [f32; 2]) -> f32 {
        let [b0, b1, b2, a1, a2] = self.0;
        let y = b0 * x + z[0];
        z[0] = b1 * x - a1 * y + z[1];
        z[1] = b2 * x - a2 * y;
        y
    }
}
pub struct Equalized<S> {
    src: S,
    shared: Shared,
    filters: [Filter; 6],
    state: Vec<[[f32; 2]; 6]>,
    channel: usize,
    levels: [f32; 6],
    trim: f32,
    wave: Vec<f32>,
    stereo: Vec<f32>,
}
impl<S: Source<Item = f32>> Equalized<S> {
    pub fn new(src: S, shared: Shared) -> Self {
        let state = vec![[[0.; 2]; 6]; src.channels() as usize];
        let levels = shared.lock().unwrap().gains.map(f32::from);
        let mut eq = Self {
            src,
            shared,
            state,
            levels,
            filters: [Filter([0.; 5]); 6],
            trim: 1.,
            channel: 0,
            wave: Vec::with_capacity(512),
            stereo: Vec::with_capacity(1024),
        };
        eq.configure();
        eq
    }
    fn configure(&mut self) {
        let rate = self.src.sample_rate() as f32;
        self.filters = std::array::from_fn(|i| Filter::new(i, self.levels[i], rate));
        self.trim = 10f32.powf(-self.levels.into_iter().fold(0., f32::max) / 20.);
    }
    fn refresh(&mut self) {
        let mut changed = false;
        if let Ok(mut controls) = self.shared.try_lock() {
            if self.wave.len() == 512 {
                controls.wave.clone_from(&self.wave);
                controls.rate = self.src.sample_rate();
                if controls.pcm.len() >= 16384 {
                    controls.pcm.drain(..8192);
                }
                controls.pcm.extend_from_slice(&self.stereo);
                self.stereo.clear();
                self.wave.clear();
            }
            for (level, target) in self.levels.iter_mut().zip(controls.gains) {
                let d = target as f32 - *level;
                if d != 0. {
                    *level += d.clamp(-0.5, 0.5);
                    changed = true;
                }
            }
        }
        if changed {
            self.configure();
        }
    }
}
impl<S: Source<Item = f32>> Iterator for Equalized<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let mut x = self.src.next()?;
        if self.channel == 0 && self.wave.len() % 128 == 0 {
            self.refresh();
        }
        x *= self.trim;
        for (filter, state) in self.filters.iter().zip(&mut self.state[self.channel]) {
            x = filter.run(x, state);
        }
        if self.channel == 0 && self.wave.len() < 512 {
            self.wave.push(x);
            self.stereo.extend_from_slice(&[x, x]);
        } else if self.channel > 0 && !self.wave.is_empty() {
            let i = self.wave.len() - 1;
            if self.channel == 1 {
                self.stereo[2 * i + 1] = x;
            } else if self.channel == 2 && self.state.len() != 4
                || self.channel == 3 && self.state.len() >= 6
            {
                for v in &mut self.stereo[2 * i..] {
                    *v = 0.75 * *v + 0.25 * x;
                }
            } else {
                let side = self.channel % 2;
                let v = &mut self.stereo[2 * i + side];
                *v = 0.7 * *v + 0.3 * x;
            }
            self.wave[i] = self.wave[i] + (x - self.wave[i]) / (self.channel + 1) as f32;
        }
        self.channel = (self.channel + 1) % self.state.len();
        Some(x.clamp(-1., 1.))
    }
}
impl<S: Source<Item = f32>> Source for Equalized<S> {
    fn channels(&self) -> u16 {
        self.src.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.src.sample_rate()
    }
    fn current_frame_len(&self) -> Option<usize> {
        self.src.current_frame_len()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.src.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.src.try_seek(pos)?;
        self.state.fill([[0.; 2]; 6]);
        self.channel = 0;
        self.stereo.clear();
        self.shared.lock().unwrap().pcm.clear();
        self.wave.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bypass_restores_signal_after_live_change() {
        let shared = Shared::default();
        let src = rodio::buffer::SamplesBuffer::new(1, 44100, vec![0.25f32; 44100]);
        let mut eq = Equalized::new(src, shared.clone());
        assert_eq!(eq.next(), Some(0.25));
        shared.lock().unwrap().gains = [-12, 0, 0, 0, 0, 0];
        assert!((eq.nth(16000).unwrap() - 0.063).abs() < 0.005);
        shared.lock().unwrap().gains = [0; 6];
        assert!((eq.nth(16000).unwrap() - 0.25).abs() < 0.005);
    }
    #[test]
    fn visualization_keeps_stereo() {
        let shared = Shared::default();
        let input = rodio::buffer::SamplesBuffer::new(2, 44100, [0.25f32, -0.25].repeat(513));
        let _ = Equalized::new(input, shared.clone()).count();
        let controls = shared.lock().unwrap();
        assert_eq!(controls.pcm, [0.25f32, -0.25].repeat(512));
        assert_eq!(controls.wave, vec![0.; 512]);
    }
    #[test]
    fn selective_and_stereo() {
        for (hz, expected) in [(20., 0.25), (2000., 1.)] {
            let signal: Vec<f32> = (0..48000)
                .flat_map(|n| [(TAU * hz * n as f32 / 48000.).sin() * 0.5, 0.])
                .collect();
            let input = rodio::buffer::SamplesBuffer::new(2, 48000, signal);
            let controls = Shared::default();
            controls.lock().unwrap().gains[0] = -12;
            let output: Vec<_> = Equalized::new(input, controls).skip(48000).collect();
            assert!(output.iter().skip(1).step_by(2).all(|v| *v == 0.));
            assert!((output.into_iter().fold(0., f32::max) * 2. - expected).abs() < 0.02);
        }
    }
}
