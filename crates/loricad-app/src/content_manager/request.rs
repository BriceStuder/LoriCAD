//! What the Content Manager asks of the app, which owns the commands: the
//! window collects these while it draws and the app carries them out.

use loricad_content::blocks_payload::BlockUuid;
use loricad_core::BlockId;

/// What the window asks of the app, which owns the commands.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Start LIBINSERT on this block.
    Insert(BlockUuid),
    /// Start INSERT on this block of the open drawing, by name.
    InsertDrawingBlock(String),
    /// Start LIBADD (on the selected objects, if any).
    AddObjects,
    /// Ask for a drawing file (or a folder, each file a block) to import.
    PickImport { folder: bool },
    /// Rename a block of the open drawing (one undo step); the answer comes
    /// back through [`super::Window::drawing_block_renamed`].
    RenameDrawingBlock(BlockId, String),
    /// Put blocks of the open drawing in another unit (one undo step); the
    /// answer comes back through [`super::Window::drawing_units_changed`].
    SetDrawingBlockUnits(Vec<BlockId>, loricad_core::InsertUnits),
    /// Ask where to write this block and write it, as WBLOCK does.
    Export(crate::block_export::Exported),
    /// Start HATCH with the pattern of this name.
    Hatch(String),
    /// Start HATCH with this pattern of the open drawing, its own lines
    /// rather than those of the built-in or library pattern of its name.
    HatchDrawing(loricad_core::hatch::PatternDef),
    /// Ask for a `.pat` file and offer its patterns for import.
    PickPatternFile,
    /// Load the linetype of this name into the drawing; the flag says the
    /// user agreed to replace one of the same name. The answer comes back
    /// through [`super::Window::linetype_loaded`].
    LoadLinetype(String, bool),
    /// Ask for a `.lin` file and offer its linetypes for import.
    PickLinetypeFile,
    /// As `LoadLinetype`, for a library text style; the answer comes back
    /// through [`super::Window::shelf_loaded`].
    LoadTextStyle(String, bool),
    /// As `LoadTextStyle`, for a library dimension style (and the text style
    /// it uses); the answer comes back through [`super::Window::shelf_loaded`].
    LoadDimStyle(String, bool),
    /// As `LoadDimStyle`, for a library multileader style.
    LoadMLeaderStyle(String, bool),
    /// As `LoadDimStyle`, for a library table style.
    LoadTableStyle(String, bool),
    /// Add a layer of this name to the drawing, unless it has one.
    AddLayer(String),
    /// Show the Layers panel and bring it to the front.
    ShowLayers,
    /// Run the command of this id (a style manager, from This drawing).
    Run(&'static str),
}
