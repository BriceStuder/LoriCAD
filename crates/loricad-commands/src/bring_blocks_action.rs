//! Undoable adding of several blocks of another drawing, with nothing placed
//! (see `Document::bring_blocks`): the blocks, the blocks they nest, and the
//! layers and styles they use, in one step.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use loricad_core::{BlockClash, BlockId, BringError, Brought, Document, TransferWarning};

use crate::{Action, Changes};

/// What the first run did, for the caller to report.
#[derive(Clone, Debug, Default)]
pub struct BringBlocksReport {
    /// The names the blocks have in the drawing, in the order asked.
    pub names: Vec<String>,
    pub warnings: Vec<TransferWarning>,
    /// Why nothing was added.
    pub refused: Option<BringError>,
}

pub type BringBlocksSink = Arc<Mutex<BringBlocksReport>>;

pub struct BringBlocks {
    source: Document,
    roots: Vec<BlockId>,
    choices: HashMap<BlockId, BlockClash>,
    done: Option<Brought>,
    sink: Option<BringBlocksSink>,
}

impl BringBlocks {
    pub fn new(
        source: Document,
        roots: Vec<BlockId>,
        choices: HashMap<BlockId, BlockClash>,
    ) -> Self {
        Self {
            source,
            roots,
            choices,
            done: None,
            sink: None,
        }
    }

    /// Put what the first run did in `sink`.
    pub fn reporting(mut self, sink: BringBlocksSink) -> Self {
        self.sink = Some(sink);
        self
    }

    fn report(&self, report: BringBlocksReport) {
        if let Some(Ok(mut sink)) = self.sink.as_ref().map(|s| s.lock()) {
            *sink = report;
        }
    }
}

impl Action for BringBlocks {
    fn name(&self) -> String {
        "Add blocks".to_owned()
    }

    fn apply(&mut self, doc: &mut Document) {
        if let Some(done) = &self.done {
            doc.rebring(done);
            return;
        }
        match doc.bring_blocks(&self.source, &self.roots, &self.choices) {
            Ok((blocks, brought)) => {
                self.report(BringBlocksReport {
                    names: blocks.iter().map(|b| b.name.clone()).collect(),
                    warnings: brought.warnings.clone(),
                    refused: None,
                });
                self.done = Some(brought);
            }
            Err(why) => self.report(BringBlocksReport {
                refused: Some(why),
                ..Default::default()
            }),
        }
    }

    fn revert(&mut self, doc: &mut Document) {
        if let Some(done) = &self.done {
            doc.unbring(done);
        }
    }

    fn changes(&self) -> Changes {
        let Some(done) = &self.done else {
            return Changes::default();
        };
        Changes {
            changed: done.changed(),
            layers: true,
            blocks: true,
            linetypes: true,
            text_styles: true,
            ..Changes::default()
        }
    }
}
