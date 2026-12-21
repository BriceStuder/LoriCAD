//! The device's errors and loss are kept, not panicked on (`health.rs`).

use egui_wgpu::wgpu;

use crate::gpu::Health;

#[test]
fn an_error_from_the_device_is_kept_not_panicked_on() {
    let Some((device, _queue)) = super::device() else {
        eprintln!("no graphics adapter: skipped");
        return;
    };
    let health = Health::watch(&device);
    assert!(!health.failed());
    // Read and write mapping together is refused by every device.
    let _refused = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 4,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::MAP_WRITE,
        mapped_at_creation: false,
    });
    assert!(health.failed(), "the error is kept");
    assert!(!health.lost(), "an error is not a loss");
    assert!(health.take_error().is_some());
    assert!(health.take_error().is_none(), "said once");
}

#[test]
fn a_device_let_go_on_purpose_is_not_lost() {
    let Some((device, _queue)) = super::device() else {
        eprintln!("no graphics adapter: skipped");
        return;
    };
    let health = Health::watch(&device);
    device.destroy();
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    assert!(!health.lost(), "destroyed, as at exit, is not a loss");
}

#[test]
fn a_loss_is_also_a_failure() {
    let health = Health::default();
    health.fail("first".into());
    health.lose("driver reset".into());
    assert!(health.lost() && health.failed());
    assert_eq!(
        health.take_error().as_deref(),
        Some("first"),
        "the first is kept"
    );
    let lost = Health::default();
    lost.lose("driver reset".into());
    let said = lost.take_error().unwrap_or_default();
    assert!(said.contains("lost: driver reset"), "{said}");
}
