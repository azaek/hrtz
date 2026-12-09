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

pub use draw::{Kind, Message};

enum Input {
    Show(Box<Message>),
    Quit,
}

/// The pop-up's thread, which owns its window.
pub struct Osd {
    tx: Sender<Input>,
    hwnd: Arc<AtomicIsize>,
}

impl Osd {
    pub fn start() -> Self {
        let (tx, rx) = unbounded();
        let hwnd = Arc::new(AtomicIsize::new(0));
        #[cfg(windows)]
        {
            let hwnd = hwnd.clone();
            let _ = std::thread::Builder::new().name("hrtz-osd".into()).spawn(move || window::run(rx, hwnd));
        }
        #[cfg(not(windows))]
        drop(rx);
        Self { tx, hwnd }
    }

    pub fn show(&self, m: Message) {
        let _ = self.tx.send(Input::Show(Box::new(m)));
        self.wake();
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
