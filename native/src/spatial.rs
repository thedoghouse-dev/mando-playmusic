//! Headphone decoder. ACN/SN3D coordinates are front, left, up.
//! Integrate the spherical sound field against measured ear responses,
//! then convolve each harmonic with the resulting two FIRs.
use std::f32::consts::{PI, TAU};
use std::sync::{Arc, Mutex};
const TAPS: usize = 112;
type Fir = [[f32; TAPS]; 2];
pub type Shared = Arc<Mutex<Pose>>;
#[derive(Copy, Clone, PartialEq, Default)]
pub struct Pose {
    pub angles: [f32; 3],
    pub enabled: bool,
}

struct Point {
    dir: [f32; 3],
    weight: f32,
    ears: Fir,
}
fn hrir(elevation: f32, azimuth: f32) -> Fir {
    // OpenAL Soft's 48 kHz SADIE D1 MinPHR03, one field, 13 elevations.
    const DATA: &[u8; 382557] = include_bytes!("../assets/SADIE-D1.mhr");
    let mut ears = [[0.; TAPS]; 2];
    let el = (6. + elevation * 12. / PI).clamp(0., 12.);
    for (side, ear) in ears.iter_mut().enumerate() {
        let az = (if side == 0 { -azimuth } else { azimuth }).rem_euclid(TAU) * 180. / TAU;
        for (e, we) in [
            (el as usize, 1. - el.fract()),
            (el as usize + 1, el.fract()),
        ] {
            for (a, wa) in [
                (az as usize, 1. - az.fract()),
                (az as usize + 1, az.fract()),
            ] {
                let index = match e {
                    0 => 0,
                    12.. => 1981,
                    _ => 1 + (e - 1) * 180 + a % 180,
                };
                let delay = DATA[31 + 1982 * 64 * 3 + index] as f32 / 4.;
                for i in 0..64 {
                    let j = 31 + (index * 64 + i) * 3;
                    let sample = i32::from_le_bytes([0, DATA[j], DATA[j + 1], DATA[j + 2]]) as f32
                        / 2147483648.;
                    let value = sample * we * wa;
                    let t = delay as usize + i;
                    ear[t] += value * (1. - delay.fract());
                    ear[t + 1] += value * delay.fract();
                }
            }
        }
    }
    ears
}
// Gauss-Legendre latitude rings and uniform azimuths. Sample at least
// twice the maximum azimuthal frequency, including at higher orders.
fn sphere(order: usize) -> Vec<Point> {
    let rings = (order + 1).max(7);
    let mut points = Vec::new();
    for i in 0..rings {
        let mut z = (PI * (i as f32 + 0.75) / (rings as f32 + 0.5)).cos();
        let mut slope = 0.;
        for _ in 0..8 {
            let (mut p, mut prev) = (1., 0.);
            for l in 1..=rings {
                let l = l as f32;
                (p, prev) = (((2. * l - 1.) * z * p - (l - 1.) * prev) / l, p);
            }
            slope = rings as f32 * (prev - z * p) / (1. - z * z);
            z -= p / slope;
        }
        let radius = (1. - z * z).sqrt();
        let weight = 1. / ((1. - z * z) * slope * slope * (2 * rings) as f32);
        for j in 0..2 * rings {
            let az = PI * j as f32 / rings as f32;
            points.push(Point {
                dir: [radius * az.cos(), radius * az.sin(), z],
                weight,
                ears: hrir(z.asin(), az),
            });
        }
    }
    points
}
fn rotate([x, y, z]: [f32; 3], [yaw, pitch, roll]: [f32; 3]) -> [f32; 3] {
    let (s, c) = roll.to_radians().sin_cos();
    let (y, z) = (c * y - s * z, s * y + c * z);
    let (s, c) = pitch.to_radians().sin_cos();
    let (x, z) = (c * x - s * z, s * x + c * z);
    let (s, c) = yaw.to_radians().sin_cos();
    [c * x - s * y, s * x + c * y, z]
}
// Associated Legendre recurrence without Condon-Shortley phase.
fn harmonics([x, y, z]: [f32; 3], order: usize) -> [f32; 225] {
    let mut ylm = [0.; 225];
    let az = y.atan2(x);
    let mut diagonal = 1.;
    for m in 0..=order {
        let (sin, cos) = (m as f32 * az).sin_cos();
        let mut norm = if m == 0 { 1. } else { 2. };
        for k in 1..=2 * m {
            norm /= k as f64
        }
        let mut prev = 0.;
        let mut p = diagonal;
        for l in m..=order {
            let k = l * (l + 1);
            let val = (p * norm.sqrt()) as f32;
            ylm[k + m] = val * cos;
            if m > 0 {
                ylm[k - m] = val * sin
            }
            let next =
                ((2 * l + 1) as f64 * z as f64 * p - (l + m) as f64 * prev) / (l + 1 - m) as f64;
            (p, prev) = (next, p);
            norm *= (l + 1 - m) as f64 / (l + 1 + m) as f64;
        }
        diagonal *= (2 * m + 1) as f64 * (1. - (z as f64).powi(2)).max(0.).sqrt();
    }
    ylm
}
pub struct Field {
    pose: Shared,
    previous: Option<Pose>,
    ambi: usize,
    order: usize,
    points: Vec<Point>,
    filters: Vec<Fir>,
    history: Vec<[f32; TAPS]>,
    work: Vec<f32>,
    band: Vec<f32>,
    output: Vec<f32>,
}
impl Field {
    pub fn new(ambi: usize, pose: Shared) -> Self {
        let order = ambi.isqrt() - 1;
        Self {
            pose,
            previous: None,
            ambi,
            order,
            points: sphere(order),
            filters: vec![[[0.; TAPS]; 2]; ambi],
            history: vec![[0.; TAPS]; ambi],
            work: Vec::new(),
            band: Vec::new(),
            output: Vec::new(),
        }
    }
    pub fn reset(&mut self) {
        self.history.fill([0.; TAPS]);
        self.previous = None;
    }
    fn filters(&self, pose: Pose) -> Vec<Fir> {
        let mut filters = vec![[[0.; TAPS]; 2]; self.ambi];
        if !pose.enabled {
            let w = if self.ambi == 1 { 1. } else { 0.5 };
            filters[0][0][0] = w;
            filters[0][1][0] = w;
            if self.ambi > 1 {
                filters[1][0][0] = 0.5;
                filters[1][1][0] = -0.5;
            }
            return filters;
        }
        for point in &self.points {
            let basis = harmonics(rotate(point.dir, pose.angles), self.order);
            for (index, filter) in filters.iter_mut().enumerate() {
                let l = index.isqrt();
                let taper = (PI * l as f32 / (2. * (self.order + 1) as f32)).cos();
                let weight = point.weight * basis[index] * (2 * l + 1) as f32 * taper;
                for (ear, coeff) in filter.iter_mut().zip(&point.ears) {
                    for (dst, &v) in ear.iter_mut().zip(coeff) {
                        *dst += weight * v
                    }
                }
            }
        }
        filters
    }
    pub fn render(&mut self, pcm: &mut Vec<f32>, width: usize) {
        let frames = pcm.len() / width;
        let pose = self
            .pose
            .try_lock()
            .map(|v| *v)
            .unwrap_or_else(|_| self.previous.unwrap_or_default());
        let old = if self.previous != Some(pose) {
            let next = self.filters(pose);
            let old = std::mem::replace(&mut self.filters, next);
            self.previous.replace(pose).map(|_| old)
        } else {
            None
        };
        self.output.clear();
        self.output.resize(frames * 2, 0.);
        self.work.resize(frames + TAPS, 0.);
        for ch in 0..self.ambi {
            self.work[..TAPS].copy_from_slice(&self.history[ch]);
            for (dst, frame) in self.work[TAPS..].iter_mut().zip(pcm.chunks_exact(width)) {
                *dst = frame[ch]
            }
            self.history[ch].copy_from_slice(&self.work[frames..]);
            // Block convolution over contiguous input. Crossfade changed filters
            // over one packet to avoid discontinuities during movement.
            for side in 0..2 {
                let band = &mut self.band;
                band.clear();
                band.resize(frames, 0.);
                for (k, &v) in self.filters[ch][side].iter().enumerate() {
                    let before = old.as_ref().map_or(v, |o| o[ch][side][k]);
                    if before == 0. && v == 0. {
                        continue;
                    }
                    let source = &self.work[TAPS - k..TAPS - k + frames];
                    if before == v {
                        for (y, x) in band.iter_mut().zip(source) {
                            *y += v * x
                        }
                    } else {
                        let delta = (v - before) / frames as f32;
                        for (i, (y, x)) in band.iter_mut().zip(source).enumerate() {
                            *y += (before + delta * (i + 1) as f32) * x
                        }
                    }
                }
                for (out, val) in self.output.chunks_exact_mut(2).zip(band) {
                    out[side] += *val
                }
            }
        }
        if width > self.ambi {
            for (out, src) in self.output.chunks_exact_mut(2).zip(pcm.chunks_exact(width)) {
                for i in 0..2 {
                    out[i] = 0.5 * (out[i] + src[self.ambi + i]);
                }
            }
        }
        std::mem::swap(pcm, &mut self.output);
    }
}
use eframe::egui::*;
use std::{
    net::UdpSocket,
    time::{Duration, Instant},
};
#[derive(Default)]
pub struct Tracking {
    pub open: bool,
    pub shared: Shared,
    socket: Option<UdpSocket>,
    last: Option<Instant>,
    raw: [f32; 3],
    center: [f32; 3],
    manual: [f32; 3],
    error: String,
    license: bool,
}
fn packet(buf: &[u8]) -> Option<[f32; 3]> {
    if buf.len() != 48 {
        return None;
    }
    let mut pose = [0.; 3];
    for (value, b) in pose.iter_mut().zip(buf[24..].chunks_exact(8)) {
        let degrees = f64::from_le_bytes(b.try_into().ok()?);
        if !degrees.is_finite() || degrees.abs() > 3600. {
            return None;
        }
        *value = degrees as f32;
    }
    Some(pose)
}
impl Tracking {
    fn poll(&mut self) {
        let Some(socket) = self.socket.as_ref() else {
            return;
        };
        let mut buf = [0; 49];
        for _ in 0..128 {
            match socket.recv(&mut buf) {
                Ok(n) => {
                    if let Some(p) = packet(&buf[..n]) {
                        self.raw = p;
                        self.last = Some(Instant::now())
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) => {
                    self.error = e.to_string();
                    break;
                }
            }
        }
    }
    pub fn update(&mut self, ctx: &Context, enabled: &mut bool) -> bool {
        let before = *enabled;
        self.poll();
        if self.socket.is_some() {
            ctx.request_repaint_after(Duration::from_millis(12));
        }
        let live = self
            .last
            .is_some_and(|t| t.elapsed() < Duration::from_secs(1));
        let mut open = self.open;
        if open {
            Window::new("Spatial audio")
                .open(&mut open)
                .default_width(380.)
                .show(ctx, |ui| {
                    ui.checkbox(enabled, "Ambisonic headphones");
                    ui.label("For Opus families 2 and 3. Turn off for the standard stereo mix.");
                    ui.separator();
                    ui.label(RichText::new("Head orientation").strong());
                    ui.label("OpenTrack UDP output • 127.0.0.1:4242");
                    let mut listening = self.socket.is_some();
                    if ui
                        .checkbox(&mut listening, "Listen for head tracking")
                        .changed()
                    {
                        self.error.clear();
                        self.center = [0.; 3];
                        self.last = None;
                        self.socket = if listening {
                            *enabled = true;
                            UdpSocket::bind("127.0.0.1:4242")
                                .and_then(|s| {
                                    s.set_nonblocking(true)?;
                                    Ok(s)
                                })
                                .map_err(|e| self.error = e.to_string())
                                .ok()
                        } else {
                            None
                        };
                    }
                    if !self.error.is_empty() {
                        ui.colored_label(Color32::LIGHT_RED, &self.error);
                    }
                    if self.socket.is_some() {
                        if live {
                            ui.label(format!(
                                "Live    Yaw {:.1}°    Pitch {:.1}°    Roll {:.1}°",
                                self.raw[0], self.raw[1], self.raw[2]
                            ));
                        } else {
                            ui.label("Waiting for tracker • using manual angles");
                        }
                    }
                    ui.label("Manual angles or tracker offsets");
                    for (angle, label) in self.manual.iter_mut().zip(["Yaw", "Pitch", "Roll"]) {
                        ui.add(Slider::new(angle, -180.0..=180.0).text(label).suffix("°"));
                    }
                    if ui.button("Recenter").clicked() {
                        self.manual = [0.; 3];
                        self.center = if live { self.raw } else { [0.; 3] };
                    }
                    ui.separator();
                    ui.small("SADIE II D1 • University of York • via OpenAL Soft");
                    if ui.link("Measurement credits and license").clicked() {
                        self.license = true
                    }
                });
        }
        self.open = open;
        if self.license {
            Window::new("SADIE II • credits")
                .open(&mut self.license)
                .show(ctx, |ui| {
                    ScrollArea::vertical().max_height(360.).show(ui, |ui| {
                        ui.label(include_str!("../assets/SADIE-LICENSE.txt"));
                    });
                });
        }
        let angles = std::array::from_fn(|i| {
            self.manual[i]
                + if live && self.socket.is_some() {
                    self.raw[i] - self.center[i]
                } else {
                    0.
                }
        });
        *self.shared.lock().unwrap() = Pose {
            angles,
            enabled: *enabled,
        };
        before != *enabled
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn acn_and_rotation() {
        let b = harmonics([0., 1., 0.], 14);
        assert!((b[1] - 1.).abs() < 1e-6 && b[2].abs() < 1e-6 && b[3].abs() < 1e-6);
        for l in 0..=14 {
            let energy = b[l * l..(l + 1) * (l + 1)]
                .iter()
                .map(|x| x * x)
                .sum::<f32>();
            assert!((energy - 1.).abs() < 1e-4);
        }
        let rotated = rotate([1., 0., 0.], [0., 90., 0.]);
        assert!((rotated[2] - 1.).abs() < 1e-6);
        let rotated = rotate([0., 1., 0.], [0., 0., 90.]);
        assert!((rotated[2] - 1.).abs() < 1e-6);
        let field = Field::new(16, Shared::default());
        assert!((field.points.iter().map(|p| p.weight).sum::<f32>() - 1.).abs() < 0.00001);
    }
    #[test]
    fn moves_sound_and_keeps_bed() {
        let pose = Shared::default();
        pose.lock().unwrap().enabled = true;
        let mut field = Field::new(9, pose.clone());
        let mut impulse = vec![0.; 256 * 11];
        impulse[1] = 1.;
        impulse[2] = 0.2;
        impulse[8] = 0.1;
        let mut a = impulse.clone();
        field.render(&mut a, 11);
        assert!(a.iter().any(|v| v.abs() > 0.0001));
        pose.lock().unwrap().angles = [90., 0., 0.];
        let mut b = impulse.clone();
        field.render(&mut b, 11);
        assert_ne!(a, b);
        for ch in [2, 3, 4, 5, 6, 7, 8] {
            field.reset();
            let mut d = vec![0.; 256 * 11];
            d[ch] = 1.;
            field.render(&mut d, 11);
            assert!(d.iter().any(|v| v.abs() > 1e-6), "missing ACN {ch}");
        }
        field.reset();
        let mut bed = vec![0.; 256 * 11];
        bed[9] = 0.2;
        bed[10] = -0.4;
        field.render(&mut bed, 11);
        assert_eq!(&bed[..2], &[0.1, -0.2]);
        assert!(bed[2..].iter().all(|v| *v == 0.));
    }
    #[test]
    fn tracking_udp() {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let dest = socket.local_addr().unwrap();
        let mut tracking = Tracking {
            socket: Some(socket),
            ..Default::default()
        };
        let bytes = [0f64, 0., 0., 110., -42., 31.]
            .map(f64::to_le_bytes)
            .concat();
        assert!(packet(&bytes[..47]).is_none());
        let mut bad = bytes.clone();
        bad[24..32].copy_from_slice(&f64::NAN.to_le_bytes());
        assert!(packet(&bad).is_none());
        UdpSocket::bind("127.0.0.1:0")
            .unwrap()
            .send_to(&bytes, dest)
            .unwrap();
        for _ in 0..50 {
            tracking.poll();
            if tracking.last.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2))
        }
        assert_eq!(tracking.raw, [110., -42., 31.]);
    }
    #[test]
    fn ambisonic_playback() {
        for file in ["ambi.opus", "projection.opus"] {
            let shared = Shared::default();
            shared.lock().unwrap().enabled = true;
            let path = std::path::Path::new("tests/fixtures").join(file);
            let mut stream =
                crate::stream::Stream::with_pose(&path, 2, Some(shared.clone())).unwrap();
            use rodio::Source;
            for angle in [0., 45., 90.] {
                shared.lock().unwrap().angles = [angle, angle, 0.];
                stream.try_seek(Duration::from_millis(150)).unwrap();
                let samples = stream.by_ref().take(20000).collect::<Vec<_>>();
                assert_eq!(samples.len(), 20000);
                assert!(samples.iter().all(|s| s.is_finite()));
                assert!(samples.iter().any(|s| s.abs() > 0.001));
            }
        }
    }
}
