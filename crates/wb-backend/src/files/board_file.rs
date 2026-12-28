//! The board file: a picture of a board that opens as a new session.

use std::{
    fs::{self, File, Permissions},
    io::{self, Read, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
};

use thiserror::Error;
use wb_core::{Aabb, Board, EncodedPoints, Page, Raw, Rgba, StrokeCodec, TombstoneBoard};

use crate::config::{
    BOARD_FILE_MAGIC, BOARD_FILE_MAX_BYTES, BOARD_FILE_MAX_PAGES, BOARD_FILE_VERSION,
    NEW_FILE_MODE, PIECE_BUDGET_BYTES,
};

/// The picture in a board file, checked: every stroke decodes and fits one op.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardFile {
    /// How many pages the board has at least.
    pub pages: u32,
    /// The strokes, bottom first.
    pub strokes: Vec<SavedStroke>,
}

/// One stroke of a board file; it gets its id and place in the draw order when the file opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedStroke {
    /// Stroke colour.
    pub color: Rgba,
    /// Width in world units.
    pub width: u32,
    /// Encoded points, at most `PIECE_BUDGET_BYTES` bytes.
    pub points: EncodedPoints,
    /// The box covering the drawn points; computed, not stored in the file.
    pub bbox: Aabb,
}

/// Why a board file was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum BoardFileError {
    /// The file could not be read.
    #[error("cannot read the file: {0}")]
    Read(io::ErrorKind),
    /// The file does not start like a board file.
    #[error("not a whiteboard file")]
    NotABoardFile,
    /// The file was saved in a version other than this build's.
    #[error("the file has version {got}, this build opens only {expected}")]
    UnknownVersion {
        /// Version in the file.
        got: u8,
        /// Version this build opens.
        expected: u8,
    },
    /// The file is over `BOARD_FILE_MAX_BYTES`.
    #[error("the file is larger than {} MiB", BOARD_FILE_MAX_BYTES / (1024 * 1024))]
    TooLarge,
    /// The file is cut short, has extra bytes, has too many pages, or holds a stroke that does
    /// not decode or lies below the last page.
    #[error("the file is damaged")]
    Damaged,
}

/// One byte past the limit shows a file is too large without reading the rest of it.
const READ_LIMIT: u64 = BOARD_FILE_MAX_BYTES as u64 + 1;

/// Page count, then the strokes; what follows the header, in postcard.
type Body = (u32, Vec<(Rgba, u32, EncodedPoints)>);

impl BoardFile {
    /// Reads the file at `path`.
    ///
    /// # Errors
    /// See `BoardFileError`; nothing of a refused file is returned.
    pub fn read(path: &Path) -> Result<Self, BoardFileError> {
        let mut bytes = Vec::new();
        File::open(path)
            .and_then(|file| file.take(READ_LIMIT).read_to_end(&mut bytes))
            .map_err(|error| BoardFileError::Read(error.kind()))?;
        let rest = bytes
            .strip_prefix(&BOARD_FILE_MAGIC)
            .ok_or(BoardFileError::NotABoardFile)?;
        let (&got, body) = rest.split_first().ok_or(BoardFileError::Damaged)?;
        if got != BOARD_FILE_VERSION {
            return Err(BoardFileError::UnknownVersion {
                got,
                expected: BOARD_FILE_VERSION,
            });
        }
        if bytes.len() > BOARD_FILE_MAX_BYTES {
            return Err(BoardFileError::TooLarge);
        }
        let Ok(((pages @ ..=BOARD_FILE_MAX_PAGES, strokes), [])) =
            postcard::take_from_bytes::<Body>(body)
        else {
            return Err(BoardFileError::Damaged);
        };
        let strokes = strokes
            .into_iter()
            .map(|(color, width, points)| {
                Some(SavedStroke {
                    bbox: bounds(&points, width)?,
                    color,
                    width,
                    points,
                })
            })
            .collect::<Option<_>>()
            .ok_or(BoardFileError::Damaged)?;
        Ok(Self { pages, strokes })
    }

    /// Writes the visible strokes and the page count of `board` to `path`, leaving out the strokes
    /// and pages that `read` would refuse. A file already there keeps its permissions, and is
    /// replaced only once the new one is completely written. Through a symlink, the file it points
    /// to is replaced.
    ///
    /// # Errors
    /// The I/O error; a file already at `path` is then unchanged. `FileTooLarge` if the picture
    /// does not fit `BOARD_FILE_MAX_BYTES`, `NotFound` if `path` is a symlink to nothing.
    pub fn write(board: &TombstoneBoard, path: &Path) -> io::Result<()> {
        let strokes: Vec<_> = board
            .visible()
            .filter(|stroke| bounds(&stroke.points, stroke.width).is_some())
            .map(|stroke| (stroke.color, stroke.width, &stroke.points))
            .collect();
        let mut bytes = BOARD_FILE_MAGIC.to_vec();
        bytes.push(BOARD_FILE_VERSION);
        let pages = board.page_count().min(BOARD_FILE_MAX_PAGES);
        let bytes = postcard::to_extend(&(pages, strokes), bytes).map_err(io::Error::other)?;
        if bytes.len() > BOARD_FILE_MAX_BYTES {
            return Err(io::ErrorKind::FileTooLarge.into());
        }

        let path = &match fs::canonicalize(path) {
            // No file yet. A symlink to nothing is refused, not replaced by a file.
            Err(_) if !path.is_symlink() => path.to_owned(),
            target => target?,
        };
        let old = fs::metadata(path).ok().map(|old| old.permissions());
        let new = || Permissions::from_mode(NEW_FILE_MODE);
        let mut file = tempfile::Builder::new()
            .permissions(old.clone().unwrap_or_else(new))
            .tempfile_in(path.parent().unwrap_or(path))?;
        if let Some(old) = old {
            // The umask may have taken some away.
            file.as_file().set_permissions(old)?;
        }
        file.write_all(&bytes)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(())
    }
}

/// The box covering a stroke, or `None` if its points do not decode, do not fit one op, or reach
/// below the last page a file holds.
fn bounds(points: &EncodedPoints, width: u32) -> Option<Aabb> {
    if points.0.len() > PIECE_BUDGET_BYTES {
        return None;
    }
    let bbox = Aabb::covering(&Raw.decode(points).ok()?, width);
    (bbox.max.y < Page(BOARD_FILE_MAX_PAGES).bounds().min.y).then_some(bbox)
}
