//! The macro the list of icons in `icons.rs` is written with.

/// Declares the icons, [`ALL`] and [`GLYPHS`].
macro_rules! icons {
    ($($(#[$doc:meta])* $name:ident = $glyph:literal;)*) => {
        #[allow(non_camel_case_types, clippy::enum_variant_names)]
        #[derive(Clone, Copy)]
        enum Index { $($name),* }

        $($(#[$doc])* pub const $name: char = id(Index::$name as u32);)*

        /// Every icon with its constant's name, which names its SVG file
        /// (`DRAW_LINE` is `draw-line.svg`).
        pub const ALL: &[(&str, char)] = &[$((stringify!($name), $name)),*];

        /// The font glyph of each icon, in the order of [`ALL`].
        const GLYPHS: &[char] = &[$($glyph),*];
    };
}
