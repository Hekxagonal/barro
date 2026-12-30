//! The meshes a scene reads, kept between one build and the next.
//!
//! A scene is built again at every change, and turning a mesh into a field
//! takes seconds: a file that is still the same, asked for the same way, is
//! not read twice.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use barro_sdf::Field;

use crate::import::{read, to_field, Placement, MOST_BYTES};

/// Fields kept at once: the oldest goes when another comes.
const KEPT: usize = 8;

/// A mesh that was read, as a field, and what is worth telling about it.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub field: Arc<Field>,
    /// The file, as it was found.
    pub file: String,
    pub bytes: u64,
    /// A short number of what is in the file: another file has another.
    pub hash: String,
    pub triangles: usize,
    /// Edges with a hole next to them.
    pub open_edges: usize,
    /// Units of the file for each unit of the scene.
    pub unit: f32,
    /// Width, height and depth in the scene.
    pub size: [f32; 3],
    /// What whoever wrote the scene should know.
    pub notes: Vec<String>,
}

struct Kept {
    path: PathBuf,
    placement: Placement,
    modified: Option<SystemTime>,
    loaded: Loaded,
}

/// Reads meshes from a folder and keeps their fields.
pub struct Library {
    base: PathBuf,
    kept: Mutex<Vec<Kept>>,
}

impl Library {
    /// A library whose files are looked for in `base` first, when their path
    /// is relative, and then where the path says.
    pub fn new(base: impl Into<PathBuf>) -> Self {
        Library {
            base: base.into(),
            kept: Mutex::new(Vec::new()),
        }
    }

    /// The field of `file`, put as `placement` says. An error says what to
    /// fix.
    pub fn load(&self, file: &str, placement: Placement) -> Result<Loaded, String> {
        let inside = self.base.join(file);
        let path =
            if Path::new(file).is_relative() && !inside.is_file() && Path::new(file).is_file() {
                PathBuf::from(file)
            } else {
                inside
            };
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let about = std::fs::metadata(&path).map_err(|_| {
            format!(
                "there is no file `{file}` in `{}`: give its whole path, or its path from that folder",
                self.base.display()
            )
        })?;
        if !about.is_file() {
            return Err(format!("`{file}` is a folder, not a mesh"));
        }
        if about.len() > MOST_BYTES {
            return Err(format!(
                "`{file}` has {} MB and a mesh of {} MB at most is read: export it with fewer triangles",
                about.len() / (1024 * 1024),
                MOST_BYTES / (1024 * 1024)
            ));
        }
        let modified = about.modified().ok();

        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        let same = |k: &Kept| k.path == path && k.placement == placement;
        if let Some(found) = kept.iter().find(|k| same(k)) {
            if found.modified == modified && found.loaded.bytes == about.len() {
                return Ok(found.loaded.clone());
            }
        }
        let before = kept
            .iter()
            .rev()
            .find(|k| k.path == path)
            .map(|k| k.loaded.hash.clone());

        let bytes = std::fs::read(&path).map_err(|e| format!("`{file}` cannot be read: {e}"))?;
        let hash = hash(&bytes);
        let soup = read(&bytes, &extension).map_err(|e| format!("`{file}`: {e}"))?;
        let imported = to_field(&soup, placement).map_err(|e| format!("`{file}`: {e}"))?;

        let cell = imported.field.cell();
        let mut notes = Vec::new();
        if before.is_some_and(|before| before != hash) {
            notes.push(format!(
                "`{file}` changed since it was last read: the parts laid on it may no longer fit"
            ));
        }
        if imported.open_edges > 0 {
            notes.push(format!(
                "`{file}` is not closed ({} open edges): its inside is where most of the mesh is around a point, so look at it near the holes",
                imported.open_edges
            ));
        }
        let longest = imported.size.iter().copied().fold(0.0, f32::max);
        if cell > longest / placement.detail as f32 * 1.01 {
            notes.push(format!(
                "`{file}` is kept in cells of {cell:.4}, larger than `detail: {}` asks, as a field has a most of samples",
                placement.detail
            ));
        }
        let loaded = Loaded {
            file: path.display().to_string(),
            bytes: bytes.len() as u64,
            hash,
            triangles: imported.triangles,
            open_edges: imported.open_edges,
            unit: imported.unit,
            size: imported.size,
            field: Arc::new(imported.field),
            notes,
        };
        kept.retain(|k| !same(k));
        if kept.len() >= KEPT {
            kept.remove(0);
        }
        kept.push(Kept {
            path,
            placement,
            modified,
            // A note is said once, when the file is read.
            loaded: Loaded {
                notes: loaded
                    .notes
                    .iter()
                    .filter(|n| !n.contains("changed since"))
                    .cloned()
                    .collect(),
                ..loaded.clone()
            },
        });
        Ok(loaded)
    }

    /// The folder the names are read from.
    pub fn base(&self) -> &Path {
        &self.base
    }
}

/// FNV-1a of the bytes, as eight hexadecimal digits.
fn hash(bytes: &[u8]) -> String {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{:08x}", (h >> 32) as u32 ^ h as u32)
}
