//! The layer a folder of My blocks puts its blocks on: its name, with the
//! colour, linetype and lineweight it is made with in a drawing that lacks
//! it. A folder with no layer of its own takes that of the nearest folder
//! above it that has one. Kept in a table of its own, made when a library is
//! opened, so an older library gains it without conversion.

use loricad_core::linetype::LinetypeDef;
use loricad_core::{Color, Document, Layer, Lineweight, StrokeElement};
use rusqlite::{params, Connection, Transaction};
use serde::{Deserialize, Serialize};

use super::error::LibraryError;
use super::organise::add_folder;
use super::Library;
use crate::blocks_payload::folder;

/// A folder's path and the layer set on it.
pub type FolderLayers = Vec<(String, FolderLayer)>;

/// A layer as a folder keeps it. Whether it is on, frozen or locked is the
/// drawing's business and is not kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FolderLayer {
    pub name: String,
    /// `None` is the drawing foreground (colour 7).
    pub color: Option<[u8; 3]>,
    /// Hundredths of a millimetre.
    pub lineweight: u16,
    /// `None` is Continuous.
    pub linetype: Option<LayerLinetype>,
}

/// A layer's linetype, whole, so it can be made where it is missing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerLinetype {
    pub name: String,
    pub description: String,
    /// The dashes as DXF writes them: a gap is negative, a dot zero.
    pub pattern: Vec<f64>,
    /// The lengths are millimetres, not inches.
    pub metric: bool,
}

impl LayerLinetype {
    /// The dashes sized for a drawing whose `MEASUREMENT` is `metric`.
    pub fn elements(&self, metric: bool) -> Vec<StrokeElement> {
        LinetypeDef {
            name: self.name.clone(),
            description: self.description.clone(),
            source: String::new(),
            elements: self
                .pattern
                .iter()
                .filter_map(|v| StrokeElement::from_dxf(*v))
                .collect(),
            complex: false,
            metric: self.metric,
        }
        .for_drawing(metric)
    }

    fn same_as(&self, other: &LayerLinetype) -> bool {
        let (a, b) = (self.elements(true), other.elements(true));
        let close = |a: f64, b: f64| (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1.0);
        self.name.eq_ignore_ascii_case(&other.name)
            && a.len() == b.len()
            && a.iter().zip(&b).all(|(a, b)| close(a.to_dxf(), b.to_dxf()))
    }
}

impl FolderLayer {
    /// A layer as a new one is made: white, continuous, default lineweight.
    pub fn plain(name: &str) -> FolderLayer {
        FolderLayer {
            name: name.to_owned(),
            color: None,
            lineweight: Lineweight::DEFAULT.0,
            linetype: None,
        }
    }

    /// Layer `layer` of `doc`, as it is now.
    pub fn of(doc: &Document, layer: &Layer) -> FolderLayer {
        let linetype = doc
            .linetypes()
            .get(layer.linetype)
            .filter(|r| !r.id.is_special() && !r.is_continuous())
            .map(|r| LayerLinetype {
                name: r.name.clone(),
                description: r.description.clone(),
                pattern: r.elements.iter().map(|e| e.to_dxf()).collect(),
                metric: doc.units().metric(),
            });
        FolderLayer {
            name: layer.name.clone(),
            color: match layer.color {
                Color::Foreground => None,
                Color::Rgb(r, g, b) => Some([r, g, b]),
            },
            lineweight: layer.lineweight.0,
            linetype,
        }
    }

    pub fn color(&self) -> Color {
        self.color
            .map_or(Color::Foreground, |[r, g, b]| Color::Rgb(r, g, b))
    }

    /// Whether both are the same layer (case aside) with the same properties.
    pub fn same_as(&self, other: &FolderLayer) -> bool {
        self.name.eq_ignore_ascii_case(&other.name)
            && self.color == other.color
            && self.lineweight == other.lineweight
            && match (&self.linetype, &other.linetype) {
                (None, None) => true,
                (Some(a), Some(b)) => a.same_as(b),
                _ => false,
            }
    }
}

/// The layer the blocks in folder `path` go on, with the folder that says
/// so: `path` itself, or the nearest one above it that has a layer.
pub fn layer_of<'a>(
    layers: &'a [(String, FolderLayer)],
    path: &str,
) -> Option<&'a (String, FolderLayer)> {
    folder::with_ancestors(path)
        .iter()
        .rev()
        .find_map(|f| layers.iter().find(|(p, _)| folder::same(p, f)))
}

impl Library {
    /// Every folder that has a layer of its own.
    pub fn folder_layers(&self) -> &[(String, FolderLayer)] {
        &self.index.folder_layers
    }

    /// Sets the layer of folder `path`, or (`None`) leaves it to the folders
    /// above it. The top of the library has none.
    pub fn set_folder_layer(
        &mut self,
        path: &str,
        layer: Option<&FolderLayer>,
    ) -> Result<(), LibraryError> {
        if path.is_empty() || !self.folders().iter().any(|f| folder::same(f, path)) {
            return Err(LibraryError::NotFound);
        }
        let text = layer
            .map(serde_json::to_string)
            .transpose()
            .map_err(|e| LibraryError::Corrupt(e.to_string()))?;
        self.edit(false, |tx, index| {
            let had = index.folder_layers.iter();
            for (had, _) in had.filter(|(p, _)| folder::same(p, path)) {
                tx.execute("DELETE FROM folder_layers WHERE path = ?1", params![had])?;
            }
            if let Some(text) = text {
                tx.execute(
                    "INSERT OR REPLACE INTO folder_layers (path, layer) VALUES (?1, ?2)",
                    params![path, text],
                )?;
                // A folder that is only there because a block is in it would
                // go with its last block, and the layer with it.
                add_folder(tx, path)?;
            }
            Ok(())
        })
    }
}

pub(super) fn ensure(conn: &Connection) -> Result<(), LibraryError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS folder_layers (path TEXT PRIMARY KEY, layer TEXT NOT NULL);",
    )?;
    Ok(())
}

/// The layers set on folders. One that cannot be read counts as not set.
pub(super) fn load(conn: &Connection) -> Result<FolderLayers, LibraryError> {
    let mut stmt = conn.prepare("SELECT path, layer FROM folder_layers")?;
    let rows: Vec<(String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(path, text)| Some((path, serde_json::from_str(&text).ok()?)))
        .collect())
}

/// The layers of folder `from` and of those inside it follow it to `to`.
pub(super) fn moved(
    tx: &Transaction,
    layers: &[(String, FolderLayer)],
    from: &str,
    to: &str,
) -> Result<(), LibraryError> {
    for (path, _) in layers {
        if let Some(new) = folder::reroot(path, from, to) {
            tx.execute(
                "UPDATE OR REPLACE folder_layers SET path = ?2 WHERE path = ?1",
                params![path, new],
            )?;
        }
    }
    Ok(())
}

/// Forgets the layers of folder `gone` and of those inside it.
pub(super) fn forget(
    tx: &Transaction,
    layers: &[(String, FolderLayer)],
    gone: &str,
) -> Result<(), LibraryError> {
    for (path, _) in layers.iter().filter(|(p, _)| folder::is_within(p, gone)) {
        tx.execute("DELETE FROM folder_layers WHERE path = ?1", params![path])?;
    }
    Ok(())
}
