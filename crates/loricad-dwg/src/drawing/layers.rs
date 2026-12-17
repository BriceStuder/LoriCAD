//! The layer table, its linetypes named and "by layer" lineweights made
//! the default.

use super::*;

pub(super) fn layers(pass: &Pass) -> Vec<DwgLayer> {
    pass.layers
        .iter()
        .map(|(&handle, l)| DwgLayer {
            handle,
            name: l.name.clone(),
            frozen: l.frozen,
            locked: l.locked,
            on: l.on,
            plot: l.plot,
            color: table_color(&l.color),
            linetype: l
                .linetype
                .and_then(|h| pass.linetypes.get(&h))
                .map(|l| l.name.clone()),
            lineweight: match lineweight(l.lineweight) {
                DwgLineweight::ByLayer => DwgLineweight::Default,
                other => other,
            },
        })
        .collect()
}
