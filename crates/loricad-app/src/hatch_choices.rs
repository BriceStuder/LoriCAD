//! The patterns a hatch can be given, as the Hatch Creation gallery and the
//! Properties panel offer them (issue #324): SOLID, USER and the built-in
//! patterns, the nine gradients, then the library's patterns, by folder. The
//! gallery's row shows SOLID, USER, the gradients (all nine while one is the
//! fill, otherwise the kind last used), the favourites, then the built-in
//! patterns; its list shows them all under a heading per group.

use loricad_core::hatch::{builtin, PatternDef};
use rust_i18n::t;

use crate::content_library::LibraryHandle;
use crate::hatch_gradient::KINDS;
use crate::hatch_memory::FillChoice;
use loricad_ui::i18n::tr;

/// Where a choice comes from, for the list's headings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Group {
    BuiltIn,
    Gradients,
    /// The library, in this folder (`""` for My patterns).
    Mine(String),
}

impl Group {
    pub fn heading(&self) -> String {
        match self {
            Group::BuiltIn => t!("Built-in").into_owned(),
            Group::Gradients => t!("Gradients").into_owned(),
            Group::Mine(path) if path.is_empty() => t!("My patterns").into_owned(),
            Group::Mine(path) => format!("{} / {}", t!("My patterns"), path.replace('/', " / ")),
        }
    }
}

/// One choice.
#[derive(Clone, Debug)]
pub struct Entry {
    /// As typed at the pattern prompt.
    pub name: String,
    pub fill: FillChoice,
    pub description: String,
    /// A library pattern's definition, to draw its picture.
    pub def: Option<PatternDef>,
    pub group: Group,
    /// Its place among the favourites.
    pub favourite: Option<usize>,
}

impl Entry {
    fn new(name: &str, fill: FillChoice, description: String) -> Self {
        Entry {
            name: name.to_owned(),
            fill,
            description,
            def: None,
            group: Group::BuiltIn,
            favourite: None,
        }
    }

    /// A built-in or library pattern (not SOLID or USER).
    pub fn is_pattern(&self) -> bool {
        matches!(self.fill, FillChoice::Named(_))
    }
}

/// SOLID, USER, the built-in patterns, then the library's by folder (My
/// patterns first), each folder's by name. Without a library, only the
/// built-in ones.
pub fn entries(library: &LibraryHandle) -> Vec<Entry> {
    let mut all = vec![
        Entry::new("SOLID", FillChoice::Solid, t!("Solid fill").into_owned()),
        Entry::new(
            "USER",
            FillChoice::UserDefined,
            t!("Parallel lines, by spacing").into_owned(),
        ),
    ];
    all.extend(builtin().patterns.iter().map(|p| {
        let name = p.name.to_uppercase();
        Entry::new(
            &name,
            FillChoice::Named(name.clone()),
            p.description.clone(),
        )
    }));
    all.extend(
        KINDS
            .iter()
            .enumerate()
            .map(|(kind, (_, name, word))| Entry {
                group: Group::Gradients,
                ..Entry::new(name, FillChoice::Gradient(kind), tr(word).into_owned())
            }),
    );
    let _ = library.with(|lib| {
        let mut mine: Vec<Entry> = lib
            .patterns()
            .iter()
            .map(|p| Entry {
                name: p.name().to_owned(),
                fill: FillChoice::Named(p.name().to_uppercase()),
                description: p.definition.description.clone(),
                def: Some(p.definition.clone()),
                group: Group::Mine(p.folder.clone()),
                favourite: None,
            })
            .collect();
        mine.sort_by_cached_key(|e| match &e.group {
            Group::Mine(f) => (f.to_lowercase(), e.name.to_lowercase()),
            _ => (String::new(), String::new()),
        });
        all.append(&mut mine);
        for (at, name) in lib.pattern_favourites().iter().enumerate() {
            if let Some(e) = all.iter_mut().find(|e| e.name.eq_ignore_ascii_case(name)) {
                e.favourite = Some(at);
            }
        }
    });
    all
}

/// The order of the gallery's row: SOLID, USER, the gradients (all nine
/// when `chosen` is one, otherwise the one of kind `kind`, the last used),
/// the favourites in the order they were made so, then the other built-in
/// patterns. Library patterns that are not favourites are only in the list.
pub fn row_order(entries: &[Entry], chosen: &FillChoice, kind: usize) -> Vec<usize> {
    let mut favourites: Vec<usize> = (0..entries.len())
        .filter(|&i| entries[i].favourite.is_some())
        .collect();
    favourites.sort_by_key(|&i| entries[i].favourite);
    let all_gradients = matches!(chosen, FillChoice::Gradient(_));
    let gradients = (0..entries.len()).filter(|&i| match entries[i].fill {
        FillChoice::Gradient(k) => all_gradients || k == kind,
        _ => false,
    });
    let plain = |i: &usize| entries[*i].favourite.is_none() && entries[*i].group == Group::BuiltIn;
    let (first, rest): (Vec<usize>, Vec<usize>) =
        (0..entries.len()).filter(plain).partition(|&i| i < 2);
    first
        .into_iter()
        .chain(gradients)
        .chain(favourites)
        .chain(rest)
        .collect()
}

/// The indexes of `entries` the row shows when it holds `room` pictures:
/// the first ones of `order`, with the chosen one in the last place if it
/// would not be seen otherwise.
pub fn shown(entries: &[Entry], order: &[usize], chosen: &FillChoice, room: usize) -> Vec<usize> {
    let mut shown: Vec<usize> = order.iter().copied().take(room).collect();
    let at = entries.iter().position(|e| &e.fill == chosen);
    if let Some(at) = at.filter(|at| !shown.contains(at)) {
        if let Some(last) = shown.last_mut() {
            *last = at;
        }
    }
    shown
}

/// Whether `entry` is kept by the filter `text` (in its name or description).
pub fn matches(entry: &Entry, text: &str) -> bool {
    let text = text.trim().to_lowercase();
    text.is_empty()
        || entry.name.to_lowercase().contains(&text)
        || entry.description.to_lowercase().contains(&text)
}

#[cfg(test)]
mod tests {
    use loricad_content::library::NameTaken;
    use loricad_core::hatch::PatternCatalog;

    use super::*;

    fn names(entries: &[Entry], at: &[usize]) -> Vec<String> {
        at.iter().map(|&i| entries[i].name.clone()).collect()
    }

    fn no_library() -> LibraryHandle {
        LibraryHandle::default()
    }

    #[test]
    fn solid_and_user_come_first_then_every_pattern() {
        let all = entries(&no_library());
        assert_eq!(all[0].fill, FillChoice::Solid);
        assert_eq!(all[1].fill, FillChoice::UserDefined);
        assert_eq!(all.len(), 2 + builtin().patterns.len() + 9);
        let patterns = 2 + builtin().patterns.len();
        assert_eq!(all[patterns].fill, FillChoice::Gradient(0));
        assert_eq!(all[patterns].group, Group::Gradients);
        // The row: SOLID, USER, the gradient last used, then the patterns.
        let row = row_order(&all, &FillChoice::Solid, 3);
        assert_eq!(row[..3], [0, 1, patterns + 3]);
        assert_eq!(row.len(), patterns + 1);
        // With a gradient the fill, all nine come after USER.
        let row = row_order(&all, &FillChoice::Gradient(3), 3);
        assert_eq!(row[2..11], (patterns..patterns + 9).collect::<Vec<_>>()[..]);
    }

    #[test]
    fn the_chosen_pattern_is_always_in_the_row() {
        let all = entries(&no_library());
        let order = row_order(&all, &FillChoice::Solid, 0);
        let last = all[order[order.len() - 1]].fill.clone();
        let row = shown(&all, &order, &last, 3);
        assert_eq!(row.len(), 3);
        assert_eq!(names(&all, &row)[..2], ["SOLID", "USER"]);
        assert_eq!(row[2], order[order.len() - 1]);
        // Already seen: the row is left as it is.
        assert_eq!(shown(&all, &order, &FillChoice::Solid, 3), order[..3]);
        // Room for all of them.
        assert_eq!(shown(&all, &order, &last, 100).len(), order.len());
    }

    #[test]
    fn the_filter_looks_at_names_and_descriptions() {
        let all = entries(&no_library());
        let kept = |text: &str| -> Vec<String> {
            all.iter()
                .filter(|e| matches(e, text))
                .map(|e| e.name.clone())
                .collect()
        };
        assert_eq!(kept("").len(), all.len());
        assert_eq!(kept("ansi3"), ["ANSI31", "ANSI32", "ANSI37"]);
        assert_eq!(kept("steel"), ["ANGLE", "ANSI32"]);
        assert!(kept("nothing like this").is_empty());
    }

    #[test]
    fn library_patterns_follow_by_folder_and_favourites_lead_the_row() {
        let dir = tempfile::tempdir().expect("temp dir");
        let library = LibraryHandle::default();
        library.set_folder(Some(dir.path().join("Library")));
        let pat = "*WALL, Wall\n0, 0,0, 0,6\n*AAA, Top\n45, 0,0, 0,3\n";
        let defs = PatternCatalog::parse(pat).patterns;
        library
            .with(|lib| {
                lib.add_patterns(&defs[..1], "Walls", true, NameTaken::Cancel, 0)
                    .unwrap();
                lib.add_patterns(&defs[1..], "", true, NameTaken::Cancel, 0)
                    .unwrap();
                lib.set_pattern_favourite("WALL", true).unwrap();
                lib.set_pattern_favourite("ANSI37", true).unwrap();
            })
            .unwrap();
        let all = entries(&library);
        let built = 2 + builtin().patterns.len() + 9;
        assert_eq!(names(&all, &[built, built + 1]), ["AAA", "WALL"]);
        assert_eq!(all[built].group, Group::Mine(String::new()));
        assert_eq!(all[built + 1].group, Group::Mine("Walls".into()));
        assert!(all[built + 1].def.is_some());
        let order = row_order(&all, &FillChoice::Solid, 0);
        assert_eq!(
            names(&all, &order[..5]),
            ["SOLID", "USER", "GR_LINEAR", "WALL", "ANSI37"]
        );
        assert_eq!(
            order.len(),
            built + 1 - 8,
            "AAA, not a favourite, is not in the row"
        );
        assert_eq!(
            order.iter().filter(|&&i| all[i].name == "ANSI37").count(),
            1,
            "a favourite built-in pattern comes once"
        );
    }
}
