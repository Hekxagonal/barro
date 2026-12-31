//! The meshes a scene reads, kept between one build and the next.
//!
//! A scene is built again at every change, and turning a mesh into a field
//! takes seconds: a file that is still the same, asked for the same way, is
//! not read twice.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use barro_sdf::Field;

use crate::import::{read, to_field, Placement, EXTENSIONS, MOST_BYTES};

/// Fields kept at once: the one asked for longest ago goes when another
/// comes.
const KEPT: usize = 8;

/// Bytes of samples kept at once, as long as the last [`ALWAYS`] asked for
/// stay: a scene that reads large meshes is not read again at every change,
/// and eight of them are not held at 32 MB each.
const KEPT_BYTES: usize = 96 * 1024 * 1024;

/// Fields that are kept whatever they weigh: the most meshes of one scene.
const ALWAYS: usize = 4;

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
    /// Width, height and depth in the scene, of the whole mesh.
    pub size: [f32; 3],
    /// The box that was kept, when only a piece was asked for.
    pub region: Option<[[f32; 3]; 2]>,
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
        // Before anything asks the system about the path: even asking
        // whether a file is there makes it go to the network for one.
        let extension = allowed(file, &self.base)?;
        let inside = self.base.join(file);
        let path =
            if Path::new(file).is_relative() && !inside.is_file() && Path::new(file).is_file() {
                PathBuf::from(file)
            } else {
                inside
            };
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
        if let Some(found) = kept.iter().position(&same) {
            if kept[found].modified == modified && kept[found].loaded.bytes == about.len() {
                // The last one asked for is the last to go.
                let found = kept.remove(found);
                let loaded = found.loaded.clone();
                kept.push(found);
                return Ok(loaded);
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
                "`{file}` is not closed ({} open edges): each hole is closed with a smooth cap, where the inside ends, so look at it there",
                imported.open_edges
            ));
        }
        let kept_size = match imported.region {
            Some([low, high]) => [0, 1, 2].map(|i| high[i] - low[i]),
            None => imported.size,
        };
        let longest = kept_size.iter().copied().fold(0.0, f32::max);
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
            region: imported.region,
            field: Arc::new(imported.field),
            notes,
        };
        kept.retain(|k| !same(k));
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
        // The ones asked for longest ago are the first of the list.
        let weight = |kept: &[Kept]| -> usize {
            kept.iter()
                .map(|k| std::mem::size_of_val(k.loaded.field.values()))
                .sum()
        };
        while kept.len() > KEPT || (kept.len() > ALWAYS && weight(&kept) > KEPT_BYTES) {
            kept.remove(0);
        }
        Ok(loaded)
    }

    /// The folder the names are read from.
    pub fn base(&self) -> &Path {
        &self.base
    }

    /// The files whose fields are kept now, from the one asked for longest
    /// ago to the last one.
    pub fn kept(&self) -> Vec<PathBuf> {
        let kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        kept.iter().map(|k| k.path.clone()).collect()
    }
}

/// Whether `file`, looked for in `base`, may be read: a file of this
/// machine, of a kind that is read. Gives its extension, in small letters.
/// Nothing here asks the system about the path.
fn allowed(file: &str, base: &Path) -> Result<String, String> {
    const EXAMPLE: &str = "copy the file to this machine and give that path, such as `mesh(\"C:/models/body.glb\")`, or a name in the folder of the scene";
    let scheme = file
        .split_once(':')
        .map(|(scheme, _)| scheme)
        .filter(|scheme| {
            // One letter is a drive of Windows.
            scheme.len() > 1
                && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
        });
    if let Some(scheme) = scheme {
        return Err(format!(
            "`{file}` is an address (`{scheme}:`), and a mesh is only read from a file of this machine: {EXAMPLE}"
        ));
    }
    if remote(file) {
        return Err(format!(
            "`{file}` is a path of the network or of a device, and a mesh is only read from a file of this machine: {EXAMPLE}"
        ));
    }
    let extension = Path::new(file)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !EXTENSIONS.contains(&extension.as_str()) {
        let kinds = "STL, OBJ and GLB are read, told by the end of the name";
        return Err(match extension.as_str() {
            "" => format!(
                "`{file}` does not say what kind of file it is: {kinds}, as in `mesh(\"body.glb\")`"
            ),
            "gltf" => format!(
                "`{file}` is a `.gltf`, which keeps its triangles in other files: save it as one `.glb`; {kinds}"
            ),
            other => format!(
                "`{file}` is a `.{other}`, which is not read: {kinds}; export it as one of those, as in `mesh(\"body.glb\")`"
            ),
        });
    }
    // A name in the folder of the scene is as far away as that folder is,
    // and so is one from the folder the program runs in.
    let from_here = Path::new(file).is_relative();
    for folder in [Some(base), from_here.then_some(Path::new("."))] {
        let Some(folder) = folder else { continue };
        let whole = std::path::absolute(folder.join(file))
            .map_err(|e| format!("`{file}` cannot be read: {e}"))?;
        if remote(&folder.to_string_lossy()) || remote_root(&whole) {
            return Err(format!(
                "`{file}` would be read from `{}`, which is on the network or a device, and a mesh is only read from a file of this machine: {EXAMPLE}",
                whole.parent().unwrap_or(&whole).display()
            ));
        }
    }
    Ok(extension)
}

/// Whether a path, as it is written, starts on another machine or on a
/// device: `\\server\share`, `//server/share`, `\\?\` and `\\.\`.
fn remote(path: &str) -> bool {
    let mut first = path.chars().take(2);
    let slash = |c: Option<char>| matches!(c, Some('/' | '\\'));
    slash(first.next()) && slash(first.next())
}

/// The same of a whole path, by what the system takes its root to be.
fn remote_root(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    match path.components().next() {
        Some(Component::Prefix(prefix)) => !matches!(prefix.kind(), Prefix::Disk(_)),
        _ => false,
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
