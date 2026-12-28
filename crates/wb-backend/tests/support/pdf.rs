//! Reads an exported PDF back: each page's size and drawing operations.

// A PDF the tests cannot read back must fail the test immediately.
#![allow(clippy::unwrap_used)]

use wb_backend::{Backend, session::StartChoice};
use wb_core::PeerId;

use super::config::SYNC_CODE;

/// A board with no network, so every edit goes straight onto it.
pub fn offline_backend() -> Backend {
    let code = StartChoice::new_board(SYNC_CODE)
        .unwrap()
        .session_code()
        .clone();
    Backend::offline(code, PeerId(1))
}

/// One page of a PDF.
pub struct PdfPage {
    /// The page's `MediaBox`: left, bottom, right, top, in points.
    pub media_box: Vec<f32>,
    /// The content stream's operators, each with its numeric operands, in order.
    pub ops: Vec<(String, Vec<f32>)>,
}

impl PdfPage {
    /// The operands of every `operator` on the page, in order.
    pub fn operands(&self, operator: &str) -> Vec<Vec<f32>> {
        self.ops
            .iter()
            .filter(|(name, _)| name == operator)
            .map(|(_, operands)| operands.clone())
            .collect()
    }

    /// The operators on the page, in order.
    pub fn operators(&self) -> Vec<&str> {
        self.ops.iter().map(|(name, _)| name.as_str()).collect()
    }

    /// Parses `bytes` as a PDF and returns its pages in order.
    pub fn all_in(bytes: &[u8]) -> Vec<Self> {
        let document = lopdf::Document::load_mem(bytes).unwrap();
        document
            .get_pages()
            .values()
            .map(|&id| {
                let page = document.get_dictionary(id).unwrap();
                let media_box = page
                    .get(b"MediaBox")
                    .unwrap()
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|number| number.as_float().unwrap())
                    .collect();
                let content =
                    lopdf::content::Content::decode(&document.get_page_content(id)).unwrap();
                let ops = content
                    .operations
                    .into_iter()
                    .map(|op| {
                        let operands = op
                            .operands
                            .iter()
                            .filter_map(|operand| operand.as_float().ok())
                            .collect();
                        (op.operator, operands)
                    })
                    .collect();
                Self { media_box, ops }
            })
            .collect()
    }
}
