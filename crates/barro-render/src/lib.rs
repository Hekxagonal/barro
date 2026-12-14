//! CPU renderer: sphere traces the SDF directly, no mesh and no GPU.
//!
//! All views are orthographic; the views of one grid share the same scale, so
//! proportions can be compared between them.

use barro_sdf::{Program, Vec3A};
use image::{Rgb, RgbImage};
use rayon::prelude::*;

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
            View::ThreeQuarter => {
                let dir = -Vec3A::new(0.62, 0.45, 1.0).normalize();
                let right = dir.cross(Vec3A::Y).normalize();
                (dir, right.cross(dir))
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RenderOptions {
    /// Side of each view, in pixels.
    pub size: u32,
    /// Samples per pixel along each axis (2 means 4 rays per pixel).
    pub supersample: u32,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            size: 512,
            supersample: 2,
        }
    }
}

const BACKGROUND: [f32; 3] = [0.93, 0.93, 0.92];
const CLAY: [f32; 3] = [0.72, 0.58, 0.49];
const MAX_STEPS: u32 = 256;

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

/// Renders one view of the model, framed to fill the image.
pub fn render_view(program: &Program, view: View, options: RenderOptions) -> RgbImage {
    let half = if program.is_empty() {
        1.0
    } else {
        fit(program, view)
    };
    render(program, view, options, half)
}

fn render(program: &Program, view: View, options: RenderOptions, half: f32) -> RgbImage {
    let size = options.size.max(1);
    let ss = options.supersample.clamp(1, 4);
    let mut image = RgbImage::new(size, size);
    if program.is_empty() {
        image.pixels_mut().for_each(|p| *p = to_rgb(BACKGROUND));
        return image;
    }

    let bounds = program.bounds();
    let center = Vec3A::from(bounds.center());
    let radius = bounds.radius().max(1e-6);
    let (dir, up) = view.basis();
    let right = dir.cross(up);
    let pixel = 2.0 * half / size as f32;
    let camera = Camera {
        origin: center - dir * (radius * 2.0),
        dir,
        far: radius * 4.0,
        hit_eps: pixel / ss as f32 * 0.25,
        normal_eps: pixel * 0.5,
        ao_step: radius * 0.06,
    };

    let row_len = size as usize * 3;
    image
        .as_mut()
        .par_chunks_mut(row_len)
        .enumerate()
        .for_each(|(y, row)| {
            for x in 0..size as usize {
                let mut acc = [0.0f32; 3];
                for sy in 0..ss {
                    for sx in 0..ss {
                        let fx = x as f32 + (sx as f32 + 0.5) / ss as f32;
                        let fy = y as f32 + (sy as f32 + 0.5) / ss as f32;
                        let u = fx * pixel - half;
                        let v = half - fy * pixel;
                        let c =
                            camera.shade(program, camera.origin + right * u + up * v, up, right);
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
        let tile = render(program, view, options, half);
        let (ox, oy) = ((i as u32 % 2) * (size + GAP), (i as u32 / 2) * (size + GAP));
        image::imageops::replace(&mut grid, &tile, ox as i64, oy as i64);
    }
    grid
}

struct Camera {
    origin: Vec3A,
    dir: Vec3A,
    far: f32,
    hit_eps: f32,
    normal_eps: f32,
    ao_step: f32,
}

impl Camera {
    fn shade(&self, program: &Program, origin: Vec3A, up: Vec3A, right: Vec3A) -> [f32; 3] {
        let Some(p) = self.trace(program, origin) else {
            return BACKGROUND;
        };
        let n = program.normal(p, self.normal_eps);

        // Neutral studio light fixed to the camera: key from the upper left,
        // a soft fill from the opposite side and a sky/ground ambient.
        let key = (up * 0.75 - right * 0.45 - self.dir * 0.8).normalize();
        let fill = (right * 0.8 - up * 0.2 - self.dir * 0.5).normalize();
        let diffuse = n.dot(key).max(0.0) * 0.62 + n.dot(fill).max(0.0) * 0.16;
        let ambient = 0.24 + 0.10 * n.dot(up);

        // Ambient occlusion: how much less room there is along the normal than
        // free space would have.
        let mut occlusion = 0.0;
        let mut weight = 1.0;
        for i in 1..=5 {
            let h = self.ao_step * i as f32;
            occlusion += (h - program.eval(p + n * h)).max(0.0) / h * weight;
            weight *= 0.6;
        }
        let ao = (1.0 - occlusion * 0.45).clamp(0.0, 1.0);

        let light = (ambient + diffuse) * ao;
        CLAY.map(|c| c * light * 1.12)
    }

    /// Sphere tracing along the camera direction. Returns the hit point.
    fn trace(&self, program: &Program, origin: Vec3A) -> Option<Vec3A> {
        let scale = program.step_scale();
        let mut t = 0.0;
        for _ in 0..MAX_STEPS {
            let p = origin + self.dir * t;
            let d = program.eval_near(p, self.hit_eps * 4.0);
            if d < self.hit_eps {
                return Some(p);
            }
            t += d * scale;
            if t > self.far {
                return None;
            }
        }
        None
    }
}

fn to_rgb(c: [f32; 3]) -> Rgb<u8> {
    // Linear to sRGB, approximated by a 2.2 gamma.
    Rgb(c.map(|v| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0 + 0.5) as u8))
}

/// The standard grid, encoded as a PNG file.
pub fn render_grid_png(program: &Program, options: RenderOptions) -> Vec<u8> {
    let mut png = Vec::new();
    render_grid(program, options)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .expect("writing a PNG to memory does not fail");
    png
}
