//! Boards to save, and what of them a file keeps.

// Invalid fixtures and an unavailable disk must fail the test immediately.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use proptest::prelude::*;
use tempfile::TempDir;
use wb_backend::config::PIECE_BUDGET_BYTES;
use wb_backend::session::net_thread::Dht;
use wb_backend::session::{SessionCode, StartChoice};
use wb_backend::{Backend, EditOutcome};
use wb_core::{Aabb, Board, EncodedPoints, Raw, Rgba, StrokeCodec, WorldPos};

use super::config::{AUTHOR, MAX_POINTS, MAX_STEPS, NET_LISTEN, REACH, SPAN, SYNC_CODE};

/// A directory of its own for one test's files, removed at the end.
pub struct Dir(TempDir);

impl Dir {
    pub fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    /// A file called `name` holding `bytes`.
    pub fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    pub fn file_count(&self) -> usize {
        std::fs::read_dir(self.0.path()).unwrap().count()
    }
}

/// An empty board without a network.
pub fn offline() -> Backend {
    Backend::offline(SessionCode::new(SYNC_CODE).unwrap(), AUTHOR)
}

/// Opens the board `choice` starts, listening on loopback only.
pub fn open(choice: StartChoice) -> Backend {
    Backend::open_with(choice, NET_LISTEN, Dht::default(), || {})
}

/// What a person sees: the page count, and each stroke from the bottom.
#[derive(Debug, PartialEq)]
pub struct Picture {
    pub pages: u32,
    pub strokes: Vec<(Rgba, u32, Aabb, EncodedPoints)>,
}

impl Picture {
    pub fn of(backend: &Backend) -> Self {
        let board = backend.board();
        Self {
            pages: board.page_count(),
            strokes: board
                .visible()
                .map(|s| (s.color, s.width, s.bbox, s.points.clone()))
                .collect(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum Edit {
    Draw(Vec<WorldPos>, Rgba, u32),
    Erase(WorldPos),
    AddPage,
}

fn position() -> impl Strategy<Value = WorldPos> {
    (-SPAN..=SPAN, -SPAN..=SPAN).prop_map(|(x, y)| WorldPos::new(x, y))
}

/// Edits crowded enough that the eraser often hits.
pub fn edits() -> impl Strategy<Value = Vec<Edit>> {
    let edit = prop_oneof![
        4 => (prop::collection::vec(position(), 1..MAX_POINTS), any::<[u8; 4]>(), 1..=REACH)
            .prop_map(|(points, color, width)| Edit::Draw(points, Rgba(color), width)),
        2 => position().prop_map(Edit::Erase),
        1 => Just(Edit::AddPage),
    ];
    prop::collection::vec(edit, 0..MAX_STEPS)
}

pub fn apply(backend: &mut Backend, edits: &[Edit]) {
    for edit in edits {
        match edit {
            Edit::Draw(points, color, width) => {
                assert_eq!(
                    backend.add_stroke(points, *color, *width),
                    EditOutcome::Done
                );
            }
            Edit::Erase(centre) => {
                backend.erase_touched(*centre, REACH);
            }
            Edit::AddPage => assert_eq!(backend.add_page(), EditOutcome::Done),
        }
    }
}

/// Well-formed points of more bytes than fit an op.
pub fn oversize_points() -> EncodedPoints {
    let points = vec![WorldPos::new(0, 0); PIECE_BUDGET_BYTES];
    let piece = Raw.encode(&points, usize::MAX).unwrap().remove(0);
    assert!(piece.0.len() > PIECE_BUDGET_BYTES);
    piece
}
