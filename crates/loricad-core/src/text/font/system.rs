//! Installed outline faces. Drawings can name an installed family, never a
//! path. A selected face keeps a stable slot for glyph and outline caches.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};

use fontdb::{Database, Family, Query, Style, Weight, ID};
use rustybuzz::Face;

use super::{metrics, FontFace, Metrics};

const MAX_FACES: usize = 128;
const MAX_BYTES: usize = 128 << 20;

struct SystemFace {
    data: Vec<u8>,
    index: u32,
    metrics: Metrics,
    parsed: OnceLock<Option<Face<'static>>>,
}

static FACES: [OnceLock<SystemFace>; MAX_FACES] = [const { OnceLock::new() }; MAX_FACES];

#[derive(Default)]
struct Loaded {
    ids: HashMap<ID, Option<usize>>,
    count: usize,
    bytes: usize,
}

struct Catalog {
    database: Database,
    names: BTreeMap<String, String>,
    families: Vec<String>,
    loaded: Mutex<Loaded>,
}

fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut database = Database::new();
        database.load_system_fonts();
        let mut names = BTreeMap::new();
        for face in database.faces() {
            for (name, _) in &face.families {
                names
                    .entry(name.to_lowercase())
                    .or_insert_with(|| name.clone());
            }
        }
        let families = names.values().cloned().collect();
        Catalog {
            database,
            names,
            families,
            loaded: Mutex::default(),
        }
    })
}

/// Sorted installed font family names. The first call scans the font folders.
pub fn system_font_families() -> &'static [String] {
    &catalog().families
}

pub(super) fn installed(family: &str, bold: bool, italic: bool) -> Option<FontFace> {
    let family = family.trim();
    if family.is_empty() || family.len() > crate::text_style::MAX_NAME_BYTES {
        return None;
    }
    let catalog = catalog();
    let name = catalog.names.get(&family.to_lowercase())?;
    let id = catalog.database.query(&Query {
        families: &[Family::Name(name)],
        weight: if bold { Weight::BOLD } else { Weight::NORMAL },
        style: if italic { Style::Italic } else { Style::Normal },
        ..Query::default()
    })?;
    let mut loaded = catalog.loaded.lock().ok()?;
    if let Some(slot) = loaded.ids.get(&id) {
        return slot.map(FontFace::System);
    }
    let slot = load_face(&catalog.database, &mut loaded, id);
    loaded.ids.insert(id, slot);
    slot.map(FontFace::System)
}

fn load_face(database: &Database, loaded: &mut Loaded, id: ID) -> Option<usize> {
    let slot = loaded.count;
    let destination = FACES.get(slot)?;
    let remaining = MAX_BYTES - loaded.bytes;
    let font = database.with_face_data(id, |data, index| {
        if data.len() > remaining {
            return None;
        }
        let face = Face::from_slice(data, index)?;
        Some(SystemFace {
            data: data.to_vec(),
            index,
            metrics: metrics(&face),
            parsed: OnceLock::new(),
        })
    })??;
    let len = font.data.len();
    destination.set(font).ok()?;
    loaded.count += 1;
    loaded.bytes += len;
    Some(slot)
}

pub(super) fn face(slot: usize) -> Option<&'static Face<'static>> {
    let font = FACES.get(slot)?.get()?;
    font.parsed
        .get_or_init(|| Face::from_slice(&font.data, font.index))
        .as_ref()
}

pub(super) fn measures(slot: usize) -> Option<Metrics> {
    Some(FACES.get(slot)?.get()?.metrics)
}
