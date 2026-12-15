//! The tree of the Customize Ribbon dialog and its right-click menu.

use eframe::egui;
use rust_i18n::t;

use super::palette::Dragged;
use crate::ribbon_overlay::{ColumnView, Draft, NewColumn, Node, PanelView};

/// What is asked of the draft, done after the tree is drawn.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Verb {
    Delete,
    Duplicate,
    Up,
    Down,
    Cut,
    Copy,
    Paste,
    Rename,
    NewPanel,
    NewColumn(NewColumn),
    NewRow,
    Separator,
    RestoreTab,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Request {
    Select(Node),
    Do(Node, Verb),
    /// An entry dragged to another.
    Move(Node, Node),
    /// An entry dragged to a place between entries.
    MoveTo(Node, Node),
    /// A command dragged from the list to an entry.
    Add(String, Node),
    /// A command dragged to a place between entries.
    AddAt(String, Node),
}

/// The tab or panel being renamed, what is typed, and whether the box has taken focus.
pub(super) type Renaming = Option<(Node, String, bool)>;

struct View<'a> {
    draft: &'a Draft,
    sel: Option<Node>,
    renaming: &'a mut Renaming,
    can_paste: bool,
    out: &'a mut Vec<Request>,
}

pub(super) fn show(
    ui: &mut egui::Ui,
    draft: &Draft,
    sel: Option<Node>,
    renaming: &mut Renaming,
    can_paste: bool,
) -> Vec<Request> {
    let mut out = Vec::new();
    let mut v = View {
        draft,
        sel,
        renaming,
        can_paste,
        out: &mut out,
    };
    for (t, tab) in draft.outline().iter().enumerate() {
        let label = match draft.is_contextual(&tab.name) {
            true => format!("{} {}", tab.name, t!("(contextual)")),
            false => tab.name.clone(),
        };
        branch(ui, &mut v, Node::Tab(t), &label, t == 0, |ui, v| {
            for (p, panel) in tab.panels.iter().enumerate() {
                panel_ui(ui, v, t, p, panel);
            }
        });
    }
    out
}

fn panel_ui(ui: &mut egui::Ui, v: &mut View, t: usize, p: usize, panel: &PanelView) {
    branch(ui, v, Node::Panel(t, p), &panel.name, false, |ui, v| {
        for (c, column) in panel.columns.iter().enumerate() {
            column_ui(ui, v, (t, p, c), column);
        }
        if let Some(launcher) = &panel.launcher {
            let text = format!("{}: {launcher}", t!("Launcher"));
            leaf(ui, v, Node::Launcher(t, p), &text);
        }
        for (i, item) in panel.flyout.iter().enumerate() {
            let text = format!("{}: {item}", t!("Flyout"));
            leaf(ui, v, Node::Flyout(t, p, i), &text);
        }
    });
}

fn column_ui(ui: &mut egui::Ui, v: &mut View, at: (usize, usize, usize), column: &ColumnView) {
    let (t, p, c) = at;
    let node = Node::Column(t, p, c);
    match column {
        ColumnView::Leaf(text) => leaf(ui, v, node, text),
        ColumnView::Items(text, items) => branch(ui, v, node, text, true, |ui, v| {
            for (i, text) in items.iter().enumerate() {
                leaf(ui, v, Node::Item(t, p, c, i), text);
            }
        }),
        ColumnView::Rows(rows) => branch(ui, v, node, &t!("Rows"), true, |ui, v| {
            for (r, row) in rows.iter().enumerate() {
                let text = format!("{} {}", t!("Row"), r + 1);
                branch(ui, v, Node::Row(t, p, c, r), &text, true, |ui, v| {
                    for (i, text) in row.iter().enumerate() {
                        leaf(ui, v, Node::Cell(t, p, c, r, i), text);
                    }
                });
            }
        }),
    }
}

fn leaf(ui: &mut egui::Ui, v: &mut View, node: Node, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(ui.spacing().indent);
        label(ui, v, node, text, true);
    });
}

fn branch(
    ui: &mut egui::Ui,
    v: &mut View,
    node: Node,
    text: &str,
    open: bool,
    body: impl FnOnce(&mut egui::Ui, &mut View),
) {
    let id = ui.make_persistent_id(node);
    let state =
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, open);
    // A drop below an open entry would look as if it were inside it.
    let below = !state.is_open();
    state
        .show_header(ui, |ui| label(ui, v, node, text, below))
        .body(|ui| body(ui, v));
}

/// Where on an entry something dragged is: on its top edge, to go before it,
/// on its bottom edge, to go after it, or on it.
#[derive(Clone, Copy, PartialEq)]
enum Zone {
    Before,
    Onto,
    After,
}

fn zone_of(rect: egui::Rect, y: Option<f32>, node: Node, below: bool) -> Zone {
    let Some(y) = y.filter(|_| !matches!(node, Node::Launcher(..))) else {
        return Zone::Onto;
    };
    let edge = rect.height() * 0.3;
    if y < rect.top() + edge {
        Zone::Before
    } else if y > rect.bottom() - edge && below {
        Zone::After
    } else {
        Zone::Onto
    }
}

/// The place between entries a drop on `zone` of `node` is.
fn slot_of(node: Node, zone: Zone) -> Node {
    match zone {
        Zone::After => node.at(node.index() + 1),
        _ => node,
    }
}

fn label(ui: &mut egui::Ui, v: &mut View, node: Node, text: &str, below: bool) {
    if let Some((at, typed, started)) = v.renaming.as_mut() {
        if *at == node {
            let edit = ui.add(egui::TextEdit::singleline(typed).desired_width(170.0));
            if !*started {
                edit.request_focus();
                *started = true;
            }
            if edit.lost_focus() {
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                if enter {
                    let name = typed.clone();
                    v.out.push(Request::Do(node, Verb::Rename));
                    v.out.push(Request::Select(node));
                    *v.renaming = Some((node, name, true));
                } else {
                    *v.renaming = None;
                }
            }
            return;
        }
    }
    let shown = v.sel == Some(node);
    let button = egui::Button::selectable(shown, text).sense(egui::Sense::click_and_drag());
    let response = ui.add(button);
    if response.drag_started() {
        response.dnd_set_drag_payload(node);
    }
    let moving = response.dnd_hover_payload::<Node>();
    let adding = response.dnd_hover_payload::<Dragged>();
    let y = ui.input(|i| i.pointer.hover_pos()).map(|p| p.y);
    let zone = zone_of(response.rect, y, node, below);
    if adding.is_some() || moving.as_ref().is_some_and(|from| !node.is_inside(**from)) {
        let stroke = ui.visuals().selection.stroke;
        let rect = response.rect;
        match zone {
            Zone::Onto => {
                ui.painter()
                    .rect_stroke(rect, 3.0, stroke, egui::StrokeKind::Inside);
            }
            Zone::Before => {
                let line = egui::Stroke::new(2.5, stroke.color);
                ui.painter().hline(rect.x_range(), rect.top(), line);
            }
            Zone::After => {
                let line = egui::Stroke::new(2.5, stroke.color);
                ui.painter().hline(rect.x_range(), rect.bottom(), line);
            }
        }
    }
    // Taking a payload of one type takes whatever is held, so only the
    // type that is being dragged is asked for.
    if moving.is_some() {
        if let Some(from) = response.dnd_release_payload::<Node>() {
            v.out.push(match zone {
                Zone::Onto => Request::Move(*from, node),
                _ => Request::MoveTo(*from, slot_of(node, zone)),
            });
        }
    } else if adding.is_some() {
        if let Some(command) = response.dnd_release_payload::<Dragged>() {
            let id = command.0.clone();
            v.out.push(match zone {
                Zone::Onto => Request::Add(id, node),
                _ => Request::AddAt(id, slot_of(node, zone)),
            });
        }
    }
    if response.clicked() || response.secondary_clicked() {
        v.out.push(Request::Select(node));
    }
    if response.double_clicked() && matches!(node, Node::Tab(_) | Node::Panel(..)) {
        v.out.push(Request::Do(node, Verb::Rename));
    }
    response.context_menu(|ui| menu(ui, v, node));
}

fn menu(ui: &mut egui::Ui, v: &mut View, node: Node) {
    let mut ask = |ui: &mut egui::Ui, text: String, verb: Verb, on: bool| {
        if ui.add_enabled(on, egui::Button::new(text)).clicked() {
            v.out.push(Request::Do(node, verb));
            ui.close();
        }
    };
    let built_in = match node {
        Node::Tab(t) => v
            .draft
            .tabs
            .get(t)
            .is_some_and(|x| v.draft.is_built_in(&x.name)),
        _ => false,
    };
    let pinned = match node {
        Node::Tab(t) => v
            .draft
            .tabs
            .get(t)
            .is_some_and(|x| v.draft.is_contextual(&x.name)),
        _ => false,
    };
    let rows = v.draft.holds_rows(node);
    match node {
        Node::Tab(_) => {
            ask(ui, t!("New Panel").into(), Verb::NewPanel, true);
            ask(
                ui,
                t!("Restore Built-in Tab").into(),
                Verb::RestoreTab,
                built_in,
            );
            ui.separator();
        }
        Node::Panel(..) => {
            ask(
                ui,
                t!("New Stack").into(),
                Verb::NewColumn(NewColumn::Stack),
                true,
            );
            ask(
                ui,
                t!("New Rows").into(),
                Verb::NewColumn(NewColumn::Rows),
                true,
            );
            ask(ui, t!("New Separator").into(), Verb::Separator, true);
            ui.separator();
        }
        Node::Column(..) | Node::Row(..) | Node::Cell(..) => {
            ask(ui, t!("New Row").into(), Verb::NewRow, rows);
            ask(ui, t!("New Separator").into(), Verb::Separator, true);
            ui.separator();
        }
        _ => {}
    }
    let renamable = matches!(node, Node::Panel(..)) || (matches!(node, Node::Tab(_)) && !built_in);
    ask(ui, t!("Rename").into(), Verb::Rename, renamable);
    ask(ui, t!("Cut").into(), Verb::Cut, !pinned);
    ask(ui, t!("Copy").into(), Verb::Copy, true);
    ask(ui, t!("Paste").into(), Verb::Paste, v.can_paste);
    ask(ui, t!("Duplicate").into(), Verb::Duplicate, !pinned);
    ask(ui, t!("Delete").into(), Verb::Delete, !pinned);
    ui.separator();
    ask(ui, t!("Move Up").into(), Verb::Up, !pinned);
    ask(ui, t!("Move Down").into(), Verb::Down, !pinned);
}
