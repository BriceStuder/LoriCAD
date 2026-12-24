//! Choosing several items with Ctrl and Shift and moving or deleting them
//! together, with the mouse and the keys as the user has them.

use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Shape};
use loricad_core::linetype::LinetypeDef;

use super::actions::{Action, Taken};
use super::shelf::{ShelfAction, ShelfPlace};
use super::tests::{apply, names, setup, theme};
use super::{Env, Linetypes, Place, Request, Selected, View, Window};
use crate::block_cmd::define_block;
use crate::library_cmd_tests::{app_with_library, submit_all};
use crate::state::AppState;

/// The window, kept open from one frame to the next.
struct Desk {
    ctx: egui::Context,
    state: AppState,
    win: Window,
    time: f64,
    /// The texts painted in the last frame, with their middles.
    texts: Vec<(String, Pos2)>,
    /// What the window asked of the app.
    asked: Vec<Request>,
}

impl Desk {
    fn new(state: AppState, mut win: Window) -> Self {
        win.view = View::List;
        let ctx = egui::Context::default();
        theme().apply(&ctx);
        let mut desk = Self {
            ctx,
            state,
            win,
            time: 0.0,
            texts: Vec::new(),
            asked: Vec::new(),
        };
        desk.settle();
        desk
    }

    fn frame(&mut self, mut events: Vec<Event>, modifiers: Modifiers) {
        events.insert(0, Event::ModifiersChanged(modifiers));
        self.time += 0.01;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1200.0, 800.0),
            )),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let defaults = std::sync::Arc::clone(self.state.defaults());
        let session = self.state.session();
        let env = Env {
            library: &defaults.library,
            document: session.document(),
            revision: session.revision(),
        };
        let theme = theme();
        let (win, asked) = (&mut self.win, &mut self.asked);
        let output = self.ctx.run_pass(input, |ctx| {
            asked.extend(win.show(ctx, &theme, &env));
        });
        let texts = output.shapes.iter().filter_map(|s| match &s.shape {
            Shape::Text(t) => Some((t.galley.text().to_owned(), t.pos + t.galley.size() / 2.0)),
            _ => None,
        });
        self.texts = texts.collect();
        output.drop_without_applying_deltas();
    }

    fn settle(&mut self) {
        for _ in 0..3 {
            self.frame(Vec::new(), Modifiers::NONE);
        }
    }

    /// Where `text` is painted, the highest one when there are several.
    fn find(&self, text: &str) -> Pos2 {
        let here = self.texts.iter().filter(|(t, _)| t == text);
        here.map(|(_, at)| *at)
            .min_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap_or_else(|| panic!("{text} is not shown: {:?}", self.texts))
    }

    fn button(&mut self, at: Pos2, pressed: bool, modifiers: Modifiers) {
        self.press(PointerButton::Primary, at, pressed, modifiers);
    }

    /// Right-clicks on `text`.
    fn menu(&mut self, text: &str) {
        self.time += 2.0;
        let at = self.find(text);
        self.frame(vec![Event::PointerMoved(at)], Modifiers::NONE);
        for pressed in [true, false] {
            self.press(PointerButton::Secondary, at, pressed, Modifiers::NONE);
        }
        self.settle();
    }

    fn press(&mut self, button: PointerButton, at: Pos2, pressed: bool, modifiers: Modifiers) {
        let event = Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers,
        };
        self.frame(vec![event], modifiers);
    }

    /// Clicks on `text`, long enough after the last click not to make a
    /// double-click.
    fn click(&mut self, text: &str, modifiers: Modifiers) {
        self.click_at(self.find(text), modifiers);
    }

    fn click_at(&mut self, at: Pos2, modifiers: Modifiers) {
        self.time += 2.0;
        self.frame(vec![Event::PointerMoved(at)], modifiers);
        self.button(at, true, modifiers);
        self.button(at, false, modifiers);
        self.settle();
    }

    /// Presses Ctrl+A, offered to the window before it is drawn as the app
    /// does; whether the window took it.
    fn ctrl_a(&mut self) -> bool {
        let press = Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        };
        let input = egui::RawInput {
            events: vec![Event::ModifiersChanged(Modifiers::COMMAND), press],
            ..Default::default()
        };
        self.time += 2.0;
        let mut taken = false;
        let win = &mut self.win;
        self.ctx
            .run_pass(input, |ctx| taken = win.take_select_all(ctx))
            .drop_without_applying_deltas();
        self.settle();
        taken
    }

    /// Drags `text` onto `folder`.
    fn drag(&mut self, text: &str, folder: &str) {
        self.time += 2.0;
        let (from, to) = (self.find(text), self.find(folder));
        self.frame(vec![Event::PointerMoved(from)], Modifiers::NONE);
        self.button(from, true, Modifiers::NONE);
        for step in 1..=4 {
            let at = from.lerp(to, step as f32 / 4.0);
            self.frame(vec![Event::PointerMoved(at)], Modifiers::NONE);
        }
        self.button(to, false, Modifiers::NONE);
        self.settle();
    }

    fn blocks_in(&self, folder: &str) -> Vec<String> {
        let library = &self.state.defaults().library;
        library
            .with(|l| l.blocks_in(folder).into_iter().map(|b| b.name).collect())
            .expect("opens")
    }
}

/// The window on My blocks, with three blocks and the folder Crates, and
/// the blocks' names in the order they are listed.
fn three_blocks(dir: &std::path::Path) -> (Desk, Vec<String>) {
    let (state, mut win) = setup(dir);
    let another = || Action::AddFromDrawing("Box".into(), Taken::KeepBoth);
    let folder = Action::NewFolder("Crates".into());
    apply(&mut win, &state, vec![another(), another(), folder]);
    assert_eq!(names(&state).len(), 3);
    let desk = Desk::new(state, win);
    let listed = desk.blocks_in("");
    (desk, listed)
}

#[test]
fn blocks_chosen_with_ctrl_are_dragged_to_a_folder_together() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut desk, names) = three_blocks(dir.path());
    desk.click(&names[0], Modifiers::NONE);
    desk.click(&names[2], Modifiers::COMMAND);
    desk.find("2 items selected");
    desk.drag(&names[0], "Crates");
    assert_eq!(desk.blocks_in("Crates"), [&*names[0], &*names[2]]);
    assert_eq!(desk.blocks_in(""), [&*names[1]]);
    assert_eq!(desk.win.status, "2 items moved to Crates.");
    assert_eq!(desk.win.selected, Selected::Nothing);
}

#[test]
fn a_block_not_chosen_is_dragged_alone() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut desk, names) = three_blocks(dir.path());
    desk.click(&names[0], Modifiers::NONE);
    desk.click(&names[1], Modifiers::COMMAND);
    desk.drag(&names[2], "Crates");
    assert_eq!(desk.blocks_in("Crates"), [&*names[2]]);
    assert_eq!(desk.win.status, "Moved to Crates.");
}

#[test]
fn blocks_chosen_with_shift_are_deleted_and_restored_together() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut desk, names) = three_blocks(dir.path());
    desk.click(&names[0], Modifiers::NONE);
    desk.click(&names[2], Modifiers::SHIFT);
    desk.find("3 items selected");
    desk.click("Delete", Modifiers::NONE);
    assert!(desk.blocks_in("").is_empty());
    assert_eq!(desk.win.status, "3 items moved to the Trash.");

    desk.win.open_on(Place::Trash);
    desk.settle();
    desk.click(&names[0], Modifiers::NONE);
    desk.click(&names[1], Modifiers::COMMAND);
    desk.click("Restore", Modifiers::NONE);
    assert_eq!(desk.blocks_in(""), [&*names[0], &*names[1]]);
    assert_eq!(desk.win.status, "2 items restored.");
}

#[test]
fn linetypes_are_chosen_and_moved_together_too() {
    const LIN: &str = "*FENCE,Fence\nA,.25,-.1\n\n*HEDGE,Hedge\nA,.5,-.1\n";
    let dir = tempfile::tempdir().expect("temp dir");
    let state = app_with_library(dir.path());
    let mut win = Window::default();
    win.start_shelf_import::<Linetypes>("site.lin", LIN);
    win.linetypes.import.as_mut().expect("a draft").folder = String::new();
    let actions = [
        ShelfAction::RunImport,
        ShelfAction::NewFolder("Outside".into()),
    ];
    let actions = actions.into_iter().map(Action::Linetype).collect();
    apply(&mut win, &state, actions);
    win.open_on(Place::Linetypes(ShelfPlace::Mine(String::new())));
    let mut desk = Desk::new(state, win);
    desk.click("FENCE", Modifiers::NONE);
    desk.click("HEDGE", Modifiers::SHIFT);
    desk.drag("HEDGE", "Outside");
    let library = &desk.state.defaults().library;
    let moved = library.with(|l| l.shelved_in::<LinetypeDef>("Outside").len());
    assert_eq!(moved.expect("opens"), 2);
    assert_eq!(desk.win.status, "2 items moved to Outside.");
}

#[test]
fn ctrl_a_chooses_every_block_shown_when_the_window_was_clicked_last() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut desk, names) = three_blocks(dir.path());
    assert!(desk.ctrl_a(), "the window has the keys when it opens");
    desk.find("3 items selected");
    desk.drag(&names[1], "Crates");
    assert_eq!(desk.blocks_in("Crates").len(), 3);

    // A click outside the window leaves the keys to the drawing.
    let outside = egui::pos2(1195.0, 795.0);
    desk.frame(vec![Event::PointerMoved(outside)], Modifiers::NONE);
    desk.button(outside, true, Modifiers::NONE);
    desk.button(outside, false, Modifiers::NONE);
    assert!(!desk.ctrl_a());
    desk.click("Crates", Modifiers::NONE);
    assert!(desk.ctrl_a());
}

#[test]
fn blocks_of_the_drawing_are_added_to_the_library_together() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut state, mut win) = setup(dir.path());
    for name in ["Crate", "Lid"] {
        state.select_all();
        state.start_command("BLOCK", define_block);
        state.settle_command();
        submit_all(&mut state, &[name, "0,0"]);
        assert!(!state.command_running());
    }
    win.open_on(Place::Drawing);
    let mut desk = Desk::new(state, win);
    desk.click("Crate", Modifiers::NONE);
    desk.click("Lid", Modifiers::COMMAND);
    desk.find("2 items selected");
    assert!(desk.ctrl_a());
    desk.find("3 items selected");
    // The button of the details, the lowest of that name.
    let buttons = desk.texts.iter().filter(|(t, _)| t == "Add to library");
    let lowest = buttons
        .map(|(_, at)| *at)
        .max_by(|a, b| a.y.total_cmp(&b.y));
    desk.click_at(lowest.expect("shown"), Modifiers::NONE);
    // The library has a Box already: that one is asked about.
    assert_eq!(names(&desk.state), ["Box", "Crate", "Lid"]);
    assert_eq!(desk.win.taken, ["Box"]);
    desk.click("Keep both", Modifiers::NONE);
    assert_eq!(names(&desk.state).len(), 4);
    assert!(desk.win.taken.is_empty());
    // The toolbar's button adds what is chosen too.
    desk.click("Add to library", Modifiers::NONE);
    assert_eq!(desk.win.taken, ["Box", "Crate", "Lid"]);
}

#[test]
fn blocks_of_the_drawing_are_put_in_a_unit_together_from_their_menu() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut state, mut win) = setup(dir.path());
    state.select_all();
    state.start_command("BLOCK", define_block);
    state.settle_command();
    submit_all(&mut state, &["Crate", "0,0"]);
    let id = |state: &AppState, name: &str| {
        let doc = state.session().document();
        doc.block_named(name).expect("a block").id
    };
    let (box_id, crate_id) = (id(&state, "Box"), id(&state, "Crate"));
    let unit = |code| loricad_core::InsertUnits::from_code(code).expect("a unit");
    state.set_block_units(&[box_id], unit(6)).expect("metres");
    win.open_on(Place::Drawing);
    let mut desk = Desk::new(state, win);
    desk.click("Box", Modifiers::NONE);
    desk.click("Crate", Modifiers::COMMAND);
    desk.find("Unit");
    desk.find("Varies");

    desk.menu("Crate");
    desk.click("Change unit", Modifiers::NONE);
    desk.click("Millimeters", Modifiers::NONE);
    let ids = vec![box_id, crate_id];
    let request = Request::SetDrawingBlockUnits(ids.clone(), unit(4));
    assert_eq!(desk.asked, [request]);

    let before = desk.state.session().revision();
    let done = desk.state.set_block_units(&ids, unit(4));
    let after = desk.state.session().revision();
    desk.win
        .drawing_units_changed(done, unit(4), (before, after));
    assert_eq!(
        desk.win.status,
        "Unit of 2 blocks: Millimeters. The blocks already placed keep their size."
    );
    desk.settle();
    desk.find("2 items selected");
    desk.find("Millimeters");
}

#[test]
fn blocks_of_the_library_are_put_in_a_unit_together_from_their_menu() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut desk, names) = three_blocks(dir.path());
    let mm = loricad_core::InsertUnits::from_code(4).expect("millimetres");
    desk.click(&names[0], Modifiers::NONE);
    desk.click(&names[2], Modifiers::COMMAND);
    desk.find("Unit");
    desk.menu(&names[0]);
    desk.click("Change unit", Modifiers::NONE);
    desk.click("Millimeters", Modifiers::NONE);
    assert_eq!(desk.win.status, "Unit of 2 blocks: Millimeters.");
    desk.find("2 items selected");
    let library = &desk.state.defaults().library;
    let units = library.with(|l| l.blocks_in("").iter().map(|b| b.unit == mm).collect());
    let units: Vec<bool> = units.expect("opens");
    assert_eq!(units, [true, false, true]);
}
