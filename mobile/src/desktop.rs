//! Desktop (Windows, Linux, macOS) odds and ends: finding the art and sounds wherever the game was
//! unzipped, Kitty's face on the window, fullscreen, and on Windows a window that fits the screen
//! and a crash that says so instead of just vanishing.

use std::sync::atomic::{AtomicBool, Ordering};

use macroquad::miniquad::conf::{Conf, Icon};
use macroquad::prelude::{Image, ImageFormat};

/// Called before the window opens: Kitty's icon and the window's name, and on Windows its size.
pub fn configure(conf: &mut Conf) {
    if let Some(icon) = icon() {
        conf.icon = Some(icon);
    }
    // What X11 desktops group and name the window by, rather than "miniquad-application"
    conf.platform.linux_wm_class = "kitty-adventure";
    #[cfg(windows)]
    {
        windows::report_crashes();
        windows::fit(conf);
    }
}

/// Called first thing once the window is open.
pub fn start() {
    macroquad::file::set_pc_assets_folder(&assets_folder());
    #[cfg(windows)]
    windows::place_window();
}

static FULLSCREEN: AtomicBool = AtomicBool::new(false);

/// F11 or Alt+Enter: fill the screen, or go back to a window.
pub fn toggle_fullscreen() {
    let fullscreen = !FULLSCREEN.fetch_xor(true, Ordering::Relaxed);
    macroquad::window::set_fullscreen(fullscreen);
    #[cfg(windows)]
    if !fullscreen {
        windows::place_window();
    }
}

/// The "assets" folder beside the executable: a release unzipped anywhere is started from a file
/// manager, a shortcut or the itch app, in whatever working folder they pick. Failing that,
/// "assets" in the working folder, as for `cargo run` from mobile/.
fn assets_folder() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("assets")))
        .filter(|dir| dir.is_dir())
        .map(|dir| dir.to_string_lossy().into_owned())
        .unwrap_or_else(|| "assets".to_owned())
}

/// Kitty's face for the title bar and taskbar in place of miniquad's logo (Windows, macOS and the
/// X11 desktops that read _NET_WM_ICON). Made by android/make_icons.py.
fn icon() -> Option<Icon> {
    fn rgba<const N: usize>(png: &[u8]) -> Option<[u8; N]> {
        Image::from_file_with_format(png, Some(ImageFormat::Png)).ok()?.bytes.try_into().ok()
    }
    Some(Icon {
        small: rgba(include_bytes!("../desktop/icon_16.png"))?,
        medium: rgba(include_bytes!("../desktop/icon_32.png"))?,
        big: rgba(include_bytes!("../desktop/icon_64.png"))?,
    })
}

#[cfg(windows)]
mod windows {
    use std::ptr::null_mut;
    use std::sync::OnceLock;

    use macroquad::miniquad::conf::Conf;
    use winapi::shared::windef::RECT;
    use winapi::um::wingdi::{GetDeviceCaps, LOGPIXELSY};
    use winapi::um::winuser::{
        AdjustWindowRectEx, GetDC, MessageBoxW, ReleaseDC, SetProcessDPIAware, SystemParametersInfoW, MB_ICONERROR,
        MB_OK, SPI_GETWORKAREA, WS_CAPTION, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_APPWINDOW, WS_EX_WINDOWEDGE,
        WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_SIZEBOX, WS_SYSMENU,
    };

    /// The window's fitted size (inside its frame) and where its corner goes to sit in the middle
    /// of the screen.
    struct Placement {
        width: u32,
        height: u32,
        x: u32,
        y: u32,
    }

    static PLACEMENT: OnceLock<Placement> = OnceLock::new();

    /// Size the window as `conf` asks at 96 dpi, scaled for this display like other apps are, but
    /// no taller than fits above the taskbar with its title bar and frame (450x900 doesn't fit a
    /// 1366x768 laptop). The game letterboxes, so any size works.
    pub fn fit(conf: &mut Conf) {
        unsafe {
            // miniquad does this too for high_dpi, then sizes the window in real pixels: so measure
            // in real pixels as well
            SetProcessDPIAware();
            let mut area: RECT = std::mem::zeroed();
            if SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut area as *mut RECT as *mut _, 0) == 0 {
                return;
            }
            let screen = GetDC(null_mut());
            let dpi = if screen.is_null() {
                96
            } else {
                let dpi = GetDeviceCaps(screen, LOGPIXELSY);
                ReleaseDC(null_mut(), screen);
                dpi
            };
            // The title bar and frame round the window miniquad makes (its style for a resizable
            // window)
            let style =
                WS_CLIPSIBLINGS | WS_CLIPCHILDREN | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SIZEBOX;
            let mut frame = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            AdjustWindowRectEx(&mut frame, style, 0, WS_EX_APPWINDOW | WS_EX_WINDOWEDGE);
            let (frame_w, frame_h) = (frame.right - frame.left, frame.bottom - frame.top);
            let (area_w, area_h) = (area.right - area.left, area.bottom - area.top);
            let height = (conf.window_height * dpi / 96).min((area_h - frame_h) * 95 / 100).max(200);
            let width = height * conf.window_width / conf.window_height;
            conf.window_width = width;
            conf.window_height = height;
            let x = area.left + (area_w - width - frame_w).max(0) / 2;
            let y = area.top + (area_h - height - frame_h).max(0) / 2;
            let _ = PLACEMENT.set(Placement { width: width as u32, height: height as u32, x: x.max(0) as u32, y: y.max(0) as u32 });
        }
    }

    /// Put the window at its fitted size in the middle of the screen: when it opens (Windows'
    /// own placement can leave its bottom under the taskbar), and after fullscreen (which miniquad
    /// leaves screen-sized in the corner).
    pub fn place_window() {
        if let Some(p) = PLACEMENT.get() {
            macroquad::miniquad::window::set_window_size(p.width, p.height);
            macroquad::miniquad::window::set_window_position(p.x, p.y);
        }
    }

    /// With no console a crash would just close the window (or never open it, without OpenGL
    /// drivers): say so instead. Only for the game's own thread: the sound thread failing (with no
    /// speakers, say) leaves the game playing on, quietly.
    pub fn report_crashes() {
        if cfg!(debug_assertions) {
            return;
        }
        let default = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            default(info);
            if std::thread::current().name() == Some("main") {
                let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
                let text = wide(&format!("Kitty Adventure had to stop:\n\n{info}"));
                unsafe { MessageBoxW(null_mut(), text.as_ptr(), wide("Kitty Adventure").as_ptr(), MB_OK | MB_ICONERROR) };
            }
        }));
    }
}
