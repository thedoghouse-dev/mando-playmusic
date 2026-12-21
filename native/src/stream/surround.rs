//! Opus multistream. Decode coupled streams first, then mono streams.
use super::*;
pub(super) struct Surround {
    field: Option<crate::spatial::Field>,
    decoders: Vec<OpusDecoder>,
    coupled: usize,
    routes: Vec<Vec<(usize, f32)>>,
    width: usize,
    scratch: Vec<f32>,
    packet: Vec<u8>,
    outputs: usize,
}

// Indices from Windows speaker order into the Vorbis order used by Opus.
fn order(n: usize) -> &'static [usize] {
    match n {
        1 => &[0],
        2 => &[0, 1],
        3 => &[0, 2, 1],
        4 => &[0, 1, 2, 3],
        5 => &[0, 2, 1, 3, 4],
        6 => &[0, 2, 1, 5, 3, 4],
        7 => &[0, 2, 1, 6, 5, 3, 4],
        8 => &[0, 2, 1, 7, 5, 6, 3, 4],
        _ => &[],
    }
}
// Compile the channel map, optional projection and output mix into sparse
// routes once. For family 3 this avoids a dense matrix multiply per sample.
fn routes(
    h: &[u8],
    device: u16,
    coded: usize,
    spatial: bool,
) -> Result<(usize, Vec<Vec<(usize, f32)>>)> {
    let n = h[9] as usize;
    let family = h[18];
    let mut routes = vec![vec![]; coded];
    let mut send = |row: usize, out: usize, gain: f32| {
        if family == 3 {
            for (col, route) in routes.iter_mut().enumerate() {
                let i = 21 + 2 * (col * n + row);
                let weight = i16::from_le_bytes([h[i], h[i + 1]]) as f32 / 32768.;
                if weight != 0. {
                    route.push((out, weight * gain));
                }
            }
        } else {
            let slot = h[21 + row] as usize;
            if slot != 255 {
                routes[slot].push((out, gain))
            }
        }
    };
    if family == 3 {
        if h.len() < 21 + 2 * n * coded {
            return Err("Truncated Opus projection matrix".into());
        }
    } else if h.len() < 21 + n
        || h[21..21 + n]
            .iter()
            .any(|&x| x != 255 && x as usize >= coded)
    {
        return Err("Invalid Opus mapping table".into());
    }
    let outputs = match family {
        1 if !order(n).is_empty() => {
            for (dest, &row) in order(n).iter().enumerate() {
                send(row, dest, 1.)
            }
            n
        }
        2 | 3 => {
            let ambi = (1..=15)
                .map(|v| v * v)
                .find(|&k| n == k || n == k + 2)
                .ok_or("Invalid Ambisonic order")?;
            if spatial {
                for i in 0..n {
                    send(i, i, 1.)
                }
                return Ok((n, routes));
            }
            // RFC 8486 section 4, W/Y stereo with optional non-diegetic L/R.
            let bed = ambi != n;
            let gain = if bed { 0.25 } else { 0.5 };
            for side in 0..2 {
                send(0, side, if ambi == 1 { 2. * gain } else { gain });
                if ambi > 1 {
                    send(1, side, if side == 0 { gain } else { -gain })
                }
                if bed {
                    send(ambi + side, side, 0.5)
                }
            }
            2
        }
        255 => {
            // Discrete channels have no defined speaker positions. Retain channel
            // indices where possible, otherwise fold odd/even pairs with headroom.
            let count = if n <= device as usize {
                n
            } else {
                device.clamp(1, 2) as usize
            };
            for row in 0..n {
                send(row, row % count, 1. / n.div_ceil(count) as f32)
            }
            count
        }
        _ => return Err("Invalid Opus mapping family or layout".into()),
    };
    Ok((outputs, routes))
}
impl Surround {
    pub(super) fn new(h: &[u8], device: u16, pose: Option<crate::spatial::Shared>) -> Result<Self> {
        let n = *h.get(9).ok_or("Missing Opus channels")? as usize;
        if n == 0 || h.len() < 21 {
            return Err("Invalid surround Opus header".into());
        }
        let streams = h[19] as usize;
        let coupled = h[20] as usize;
        if streams == 0 || coupled > streams || streams + coupled > 255 {
            return Err("Invalid Opus stream count".into());
        }
        let spatial = pose.is_some() && matches!(h[18], 2 | 3);
        let (width, routes) = routes(h, device, streams + coupled, spatial)?;
        let field = if spatial {
            Some(crate::spatial::Field::new(n.isqrt().pow(2), pose.unwrap()))
        } else {
            None
        };
        let decoders = (0..streams)
            .map(|i| OpusDecoder::new(48000, if i < coupled { 2 } else { 1 }))
            .collect::<std::result::Result<_, _>>()?;
        let outputs = if device == 1 {
            1
        } else if spatial {
            2
        } else if h[18] != 1 {
            width
        } else if n <= 2 || (matches!((n, device), (4, 4) | (6, 6 | 8) | (8, 8))) {
            n
        } else {
            2
        };
        Ok(Self {
            field,
            decoders,
            coupled,
            routes,
            width,
            scratch: vec![0.; 5760 * 2],
            packet: vec![],
            outputs,
        })
    }
    pub(super) fn channels(&self) -> u16 {
        self.outputs as u16
    }
    pub(super) fn reset(&mut self) {
        if let Some(f) = &mut self.field {
            f.reset()
        }
        for d in &mut self.decoders {
            d.reset()
        }
    }
    pub(super) fn decode(&mut self, mut data: &[u8], pcm: &mut Vec<f32>) -> Result<()> {
        let mut frames = 0;
        let last = self.decoders.len() - 1;
        let n = self.width;
        for (i, d) in self.decoders.iter_mut().enumerate() {
            let bytes = if i == last {
                data
            } else {
                data = unframe(data, &mut self.packet)?;
                &self.packet
            };
            if bytes.is_empty() {
                return Err("Missing Opus stream".into());
            }
            let width = if i < self.coupled { 2 } else { 1 };
            let count = d.decode_float(bytes, &mut self.scratch[..5760 * width], false)?;
            if i == 0 {
                frames = count;
                pcm.clear();
                pcm.resize(n * frames, 0.);
            } else if count != frames {
                return Err("Mismatched Opus frame durations".into());
            }
            let start = i + i.min(self.coupled);
            for slot in start..start + width {
                for &(ch, weight) in &self.routes[slot] {
                    for (frame, samples) in pcm
                        .chunks_exact_mut(n)
                        .zip(self.scratch.chunks_exact(width))
                    {
                        frame[ch] += weight * samples[slot - start];
                    }
                }
            }
        }
        let n = if let Some(f) = &mut self.field {
            f.render(pcm, n);
            2
        } else {
            n
        };
        if self.outputs < n {
            for i in 0..frames {
                let [l, r] = stereo(&pcm[i * n..i * n + n]);
                if self.outputs == 1 {
                    pcm[i] = (l + r) * 0.5
                } else {
                    pcm[2 * i] = l;
                    pcm[2 * i + 1] = r;
                }
            }
            pcm.truncate(frames * self.outputs);
        }
        Ok(())
    }
}
fn stereo(s: &[f32]) -> [f32; 2] {
    let a = std::f32::consts::FRAC_1_SQRT_2;
    let (center, left, right, scale) = match *s {
        [_, _, c] => (a * c, 0., 0., 1. + a),
        [_, _, l, r] => (0., a * l, a * r, 1. + a),
        [_, _, c, l, r] => (a * c, a * l, a * r, 1. + 2. * a),
        [_, _, c, b, l, r] => (a * c + 0.5 * b, a * l, a * r, 1.5 + 2. * a),
        [_, _, c, b, back, l, r] => (a * c + 0.5 * (b + back), a * l, a * r, 2. + 2. * a),
        [_, _, c, b, l, r, sl, sr] => (a * c + 0.5 * b, 0.5 * (l + sl), 0.5 * (r + sr), 2.5 + a),
        _ => (0., 0., 0., 1.),
    };
    [
        (s[0] + center + left) / scale,
        (s[1] + center + right) / scale,
    ]
}

// RFC 6716 Appendix B. Only the final subpacket has ordinary framing.
// Remove the explicit last-frame length after the TOC, padding count and VBR sizes.
fn byte(data: &[u8], pos: &mut usize) -> Result<usize> {
    let b = *data.get(*pos).ok_or("Short Opus subpacket")?;
    *pos += 1;
    Ok(b as usize)
}
fn size(data: &[u8], pos: &mut usize) -> Result<usize> {
    let b = byte(data, pos)?;
    Ok(if b < 252 { b } else { b + 4 * byte(data, pos)? })
}
fn unframe<'a>(data: &'a [u8], out: &mut Vec<u8>) -> Result<&'a [u8]> {
    let mut pos = 0;
    let mut payload = 0;
    let (count, vbr) = match byte(data, &mut pos)? & 3 {
        0 => (1, false),
        1 => (2, false),
        2 => (2, true),
        _ => {
            let code = byte(data, &mut pos)?;
            let count = code & 63;
            if !(1..=48).contains(&count) {
                return Err("Invalid Opus frame count".into());
            }
            if code & 64 != 0 {
                loop {
                    let p = byte(data, &mut pos)?;
                    payload += p.min(254);
                    if p != 255 {
                        break;
                    }
                }
            }
            (count, code & 128 != 0)
        }
    };
    if vbr {
        for _ in 1..count {
            payload += size(data, &mut pos)?
        }
    }
    let header = pos;
    payload += size(data, &mut pos)? * if vbr { 1 } else { count };
    let end = pos + payload;
    if end >= data.len() {
        return Err("Truncated multistream packet".into());
    }
    out.clear();
    out.extend_from_slice(&data[..header]);
    out.extend_from_slice(&data[pos..end]);
    Ok(&data[end..])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn framing() {
        let mut out = vec![];
        for (packet, expected) in [
            (&[0, 1, 42, 99][..], vec![0, 42]),
            (&[1, 1, 42, 43, 99], vec![1, 42, 43]),
            (&[2, 1, 2, 42, 43, 44, 99], vec![2, 1, 42, 43, 44]),
            (
                &[3, 194, 1, 1, 2, 42, 43, 44, 0, 99],
                vec![3, 194, 1, 1, 42, 43, 44, 0],
            ),
        ] {
            assert_eq!(unframe(packet, &mut out).unwrap(), [99]);
            assert_eq!(out, expected);
            for len in 0..packet.len() {
                assert!(unframe(&packet[..len], &mut out).is_err())
            }
        }
    }
}
