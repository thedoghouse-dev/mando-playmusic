//! Streaming Ogg and WebM audio. Keep video packets out of the audio decoder.
mod ogg;
mod surround;
use opus_decoder::OpusDecoder;
use rodio::{source::SeekError, Source};
use std::{fs::File, io, path::Path, time::Duration};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::{Decoder, CODEC_TYPE_OPUS, CODEC_TYPE_VORBIS},
    formats::{FormatOptions, FormatReader, SeekMode, SeekTo},
    io::MediaSourceStream,
    probe::Hint,
    units::TimeBase,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
enum Codec {
    Surround(surround::Surround),
    Opus(Box<OpusDecoder>),
    Vorbis(Box<dyn Decoder>),
}
pub struct Stream {
    reader: Box<dyn FormatReader>,
    track: u32,
    clock: TimeBase,
    codec: Codec,
    channels: u16,
    rate: u32,
    duration: Option<Duration>,
    delay: u64,
    gain: f32,
    pcm: Vec<f32>,
    index: usize,
    skip: u64,
    remaining: u64,
}

pub fn handles(path: &Path) -> bool {
    matches!(
        path.extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase()
            .as_str(),
        "webm" | "opus" | "oga" | "ogg" | "mka"
    )
}
impl Stream {
    pub fn open(path: &Path) -> Result<Self> {
        Self::for_device(path, 2)
    }
    pub fn for_device(path: &Path, device: u16) -> Result<Self> {
        Self::with_pose(path, device, None)
    }
    pub fn with_pose(
        path: &Path,
        device: u16,
        pose: Option<crate::spatial::Shared>,
    ) -> Result<Self> {
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let (file, original) = ogg::open(File::open(path)?)?;
        let stream = MediaSourceStream::new(file, Default::default());
        let reader = symphonia::default::get_probe()
            .format(
                &hint,
                stream,
                &FormatOptions {
                    enable_gapless: true,
                    ..Default::default()
                },
                &Default::default(),
            )?
            .format;
        let track = reader
            .tracks()
            .iter()
            .find(|t| matches!(t.codec_params.codec, CODEC_TYPE_OPUS | CODEC_TYPE_VORBIS))
            .ok_or("No Opus or Vorbis audio track")?;
        let params = &track.codec_params;
        let clock = params.time_base.ok_or("Missing track time base")?;
        let mut gain = 1.;
        let mut delay = 0;
        let (codec, channels, rate) = if params.codec == CODEC_TYPE_OPUS {
            let head = original
                .as_deref()
                .or(params.extra_data.as_deref())
                .filter(|h| h.starts_with(b"OpusHead") && h.len() >= 19)
                .ok_or("Missing Opus header")?;
            let channels = head[9] as usize;
            delay = u16::from_le_bytes([head[10], head[11]]) as u64;
            gain = 10f32.powf(i16::from_le_bytes([head[16], head[17]]) as f32 / (20. * 256.));
            match head[18] {
                0 if (1..=2).contains(&channels) => (
                    Codec::Opus(Box::new(OpusDecoder::new(48000, channels)?)),
                    channels as u16,
                    48000,
                ),
                1 | 2 | 3 | 255 => {
                    let decoder = surround::Surround::new(head, device, pose)?;
                    let output = decoder.channels();
                    (Codec::Surround(decoder), output, 48000)
                }
                _ => return Err("Unsupported Opus channel mapping".into()),
            }
        } else {
            let decoder = symphonia::default::get_codecs().make(params, &Default::default())?;
            let channels = decoder
                .codec_params()
                .channels
                .or_else(|| params.channel_layout.map(|l| l.into_channels()))
                .ok_or("Missing Vorbis channels")?
                .count() as u16;
            let rate = decoder
                .codec_params()
                .sample_rate
                .ok_or("Missing sample rate")?;
            (Codec::Vorbis(decoder), channels, rate)
        };
        let duration = params
            .n_frames
            .map(|n| {
                let time = clock.calc_time(n);
                Duration::from_secs_f64(
                    (time.seconds as f64 + time.frac - delay as f64 / rate as f64).max(0.),
                )
            })
            .filter(|d| !d.is_zero());
        let remaining =
            duration.map_or(u64::MAX, |d| (d.as_secs_f64() * rate as f64).round() as u64);
        let mut src = Self {
            track: track.id,
            reader,
            clock,
            codec,
            channels,
            rate,
            duration,
            delay,
            gain,
            pcm: Vec::new(),
            index: 0,
            skip: delay,
            remaining,
        };
        src.fill()?;
        Ok(src)
    }
    fn fill(&mut self) -> Result<()> {
        let channels = self.channels as usize;
        while self.remaining > 0 {
            let packet = self.reader.next_packet()?;
            if packet.track_id() != self.track {
                continue;
            }
            match &mut self.codec {
                Codec::Surround(d) => d.decode(&packet.data, &mut self.pcm)?,
                Codec::Opus(decoder) => {
                    self.pcm
                        .resize(decoder.max_frame_size_per_channel() * channels, 0.);
                    let frames = decoder.decode_float(&packet.data, &mut self.pcm, false)?;
                    self.pcm.truncate(frames * channels);
                }
                Codec::Vorbis(decoder) => {
                    let buf = decoder.decode(&packet)?;
                    let mut interleaved =
                        SampleBuffer::<f32>::new(buf.capacity() as u64, *buf.spec());
                    interleaved.copy_interleaved_ref(buf);
                    self.pcm.clear();
                    self.pcm.extend_from_slice(interleaved.samples());
                }
            }
            let frames = (self.pcm.len() / channels) as u64;
            let trim = self.skip.min(frames);
            self.skip -= trim;
            let used = (frames - trim).min(self.remaining);
            if used == 0 {
                continue;
            }
            self.remaining -= used;
            self.index = trim as usize * channels;
            self.pcm.truncate(self.index + used as usize * channels);
            return Ok(());
        }
        Err("End of audio".into())
    }
}
impl Iterator for Stream {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.index >= self.pcm.len() {
            self.fill().ok()?;
        }
        let value = self.pcm[self.index] * self.gain;
        self.index += 1;
        Some(value)
    }
}
impl Source for Stream {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        self.channels
    }
    fn sample_rate(&self) -> u32 {
        self.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        self.duration
    }
    fn try_seek(&mut self, pos: Duration) -> std::result::Result<(), SeekError> {
        // Decode a short preroll to rebuild overlap and prediction state after a seek.
        let target = pos.as_secs_f64();
        let start = (target - 0.1).max(0.);
        let seek = self
            .reader
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: start.into(),
                    track_id: Some(self.track),
                },
            )
            .map_err(|e| SeekError::Other(Box::new(io::Error::other(e.to_string()))))?;
        match &mut self.codec {
            Codec::Surround(d) => d.reset(),
            Codec::Opus(d) => d.reset(),
            Codec::Vorbis(d) => d.reset(),
        }
        let time = self.clock.calc_time(seek.actual_ts);
        self.skip = ((target - time.seconds as f64 - time.frac).max(0.) * self.rate as f64).round()
            as u64
            + self.delay;
        self.remaining = self.duration.map_or(u64::MAX, |d| {
            (d.saturating_sub(pos).as_secs_f64() * self.rate as f64).round() as u64
        });
        self.pcm.clear();
        self.index = 0;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mapped_audio() {
        let open = |name: &str, device| {
            Stream::for_device(&Path::new("tests/fixtures").join(name), device).unwrap()
        };
        for ms in [0, 700, 150] {
            let samples = |name: &str, device| {
                let mut stream = open(name, device);
                if ms > 0 {
                    stream.try_seek(Duration::from_millis(ms)).unwrap()
                }
                let data = stream.collect::<Vec<_>>();
                assert!((data.len() / device as usize).abs_diff(60000 - ms as usize * 48) < 1500);
                data
            };
            let a = samples("ambi.opus", 2);
            let b = samples("projection.opus", 2);
            let c = samples("custom.opus", 4);
            let d = samples("custom.opus", 2);
            assert!(a.iter().any(|s| s.abs() > 0.03));
            for (((a, b), c), d) in a
                .chunks_exact(2)
                .zip(b.chunks_exact(2))
                .zip(c.chunks_exact(4))
                .zip(d.chunks_exact(2))
            {
                let [y, w, zero, copy] = *c else {
                    unreachable!()
                };
                assert_eq!(zero, 0.);
                assert_eq!(copy, y);
                assert!((a[0] - (w + y) * 0.5).abs() < 1e-6 && (a[1] - (w - y) * 0.5).abs() < 1e-6);
                assert!((b[0] - a[1] * 0.5).abs() < 1e-6 && (b[1] - a[0] * 0.5).abs() < 1e-6);
                assert_eq!(d, [y * 0.5, (w + y) * 0.5]);
            }
        }
    }
    #[test]
    fn surround() {
        for (file, n) in [("six.opus", 6), ("eight.webm", 8)] {
            let path = Path::new("tests/fixtures").join(file);
            for outputs in [n, 2] {
                let mut src = Stream::for_device(&path, outputs).unwrap();
                assert_eq!(src.channels(), outputs);
                for ms in [0, 600, 100] {
                    if ms > 0 {
                        src.try_seek(Duration::from_millis(ms)).unwrap()
                    }
                    let samples: Vec<_> = src.by_ref().collect();
                    let len = samples.len() / outputs as usize;
                    assert!(
                        len.abs_diff(60000 - ms as usize * 48) < 1500,
                        "{file} {ms} {len}"
                    );
                    for (ch, hz) in [300., 400., 500., 70., 600., 700., 800., 900.]
                        .into_iter()
                        .take(n as usize)
                        .enumerate()
                    {
                        let target = if outputs == n { ch } else { ch % 2 };
                        let amp = |channel: usize| {
                            samples
                                .chunks_exact(outputs as usize)
                                .enumerate()
                                .map(|(i, f)| {
                                    f[channel]
                                        * (std::f32::consts::TAU * hz * i as f32 / 48000.).sin()
                                })
                                .sum::<f32>()
                        };
                        let power = |channel: usize| {
                            amp(channel).hypot(
                                samples
                                    .chunks_exact(outputs as usize)
                                    .enumerate()
                                    .map(|(i, f)| {
                                        f[channel]
                                            * (std::f32::consts::TAU * hz * i as f32 / 48000.).cos()
                                    })
                                    .sum::<f32>(),
                            ) / len as f32
                        };
                        assert!(power(target) > 0.004, "{file} {ms} {ch} {}", power(target));
                        if outputs == n || !matches!(ch, 2 | 3) {
                            assert!(power(target ^ 1) < 0.003)
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn plays_and_seeks() {
        for (name, channels) in [("tone.opus", 1), ("video.webm", 2), ("vorbis.webm", 1)] {
            let mut src = Stream::open(&Path::new("tests/fixtures").join(name)).unwrap();
            let rate = src.sample_rate() as f64;
            assert_eq!(src.channels(), channels);
            let duration = src.total_duration().unwrap().as_secs_f64();
            println!("{name} {duration}");
            assert!((duration - 1.25).abs() < 0.025);
            for ms in [0, 700, 150] {
                if ms > 0 {
                    src.try_seek(Duration::from_millis(ms)).unwrap();
                }
                let data: Vec<_> = src.by_ref().step_by(channels as usize).collect();
                let length = data.len() as f64 / rate;
                let hz =
                    data.windows(2).filter(|p| p[0] < 0. && p[1] >= 0.).count() as f64 / length;
                println!("{name} {ms} {length} {hz}");
                assert!((length - (1.25 - ms as f64 / 1000.)).abs() < 0.035);
                assert!((hz - 440.).abs() < 10.);
                assert!(data.iter().all(|s| s.is_finite()));
            }
        }
    }
}
