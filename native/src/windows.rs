use eframe::egui::{pos2, Rect};
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::*,
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        Input::KeyboardAndMouse::*,
    },
};

pub fn monitors() -> Vec<Rect> {
    unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, _: *mut RECT, data: isize) -> i32 {
        // EnumDisplayMonitors invokes the callback synchronously with the vector below.
        let screens = unsafe { &mut *(data as *mut Vec<Rect>) };
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
            let r = info.rcWork;
            let (mut x, mut y) = (96, 96);
            unsafe {
                GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            }
            let scale = 96. / x.max(1) as f32;
            let rect = Rect::from_min_max(
                pos2(r.left as f32 * scale, r.top as f32 * scale),
                pos2(r.right as f32 * scale, r.bottom as f32 * scale),
            );
            if info.dwFlags & 1 != 0 {
                screens.insert(0, rect);
            } else {
                screens.push(rect);
            }
        }
        1
    }
    let mut screens = vec![];
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(collect),
            &mut screens as *mut Vec<Rect> as isize,
        );
    }
    screens
}
pub fn display_position(saved: Option<[f32; 2]>) -> Option<[f32; 2]> {
    let screens = monitors();
    if let Some([x, y]) = saved {
        if screens.iter().any(|r| r.contains(pos2(x + 50., y + 20.))) {
            return saved;
        }
    }
    screens
        .get(1)
        .or_else(|| screens.first())
        .map(|r| [r.left() + 32., r.top() + 32.])
}
pub fn media() -> [bool; 3] {
    // Read only the three transport keys from this window thread's message queue.
    [
        VK_MEDIA_PLAY_PAUSE,
        VK_MEDIA_PREV_TRACK,
        VK_MEDIA_NEXT_TRACK,
    ]
    .map(|key| unsafe { GetKeyState(key as i32) < 0 })
}
