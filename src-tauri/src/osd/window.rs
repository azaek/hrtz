//! The pop-up's window and the thread that owns it: a layered popup like the HUD's, presented
//! with `UpdateLayeredWindow`. A value is drawn once; its entrance and its fade only move the
//! window and change its alpha, on a timer that runs while it's on screen.

use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::Instant;

use crossbeam_channel::Receiver;
use parking_lot::RwLock;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_TOPMOST, KillTimer,
    MA_NOACTIVATE, MSG, PM_NOREMOVE, PeekMessageW, PostMessageW, RegisterClassExW, SPI_GETCLIENTAREAANIMATION, SW_HIDE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetTimer,
    SetWindowPos, ShowWindow, SystemParametersInfoW, TranslateMessage, ULW_ALPHA, UpdateLayeredWindow, WM_APP,
    WM_MOUSEACTIVATE, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::w;

use super::Input;
use super::draw::{self, Design, Message};
use crate::hud::draw::{Look, Painter};
use crate::hud::text::Gdi;
use crate::hud::window::Surface;

/// Something was queued for the pop-up.
const WM_WAKE: u32 = WM_APP;
const TIMER_FRAME: usize = 1;
const FRAME_MS: u32 = 16;
/// The page's entrance: 150 ms, rising 4 px, on cubic-bezier(0, 0, 0, 1). Its exit: 200 ms,
/// ease-in.
const ENTER_MS: f32 = 150.0;
const RISE: f32 = 4.0;
const LEAVE_MS: f32 = 200.0;

pub(super) fn wake(hwnd: isize) {
    if hwnd != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_WAKE, WPARAM(0), LPARAM(0));
        }
    }
}

pub(super) fn run(rx: Receiver<Input>, hwnd_out: Arc<AtomicIsize>, design: Arc<RwLock<Design>>) {
    unsafe {
        // Physical pixels, so it's placed and sized right on every monitor.
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
    }
    let Some(hwnd) = create_window() else {
        eprintln!("osd: couldn't create its window");
        return;
    };
    let (Some(text), Some(hud_text)) = (Gdi::text(), Gdi::new()) else {
        eprintln!("osd: couldn't make a DC for its text");
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        return;
    };
    hwnd_out.store(hwnd.0 as isize, Ordering::SeqCst);
    let mut osd = State {
        hwnd,
        clock: Instant::now(),
        fonts: text,
        hud: Painter::new(hud_text),
        design,
        surface: None,
        shown: false,
        entered: 0,
        since: 0,
        hold: 0,
        base: POINT::default(),
        rise: 0.0,
        alpha: 0,
        pos: POINT::default(),
        timer: false,
    };
    if osd.drain(&rx) {
        let mut msg = MSG::default();
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
            match msg.message {
                WM_WAKE => {
                    if !osd.drain(&rx) {
                        break;
                    }
                }
                WM_TIMER if msg.hwnd == hwnd => osd.frame(),
                _ => unsafe {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                },
            }
        }
    }
    hwnd_out.store(0, Ordering::SeqCst);
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
}

fn create_window() -> Option<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: w!("hrtzOSD"),
            ..Default::default()
        };
        RegisterClassExW(&class);
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("hrtzOSD"),
            w!("hrtz OSD"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .ok()
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

struct State {
    hwnd: HWND,
    clock: Instant,
    fonts: Gdi,
    /// The HUD style, drawn as the HUD draws, in its own faces.
    hud: Painter<Gdi>,
    design: Arc<RwLock<Design>>,
    surface: Option<(Surface, i32, i32)>,
    shown: bool,
    /// When the entrance started, and when the value on screen came, in ms on the clock.
    entered: u64,
    since: u64,
    hold: u32,
    /// Where the window goes once it has risen, and how far below that it starts.
    base: POINT,
    rise: f32,
    /// What's on screen now.
    alpha: u8,
    pos: POINT,
    timer: bool,
}

impl State {
    fn now(&self) -> u64 {
        self.clock.elapsed().as_millis() as u64
    }

    /// Handles everything queued; false once it's time to quit.
    fn drain(&mut self, rx: &Receiver<Input>) -> bool {
        // Only the newest value matters: pressing through stages shows the last one.
        let mut last = None;
        for input in rx.try_iter() {
            match input {
                Input::Show(m, look) => last = Some((m, look)),
                Input::Quit => return false,
            }
        }
        if let Some((m, look)) = last {
            self.show(&m, look);
        }
        true
    }

    fn show(&mut self, m: &Message, look: Look) {
        let design = *self.design.read();
        let Some((area, scale)) = primary() else { return };
        let dark = !crate::win::apps_are_light();
        let Some(drawn) = draw::render(m, &design, dark, scale, &mut self.fonts, Some((&mut self.hud, look))) else {
            return;
        };
        let (w, h) = (drawn.bitmap.width as i32, drawn.bitmap.height as i32);
        if w <= 0 || h <= 0 {
            return;
        }
        let now = self.now();
        let replay = !self.shown || design.replay;
        let width = area.right - area.left;
        self.base = POINT {
            x: area.left + (width - drawn.box_w) / 2 - drawn.box_x,
            y: area.bottom - (design.bottom * scale).round() as i32 - drawn.box_h - drawn.box_y,
        };
        self.rise = if motion() { RISE * scale * design.size as f32 / 100.0 } else { 0.0 };
        if replay {
            self.entered = now;
        }
        self.since = now;
        self.hold = design.hold_ms;
        if self.surface.as_ref().is_none_or(|(_, sw, sh)| (*sw, *sh) != (w, h)) {
            self.surface = Surface::new(w, h).map(|s| (s, w, h));
        }
        let (alpha, pos) = self.at(now);
        let Some((surface, _, _)) = self.surface.as_mut() else { return };
        surface.write(&drawn.bitmap.bgra());
        let blend = blend(alpha);
        let size = SIZE { cx: w, cy: h };
        let src = POINT::default();
        unsafe {
            let _ = UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&pos as *const _),
                Some(&size as *const _),
                Some(surface.dc),
                Some(&src as *const _),
                COLORREF(0),
                Some(&blend as *const _),
                ULW_ALPHA,
            );
            // Topmost again, over whatever came to the front since, without taking the focus.
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
            if !self.timer {
                SetTimer(Some(self.hwnd), TIMER_FRAME, FRAME_MS, None);
                self.timer = true;
            }
        }
        (self.alpha, self.pos, self.shown) = (alpha, pos, true);
    }

    /// The alpha and place `now`: rising and fading in, held, then fading out.
    fn at(&self, now: u64) -> (u8, POINT) {
        let e = (now.saturating_sub(self.entered)) as f32 / ENTER_MS;
        let since = now.saturating_sub(self.since) as f32;
        let mut a = if e < 1.0 { bezier(0.0, 0.0, 0.0, 1.0, e) } else { 1.0 };
        let rise = if e < 1.0 { self.rise * (1.0 - bezier(0.0, 0.0, 0.0, 1.0, e)) } else { 0.0 };
        let hold = self.hold as f32;
        if since > hold {
            a *= 1.0 - bezier(0.42, 0.0, 1.0, 1.0, ((since - hold) / LEAVE_MS).min(1.0));
        }
        ((a.clamp(0.0, 1.0) * 255.0).round() as u8, POINT { x: self.base.x, y: self.base.y + rise.round() as i32 })
    }

    fn frame(&mut self) {
        let now = self.now();
        if !self.shown || now.saturating_sub(self.since) as f32 >= self.hold as f32 + LEAVE_MS {
            self.hide();
            return;
        }
        let (alpha, pos) = self.at(now);
        if alpha != self.alpha || pos.x != self.pos.x || pos.y != self.pos.y {
            let blend = blend(alpha);
            unsafe {
                let _ = UpdateLayeredWindow(
                    self.hwnd,
                    None,
                    Some(&pos as *const _),
                    None,
                    None,
                    None,
                    COLORREF(0),
                    Some(&blend as *const _),
                    ULW_ALPHA,
                );
            }
            (self.alpha, self.pos) = (alpha, pos);
        }
    }

    fn hide(&mut self) {
        unsafe {
            if self.timer {
                let _ = KillTimer(Some(self.hwnd), TIMER_FRAME);
                self.timer = false;
            }
            if self.shown {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
        self.shown = false;
        self.alpha = 0;
    }
}

fn blend(alpha: u8) -> BLENDFUNCTION {
    BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: alpha,
        AlphaFormat: AC_SRC_ALPHA as u8,
    }
}

/// The primary monitor, all of it, and its scale: the page's pop-up sat there.
fn primary() -> Option<(windows::Win32::Foundation::RECT, f32)> {
    unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(monitor, &mut mi).as_bool() {
            return None;
        }
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        Some((mi.rcMonitor, dx.max(48) as f32 / 96.0))
    }
}

/// Windows' "Animation effects", which the page's reduced motion followed: off, it only fades.
fn motion() -> bool {
    let mut on = windows::core::BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut on as *mut windows::core::BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    on.as_bool()
}

/// CSS's cubic-bezier(x1, y1, x2, y2) at `x`, 0 to 1.
fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    let at = |a: f32, b: f32, t: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if at(x1, x2, mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    at(y1, y2, (lo + hi) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Puts the real pop-up on screen, in each style, checks it rises and fades in, saves what the
    /// screen showed, and checks it hides on time. It does appear on this PC's screen, for about
    /// two seconds a style. `cargo test --lib osd_on_screen -- --ignored`; `HRTZ_OUT` names the
    /// folder for `osd-on-screen-<style>.png`.
    #[test]
    #[ignore = "shows the pop-up on screen"]
    fn osd_on_screen() {
        use windows::Win32::Foundation::RECT;
        use windows::Win32::Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, DIB_RGB_COLORS, GetDC, GetDIBits, ReleaseDC,
            SRCCOPY,
        };
        use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsWindowVisible, PM_REMOVE};

        fn pump(osd: &mut State, ms: u64) {
            let until = Instant::now() + std::time::Duration::from_millis(ms);
            let mut msg = MSG::default();
            while Instant::now() < until {
                while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                    if msg.message == WM_TIMER && msg.hwnd == osd.hwnd {
                        osd.frame();
                    } else {
                        unsafe { DispatchMessageW(&msg) };
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }

        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let hwnd = create_window().unwrap();
        let design = Arc::new(RwLock::new(Design::default()));
        let mut osd = State {
            hwnd,
            clock: Instant::now(),
            fonts: Gdi::text().unwrap(),
            hud: Painter::new(Gdi::new().unwrap()),
            design: design.clone(),
            surface: None,
            shown: false,
            entered: 0,
            since: 0,
            hold: 0,
            base: POINT::default(),
            rise: 0.0,
            alpha: 0,
            pos: POINT::default(),
            timer: false,
        };
        let m = Message {
            kind: super::super::Kind::Dpi,
            value: "1,600".into(),
            unit: Some("DPI".into()),
            detail: "Stage 2".into(),
            of: Some((1, 4)),
        };
        let look = Look::of(&crate::store::Prefs::default().hud);
        let dir = std::env::var("HRTZ_OUT").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
        for style in [
            super::super::Style::Flyout,
            super::super::Style::Stages,
            super::super::Style::Large,
            super::super::Style::Hud,
        ] {
            *design.write() = Design { style, ..Design::default() };
            osd.show(&m, look);
            assert!(osd.shown && unsafe { IsWindowVisible(hwnd) }.as_bool());
            assert!(osd.alpha < 128, "starts faded out: {}", osd.alpha);
            assert!(osd.pos.y > osd.base.y, "starts below");
            pump(&mut osd, 300);
            assert_eq!(osd.alpha, 255, "faded in");
            assert_eq!(osd.pos.y, osd.base.y, "risen");

            let mut r = RECT::default();
            unsafe { GetWindowRect(hwnd, &mut r).unwrap() };
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let surface = Surface::new(w, h).unwrap();
            let mut px = vec![0u8; (w * h * 4) as usize];
            unsafe {
                let screen = GetDC(None);
                BitBlt(surface.dc, 0, 0, w, h, Some(screen), r.left, r.top, SRCCOPY | CAPTUREBLT).unwrap();
                ReleaseDC(None, screen);
                let mut bi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w,
                        biHeight: -h,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                GetDIBits(surface.dc, surface.bmp, 0, h as u32, Some(px.as_mut_ptr().cast()), &mut bi, DIB_RGB_COLORS);
            }
            for p in px.chunks_mut(4) {
                p.swap(0, 2);
                p[3] = 255;
            }
            let file = dir.join(format!("osd-on-screen-{style:?}.png").to_lowercase());
            std::fs::write(&file, crate::win::encode_png(w as u32, h as u32, &px).unwrap()).unwrap();
            eprintln!("{style:?}: {w}x{h} at {},{}; saved {}", r.left, r.top, file.display());

            // Held until 1.2 s after it came, faded, and hidden at 1.4 s.
            let after = |osd: &State| osd.now() - osd.since;
            let wait = 1100u64.saturating_sub(after(&osd));
            pump(&mut osd, wait);
            assert_eq!(osd.alpha, 255, "still held at {} ms", after(&osd));
            let wait = 1300u64.saturating_sub(after(&osd));
            pump(&mut osd, wait);
            assert!(osd.alpha < 255, "fading at {} ms", after(&osd));
            let wait = 1460u64.saturating_sub(after(&osd));
            pump(&mut osd, wait);
            assert!(!osd.shown && !unsafe { IsWindowVisible(hwnd) }.as_bool(), "hidden at {} ms", after(&osd));
        }
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }

    #[test]
    fn eases_as_css_does() {
        assert!((bezier(0.42, 0.0, 1.0, 1.0, 0.0)).abs() < 1e-4);
        assert!((bezier(0.42, 0.0, 1.0, 1.0, 1.0) - 1.0).abs() < 1e-4);
        // Ease-in starts slowly; cubic-bezier(0, 0, 0, 1) is three quarters there at a third
        // (x = t³ there, so t = 0.69 and y = 0.77).
        assert!(bezier(0.42, 0.0, 1.0, 1.0, 0.5) < 0.35);
        assert!((bezier(0.0, 0.0, 0.0, 1.0, 0.33) - 0.773).abs() < 0.005);
    }
}
