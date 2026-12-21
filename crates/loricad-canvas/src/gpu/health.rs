//! What has gone wrong with the window's graphics device. wgpu's own answer
//! to an error nothing catches is to panic, which took the whole app down
//! with any GPU fault, whichever renderer drew; [`Health::watch`] takes the
//! device's errors and its loss instead and keeps them here. After an error
//! the GPU no longer draws the drawing ([`super::Renderer::uses_gpu`]) and the
//! tiles do, for the rest of the run. A lost device (a driver reset) cannot
//! be helped that way, since the tiles and every panel are drawn through it
//! too: the app is told ([`Health::lost`]) and saves what it can.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use egui_wgpu::wgpu;

/// The device's errors and loss, written from wgpu's callbacks.
#[derive(Debug, Default)]
pub struct Health {
    failed: AtomicBool,
    lost: AtomicBool,
    /// The first error, until the app takes it to say and log.
    first: Mutex<Option<String>>,
}

impl Health {
    /// Take `device`'s uncaught errors and its loss.
    pub(crate) fn watch(device: &wgpu::Device) -> Arc<Self> {
        let health = Arc::new(Self::default());
        let on_error = Arc::clone(&health);
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            on_error.fail(error.to_string());
        }));
        let on_loss = Arc::clone(&health);
        device.set_device_lost_callback(move |reason, message| {
            // Destroyed is the device let go on purpose, as at exit.
            if reason != wgpu::DeviceLostReason::Destroyed {
                on_loss.lose(message);
            }
        });
        health
    }

    /// An error from the device: the GPU stops drawing the drawing.
    pub(crate) fn fail(&self, message: String) {
        self.failed.store(true, Ordering::Relaxed);
        if let Ok(mut first) = self.first.lock() {
            first.get_or_insert(message);
        }
    }

    /// The device is gone.
    pub(crate) fn lose(&self, message: String) {
        self.lost.store(true, Ordering::Relaxed);
        let said = match message.trim() {
            "" => "the graphics device was lost".to_owned(),
            why => format!("the graphics device was lost: {why}"),
        };
        self.fail(said);
    }

    /// Whether the device has reported an error (or was lost).
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }

    /// Whether the device was lost: nothing more can be drawn this run.
    pub fn lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }

    /// The first error, once: for the app to say and to log.
    pub fn take_error(&self) -> Option<String> {
        self.first.lock().ok().and_then(|mut first| first.take())
    }
}
