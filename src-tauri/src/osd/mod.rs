//! The DPI, polling and profile pop-up near the bottom of the screen, drawn by hrtz itself as the
//! HUD is, so no web view stays loaded for it while hrtz sits in the tray.
//!
//! - `draw`: the look, into an RGBA bitmap. No Win32.
//! - `path`: SVG paths as polygons, for its icons.
//! - `window`: the window, its thread and its fades.

pub mod draw;
pub mod path;
#[cfg(windows)]
mod window;

use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, Ordering};

use crossbeam_channel::{Sender, unbounded};
use parking_lot::RwLock;

pub use draw::{Design, Kind, Message, Style};

use crate::hud::draw::Look;

enum Input {
    Show(Box<Message>, Look),
    Quit,
}

/// The pop-up's thread, which owns its window.
pub struct Osd {
    tx: Sender<Input>,
    hwnd: Arc<AtomicIsize>,
    design: Arc<RwLock<Design>>,
}

impl Osd {
    pub fn start() -> Self {
        let (tx, rx) = unbounded();
        let hwnd = Arc::new(AtomicIsize::new(0));
        let design = Arc::new(RwLock::new(Design::default()));
        #[cfg(windows)]
        {
            let (hwnd, design) = (hwnd.clone(), design.clone());
            let _ = std::thread::Builder::new().name("hrtz-osd".into()).spawn(move || window::run(rx, hwnd, design));
        }
        #[cfg(not(windows))]
        drop(rx);
        Self { tx, hwnd, design }
    }

    /// Shows `m`, in the HUD's `look` when that's the style.
    pub fn show(&self, m: Message, look: Look) {
        let _ = self.tx.send(Input::Show(Box::new(m), look));
        self.wake();
    }

    pub fn design(&self) -> Design {
        *self.design.read()
    }

    /// The pop-up lab's pick, until hrtz quits.
    pub fn set_design(&self, d: Design) {
        *self.design.write() = d;
    }

    fn wake(&self) {
        #[cfg(windows)]
        window::wake(self.hwnd.load(Ordering::SeqCst));
    }
}

impl Drop for Osd {
    fn drop(&mut self) {
        let _ = self.tx.send(Input::Quit);
        self.wake();
    }
}
