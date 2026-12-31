//! How the language gets a mesh made elsewhere: whoever runs the engine
//! reads the file and hands over its distance field. The language, like the
//! engine, never touches the disk.

use std::sync::Arc;

use barro_sdf::{Field, Vec3};

/// Fewest and most cells along the longest side of a mesh: its `detail`.
pub const DETAIL: (u32, u32) = (32, 256);

/// Cells along the longest side of a mesh that does not say its `detail`.
pub const DEFAULT_DETAIL: u32 = 128;

/// Most meshes one scene reads.
pub const MOST_MESHES: usize = 4;

/// How a `mesh(...)` asks for its file to be put in the scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placing {
    /// How tall it is made; `None` makes its longest side 2.
    pub height: Option<f32>,
    /// The direction that is up in the file, of length one; `None` is the
    /// usual one of its format.
    pub up: Option<Vec3>,
    /// Turned by this much about the way up, in degrees.
    pub turn: f32,
    /// Cells along its longest side.
    pub detail: u32,
}

/// What is worth telling about a mesh that was read.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshInfo {
    /// The part that reads it.
    pub part: String,
    /// The file, as it was found.
    pub file: String,
    pub bytes: u64,
    /// A short number of what is in the file: another file has another.
    pub hash: String,
    pub triangles: usize,
    /// Units of the file for each unit of the scene.
    pub unit: f32,
    /// The direction of the file that was taken as up.
    pub up: Vec3,
    /// Nothing thinner than this is kept, in units of the scene.
    pub cell: f32,
    /// Width, height and depth in the scene.
    pub size: [f32; 3],
    /// Millimetres for each unit of the scene, when the mesh says how tall
    /// the thing it shows really is: its `mm`.
    pub mm_per_unit: Option<f32>,
}

impl MeshInfo {
    /// The direction of the file that was taken as up, in words.
    pub fn up_name(&self) -> String {
        let [x, y, z] = self.up.to_array();
        for (value, axis) in [(x, "X"), (y, "Y"), (z, "Z")] {
            if value.abs() > 0.999 {
                return format!("{}{axis}", if value < 0.0 { "-" } else { "" });
            }
        }
        format!("({x:.2}, {y:.2}, {z:.2})")
    }
}

/// A mesh as the field of its surface, with the middle of its box on the
/// origin.
#[derive(Clone, Debug)]
pub struct LoadedMesh {
    pub field: Arc<Field>,
    pub info: MeshInfo,
    /// What whoever wrote the scene should know: a mesh with holes, a file
    /// that changed.
    pub notes: Vec<String>,
}

impl LoadedMesh {
    /// A mesh that was read, with what is told about it; the part that
    /// reads it is filled in by the language.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        field: Arc<Field>,
        file: String,
        bytes: u64,
        hash: String,
        triangles: usize,
        unit: f32,
        up: Vec3,
        size: [f32; 3],
        notes: Vec<String>,
    ) -> Self {
        LoadedMesh {
            info: MeshInfo {
                part: String::new(),
                file,
                bytes,
                hash,
                triangles,
                unit,
                up,
                cell: field.cell(),
                size,
                mm_per_unit: None,
            },
            field,
            notes,
        }
    }
}

/// Reads meshes for the language. An error says what to fix.
pub trait Meshes: Send + Sync {
    fn load(&self, file: &str, placing: &Placing) -> Result<LoadedMesh, String>;
}
