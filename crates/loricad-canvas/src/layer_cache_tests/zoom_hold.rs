//! A zoom that waits for its picture (`view/zoom_hold.rs`): the view, picture
//! and camera alike, stays as it was until every tile on screen of the new
//! picture is made, then changes in one frame.

use super::tiles::{rig as moved_rig, tiles_config};
use super::*;
use crate::layer_cache::ZoomShow;

/// The tiles' rig, with a zoom that waits for its picture.
fn waiting() -> Rig {
    let mut rig = moved_rig();
    rig.view.set_cache_config(CacheConfig {
        zoom: ZoomShow::WhenReady,
        ..tiles_config()
    });
    rig
}

fn canvas() -> Rect {
    Rect::from_min_size(Pos2::ZERO, SCREEN)
}

fn middle() -> Pos2 {
    canvas().center() + Vec2::new(37.0, -21.0)
}

/// Frames until the view shows `to`; how many there were.
fn until_shown(rig: &mut Rig, doc: &Document, to: &Camera) -> usize {
    for n in 1..2_000 {
        rig.frame(doc, &none());
        if rig.view.camera == *to {
            return n;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("the zoom never landed");
}

fn zoomed(from: &Camera, factor: f64) -> Camera {
    let mut to = *from;
    to.zoom_at(middle(), canvas(), factor);
    to
}

#[test]
fn every_frame_of_a_wait_is_the_picture_before_and_then_the_new_one_whole() {
    let doc = drawing(300);
    let mut rig = waiting();
    settle(&mut rig, &doc);
    let before = rig.frame(&doc, &none());
    let (shown, to) = (rig.view.camera, zoomed(&rig.view.camera, 1.25));
    rig.view.zoom_by(middle(), canvas(), 1.25);
    let mut waited = 0;
    loop {
        let frame = rig.frame(&doc, &none());
        if rig.view.camera == to {
            break;
        }
        assert_eq!(rig.view.camera, shown, "the camera waits with the picture");
        assert!(
            frame == before,
            "frame {waited} of the wait is the old picture"
        );
        waited += 1;
        assert!(waited < 2_000, "the zoom lands");
    }
    assert!(waited > 0, "the tiles took more than one frame to make");
    // The frame it lands on is the new picture whole: the same as a view that
    // was at that camera all along.
    settle(&mut rig, &doc);
    let landed = rig.frame(&doc, &none());
    let mut fresh = waiting();
    fresh.view.camera = to;
    settle(&mut fresh, &doc);
    assert!(
        landed == fresh.frame(&doc, &none()),
        "the new picture, whole"
    );
}

#[test]
fn a_burst_of_notches_waits_once_for_where_it_ends() {
    let doc = drawing(300);
    let mut rig = waiting();
    // Long enough that no tile is started between the notches.
    rig.view.set_cache_config(CacheConfig {
        settle_ms: 200,
        zoom: ZoomShow::WhenReady,
        ..tiles_config()
    });
    settle(&mut rig, &doc);
    let shown = rig.view.camera;
    let mut to = shown;
    for _ in 0..3 {
        rig.view.zoom_by(middle(), canvas(), 1.2);
        to.zoom_at(middle(), canvas(), 1.2);
        rig.frame(&doc, &none());
        assert_eq!(rig.view.camera, shown);
    }
    until_shown(&mut rig, &doc, &to);
}

#[test]
fn a_pan_while_waiting_moves_the_picture_shown_and_the_zoom_alike() {
    let doc = drawing(300);
    let mut rig = waiting();
    settle(&mut rig, &doc);
    let mut to = zoomed(&rig.view.camera, 1.25);
    rig.view.zoom_by(middle(), canvas(), 1.25);
    let mut shown = rig.view.camera;
    rig.view.pan_pixels(Vec2::new(30.0, -10.0));
    shown.pan_by_pixels(Vec2::new(30.0, -10.0));
    to.pan_by_pixels(Vec2::new(30.0, -10.0));
    assert_eq!(rig.view.camera, shown);
    until_shown(&mut rig, &doc, &to);
}

#[test]
fn without_tiles_or_when_asked_the_zoom_is_shown_at_once() {
    let doc = drawing(300);
    // A small drawing in Automatic mode is painted directly.
    let mut small = Rig::new(CacheMode::Automatic, Some((1, 0)));
    let to = zoomed(&small.view.camera, 1.25);
    small.view.zoom_by(middle(), canvas(), 1.25);
    assert_eq!(until_shown(&mut small, &doc, &to), 1);
    // Tiles, but the setting says at once: no frame shows the camera before.
    let mut rig = moved_rig();
    settle(&mut rig, &doc);
    let to = zoomed(&rig.view.camera, 1.25);
    rig.view.zoom_by(middle(), canvas(), 1.25);
    assert_eq!(until_shown(&mut rig, &doc, &to), 1);
}

#[test]
fn a_zoom_command_waits_as_the_wheel_does_and_so_does_one_made_while_waiting() {
    let doc = drawing(300);
    let mut rig = waiting();
    settle(&mut rig, &doc);
    let shown = rig.view.camera;
    // ZOOM, Zoom Previous and the wheel's double click set the camera itself.
    let set = zoomed(&shown, 0.5);
    rig.view.camera = set;
    rig.frame(&doc, &none());
    assert_eq!(rig.view.camera, shown, "the zoom waits for its picture");
    // Another one while it waits: that is the one waited for.
    let again = zoomed(&shown, 2.0);
    rig.view.camera = again;
    until_shown(&mut rig, &doc, &again);
    settle(&mut rig, &doc);
    assert_eq!(rig.view.camera, again, "the first does not land after it");
}

#[test]
fn a_turn_is_shown_at_once() {
    let doc = drawing(300);
    let mut rig = waiting();
    settle(&mut rig, &doc);
    let mut turned = zoomed(&rig.view.camera, 2.0);
    turned.twist = 0.3;
    rig.view.camera = turned;
    assert_eq!(until_shown(&mut rig, &doc, &turned), 1);
}
