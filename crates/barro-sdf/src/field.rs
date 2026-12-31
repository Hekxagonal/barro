//! A distance field kept as samples on a grid: what a mesh made elsewhere
//! becomes, so that it can be a shape like any other.

use glam::{Vec3, Vec3A};

use crate::Aabb;

/// How far, in cells, the value read between the samples of a [`Field`] can
/// be from the distance there: half the diagonal of a cell.
const SLACK: f32 = 0.87;

/// Signed distances to a surface, sampled on a grid and read between the
/// samples. Built once and shared: a program holds it by reference.
pub struct Field {
    dims: [u32; 3],
    /// Where the sample `(0, 0, 0)` is.
    origin: Vec3,
    cell: f32,
    /// The sample `(x, y, z)` is at `x + dims[0] * (y + dims[1] * z)`.
    values: Vec<f32>,
    /// No point of the faces of the grid is nearer the surface than this.
    margin: f32,
    /// The box of what is inside the surface.
    solid: Aabb,
    /// The point of the inside that is farthest to the left, to the right,
    /// down, up, back and front.
    extremes: [Vec3; 6],
    /// The least and the greatest of the samples.
    range: (f32, f32),
    /// Tells two fields apart without comparing their samples.
    id: u64,
    /// How far from the surface the samples are a true distance, when
    /// whoever sampled it says so: see [`Field::cut`].
    reach: Option<f32>,
}

impl std::fmt::Debug for Field {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Field")
            .field("dims", &self.dims)
            .field("origin", &self.origin)
            .field("cell", &self.cell)
            .field("id", &self.id)
            .finish()
    }
}

impl PartialEq for Field {
    fn eq(&self, other: &Field) -> bool {
        self.id == other.id && self.dims == other.dims
    }
}

impl Field {
    /// A field from its samples: `dims[0] * dims[1] * dims[2]` distances,
    /// the one of `(x, y, z)` at `x + dims[0] * (y + dims[1] * z)`, taken
    /// `cell` apart from `origin` on. The surface is inside the grid, away
    /// from its faces; where it is not, it ends flat on the face it crosses:
    /// see [`Field::cut`]. Panics when the samples are not as many as
    /// `dims` says, or when a side has fewer than two.
    pub fn new(origin: Vec3, cell: f32, dims: [u32; 3], values: Vec<f32>) -> Field {
        let [nx, ny, nz] = dims.map(|n| n as usize);
        assert!(
            nx >= 2 && ny >= 2 && nz >= 2,
            "a field has two samples a side"
        );
        assert_eq!(values.len(), nx * ny * nz, "samples of a field");
        let at = |x: usize, y: usize, z: usize| values[x + nx * (y + ny * z)];
        let point =
            |x: usize, y: usize, z: usize| origin + Vec3::new(x as f32, y as f32, z as f32) * cell;

        let mut border = f32::MAX;
        let mut low = Vec3::splat(f32::MAX);
        let mut high = Vec3::splat(f32::MIN);
        let mut extremes = [Vec3::ZERO; 6];
        let mut reach = [f32::MIN; 6];
        let middle =
            origin + Vec3::new(nx as f32 - 1.0, ny as f32 - 1.0, nz as f32 - 1.0) * (0.5 * cell);
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    let d = at(x, y, z);
                    if x == 0 || y == 0 || z == 0 || x == nx - 1 || y == ny - 1 || z == nz - 1 {
                        border = border.min(d);
                    }
                    if d >= 0.0 {
                        continue;
                    }
                    let p = point(x, y, z);
                    // The surface is `-d` beyond an inside sample, at most.
                    let out = (-d).min(cell);
                    low = low.min(p - Vec3::splat(out));
                    high = high.max(p + Vec3::splat(out));
                    for (i, way) in WAYS.iter().enumerate() {
                        // The farthest that way; of those, the nearest the
                        // middle of the grid.
                        let across = (p - middle) - *way * (p - middle).dot(*way);
                        let far = p.dot(*way) + out - 1e-3 * across.length();
                        if far > reach[i] {
                            reach[i] = far;
                            extremes[i] = p + *way * out;
                        }
                    }
                }
            }
        }
        if low.cmpgt(high).any() {
            // Nothing is inside: a surface thinner than a cell. The grid
            // itself is all that is known of where it is.
            (low, high) = (origin, point(nx - 1, ny - 1, nz - 1));
            let half = (high - low) * 0.5;
            extremes = WAYS.map(|way| middle + way * half);
        }

        let mut id = 0xcbf2_9ce4_8422_2325u64;
        let mut feed = |bits: u32| {
            id = (id ^ bits as u64).wrapping_mul(0x0000_0100_0000_01b3);
        };
        dims.iter().for_each(|n| feed(*n));
        origin.to_array().iter().for_each(|v| feed(v.to_bits()));
        feed(cell.to_bits());
        values.iter().for_each(|v| feed(v.to_bits()));

        let range = values
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        Field {
            dims,
            origin,
            cell,
            range,
            // Between the samples of a face the surface can be nearer.
            margin: (border - 0.71 * cell).max(0.0),
            solid: Aabb::new(low, high),
            extremes,
            id,
            values,
            reach: None,
        }
    }

    /// A field of a piece of a surface that goes on beyond the grid: the
    /// samples are distances to all of it, true up to `reach` from it, and
    /// the faces it crosses have no room around them. Outside the grid the
    /// piece ends flat on those faces, which is not where the surface is.
    pub fn cut(mut self, reach: f32) -> Field {
        self.reach = Some(reach.max(0.0));
        self
    }

    /// How far from the surface a value read inside the grid is a true
    /// distance.
    pub fn reach(&self) -> f32 {
        self.reach.unwrap_or(self.margin)
    }

    /// Samples along each side.
    pub fn dims(&self) -> [u32; 3] {
        self.dims
    }

    /// Where the sample `(0, 0, 0)` is.
    pub fn origin(&self) -> Vec3 {
        self.origin
    }

    /// Distance between two samples: nothing smaller than this is kept.
    pub fn cell(&self) -> f32 {
        self.cell
    }

    pub fn values(&self) -> &[f32] {
        &self.values
    }

    /// How far from the surface the field is still a true distance: the
    /// room the grid leaves around it. Farther out, and deeper in than
    /// whoever sampled it looked, the value is a lower bound of the distance.
    pub fn margin(&self) -> f32 {
        self.margin
    }

    /// How far a value read between the samples can be from the distance.
    pub fn slack(&self) -> f32 {
        SLACK * self.cell
    }

    /// The samples in 16 bits each, two to a word, the first in the low
    /// half: a sample `v` is kept as `(v - least) / step`, rounded, where
    /// `(least, step)` is what [`Field::packing`] gives. Padded with zeros
    /// to `block` samples.
    pub fn packed(&self, block: usize) -> Vec<u32> {
        let (least, step) = self.packing();
        let pack = |v: f32| (((v - least) / step).round() as u32).min(0xffff);
        let mut words = vec![0u32; self.values.len().div_ceil(block) * block / 2];
        for (word, pair) in words.iter_mut().zip(self.values.chunks(2)) {
            *word = pack(pair[0]) | pair.get(1).map_or(0, |v| pack(*v) << 16);
        }
        words
    }

    /// The least sample and the step between two values that 16 bits tell
    /// apart: see [`Field::packed`].
    pub fn packing(&self) -> (f32, f32) {
        let (least, most) = self.range;
        (least, ((most - least) / 65535.0).max(f32::MIN_POSITIVE))
    }

    /// The box of what is inside the surface.
    pub fn solid(&self) -> Aabb {
        self.solid
    }

    /// The point of the surface farthest to the left, to the right, down,
    /// up, back and front.
    pub fn extremes(&self) -> [Vec3; 6] {
        self.extremes
    }

    /// A number that is the same for the same samples.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Signed distance at `p`: read between the eight samples around it.
    /// Outside the grid it is a lower bound of the distance, and joins what
    /// is read on the faces without a step.
    #[inline]
    pub fn eval(&self, p: Vec3A) -> f32 {
        let last = Vec3A::new(
            (self.dims[0] - 1) as f32,
            (self.dims[1] - 1) as f32,
            (self.dims[2] - 1) as f32,
        );
        let q = (p - Vec3A::from(self.origin)) / self.cell;
        let c = q.clamp(Vec3A::ZERO, last);
        let low = c.floor().min(last - Vec3A::ONE);
        let f = c - low;
        let (nx, ny) = (self.dims[0] as usize, self.dims[1] as usize);
        let i = low.x as usize + nx * (low.y as usize + ny * low.z as usize);
        let v = &self.values;
        let along = |i: usize| v[i] + (v[i + 1] - v[i]) * f.x;
        let across = |i: usize| {
            let (a, b) = (along(i), along(i + nx));
            a + (b - a) * f.y
        };
        let (a, b) = (across(i), across(i + nx * ny));
        let inside = a + (b - a) * f.z;
        let outside = ((q - c) * self.cell).length();
        if outside > 0.0 {
            (outside + self.margin).max(inside - outside)
        } else {
            inside
        }
    }
}

/// Left, right, down, up, back and front.
const WAYS: [Vec3; 6] = [
    Vec3::NEG_X,
    Vec3::X,
    Vec3::NEG_Y,
    Vec3::Y,
    Vec3::NEG_Z,
    Vec3::Z,
];
