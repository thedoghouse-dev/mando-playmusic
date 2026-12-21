use eframe::egui::{ColorImage, Context};
use lactea::{Engine, EngineConfig, FrameClock, Transition};
use std::{
    sync::{mpsc, Arc},
    time::Instant,
};
use wgpu::*;

type Result<T> = std::result::Result<T, String>;
#[derive(Clone, Default)]
pub struct Textures(pub Arc<std::collections::BTreeMap<String, lactea::Image>>);
impl lactea::TextureProvider for Textures {
    fn load(&mut self, name: &str) -> Option<lactea::Image> {
        let lower = name.to_ascii_lowercase();
        let file = lower.rsplit(['/', '\\']).next()?;
        self.0
            .get(file)
            .or_else(|| self.0.get(file.rsplit_once('.')?.0))
            .cloned()
    }
    fn random_pool(&self) -> Vec<String> {
        self.0.keys().cloned().collect()
    }
}
pub struct Request {
    pub trusted: bool,
    pub source: Arc<str>,
    pub textures: Textures,
    pub preset: Arc<[u8]>,
    pub name: String,
    pub wave: Vec<f32>,
    pub blend: f64,
    pub sensitivity: f32,
    pub size: [u32; 2],
}
pub struct Rendered {
    pub image: ColorImage,
    pub report: Option<lactea::PresetReport>,
}
pub struct Worker {
    pub web: bool,
    pub rate: u32,
    pub pending: Option<std::sync::Arc<str>>,
    pub tx: mpsc::SyncSender<Request>,
    pub rx: mpsc::Receiver<Result<Rendered>>,
}
impl Worker {
    #[cfg(test)]
    pub fn start(ctx: Context) -> Self {
        Self::with_mode(ctx, false, 44100, true)
    }
    pub fn with_mode(ctx: Context, web: bool, rate: u32, recover: bool) -> Self {
        let (tx, jobs) = mpsc::sync_channel::<Request>(1);
        let (out, rx) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            if web {
                let mut bridge = crate::bridge::Bridge::start().map(|mut b| {
                    b.rate = Some(rate);
                    b.recover = recover;
                    b
                });
                while let Ok(job) = jobs.recv() {
                    let frame = match &mut bridge {
                        Ok(renderer) => renderer.draw(&job).map_err(|e| e.to_string()),
                        Err(e) => Err(e.to_string()),
                    };
                    let failed = frame.is_err();
                    if out.send(frame).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                    if failed {
                        break;
                    }
                }
                return;
            }
            let mut gpu = None;
            while let Ok(job) = jobs.recv() {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    if gpu.is_none() {
                        gpu = Some(Gpu::new(job.size)?);
                    }
                    gpu.as_mut().unwrap().draw(job)
                }))
                .unwrap_or_else(|_| {
                    Err("MilkDrop renderer stopped. Try another preset or graphics driver.".into())
                });
                let failed = result
                    .as_ref()
                    .is_err_and(|e| e.starts_with("MilkDrop renderer stopped") || gpu.is_none());
                if out.send(result).is_err() {
                    break;
                }
                ctx.request_repaint();
                if failed {
                    break;
                }
            }
        });
        Self {
            tx,
            rx,
            web,
            rate,
            pending: None,
        }
    }
}
pub(crate) struct Gpu {
    device: Device,
    queue: Queue,
    engine: Engine,
    target: Texture,
    readback: Buffer,
    start: Instant,
    frame: u32,
    current: Option<Arc<[u8]>>,
}
fn buffers(device: &Device, [width, height]: [u32; 2]) -> (Texture, Buffer) {
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("MilkDrop"),
        size: Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        texture_binding_view_dimension: None,
        view_formats: &[],
    });
    let buffer = device.create_buffer(&BufferDescriptor {
        label: None,
        size: (width * height * 4) as u64,
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    (texture, buffer)
}
impl Gpu {
    pub(crate) fn new(size: [u32; 2]) -> Result<Self> {
        let instance = Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
            .map_err(|e| e.to_string())?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&DeviceDescriptor::default()))
                .map_err(|e| e.to_string())?;
        let mut engine = Engine::new(
            &device,
            &queue,
            EngineConfig {
                width: size[0],
                height: size[1],
                fps: 30,
                auto_compat: true,
                keep_feedback_on_resize: true,
                ..Default::default()
            },
        )
        .map_err(|e| e.to_string())?;
        // Auto compatibility needs an active renderer when it retries a shader in a second dialect.
        engine
            .load_preset(b"[preset00]\nfDecay=0.95\n", "Initial", Transition::Cut)
            .map_err(|e| e.to_string())?;
        let (target, readback) = buffers(&device, size);
        Ok(Self {
            device,
            queue,
            engine,
            target,
            readback,
            start: Instant::now(),
            frame: 0,
            current: None,
        })
    }
    #[cfg(test)]
    pub(crate) fn restart(&mut self) -> Result<()> {
        self.engine = Engine::new(
            &self.device,
            &self.queue,
            EngineConfig {
                width: 320,
                height: 180,
                fps: 30,
                auto_compat: true,
                keep_feedback_on_resize: true,
                ..Default::default()
            },
        )
        .map_err(|e| e.to_string())?;
        self.engine
            .load_preset(b"[preset00]\nfDecay=0.95\n", "Initial", Transition::Cut)
            .map_err(|e| e.to_string())?;
        self.frame = 0;
        self.current = None;
        Ok(())
    }
    pub(crate) fn draw(&mut self, job: Request) -> Result<Rendered> {
        let mut loaded = None;
        let [w, h] = job.size;
        if self.engine.output_size() != (w, h) {
            self.engine.resize(w, h).map_err(|e| e.to_string())?;
            (self.target, self.readback) = buffers(&self.device, job.size);
        }
        if !self
            .current
            .as_ref()
            .is_some_and(|v| Arc::ptr_eq(v, &job.preset))
        {
            self.engine.set_texture_provider(Box::new(job.textures));
            let transition = if self.current.is_none() || job.blend <= 0. {
                Transition::Cut
            } else {
                Transition::Soft { seconds: job.blend }
            };
            let report = self
                .engine
                .load_preset(&job.preset, &job.name, transition)
                .map_err(|e| format!("{}: {e}", job.name))?;
            loaded = Some(report);
            self.current = Some(job.preset);
        }
        self.engine.set_volume_sensitivity(job.sensitivity);
        self.engine.push_pcm_f32(&job.wave, 2);
        let mut enc = self.device.create_command_encoder(&Default::default());
        self.engine.render(
            &mut enc,
            &self.target.create_view(&Default::default()),
            FrameClock {
                time: if cfg!(test) {
                    self.frame as f64 / 30.
                } else {
                    self.start.elapsed().as_secs_f64()
                },
                frame: self.frame,
            },
        );
        self.frame = self.frame.wrapping_add(1);
        enc.copy_texture_to_buffer(
            self.target.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &self.readback,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * w),
                    rows_per_image: None,
                },
            },
            self.target.size(),
        );
        self.queue.submit([enc.finish()]);
        let slice = self.readback.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        self.device
            .poll(PollType::wait_indefinitely())
            .map_err(|e| e.to_string())?;
        rx.recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let image = ColorImage::from_rgba_unmultiplied(
            [w as usize, h as usize],
            &slice.get_mapped_range().map_err(|e| e.to_string())?,
        );
        self.readback.unmap();
        Ok(Rendered {
            image,
            report: loaded,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "needs a graphics adapter"]
    fn starter_pack() {
        use std::io::{Cursor, Read};
        let mut zip = zip::ZipArchive::new(Cursor::new(include_bytes!(
            "../../examples/Mando-Starter-Pack.zip"
        )))
        .unwrap();
        let mut gpu = Gpu::new([512, 288]).unwrap();
        for i in 0..zip.len() {
            let mut f = zip.by_index(i).unwrap();
            if !f.name().ends_with(".milk") {
                continue;
            }
            let mut bytes = vec![];
            f.read_to_end(&mut bytes).unwrap();
            let preset: Arc<[u8]> = crate::converted::infer_versions(bytes).into();
            let mut peak = 0;
            for n in 0..12 {
                let img = gpu
                    .draw(Request {
                        trusted: true,
                        source: Arc::from(""),
                        preset: preset.clone(),
                        textures: Default::default(),
                        name: f.name().to_owned(),
                        wave: (0..512)
                            .map(|x| ((x + n * 512) as f32 * 0.031).sin() * 0.4)
                            .collect(),
                        sensitivity: 1.,
                        blend: 0.,
                        size: [512, 288],
                    })
                    .unwrap();
                if n == 0 && f.name().contains("Shader") {
                    assert!(matches!(
                        img.report.as_ref().unwrap().warp,
                        lactea::ShaderOutcome::User
                    ));
                }
                peak = peak.max(
                    img.image
                        .pixels
                        .iter()
                        .map(|p| p.r().max(p.g()).max(p.b()))
                        .max()
                        .unwrap(),
                );
            }
            println!("{} peak {peak}", f.name());
            assert!(peak > 5);
        }
    }
}
