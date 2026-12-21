//! Windows-only offscreen WebView2. All COM objects stay on this worker's STA.
use crate::milk::{Rendered, Request};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    sync::{
        mpsc::{self, Receiver},
        Arc,
    },
    time::{Duration, Instant},
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    core::{w, Interface, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{HWND, RECT},
        System::Com::*,
        UI::WindowsAndMessaging::*,
    },
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const LIMIT: usize = 1280 * 1080 * 4;
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
struct Parent(HWND);
impl Drop for Parent {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}
struct Controller(ICoreWebView2Controller);
impl Drop for Controller {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Close();
        }
    }
}
pub struct Bridge {
    view: ICoreWebView2,
    buffer: ICoreWebView2SharedBuffer,
    rx: Receiver<String>,
    _controller: Controller,
    _parent: Parent,
    _com: Apartment,
    pub rate: Option<u32>,
    pub recover: bool,
    previous: Option<Instant>,
    frames: u64,
    pcm: Vec<u8>,
    current: Option<Arc<str>>,
}
fn wait(rx: &Receiver<String>, expected: &str) -> Result<()> {
    let start = Instant::now();
    loop {
        if let Ok(msg) = rx.try_recv() {
            if msg == expected {
                return Ok(());
            }
            return Err(msg.into());
        }
        if start.elapsed() > Duration::from_secs(15) {
            return Err(format!("WebView2 timed out waiting for {expected}").into());
        }
        unsafe {
            let mut msg = MSG::default();
            if PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            } else {
                let _ = MsgWaitForMultipleObjects(None, false, 2, QS_ALLINPUT);
            }
        }
    }
}
impl Bridge {
    pub fn start() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let com = Apartment;
            let parent = Parent(CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("Mando visualizer"),
                WS_POPUP,
                0,
                0,
                320,
                180,
                None,
                None,
                None,
                None,
            )?);
            let hwnd = parent.0;
            let profile = std::env::var_os("LOCALAPPDATA")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join("MandoNative/WebView2");
            let path = HSTRING::from(profile.as_os_str());
            let (tx, rx) = mpsc::channel();
            CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
                Box::new(move |handler| {
                    CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &path, None, &handler)
                        .map_err(webview2_com::Error::WindowsError)
                }),
                Box::new(move |error, env| {
                    error?;
                    let _ = tx.send(env);
                    Ok(())
                }),
            )?;
            let env = rx.recv()?.ok_or("No WebView2 environment")?;
            let buffer = env
                .cast::<ICoreWebView2Environment12>()?
                .CreateSharedBuffer(LIMIT as u64)?;
            let (tx, rx) = mpsc::channel();
            CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
                Box::new(move |handler| {
                    env.CreateCoreWebView2Controller(hwnd, &handler)
                        .map_err(webview2_com::Error::WindowsError)
                }),
                Box::new(move |error, control| {
                    error?;
                    let _ = tx.send(control);
                    Ok(())
                }),
            )?;
            let controller = Controller(rx.recv()?.ok_or("No WebView2 controller")?);
            controller.0.SetBounds(RECT {
                left: 0,
                top: 0,
                right: 320,
                bottom: 180,
            })?;
            controller.0.SetIsVisible(true)?;
            let view = controller.0.CoreWebView2()?;
            let settings = view.Settings()?;
            settings.SetAreHostObjectsAllowed(false)?;
            settings.SetAreDefaultScriptDialogsEnabled(false)?;
            settings.SetAreDevToolsEnabled(false)?;
            settings.SetAreDefaultContextMenusEnabled(false)?;
            let (tx, rx) = mpsc::channel();
            let mut token = 0;
            view.add_WebMessageReceived(
                &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut s = PWSTR::null();
                        args.TryGetWebMessageAsString(&mut s)?;
                        let _ = tx.send(take_pwstr(s));
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            view.NavigateToString(&HSTRING::from(r#"<!doctype html><meta charset=utf-8><meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval'; img-src data:; worker-src blob:"><script>chrome.webview.postMessage('loaded')</script>"#))?;
            wait(&rx, "loaded")?;
            for source in [
include_str!("../assets/acorn.js"),
include_str!("../../node_modules/butterchurn/lib/butterchurn.min.js"),
include_str!("../../node_modules/milkdrop-preset-converter/dist/milkdrop-preset-converter.min.js"),
include_str!("compat.js"),include_str!("butterchurn.js"),
]{
 view.ExecuteScript(&HSTRING::from(source),None)?;
 }
            wait(&rx, "ready")?;
            view.cast::<ICoreWebView2_17>()?.PostSharedBufferToScript(
                &buffer,
                COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_WRITE,
                w!("{}"),
            )?;
            wait(&rx, "buffer")?;
            Ok(Self {
                view,
                buffer,
                rx,
                _controller: controller,
                _parent: parent,
                _com: com,
                rate: None,
                recover: true,
                previous: None,
                frames: 0,
                pcm: vec![128; 2048],
                current: None,
            })
        }
    }
    fn post(&self, msg: &serde_json::Value, ack: &str) -> Result<()> {
        unsafe {
            self.view
                .PostWebMessageAsJson(&HSTRING::from(msg.to_string()))?;
        }
        wait(&self.rx, ack)
    }
    pub fn draw(&mut self, job: &Request) -> Result<Rendered> {
        let n = job.wave.len().min(2048);
        self.pcm.rotate_left(n);
        for (dst, &v) in self.pcm[2048 - n..]
            .iter_mut()
            .zip(&job.wave[job.wave.len() - n..])
        {
            *dst = if self.rate.is_some() {
                crate::signal::byte(v)
            } else {
                (128. + v * job.sensitivity * 128.).round().clamp(0., 255.) as u8
            };
        }
        let [width, height] = job.size;
        if !(1..=1280).contains(&width) || !(1..=1080).contains(&height) {
            return Err("Invalid render dimensions".into());
        }
        let source = if self
            .current
            .as_ref()
            .is_some_and(|s| Arc::ptr_eq(s, &job.source))
        {
            None
        } else {
            for (name, image) in job.textures.0.iter() {
                self.post(&serde_json::json!({"texture":[name,image.width,image.height,STANDARD.encode(&image.rgba8)]}),"texture")?;
            }
            Some(job.source.as_ref())
        };

        let now = Instant::now();
        let dt = self
            .previous
            .replace(now)
            .map(|prev| now.duration_since(prev).as_secs_f64())
            .filter(|dt| self.rate.is_some() && self.frames >= 2 && *dt > 0. && *dt <= 1.)
            .unwrap_or(1. / 30.);
        self.frames += 1;
        let mono = self.rate.map(|_| {
            job.wave
                .chunks_exact(2)
                .map(|x| crate::signal::byte((x[0] + x[1]) * 0.5))
                .collect::<Vec<_>>()
        });
        let mut input = serde_json::json!({"recover":self.recover,"trusted":job.trusted,"width":width,"height":height,"pcm":self.pcm,"mono":mono,"rate":self.rate,"blend":job.blend,"dt":dt});
        input["source"] = source.into();
        self.post(&input, "frame")?;
        self.current = Some(job.source.clone());
        // JS writes a single frame, acknowledges it, and waits for the next request.
        let image = unsafe {
            let mut data = std::ptr::null_mut();
            self.buffer.Buffer(&mut data)?;
            if data.is_null() {
                return Err("No shared pixels".into());
            }
            let bytes = std::slice::from_raw_parts(data, (4 * width * height) as usize);
            #[cfg(feature = "smoke")]
            if let Some(path) = std::env::var_os("MANDO_TRACE") {
                use sha2::{Digest, Sha256};
                use std::io::Write;
                input["sha"] = format!("{:x}", Sha256::digest(bytes)).into();
                writeln!(
                    std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(path)?,
                    "{input}"
                )?;
            }
            eframe::egui::ColorImage::from_rgba_unmultiplied(
                [width as usize, height as usize],
                bytes,
            )
        };
        Ok(Rendered {
            image,
            report: None,
        })
    }
}
