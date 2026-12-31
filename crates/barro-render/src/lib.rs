//! CPU renderer: sphere traces the SDF directly, no mesh and no GPU.
//!
//! All views are orthographic; the views of one grid share the same scale, so
//! proportions can be compared between them.

use barro_sdf::{Aabb, PartId, Program, Vec3A, REFERENCE};
use image::{Rgb, RgbImage};
use rayon::prelude::*;

pub mod outline;
pub use outline::render_turnaround;

/// Where the camera stands. The model's front is +Z and up is +Y.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// From +Z: X to the right, Y up.
    Front,
    /// From +X: the front of the model points to the left of the image.
    Side,
    /// From the front, a bit to the right and above.
    ThreeQuarter,
    /// From +Y: X to the right, the front of the model at the bottom.
    Top,
    /// From -Z: the mirror image of the front. Not part of the grid.
    Back,
    /// From -X: the mirror image of the side, the front of the model points
    /// to the right of the image. Not part of the grid.
    Left,
}

impl View {
    /// The four views of the standard grid, in reading order.
    pub const GRID: [View; 4] = [View::Front, View::Side, View::ThreeQuarter, View::Top];

    /// (direction the camera looks at, up of the image).
    fn basis(self) -> (Vec3A, Vec3A) {
        match self {
            View::Front => (Vec3A::NEG_Z, Vec3A::Y),
            View::Side => (Vec3A::NEG_X, Vec3A::Y),
            View::Top => (Vec3A::NEG_Y, Vec3A::NEG_Z),
            View::Back => (Vec3A::Z, Vec3A::Y),
            View::Left => (Vec3A::X, Vec3A::Y),
            View::ThreeQuarter => {
                let dir = -Vec3A::new(0.62, 0.45, 1.0).normalize();
                let right = dir.cross(Vec3A::Y).normalize();
                (dir, right.cross(dir))
            }
        }
    }
}

/// What the image shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Lit clay: the default, to judge the form.
    #[default]
    Clay,
    /// The model in black on white: to judge proportions and outline.
    Silhouette,
    /// Each named part in its own colour, see [`part_color`].
    Parts,
    /// How the surface bends: bumps and ridges in red, creases and dents in
    /// blue, flat and gently curved areas in grey.
    Curvature,
}

impl Mode {
    pub fn from_name(name: &str) -> Option<Mode> {
        match name.to_ascii_lowercase().as_str() {
            "clay" => Some(Mode::Clay),
            "silhouette" => Some(Mode::Silhouette),
            "parts" => Some(Mode::Parts),
            "curvature" => Some(Mode::Curvature),
            _ => None,
        }
    }
}

/// Twelve muted colours that stay apart from each other on a lit surface.
const PALETTE: [([u8; 3], &str); 12] = [
    ([0xd9, 0x8a, 0x5f], "orange"),
    ([0x5f, 0x9e, 0xd9], "blue"),
    ([0x8f, 0xbf, 0x6a], "green"),
    ([0xc9, 0x7f, 0xc4], "purple"),
    ([0xe0, 0xbd, 0x55], "yellow"),
    ([0x58, 0xbd, 0xb0], "teal"),
    ([0xd9, 0x6f, 0x7d], "red"),
    ([0x8d, 0x8f, 0xe0], "violet"),
    ([0xb8, 0xa0, 0x7a], "tan"),
    ([0x6f, 0xc4, 0x8c], "mint"),
    ([0xe3, 0x9b, 0xa8], "pink"),
    ([0x9a, 0xb3, 0xc9], "grey blue"),
];

/// A mesh that was read is not clay: it is drawn in this grey in every mode.
const REFERENCE_GREY: [u8; 3] = [0x8e, 0x94, 0x9c];

/// Colour of a named part, the same in the renders and in the live viewer.
pub fn part_color(part: PartId) -> [u8; 3] {
    if part == REFERENCE {
        return REFERENCE_GREY;
    }
    PALETTE[part as usize % PALETTE.len()].0
}

/// Plain name of [`part_color`], for a legend in text.
pub fn part_color_name(part: PartId) -> &'static str {
    if part == REFERENCE {
        return "grey";
    }
    PALETTE[part as usize % PALETTE.len()].1
}

/// Linear colour of every part in clay: the clay, and the grey of a mesh
/// that was read.
fn clay_table() -> &'static [Vec3A] {
    static TABLE: std::sync::OnceLock<Vec<Vec3A>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = vec![Vec3A::from(CLAY); PartId::MAX as usize + 1];
        table[REFERENCE as usize] = part_table()[REFERENCE as usize];
        table
    })
}

/// Linear colour of every possible part, for [`Program::mix`].
fn part_table() -> &'static [Vec3A] {
    static TABLE: std::sync::OnceLock<Vec<Vec3A>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        (0..=PartId::MAX)
            .map(|part| Vec3A::from(part_color(part).map(|c| (c as f32 / 255.0).powf(2.2))))
            .collect()
    })
}

#[derive(Clone, Copy, Debug)]
pub struct RenderOptions {
    /// Side of each view, in pixels.
    pub size: u32,
    /// Samples per pixel along each axis (2 means 4 rays per pixel).
    pub supersample: u32,
    pub mode: Mode,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            size: 512,
            supersample: 2,
            mode: Mode::Clay,
        }
    }
}

const BACKGROUND: [f32; 3] = [0.93, 0.93, 0.92];
const CLAY: [f32; 3] = [0.72, 0.58, 0.49];
const MAX_STEPS: u32 = 256;
/// Side, in pixels, of the blocks that share one wide ray.
const TILE: usize = 8;

/// Half side of the square that frames the model in `view`, with a margin.
fn fit(program: &Program, view: View) -> f32 {
    let bounds = program.bounds();
    let half = Vec3A::from(bounds.size()) * 0.5;
    let (dir, up) = view.basis();
    let right = dir.cross(up);
    // Extent of a box along an axis: the sum of its half sides projected on it.
    let along = |axis: Vec3A| (axis.abs() * half).element_sum();
    along(right).max(along(up)).max(1e-6) * 1.08
}

/// A place of the model to look at closely: the centre of the views and half
/// their side.
#[derive(Clone, Copy, Debug)]
struct Frame {
    center: Vec3A,
    half: f32,
}

/// Renders one view of the model, framed to fill the image.
pub fn render_view(program: &Program, view: View, options: RenderOptions) -> RgbImage {
    let half = if program.is_empty() {
        1.0
    } else {
        fit(program, view)
    };
    render(program, view, options, half, None)
}

fn render(
    program: &Program,
    view: View,
    options: RenderOptions,
    half: f32,
    close: Option<Frame>,
) -> RgbImage {
    let size = options.size.max(1);
    let ss = options.supersample.clamp(1, 4);
    let mut image = RgbImage::new(size, size);
    if program.is_empty() {
        image.pixels_mut().for_each(|p| *p = to_rgb(BACKGROUND));
        return image;
    }

    let bounds = program.bounds();
    let middle = Vec3A::from(bounds.center());
    let radius = bounds.radius().max(1e-6);
    let (center, half) = close.map_or((middle, half), |frame| (frame.center, frame.half));
    // Far enough to be outside the model, wherever the views are centred.
    let back = radius * 2.0 + center.distance(middle);
    let (dir, up) = view.basis();
    let right = dir.cross(up);
    let pixel = 2.0 * half / size as f32;
    let camera = Camera {
        origin: center - dir * back,
        dir,
        far: back + radius * 2.0 + center.distance(middle),
        hit_eps: pixel / ss as f32 * 0.25,
        normal_eps: pixel * 0.5,
        radius,
        mode: options.mode,
    };

    // One wide ray per block of pixels first: it says where the rays of the
    // block can start, or that none of them hits anything.
    let tiles = (size as usize).div_ceil(TILE);
    let reach = pixel * TILE as f32 * std::f32::consts::FRAC_1_SQRT_2;
    let starts: Vec<f32> = (0..tiles * tiles)
        .into_par_iter()
        .map(|i| {
            let (tx, ty) = (i % tiles, i / tiles);
            let u = (tx as f32 + 0.5) * TILE as f32 * pixel - half;
            let v = half - (ty as f32 + 0.5) * TILE as f32 * pixel;
            camera.clear(program, camera.origin + right * u + up * v, reach)
        })
        .collect();

    let row_len = size as usize * 3;
    image
        .as_mut()
        .par_chunks_mut(row_len)
        .enumerate()
        .for_each(|(y, row)| {
            for x in 0..size as usize {
                let start = starts[x / TILE + tiles * (y / TILE)];
                if start.is_infinite() {
                    let empty = if camera.mode == Mode::Silhouette {
                        [1.0; 3]
                    } else {
                        BACKGROUND
                    };
                    row[x * 3..x * 3 + 3].copy_from_slice(&to_rgb(empty).0);
                    continue;
                }
                let mut acc = [0.0f32; 3];
                for sy in 0..ss {
                    for sx in 0..ss {
                        let fx = x as f32 + (sx as f32 + 0.5) / ss as f32;
                        let fy = y as f32 + (sy as f32 + 0.5) / ss as f32;
                        let u = fx * pixel - half;
                        let v = half - fy * pixel;
                        let origin = camera.origin + right * u + up * v;
                        let c = camera.shade(program, origin, start, up, right);
                        for i in 0..3 {
                            acc[i] += c[i];
                        }
                    }
                }
                let n = (ss * ss) as f32;
                let rgb = to_rgb([acc[0] / n, acc[1] / n, acc[2] / n]);
                row[x * 3..x * 3 + 3].copy_from_slice(&rgb.0);
            }
        });
    image
}

/// Renders the standard 2x2 grid: front, side, three-quarter and top. The four
/// views share one scale, so sizes can be compared between them.
pub fn render_grid(program: &Program, options: RenderOptions) -> RgbImage {
    const GAP: u32 = 2;
    let size = options.size.max(1);
    let mut grid = RgbImage::from_pixel(size * 2 + GAP, size * 2 + GAP, Rgb([255, 255, 255]));
    let half = if program.is_empty() {
        1.0
    } else {
        View::GRID
            .into_iter()
            .map(|view| fit(program, view))
            .fold(0.0, f32::max)
    };
    for (i, view) in View::GRID.into_iter().enumerate() {
        let tile = render(program, view, options, half, None);
        let (ox, oy) = ((i as u32 % 2) * (size + GAP), (i as u32 / 2) * (size + GAP));
        image::imageops::replace(&mut grid, &tile, ox as i64, oy as i64);
    }
    grid
}

/// The standard grid, drawn close around one place of the model: the four
/// views are centred on `place` and show it with some of what is around it.
/// Also says how many times closer than [`render_grid`] that is.
pub fn render_grid_close(
    program: &Program,
    options: RenderOptions,
    place: &Aabb,
) -> (RgbImage, f32) {
    const GAP: u32 = 2;
    let size = options.size.max(1);
    let mut grid = RgbImage::from_pixel(size * 2 + GAP, size * 2 + GAP, Rgb([255, 255, 255]));
    let whole = View::GRID
        .into_iter()
        .map(|view| fit(program, view))
        .fold(1e-6, f32::max);
    let frame = Frame {
        center: place.center().into(),
        // Never closer than a fortieth of the model, never wider than all of it.
        half: (place.radius() * 2.0).clamp(whole / 40.0, whole),
    };
    for (i, view) in View::GRID.into_iter().enumerate() {
        let tile = render(program, view, options, whole, Some(frame));
        let (ox, oy) = ((i as u32 % 2) * (size + GAP), (i as u32 / 2) * (size + GAP));
        image::imageops::replace(&mut grid, &tile, ox as i64, oy as i64);
    }
    (grid, whole / frame.half)
}

/// Two versions of a model in one image, at the same scale: `before` in the
/// top row and `after` in the bottom row, each from the front and in
/// three-quarter view.
pub fn render_compare(before: &Program, after: &Program, options: RenderOptions) -> RgbImage {
    const GAP: u32 = 2;
    const VIEWS: [View; 2] = [View::Front, View::ThreeQuarter];
    let size = options.size.max(1);
    let mut grid = RgbImage::from_pixel(size * 2 + GAP, size * 2 + GAP, Rgb([255, 255, 255]));
    let half = [before, after]
        .into_iter()
        .filter(|program| !program.is_empty())
        .flat_map(|program| VIEWS.map(|view| fit(program, view)))
        .fold(0.0, f32::max);
    let half = if half > 0.0 { half } else { 1.0 };
    for (row, program) in [before, after].into_iter().enumerate() {
        for (column, view) in VIEWS.into_iter().enumerate() {
            let tile = render(program, view, options, half, None);
            let (ox, oy) = (column as u32 * (size + GAP), row as u32 * (size + GAP));
            image::imageops::replace(&mut grid, &tile, ox as i64, oy as i64);
        }
    }
    grid
}

/// Encodes an image as a PNG file.
pub fn png(image: &RgbImage) -> Vec<u8> {
    let mut png = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .expect("writing a PNG to memory does not fail");
    png
}

/// How open the space around a point of the surface is, from 0 to 1: the soft
/// shadow where two parts meet. It looks to every side and not only along the
/// normal, which would draw a light ring in the middle of every fillet.
fn openness(program: &Program, p: Vec3A, n: Vec3A, radius: f32) -> f32 {
    let mut closed = 0.0;
    for axis in [Vec3A::X, Vec3A::Y, Vec3A::Z] {
        for lean in [axis * 0.9, axis * -0.9] {
            let dir = (n + lean).normalize();
            // The distance a flat surface would leave, for each unit of reach.
            let rise = dir.dot(n);
            for step in 1..=3 {
                let reach = radius * 0.09 * step as f32;
                let flat = reach * rise;
                let room = program.eval_near(p + dir * reach, flat) / flat;
                closed += rise * (0.5 - 0.5 * room.clamp(-1.0, 1.0)) / step as f32;
            }
        }
    }
    (1.0 - closed * 0.16).clamp(0.0, 1.0)
}

/// How much the surface bends at `p`, from -1 (a sharp crease) to 1 (a sharp
/// ridge). The Laplacian of a distance field is twice the mean curvature of
/// the surface; measured in model radii, so the result does not depend on the
/// units of the script.
fn bend(program: &Program, p: Vec3A, h: f32, radius: f32) -> f32 {
    let mut sum = -6.0 * program.eval(p);
    for axis in [Vec3A::X, Vec3A::Y, Vec3A::Z] {
        sum += program.eval(p + axis * h) + program.eval(p - axis * h);
    }
    (sum / (h * h) * 0.5 * radius / 14.0).tanh()
}

/// Red for ridges, blue for creases, grey for what is flat. Linear light.
fn bend_color(bend: f32) -> Vec3A {
    let flat = Vec3A::splat(0.62);
    if bend >= 0.0 {
        flat.lerp(Vec3A::new(0.85, 0.12, 0.08), bend)
    } else {
        flat.lerp(Vec3A::new(0.08, 0.22, 0.85), -bend)
    }
}

/// Colour of the curvature view at a point of the surface, as sRGB bytes:
/// the same colours `Mode::Curvature` paints, without the light.
pub fn curvature_color(program: &Program, p: Vec3A) -> [u8; 3] {
    let radius = (program.bounds().size().length() * 0.5).max(1e-6);
    to_rgb(bend_color(bend(program, p, radius * 0.012, radius)).to_array()).0
}

struct Camera {
    origin: Vec3A,
    dir: Vec3A,
    far: f32,
    hit_eps: f32,
    normal_eps: f32,
    /// Radius of the model: the unit of curvature.
    radius: f32,
    mode: Mode,
}

impl Camera {
    fn shade(
        &self,
        program: &Program,
        origin: Vec3A,
        start: f32,
        up: Vec3A,
        right: Vec3A,
    ) -> [f32; 3] {
        let hit = self.trace(program, origin, start);
        if self.mode == Mode::Silhouette {
            return if hit.is_some() { [0.0; 3] } else { [1.0; 3] };
        }
        let Some(p) = hit else {
            return BACKGROUND;
        };
        let n = program.normal(p, self.normal_eps);

        // Neutral studio light fixed to the camera: key from the upper left,
        // a soft fill from the opposite side and a sky/ground ambient.
        let key = (up * 0.75 - right * 0.45 - self.dir * 0.8).normalize();
        let fill = (right * 0.8 - up * 0.2 - self.dir * 0.5).normalize();
        let diffuse = n.dot(key).max(0.0) * 0.62 + n.dot(fill).max(0.0) * 0.16;
        let ambient = 0.24 + 0.10 * n.dot(up);

        let light = (ambient + diffuse) * openness(program, p, n, self.radius);
        match self.mode {
            Mode::Parts => (program.mix(p, part_table()) * (light * 1.25)).to_array(),
            Mode::Curvature => {
                let color = bend_color(bend(program, p, self.normal_eps * 2.0, self.radius));
                (color * (0.55 + 0.45 * light)).to_array()
            }
            Mode::Clay | Mode::Silhouette if program.has_field() => {
                (program.mix(p, clay_table()) * (light * 1.12)).to_array()
            }
            Mode::Clay | Mode::Silhouette => CLAY.map(|c| c * light * 1.12),
        }
    }

    /// How far every ray within `reach` of the one from `origin` can go
    /// before it may touch the surface; infinite when none of them can.
    ///
    /// A sample `d` away from the surface clears a ball of that radius, and
    /// the rays around cross that ball for `sqrt(d^2 - reach^2)` on each side
    /// of the sample.
    fn clear(&self, program: &Program, origin: Vec3A, reach: f32) -> f32 {
        let scale = program.step_scale();
        // Brushes and relief can bring the surface closer than the field
        // away from them says.
        let hidden = 2.0 * program.moved();
        let band = 2.0 * reach / scale + hidden;
        let mut t = 0.0;
        for _ in 0..MAX_STEPS {
            let d = (program.eval_near(origin + self.dir * t, band) - hidden) * scale;
            if d <= reach {
                return t;
            }
            t += (d * d - reach * reach).sqrt();
            if t > self.far {
                return f32::INFINITY;
            }
        }
        t
    }

    /// Sphere tracing along the camera direction, from `start` on. Returns
    /// the hit point.
    fn trace(&self, program: &Program, origin: Vec3A, start: f32) -> Option<Vec3A> {
        let scale = program.step_scale();
        let band = self.hit_eps * 4.0;
        let (mut before, mut t) = (start, start);
        for _ in 0..MAX_STEPS {
            let p = origin + self.dir * t;
            let d = program.eval_near(p, band);
            if d < 0.0 && t > before {
                // A brush or the relief raised the surface inside the step:
                // it is between the last point outside and this one.
                let (mut out, mut inside) = (before, t);
                for _ in 0..12 {
                    let middle = 0.5 * (out + inside);
                    if program.eval_near(origin + self.dir * middle, band) < 0.0 {
                        inside = middle;
                    } else {
                        out = middle;
                    }
                }
                return Some(origin + self.dir * out);
            }
            if d < self.hit_eps {
                return Some(p);
            }
            before = t;
            t += d * scale;
            if t > self.far {
                return None;
            }
        }
        // Out of steps: a ray that grazes the surface, or that ends in a
        // narrow groove, where every step is short. It has all but arrived.
        Some(origin + self.dir * t)
    }
}

fn to_rgb(c: [f32; 3]) -> Rgb<u8> {
    // Linear to sRGB, approximated by a 2.2 gamma.
    Rgb(c.map(|v| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0 + 0.5) as u8))
}

/// The standard grid, encoded as a PNG file.
pub fn render_grid_png(program: &Program, options: RenderOptions) -> Vec<u8> {
    png(&render_grid(program, options))
}
