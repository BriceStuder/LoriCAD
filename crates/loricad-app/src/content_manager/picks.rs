//! Choosing several items of the contents pane at once, as file managers do:
//! a click chooses one, Ctrl+click adds an item or takes it out, Shift+click
//! chooses from the last one clicked to this one, and both together add that
//! run to what is chosen. Written once for blocks, patterns and the kinds of
//! the shelf, with the buttons for what is done to several at once.
//!
//! The window still keeps the one item its details show (the lead:
//! `Window::selected`, `chosen` elsewhere); [`Picks`] only remembers the
//! others. It counts while it holds the lead, so whatever sets the lead alone
//! goes back to one item.

use eframe::egui;
use loricad_ui::Theme;
use rust_i18n::t;

/// What a click does to the items already chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// Choose the item alone.
    Only,
    /// Add it, or take it out (Ctrl).
    Toggle,
    /// Choose from the last item clicked to this one (Shift).
    Range,
    /// Add that run to what is chosen (Ctrl+Shift).
    AddRange,
}

impl How {
    fn of(keys: egui::Modifiers) -> Self {
        match (keys.command, keys.shift) {
            (false, false) => Self::Only,
            (true, false) => Self::Toggle,
            (false, true) => Self::Range,
            (true, true) => Self::AddRange,
        }
    }
}

/// What the window keeps between frames: every item chosen, and the one a
/// Shift+click counts from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picks<T> {
    all: Vec<T>,
    anchor: Option<T>,
}

impl<T> Default for Picks<T> {
    fn default() -> Self {
        Self {
            all: Vec::new(),
            anchor: None,
        }
    }
}

impl<T> Picks<T> {
    /// Whether more than one item is kept.
    pub fn many(&self) -> bool {
        self.all.len() > 1
    }
}

/// What is chosen in one frame, among the items shown.
pub struct Choice<T> {
    lead: Option<T>,
    anchor: Option<T>,
    /// The items shown that can be chosen together, in their order.
    order: Vec<T>,
    chosen: Vec<T>,
}

impl<T: Clone + PartialEq> Choice<T> {
    /// What is chosen of `order`, the items shown. An item no longer shown (a
    /// search narrows the list) is left out, so nothing is done to an item
    /// the user cannot see. With an empty `order` only one item is chosen at
    /// a time.
    pub fn new(lead: Option<T>, picks: &Picks<T>, order: Vec<T>) -> Self {
        let mut chosen: Vec<T> = Vec::new();
        if lead.as_ref().is_some_and(|l| picks.all.contains(l)) {
            chosen.extend(picks.all.iter().filter(|i| order.contains(i)).cloned());
        }
        if chosen.len() < 2 {
            chosen = lead.iter().cloned().collect();
        }
        Self {
            // With nothing chosen there is nothing to count from.
            anchor: lead.as_ref().and(picks.anchor.clone()),
            lead,
            order,
            chosen,
        }
    }

    pub fn chosen(&self) -> &[T] {
        &self.chosen
    }

    pub fn several(&self) -> bool {
        self.chosen.len() > 1
    }

    pub fn has(&self, item: &T) -> bool {
        self.chosen.contains(item)
    }

    /// What a drag or a menu on `item` is about: everything chosen when it is
    /// one of them, else `item` alone.
    pub fn with(&self, item: &T) -> Vec<T> {
        if self.has(item) {
            self.chosen.clone()
        } else {
            vec![item.clone()]
        }
    }

    /// The lead and the picks after a click on `item`.
    pub fn click(&self, item: &T, how: How) -> (Option<T>, Picks<T>) {
        let run = match how {
            How::Range | How::AddRange => self.run_to(item),
            How::Only | How::Toggle => None,
        };
        match (how, run) {
            (How::Toggle, _) => {
                let mut all = self.chosen.clone();
                match all.iter().position(|i| i == item) {
                    Some(at) => {
                        all.remove(at);
                    }
                    None => all.push(item.clone()),
                }
                let anchor = Some(item.clone());
                (all.last().cloned(), Picks { all, anchor })
            }
            (_, Some((anchor, run))) => {
                let mut all = match how {
                    How::AddRange => self.chosen.clone(),
                    _ => Vec::new(),
                };
                for one in run {
                    if !all.contains(&one) {
                        all.push(one);
                    }
                }
                let anchor = Some(anchor);
                (Some(item.clone()), Picks { all, anchor })
            }
            (_, None) => {
                let picks = Picks {
                    all: vec![item.clone()],
                    anchor: Some(item.clone()),
                };
                (Some(item.clone()), picks)
            }
        }
    }

    /// The lead and the picks once every item shown is chosen, when `asked`
    /// (Ctrl+A) and there are any; the details keep the item they show.
    pub fn all(&self, asked: bool) -> Option<(Option<T>, Picks<T>)> {
        let first = self.order.first().filter(|_| asked)?;
        let kept = self.lead.as_ref().filter(|l| self.order.contains(l));
        let lead = Some(kept.unwrap_or(first).clone());
        let picks = Picks {
            all: self.order.clone(),
            anchor: lead.clone(),
        };
        Some((lead, picks))
    }

    /// The item a Shift+click on `item` counts from, and the items from it to
    /// `item`; `None` when either is not shown.
    fn run_to(&self, item: &T) -> Option<(T, Vec<T>)> {
        let anchor = self.anchor.as_ref().or(self.lead.as_ref())?;
        let from = self.order.iter().position(|i| i == anchor)?;
        let to = self.order.iter().position(|i| i == item)?;
        let run = self.order.get(from.min(to)..=from.max(to))?;
        Some((anchor.clone(), run.to_vec()))
    }

    /// What the mouse did to `item` this frame, if it changes what is chosen:
    /// a click, or a drag or a right-click on an item not chosen yet, which
    /// chooses it alone so the others are not moved or deleted by surprise.
    pub fn touched(&self, response: &egui::Response, item: &T) -> Option<(Option<T>, Picks<T>)> {
        if response.clicked() {
            let keys = response.ctx.input(|i| i.modifiers);
            return Some(self.click(item, How::of(keys)));
        }
        let grabbed = response.drag_started() || response.secondary_clicked();
        (grabbed && !self.has(item)).then(|| self.click(item, How::Only))
    }
}

/// A double-click, but not two quick Ctrl or Shift clicks.
pub fn opened(response: &egui::Response) -> bool {
    let keys = response.ctx.input(|i| i.modifiers);
    response.double_clicked() && !keys.command && !keys.shift
}

/// An item of the contents pane that can be chosen with others.
pub trait Pickable: Clone + PartialEq {
    /// What names it in the library, then in the Trash.
    type Id;
    type TrashId;
    fn library_id(&self) -> Option<Self::Id>;
    fn trash_id(&self) -> Option<Self::TrashId>;
    /// The name of one of the open drawing's.
    fn drawing_name(&self) -> Option<&str>;
}

/// The library's own among `items`: what can be moved and deleted.
pub fn library_ids<T: Pickable>(items: &[T]) -> Vec<T::Id> {
    items.iter().filter_map(T::library_id).collect()
}

/// What the user asked for several items.
pub enum Batch<T: Pickable> {
    /// Make them favourites, or not.
    Favourite(Vec<T>, bool),
    Delete(Vec<T::Id>),
    Restore(Vec<T::TrashId>),
    /// Add the drawing's, by name, to the library.
    Add(Vec<String>),
}

/// The buttons for several items, in their menu and in the details: Restore
/// in the Trash; Add to library in This drawing; elsewhere the favourites and, when all are the library's
/// own, Delete.
pub fn batch_buttons<T: Pickable>(
    ui: &mut egui::Ui,
    items: &[T],
    favourite: impl Fn(&T) -> bool,
) -> Option<Batch<T>> {
    let trashed: Vec<T::TrashId> = items.iter().filter_map(T::trash_id).collect();
    if !trashed.is_empty() {
        let restore = ui.button(t!("Restore")).clicked();
        return restore.then_some(Batch::Restore(trashed));
    }
    let drawn: Vec<String> = items
        .iter()
        .filter_map(|i| i.drawing_name().map(str::to_owned))
        .collect();
    if !drawn.is_empty() {
        let add = ui.button(t!("Add to library")).clicked();
        return add.then_some(Batch::Add(drawn));
    }
    let on = !items.iter().all(favourite);
    let star = if on {
        t!("Add to Favourites")
    } else {
        t!("Remove from Favourites")
    };
    let mut asked = None;
    if ui.button(star).clicked() {
        asked = Some(Batch::Favourite(items.to_vec(), on));
    }
    let owned = library_ids(items);
    if owned.len() == items.len() && ui.button(t!("Delete")).clicked() {
        asked = Some(Batch::Delete(owned));
    }
    asked
}

/// What the details pane says first while several `items` are chosen.
pub fn batch_heading<T: Pickable>(ui: &mut egui::Ui, theme: &Theme, items: &[T]) {
    ui.label(
        egui::RichText::new(t!("%{count} items selected", count = items.len()))
            .size(theme.font_size_heading)
            .color(theme.colors.text),
    );
    if library_ids(items).len() == items.len() {
        ui.weak(t!("Drag them onto a folder to move them there."));
    }
}

/// The details pane while several `items` are chosen.
pub fn batch_details<T: Pickable>(
    ui: &mut egui::Ui,
    theme: &Theme,
    items: &[T],
    favourite: impl Fn(&T) -> bool,
) -> Option<Batch<T>> {
    batch_heading(ui, theme, items);
    ui.horizontal(|ui| batch_buttons(ui, items, favourite))
        .inner
}

/// What is said once `count` items are in folder `to`: `mine` is the top
/// folder's name and `one_to_mine` what is said of one item moved there.
pub fn moved_text(count: usize, to: &str, mine: &str, one_to_mine: String) -> String {
    let folder = if to.is_empty() { mine } else { to };
    if count > 1 {
        t!(
            "%{count} items moved to %{folder}.",
            count = count,
            folder = folder
        )
        .into_owned()
    } else if to.is_empty() {
        one_to_mine
    } else {
        t!("Moved to %{folder}.", folder = folder).into_owned()
    }
}

/// What is said once the drawing's items were added to the library: `done`
/// says it of each one added, `left` why each of the others was not. Up to
/// two are said in full, more are counted.
pub fn added_text(done: Vec<String>, left: Vec<String>) -> String {
    if done.len() + left.len() <= 2 {
        return [done, left].concat().join(" ");
    }
    let mut said = match done.len() {
        0 | 1 => done,
        n => vec![t!("%{count} items added to the library.", count = n).into_owned()],
    };
    match left.len() {
        0 | 1 => said.extend(left),
        n => said.push(
            t!(
                "%{count} items not added: there already, or the library cannot keep them.",
                count = n
            )
            .into_owned(),
        ),
    }
    said.join(" ")
}

/// What is said once `count` items are in the Trash; `name` is the one
/// item's when there is only one.
pub fn trashed_text(count: usize, name: &str) -> String {
    if count > 1 {
        t!("%{count} items moved to the Trash.", count = count).into_owned()
    } else {
        t!("\"%{name}\" moved to the Trash.", name = name).into_owned()
    }
}

/// What is said once `count` items are back from the Trash.
pub fn restored_text(count: usize, name: &str) -> String {
    if count > 1 {
        t!("%{count} items restored.", count = count).into_owned()
    } else {
        t!("\"%{name}\" restored.", name = name).into_owned()
    }
}

#[cfg(test)]
#[path = "picks_tests.rs"]
mod tests;
