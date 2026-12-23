//! Outlines: the figures of a reference picture, the outline of the model
//! from the same sides, and how the two differ.
//!
//! A reference is a picture of one object seen from the front, a side or the
//! back, on a plain or transparent background. Nothing here knows the
//! language or who asks: it reads pictures and the SDF program.

use std::fmt;
use std::path::Path;

use barro_sdf::{PartId, Program, Vec3A};
use image::{DynamicImage, Rgb, RgbImage};

use crate::{render, Frame, Mode, RenderOptions, View};

/// Longest side a picture is read at, in pixels.
const WORK: u32 = 2048;
/// How far a pixel is from the background before it is figure: the largest
/// difference among the three channels, of 255.
const THRESHOLD: i32 = 32;
/// Largest file and longest side of a picture that is opened.
const MAX_BYTES: u64 = 20 * 1024 * 1024;
const MAX_SIDE: u32 = 8192;
/// Side of the image the model is drawn in to be compared.
const SHOT: u32 = 512;
/// Height of the model, in pixels, in the coarse search of a placement.
const COARSE: f32 = 128.0;
/// A band is listed when it differs by more than this share of the height.
const WORTH: f32 = 0.04;
/// Most lines of difference for one view.
const LINES: usize = 5;
/// A side view is said to agree more the other way round from this much on.
const SWAPPED: f32 = 0.05;
/// Two opposite views agree poorly under this overlap.
pub const POOR: f32 = 0.90;

/// The four sides a reference can show, in the order they are drawn.
pub const SIDES: [View; 4] = [View::Front, View::Side, View::Back, View::Left];

impl View {
    /// The side named by one of the four words of a reference.
    pub fn from_side(name: &str) -> Option<View> {
        match name.to_ascii_lowercase().as_str() {
            "front" => Some(View::Front),
            "right" => Some(View::Side),
            "back" => Some(View::Back),
            "left" => Some(View::Left),
            _ => None,
        }
    }

    /// The word of a side: `right` is the side view of the grid.
    pub fn side_name(self) -> &'static str {
        match self {
            View::Front => "front",
            View::Side => "right",
            View::Back => "back",
            View::Left => "left",
            View::ThreeQuarter => "three-quarter",
            View::Top => "top",
        }
    }

    /// The side that shows the same outline mirrored.
    pub fn opposite(self) -> Option<View> {
        match self {
            View::Front => Some(View::Back),
            View::Back => Some(View::Front),
            View::Side => Some(View::Left),
            View::Left => Some(View::Side),
            View::ThreeQuarter | View::Top => None,
        }
    }

    /// True for the two views from a side, where sizes are depths.
    fn is_profile(self) -> bool {
        matches!(self, View::Side | View::Left)
    }

    fn measure(self) -> &'static str {
        if self.is_profile() {
            "deep"
        } else {
            "wide"
        }
    }
}

/// A grid of figure and background.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mask {
    width: usize,
    height: usize,
    bits: Vec<bool>,
}

impl Mask {
    pub fn new(width: usize, height: usize) -> Mask {
        Mask {
            width,
            height,
            bits: vec![false; width * height],
        }
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// Figure at a pixel; background outside the grid.
    pub fn get(&self, x: i64, y: i64) -> bool {
        x >= 0
            && y >= 0
            && (x as usize) < self.width
            && (y as usize) < self.height
            && self.bits[y as usize * self.width + x as usize]
    }

    pub fn set(&mut self, x: usize, y: usize, figure: bool) {
        self.bits[y * self.width + x] = figure;
    }

    fn row(&self, y: usize) -> &[bool] {
        &self.bits[y * self.width..(y + 1) * self.width]
    }

    /// Pixels of figure.
    pub fn area(&self) -> usize {
        self.bits.iter().filter(|&&b| b).count()
    }

    /// The smallest box around the figure: `(left, top, right, bottom)`, the
    /// last two one past the end. `None` when the mask is all background.
    pub fn bounds(&self) -> Option<(usize, usize, usize, usize)> {
        let mut found: Option<(usize, usize, usize, usize)> = None;
        for y in 0..self.height {
            let row = self.row(y);
            let Some(first) = row.iter().position(|&b| b) else {
                continue;
            };
            let last = row.iter().rposition(|&b| b).unwrap_or(first);
            found = Some(match found {
                None => (first, y, last + 1, y + 1),
                Some((l, t, r, _)) => (l.min(first), t, r.max(last + 1), y + 1),
            });
        }
        found
    }

    /// The part of the mask inside a box.
    pub fn crop(&self, left: usize, top: usize, right: usize, bottom: usize) -> Mask {
        let mut out = Mask::new(right - left, bottom - top);
        for y in top..bottom {
            let from = y * self.width;
            out.bits[(y - top) * out.width..(y - top + 1) * out.width]
                .copy_from_slice(&self.bits[from + left..from + right]);
        }
        out
    }

    /// The mask cut to the box of its figure; itself when it is empty.
    pub fn trimmed(&self) -> Mask {
        match self.bounds() {
            Some((l, t, r, b)) => self.crop(l, t, r, b),
            None => self.clone(),
        }
    }

    /// Left and right swapped.
    pub fn mirrored(&self) -> Mask {
        let mut out = self.clone();
        for y in 0..self.height {
            out.bits[y * self.width..(y + 1) * self.width].reverse();
        }
        out
    }

    /// The mask at another size, taking the nearest pixel.
    pub fn scaled(&self, width: usize, height: usize) -> Mask {
        let mut out = Mask::new(width, height);
        if self.width == 0 || self.height == 0 {
            return out;
        }
        for y in 0..height {
            let sy = ((y as f32 + 0.5) * self.height as f32 / height as f32) as usize;
            for x in 0..width {
                let sx = ((x as f32 + 0.5) * self.width as f32 / width as f32) as usize;
                out.bits[y * width + x] =
                    self.bits[sy.min(self.height - 1) * self.width + sx.min(self.width - 1)];
            }
        }
        out
    }

    /// The outline of the model from one side, framed as [`crate::render_view`]
    /// frames it: one sample a pixel, figure where a ray hits.
    pub fn from_program(program: &Program, view: View) -> Mask {
        if program.is_empty() {
            return Mask::new(SHOT as usize, SHOT as usize);
        }
        let frame = Frame {
            center: program.bounds().center().into(),
            half: crate::fit(program, view),
        };
        shoot(program, view, frame)
    }

    /// First and one past the last pixel of figure in a row, and the runs of
    /// figure in it that are at least `least` wide.
    fn runs(&self, y: usize, least: usize) -> Vec<(usize, usize)> {
        let row = self.row(y);
        let mut runs = Vec::new();
        let mut x = 0;
        while x < row.len() {
            if row[x] {
                let start = x;
                while x < row.len() && row[x] {
                    x += 1;
                }
                if x - start >= least.max(1) {
                    runs.push((start, x));
                }
            } else {
                x += 1;
            }
        }
        runs
    }

    /// From the first to the last pixel of figure in a row.
    fn extent(&self, y: usize) -> Option<(usize, usize)> {
        let row = self.row(y);
        let first = row.iter().position(|&b| b)?;
        Some((first, row.iter().rposition(|&b| b)? + 1))
    }

    /// Black on white.
    pub fn to_image(&self) -> RgbImage {
        RgbImage::from_fn(self.width as u32, self.height as u32, |x, y| {
            if self.bits[y as usize * self.width + x as usize] {
                Rgb([0, 0, 0])
            } else {
                Rgb([255, 255, 255])
            }
        })
    }
}

/// The model as booleans, in a square frame of [`SHOT`] pixels.
fn shoot(program: &Program, view: View, frame: Frame) -> Mask {
    let options = RenderOptions {
        size: SHOT,
        supersample: 1,
        mode: Mode::Silhouette,
    };
    let image = render(program, view, options, frame.half, Some(frame));
    let mut mask = Mask::new(SHOT as usize, SHOT as usize);
    for (bit, pixel) in mask.bits.iter_mut().zip(image.pixels()) {
        *bit = pixel.0[0] < 128;
    }
    mask
}

/// What is wrong with a picture, or with what was asked of it.
#[derive(Clone, Debug, PartialEq)]
pub enum OutlineError {
    Missing {
        path: String,
    },
    NotPicture {
        path: String,
    },
    TooLarge {
        path: String,
        megabytes: u64,
    },
    TooWide {
        path: String,
        side: u32,
    },
    Background {
        file: String,
    },
    Empty {
        file: String,
    },
    Border {
        file: String,
        figure: usize,
        side: &'static str,
    },
    TooMany {
        file: String,
        figures: usize,
    },
    Rows {
        file: String,
    },
    Unchecked,
    Count {
        file: String,
        figures: usize,
        named: usize,
    },
    Word {
        word: String,
    },
    Twice {
        view: &'static str,
    },
    NoSet,
    Few {
        views: Vec<&'static str>,
    },
    EmptyModel,
}

impl OutlineError {
    /// What to do about it.
    pub fn help(&self) -> String {
        match self {
            OutlineError::Missing { .. } => "give the path of a PNG or JPEG file on this machine; if the user pasted the picture into the chat, ask them to save it and say where".into(),
            OutlineError::NotPicture { .. }
            | OutlineError::TooLarge { .. }
            | OutlineError::TooWide { .. } => {
                format!("export it as PNG, at most {MAX_SIDE} pixels on a side")
            }
            OutlineError::Background { .. } | OutlineError::Empty { .. } => "ask for the renders on a plain white background, without a floor or shadows".into(),
            OutlineError::Border { .. } => "use a picture that shows every figure whole, with background around it".into(),
            OutlineError::TooMany { .. } => "crop the picture to the front, side and back views of one object".into(),
            OutlineError::Rows { .. } => "give one row of views in each file".into(),
            OutlineError::Unchecked => "look first with reference(file: \"sheet.png\"), then name the view of each figure".into(),
            OutlineError::Count { .. } => "give one word for each figure, from left to right; \"skip\" leaves one out".into(),
            OutlineError::Word { .. } => "use \"front\", \"left\", \"right\" or \"back\", or \"skip\" for a figure seen from another angle".into(),
            OutlineError::Twice { .. } => "each figure is a different view; if two show the same side, skip one".into(),
            OutlineError::NoSet => "look at a picture first: reference(file: \"sheet.png\")".into(),
            OutlineError::Few { views } => {
                let has = |view: View| views.contains(&view.side_name());
                let lacks = match (has(View::Front) || has(View::Back), has(View::Side) || has(View::Left)) {
                    (true, false) => "a left or a right view",
                    (false, true) => "a front or a back view",
                    _ if has(View::Front) => "a left or a back view",
                    _ => "a front or a left view",
                };
                format!("add {lacks} with `reference`, or go on without comparing")
            }
            OutlineError::EmptyModel => "build the first masses with `eval`, taking their proportions from the numbers of `reference`".into(),
        }
    }
}

impl fmt::Display for OutlineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OutlineError::Missing { path } => write!(f, "no picture at {path}"),
            OutlineError::NotPicture { path } => write!(f, "{path} is not a PNG or JPEG picture"),
            OutlineError::TooLarge { path, megabytes } => write!(
                f,
                "{path} is too large ({megabytes} MB; the limit is {})",
                MAX_BYTES / (1024 * 1024)
            ),
            OutlineError::TooWide { path, side } => write!(
                f,
                "{path} is too large ({side} pixels on a side; the limit is {MAX_SIDE})"
            ),
            OutlineError::Background { file } => write!(
                f,
                "the background of {file} is not plain, so the figures cannot be cut out"
            ),
            OutlineError::Empty { file } => {
                write!(f, "no figure found in {file}: it is all background")
            }
            OutlineError::Border { file, figure, side } => write!(
                f,
                "figure {figure} of {file} touches the border {side}, so part of it is missing"
            ),
            OutlineError::TooMany { file, figures } => write!(
                f,
                "{file} has {figures} figures; a set has four views at most"
            ),
            OutlineError::Rows { file } => {
                write!(f, "the figures of {file} are in 2 rows")
            }
            OutlineError::Unchecked => {
                write!(f, "setting a reference needs `checked: true` and `views`")
            }
            OutlineError::Count {
                file,
                figures,
                named,
            } => write!(
                f,
                "{file} has {} and `views` names {named}",
                count(*figures, "figure")
            ),
            OutlineError::Word { word } => write!(f, "unknown view `{word}`"),
            OutlineError::Twice { view } => write!(f, "`views` names \"{view}\" twice"),
            OutlineError::NoSet => write!(f, "no reference is set"),
            OutlineError::Few { views } => write!(
                f,
                "the reference has {} ({}) and needs 3",
                count(views.len(), "view"),
                views.join(", ")
            ),
            OutlineError::EmptyModel => {
                write!(f, "the scene is empty, so there is no outline to compare")
            }
        }
    }
}

impl std::error::Error for OutlineError {}

fn count(n: usize, what: &str) -> String {
    if n == 1 {
        format!("1 {what}")
    } else {
        format!("{n} {what}s")
    }
}

/// Opens a PNG or JPEG picture, within the limits of size.
pub fn open(path: &Path) -> Result<DynamicImage, OutlineError> {
    let shown = path.display().to_string();
    let meta = std::fs::metadata(path).map_err(|_| OutlineError::Missing {
        path: shown.clone(),
    })?;
    if !meta.is_file() {
        return Err(OutlineError::Missing { path: shown });
    }
    if meta.len() > MAX_BYTES {
        return Err(OutlineError::TooLarge {
            path: shown,
            megabytes: meta.len().div_ceil(1024 * 1024),
        });
    }
    let bytes = std::fs::read(path).map_err(|_| OutlineError::Missing {
        path: shown.clone(),
    })?;
    let not_picture = || OutlineError::NotPicture {
        path: shown.clone(),
    };
    let format = image::guess_format(&bytes).map_err(|_| not_picture())?;
    if !matches!(format, image::ImageFormat::Png | image::ImageFormat::Jpeg) {
        return Err(not_picture());
    }
    let (width, height) = image::ImageReader::with_format(std::io::Cursor::new(&bytes), format)
        .into_dimensions()
        .map_err(|_| not_picture())?;
    if width.max(height) > MAX_SIDE {
        return Err(OutlineError::TooWide {
            path: shown,
            side: width.max(height),
        });
    }
    image::load_from_memory_with_format(&bytes, format).map_err(|_| not_picture())
}

/// One figure cut out of a picture.
#[derive(Clone, Debug)]
pub struct Figure {
    /// The figure alone, cut to its box.
    pub mask: Mask,
    /// Left and top of that box in [`Sheet::picture`].
    pub x: usize,
    pub y: usize,
}

/// A picture and the figures found in it, from left to right.
#[derive(Clone, Debug)]
pub struct Sheet {
    /// The picture as it was read: over white, at most [`WORK`] pixels long.
    pub picture: RgbImage,
    /// Width and height of the file.
    pub size: (u32, u32),
    pub figures: Vec<Figure>,
    /// True when the background is transparent, false when it is a colour.
    pub transparent: bool,
}

/// Cuts a picture into its figures. `file` is the name used in the errors.
pub fn figures(image: &DynamicImage, file: &str) -> Result<Sheet, OutlineError> {
    let size = (image.width(), image.height());
    let long = size.0.max(size.1);
    let scaled;
    let image = if long > WORK {
        let scale = WORK as f32 / long as f32;
        scaled = image.resize_exact(
            ((size.0 as f32 * scale).round() as u32).max(1),
            ((size.1 as f32 * scale).round() as u32).max(1),
            image::imageops::FilterType::Triangle,
        );
        &scaled
    } else {
        image
    };
    let rgba = image.to_rgba8();
    let (width, height) = (rgba.width() as usize, rgba.height() as usize);
    let file = file.to_string();
    if width < 3 || height < 3 {
        return Err(OutlineError::Empty { file });
    }

    // Figure or background.
    let clear = rgba.pixels().filter(|p| p.0[3] < 128).count();
    let transparent = image.color().has_alpha() && clear * 50 >= width * height;
    let mut mask = Mask::new(width, height);
    if transparent {
        for (bit, pixel) in mask.bits.iter_mut().zip(rgba.pixels()) {
            *bit = pixel.0[3] >= 128;
        }
    } else {
        let border: Vec<[u8; 4]> = (0..width)
            .flat_map(|x| [(x, 0), (x, height - 1)])
            .chain((1..height - 1).flat_map(|y| [(0, y), (width - 1, y)]))
            .map(|(x, y)| rgba.get_pixel(x as u32, y as u32).0)
            .collect();
        let median = |channel: usize| {
            let mut values: Vec<u8> = border.iter().map(|p| p[channel]).collect();
            values.sort_unstable();
            values[values.len() / 2] as i32
        };
        let background = [median(0), median(1), median(2)];
        let far = |p: &[u8; 4]| {
            (0..3)
                .map(|c| (p[c] as i32 - background[c]).abs())
                .max()
                .unwrap_or(0)
                > THRESHOLD
        };
        let off = border.iter().filter(|p| far(p)).count();
        if off * 100 > border.len() * 15 {
            return Err(OutlineError::Background { file });
        }
        for (bit, pixel) in mask.bits.iter_mut().zip(rgba.pixels()) {
            *bit = far(&pixel.0);
        }
    }

    // Connected shapes, 4 neighbours.
    struct Shape {
        area: usize,
        left: usize,
        top: usize,
        right: usize,
        bottom: usize,
    }
    let mut labels = vec![0u32; width * height];
    let mut shapes: Vec<Shape> = Vec::new();
    let mut stack = Vec::new();
    for start in 0..width * height {
        if !mask.bits[start] || labels[start] != 0 {
            continue;
        }
        let label = shapes.len() as u32 + 1;
        let mut shape = Shape {
            area: 0,
            left: width,
            top: height,
            right: 0,
            bottom: 0,
        };
        labels[start] = label;
        stack.push(start);
        while let Some(at) = stack.pop() {
            let (x, y) = (at % width, at / width);
            shape.area += 1;
            shape.left = shape.left.min(x);
            shape.right = shape.right.max(x + 1);
            shape.top = shape.top.min(y);
            shape.bottom = shape.bottom.max(y + 1);
            let mut visit = |next: usize| {
                if mask.bits[next] && labels[next] == 0 {
                    labels[next] = label;
                    stack.push(next);
                }
            };
            if x > 0 {
                visit(at - 1);
            }
            if x + 1 < width {
                visit(at + 1);
            }
            if y > 0 {
                visit(at - width);
            }
            if y + 1 < height {
                visit(at + width);
            }
        }
        shapes.push(shape);
    }
    let largest = shapes.iter().map(|s| s.area).max().unwrap_or(0);
    if largest == 0 {
        return Err(OutlineError::Empty { file });
    }

    // Shapes into figures. A large shape is a figure; a small one (a
    // detached eyebrow, a prop) goes with the large one it is closest to,
    // when their columns overlap or nearly touch.
    let big = |s: &Shape| s.area * 10 >= largest * 3;
    let mut groups: Vec<Vec<usize>> = (0..shapes.len())
        .filter(|&i| big(&shapes[i]))
        .map(|i| vec![i])
        .collect();
    groups.sort_by_key(|group| shapes[group[0]].left);
    for (i, first) in groups.iter().enumerate() {
        for second in &groups[i + 1..] {
            let (a, b) = (&shapes[first[0]], &shapes[second[0]]);
            let shared = a.right.min(b.right).saturating_sub(a.left.max(b.left));
            let narrower = (a.right - a.left).min(b.right - b.left);
            if shared * 2 > narrower && (a.bottom <= b.top || b.bottom <= a.top) {
                return Err(OutlineError::Rows { file });
            }
        }
    }
    let gap = (width as f32 * 0.02) as usize;
    let apart = |a: (usize, usize), b: (usize, usize)| a.0.max(b.0).saturating_sub(a.1.min(b.1));
    for i in 0..shapes.len() {
        let shape = &shapes[i];
        if big(shape) || shape.area * 200 < largest {
            continue;
        }
        let near = (0..groups.len())
            .map(|g| {
                let main = &shapes[groups[g][0]];
                let across = apart((shape.left, shape.right), (main.left, main.right));
                let down = apart((shape.top, shape.bottom), (main.top, main.bottom));
                (across, down, g)
            })
            .min();
        match near {
            Some((across, _, g)) if across <= gap => groups[g].push(i),
            _ => groups.push(vec![i]),
        }
    }
    groups.sort_by_key(|group| group.iter().map(|&i| shapes[i].left).min());

    let mut picture = RgbImage::new(width as u32, height as u32);
    for (to, from) in picture.pixels_mut().zip(rgba.pixels()) {
        let alpha = from.0[3] as u32;
        to.0 = [0, 1, 2].map(|c| ((from.0[c] as u32 * alpha + 255 * (255 - alpha)) / 255) as u8);
    }

    let mut found = Vec::new();
    for (index, group) in groups.iter().enumerate() {
        let left = group.iter().map(|&i| shapes[i].left).min().unwrap_or(0);
        let right = group.iter().map(|&i| shapes[i].right).max().unwrap_or(0);
        let top = group.iter().map(|&i| shapes[i].top).min().unwrap_or(0);
        let bottom = group.iter().map(|&i| shapes[i].bottom).max().unwrap_or(0);
        let side = if left == 0 {
            Some("on the left")
        } else if right == width {
            Some("on the right")
        } else if top == 0 {
            Some("at the top")
        } else if bottom == height {
            Some("at the bottom")
        } else {
            None
        };
        if let Some(side) = side {
            return Err(OutlineError::Border {
                file,
                figure: index + 1,
                side,
            });
        }
        let mut cut = Mask::new(right - left, bottom - top);
        for y in top..bottom {
            for x in left..right {
                let label = labels[y * width + x];
                if label != 0 && group.contains(&(label as usize - 1)) {
                    cut.set(x - left, y - top, true);
                }
            }
        }
        found.push(Figure {
            mask: cut,
            x: left,
            y: top,
        });
    }
    if found.len() > 4 {
        return Err(OutlineError::TooMany {
            file,
            figures: found.len(),
        });
    }
    Ok(Sheet {
        picture,
        size,
        figures: found,
        transparent,
    })
}

/// Reads the words of `views`, one for each figure: `None` for "skip".
pub fn name_views(
    words: &[impl AsRef<str>],
    figures: usize,
    file: &str,
) -> Result<Vec<Option<View>>, OutlineError> {
    if words.len() != figures {
        return Err(OutlineError::Count {
            file: file.to_string(),
            figures,
            named: words.len(),
        });
    }
    let mut views = Vec::new();
    for word in words {
        let word = word.as_ref().trim();
        if word.eq_ignore_ascii_case("skip") {
            views.push(None);
            continue;
        }
        let view = View::from_side(word).ok_or_else(|| OutlineError::Word {
            word: word.to_string(),
        })?;
        if views.contains(&Some(view)) {
            return Err(OutlineError::Twice {
                view: view.side_name(),
            });
        }
        views.push(Some(view));
    }
    Ok(views)
}

/// The error of a set that cannot be compared yet, if it is one.
pub fn whole(set: &[(View, &Mask)]) -> Result<(), OutlineError> {
    match set.len() {
        0 => Err(OutlineError::NoSet),
        1 | 2 => Err(OutlineError::Few {
            views: in_order(set).iter().map(|(v, _)| v.side_name()).collect(),
        }),
        _ => Ok(()),
    }
}

fn in_order<'a>(set: &[(View, &'a Mask)]) -> Vec<(View, &'a Mask)> {
    SIDES
        .iter()
        .filter_map(|side| set.iter().find(|(view, _)| view == side).copied())
        .collect()
}

/// The answer of a look: what was found and the check to make.
pub fn look_text(sheet: &Sheet, file: &str) -> String {
    let n = sheet.figures.len();
    let example: Vec<&str> = match n {
        1 => vec!["front"],
        2 => vec!["front", "right"],
        3 => vec!["front", "right", "back"],
        _ => vec!["front", "right", "back", "left"],
    };
    let example = example
        .iter()
        .map(|word| format!("\"{word}\""))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "{file}, {} x {}: {} on a {} background{}. Nothing is set yet.\n\
         Look at them. They can be compared with the model only if all of this holds:\n\
         1. they are 3D renders, not drawings or photographs;\n\
         2. every figure is the same object, in the same pose;\n\
         3. each one is seen straight from the front, the left, the right or the back, with the camera level.\n\
         Name the view of each figure, in order, and \"skip\" for one that is from another angle:\n  \
         reference(file: \"{file}\", checked: true, views: [{example}])\n\
         \"right\" is the right-side view of `view`: the figure faces the left of the picture. In \"left\" it faces the right.\n\
         A set needs three or four different views; they can come from several files.\n\
         If 1 or 2 fails, do not set it: tell the user why, and model from what you see.",
        sheet.size.0,
        sheet.size.1,
        count(n, "figure"),
        if sheet.transparent { "transparent" } else { "plain" },
        if n > 1 { ", numbered from left to right" } else { "" },
    )
}

/// One tenth of the height of a figure.
#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    /// From the first to the last pixel of figure, as a share of the height:
    /// the mean of the rows of the band.
    pub size: f32,
    /// Runs of figure in the middle row, each as a share of the height.
    pub pieces: Vec<f32>,
    /// Background between the first two pieces, when there are two.
    pub apart: f32,
}

/// Sizes of a figure at each tenth of its height, from the top.
pub fn profile(mask: &Mask) -> Vec<Band> {
    let mask = mask.trimmed();
    let h = mask.height.max(1) as f32;
    let least = (h * 0.01).ceil() as usize;
    (0..10)
        .map(|band| {
            let from = mask.height * band / 10;
            let to = (mask.height * (band + 1) / 10)
                .max(from + 1)
                .min(mask.height);
            let rows: Vec<usize> = (from..to)
                .filter_map(|y| mask.extent(y).map(|(a, b)| b - a))
                .collect();
            let size = if rows.is_empty() {
                0.0
            } else {
                rows.iter().sum::<usize>() as f32 / rows.len() as f32 / h
            };
            let runs = mask.runs((from + to) / 2, least);
            Band {
                size,
                pieces: runs.iter().map(|(a, b)| (b - a) as f32 / h).collect(),
                apart: match runs.as_slice() {
                    [a, b] => (b.0 - a.1) as f32 / h,
                    _ => 0.0,
                },
            }
        })
        .collect()
}

/// How much two opposite views of a set agree after mirroring one: 1 is the
/// same outline. One entry for each pair that is set.
pub fn agreement(set: &[(View, &Mask)]) -> Vec<(View, View, f32)> {
    const TALL: usize = 256;
    let mut pairs = Vec::new();
    for (first, second) in [(View::Front, View::Back), (View::Side, View::Left)] {
        let find = |view: View| set.iter().find(|(v, _)| *v == view).map(|(_, m)| *m);
        let (Some(a), Some(b)) = (find(first), find(second)) else {
            continue;
        };
        let level = |mask: &Mask| {
            let mask = mask.trimmed();
            let width = (mask.width * TALL).div_ceil(mask.height.max(1)).max(1);
            mask.scaled(width, TALL)
        };
        let (a, b) = (level(a), level(b).mirrored());
        let (area_a, area_b) = (a.area(), b.area());
        let start = (center_x(&a) - center_x(&b)).round() as i64;
        let mut best = 0.0f32;
        for dx in start - 12..=start + 12 {
            let mut both = 0;
            for y in 0..TALL {
                for x in 0..a.width {
                    both += (a.bits[y * a.width + x] && b.get(x as i64 - dx, y as i64)) as usize;
                }
            }
            best = best.max(both as f32 / (area_a + area_b - both).max(1) as f32);
        }
        pairs.push((first, second, best));
    }
    pairs
}

/// Column of the centre of area.
fn center_x(mask: &Mask) -> f32 {
    let (mut sum, mut n) = (0usize, 0usize);
    for y in 0..mask.height {
        for (x, &bit) in mask.row(y).iter().enumerate() {
            if bit {
                sum += x;
                n += 1;
            }
        }
    }
    (sum as f32 + 0.5 * n as f32) / n.max(1) as f32
}

/// The answer of a set: which views there are, their proportions and how
/// well opposite views agree. `heights` are the heights, in pixels of the
/// picture, of the figures set by this call, to say when one is off.
pub fn set_text(set: &[(View, &Mask)], added: &[(View, usize)], file: &str) -> String {
    let set = in_order(set);
    let names: Vec<&str> = set.iter().map(|(v, _)| v.side_name()).collect();
    let mut text = String::new();
    let new: Vec<&str> = added.iter().map(|(v, _)| v.side_name()).collect();
    if set.len() >= 3 {
        text.push_str(&format!(
            "set: {} (from {file}). The set is whole ({}): compare with `view`, `mode: \"match\"`.\n",
            new.join(", "),
            names.join(", ")
        ));
    } else {
        text.push_str(&format!("set: {} (from {file}).\n", new.join(", ")));
    }

    if added.len() > 1 {
        let mut heights: Vec<usize> = added.iter().map(|(_, h)| *h).collect();
        heights.sort_unstable();
        let median = heights[heights.len() / 2] as f32;
        for (view, height) in added {
            let off = *height as f32 / median - 1.0;
            if off.abs() > 0.10 {
                text.push_str(&format!(
                    "the {} view is {:.0}% {} than the others in the picture; every view is brought to the same height\n",
                    view.side_name(),
                    off.abs() * 100.0,
                    if off > 0.0 { "taller" } else { "shorter" }
                ));
            }
        }
    }

    text.push_str("sizes are shares of the height of the figure\n");
    for (view, mask) in &set {
        // The outline of the opposite view is this one mirrored.
        let repeats = matches!(view, View::Back | View::Left)
            && view
                .opposite()
                .is_some_and(|other| set.iter().any(|(v, _)| *v == other));
        if repeats {
            continue;
        }
        let mask = mask.trimmed();
        let h = mask.height.max(1) as f32;
        let measure = view.measure();
        text.push_str(&format!(
            "{}: {:.2} as {measure} as it is tall\n  {} at each tenth of the height, from the top:\n",
            view.side_name(),
            mask.width as f32 / h,
            if view.is_profile() { "depth" } else { "width" },
        ));
        for (i, band) in profile(&mask).iter().enumerate() {
            let pieces = match band.pieces.as_slice() {
                [a, b] => format!(" in 2 pieces ({a:.2} and {b:.2}, {:.2} apart)", band.apart),
                pieces if pieces.len() > 2 => format!(" in {} pieces", pieces.len()),
                _ => String::new(),
            };
            text.push_str(&format!(
                "    {:.1}-{:.1}: {:.2}{pieces}\n",
                1.0 - i as f32 / 10.0,
                0.9 - i as f32 / 10.0,
                band.size
            ));
        }
        let extents: Vec<(usize, f32)> = (0..mask.height)
            .filter_map(|y| mask.extent(y).map(|(a, b)| (y, (b - a) as f32 / h)))
            .collect();
        let at = |y: usize| 1.0 - (y as f32 + 0.5) / h;
        if let Some(widest) = extents.iter().max_by(|a, b| a.1.total_cmp(&b.1)) {
            text.push_str(&format!(
                "  {}est at {:.2} of the height ({:.2})",
                if view.is_profile() { "deep" } else { "wid" },
                at(widest.0),
                widest.1
            ));
            let narrowest = extents
                .iter()
                .filter(|(y, _)| (0.12..=0.88).contains(&at(*y)))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some(narrowest) = narrowest {
                text.push_str(&format!(
                    "; {} between top and bottom at {:.2} ({:.2})",
                    if view.is_profile() {
                        "shallowest"
                    } else {
                        "narrowest"
                    },
                    at(narrowest.0),
                    narrowest.1
                ));
            }
            text.push('\n');
        }
    }

    for (first, second, overlap) in agreement(&set) {
        if overlap < POOR {
            text.push_str(&format!(
                "the {} and the {} of the picture do not agree well ({overlap:.2} after mirroring): expect differences of that size that are not errors of the model\n",
                first.side_name(),
                second.side_name()
            ));
        }
    }

    if set.len() < 3 {
        let has = |view: View| set.iter().any(|(v, _)| *v == view);
        let lacks = match (
            has(View::Front) || has(View::Back),
            has(View::Side) || has(View::Left),
        ) {
            (true, false) => "a left or a right view",
            (false, true) => "a front or a back view",
            _ if has(View::Front) => "a left or a back view",
            _ => "a front or a left view",
        };
        text.push_str(&format!(
            "{} of at least 3 views set: {}. Add {lacks}.\n",
            set.len(),
            names.join(", ")
        ));
    }
    text.pop();
    text
}

/// Where the reference lies over the model.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    /// Height of the reference, in model units.
    pub height: f32,
    /// Y of the bottom of the reference.
    pub bottom: f32,
    /// One for each view of the set, in the order of [`SIDES`].
    pub views: Vec<Placed>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub view: View,
    /// Middle of the box of the reference, to the right of the centre of the
    /// model as the view shows it, in model units.
    pub center: f32,
    /// Area both cover over the area either covers, from 0 to 1.
    pub overlap: f32,
}

/// Rows of bits, to count where two masks overlap at any shift.
struct Bits {
    words: usize,
    rows: usize,
    data: Vec<u64>,
    area: u32,
}

impl Bits {
    fn new(mask: &Mask) -> Bits {
        let words = mask.width.div_ceil(64).max(1);
        let mut data = vec![0u64; words * mask.height];
        let mut area = 0;
        for y in 0..mask.height {
            for (x, &bit) in mask.row(y).iter().enumerate() {
                if bit {
                    data[y * words + x / 64] |= 1 << (x % 64);
                    area += 1;
                }
            }
        }
        Bits {
            words,
            rows: mask.height,
            data,
            area,
        }
    }

    /// 64 bits of a row from bit `from` on; zeros outside.
    fn word(&self, row: usize, from: i64) -> u64 {
        let get = |index: i64| {
            if index >= 0 && (index as usize) < self.words {
                self.data[row * self.words + index as usize]
            } else {
                0
            }
        };
        let (index, shift) = (from.div_euclid(64), from.rem_euclid(64));
        if shift == 0 {
            get(index)
        } else {
            (get(index) >> shift) | (get(index + 1) << (64 - shift))
        }
    }

    /// Overlap with `other` moved by `(dx, dy)`: both over either.
    fn overlap(&self, other: &Bits, dx: i64, dy: i64) -> f32 {
        let mut both = 0u32;
        for row in 0..self.rows {
            let theirs = row as i64 - dy;
            if theirs < 0 || theirs >= other.rows as i64 {
                continue;
            }
            for word in 0..self.words {
                both += (self.data[row * self.words + word]
                    & other.word(theirs as usize, word as i64 * 64 - dx))
                .count_ones();
            }
        }
        both as f32 / (self.area + other.area - both).max(1) as f32
    }
}

/// The model from one side, and where its image lies in the model.
struct Shot {
    mask: Mask,
    /// Model units for one pixel.
    pixel: f32,
    /// Y of the top edge of the image.
    top: f32,
    /// Half the side of the image.
    half: f32,
}

impl Shot {
    fn take(program: &Program, view: View, frame: Frame) -> Shot {
        Shot {
            mask: shoot(program, view, frame),
            pixel: 2.0 * frame.half / SHOT as f32,
            top: frame.center.y + frame.half,
            half: frame.half,
        }
    }

    /// Overlap with a reference `height` tall, standing on `bottom`, with the
    /// middle of its box `center` to the right of the middle of the image.
    fn overlap(&self, reference: &Mask, height: f32, bottom: f32, center: f32) -> f32 {
        let theirs = height / reference.height as f32;
        let left = center - reference.width as f32 * theirs * 0.5;
        let top = bottom + height;
        let size = SHOT as i64;
        let column = |u: f32| ((u + self.half) / self.pixel).floor() as i64;
        let row = |v: f32| ((self.top - v) / self.pixel).floor() as i64;
        let (x0, x1) = (
            column(left).max(0),
            (column(left + reference.width as f32 * theirs) + 1).min(size),
        );
        let (y0, y1) = (row(top).max(0), (row(bottom) + 1).min(size));
        let mut both = 0usize;
        for y in y0..y1 {
            let v = self.top - (y as f32 + 0.5) * self.pixel;
            let ry = ((top - v) / theirs).floor() as i64;
            for x in x0..x1 {
                if !self.mask.bits[y as usize * SHOT as usize + x as usize] {
                    continue;
                }
                let u = (x as f32 + 0.5) * self.pixel - self.half;
                both += reference.get(((u - left) / theirs).floor() as i64, ry) as usize;
            }
        }
        let area = reference.area() as f32 * (theirs / self.pixel).powi(2)
            + self.mask.area() as f32
            - both as f32;
        both as f32 / area.max(1.0)
    }
}

/// Finds where the outlines of a set agree most with the model: one height
/// and one vertical place for every view, and a place sideways for each.
/// `None` when the model is empty. The masks are cut to their figures.
pub fn fit(set: &[(View, &Mask)], program: &Program) -> Option<Placement> {
    if program.is_empty() || set.is_empty() {
        return None;
    }
    let set: Vec<(View, Mask)> = in_order(set)
        .into_iter()
        .map(|(view, mask)| (view, mask.trimmed()))
        .filter(|(_, mask)| mask.width > 0)
        .collect();
    let frame = Frame {
        center: program.bounds().center().into(),
        half: set
            .iter()
            .map(|(view, _)| crate::fit(program, *view))
            .fold(1e-6, f32::max),
    };
    let shots: Vec<Shot> = set
        .iter()
        .map(|(view, _)| Shot::take(program, *view, frame))
        .collect();
    let boxes: Vec<_> = shots.iter().filter_map(|s| s.mask.bounds()).collect();
    if boxes.len() < shots.len() {
        return None;
    }
    let top = boxes.iter().map(|b| b.1).min()?;
    let bottom = boxes.iter().map(|b| b.3).max()?;
    let pixel = shots[0].pixel;
    let tall = (bottom - top) as f32 * pixel;
    let floor = shots[0].top - bottom as f32 * pixel;

    // The coarse search, on small copies: the model is `COARSE` pixels tall.
    let unit = tall / COARSE;
    let small: Vec<(Bits, f32, i64)> = shots
        .iter()
        .zip(&boxes)
        .map(|(shot, b)| {
            let cut = shot.mask.crop(b.0, top, b.2, bottom);
            let width = ((cut.width as f32 * pixel / unit).round() as usize).max(1);
            let mask = cut.scaled(width, COARSE as usize);
            // Columns from the middle of the image to the left of the cut.
            let left = ((b.0 as f32 * pixel - shot.half) / unit).round() as i64;
            (Bits::new(&mask), center_x(&mask), left)
        })
        .collect();
    // (sum of overlaps, scale, shift up in pixels, the shift of each view)
    let mut best: (f32, f32, i64, Vec<i64>) = (-1.0, 1.0, 0, vec![0; set.len()]);
    let mut scales: Vec<f32> = (0..15).map(|i| 0.7 + 0.05 * i as f32).collect();
    // Closest to the start first, so that a tie stays there.
    scales.sort_by(|a, b| (a - 1.0).abs().total_cmp(&(b - 1.0).abs()));
    let mut shifts: Vec<i64> = (-9..=9).map(|i| i * 2).collect();
    shifts.sort_by_key(|s| s.abs());
    let mut sides: Vec<i64> = (-12..=12).map(|i| i * 2).collect();
    sides.sort_by_key(|s| s.abs());
    for &scale in &scales {
        let rows = ((COARSE * scale).round() as usize).max(1);
        let theirs: Vec<(Bits, f32)> = set
            .iter()
            .map(|(_, mask)| {
                let width = (mask.width * rows).div_ceil(mask.height).max(1);
                let mask = mask.scaled(width, rows);
                (Bits::new(&mask), center_x(&mask))
            })
            .collect();
        for &up in &shifts {
            // Bottoms together, then `up` pixels higher.
            let dy = COARSE as i64 - rows as i64 - up;
            let mut sum = 0.0;
            let mut places = Vec::new();
            for ((ours, middle, _), (reference, their_middle)) in small.iter().zip(&theirs) {
                let start = (middle - their_middle).round() as i64;
                let mut found = (-1.0f32, start);
                for &side in &sides {
                    let overlap = ours.overlap(reference, start + side, dy);
                    if overlap > found.0 {
                        found = (overlap, start + side);
                    }
                }
                sum += found.0;
                places.push(found.1);
            }
            if sum > best.0 + 1e-6 {
                best = (sum, scale, up, places);
            }
        }
    }

    // In model units, then refined on the full images.
    let mut height = tall * best.1;
    let mut low = floor + best.2 as f32 * unit;
    let mut centers: Vec<f32> = set
        .iter()
        .zip(&small)
        .zip(&best.3)
        .map(|(((_, mask), (_, _, left)), dx)| {
            let width = mask.width as f32 * height / mask.height as f32;
            (left + dx) as f32 * unit + width * 0.5
        })
        .collect();
    let score = |height: f32, low: f32, centers: &[f32]| -> f32 {
        shots
            .iter()
            .zip(&set)
            .zip(centers)
            .map(|((shot, (_, mask)), center)| shot.overlap(mask, height, low, *center))
            .sum()
    };
    let mut now = score(height, low, &centers);
    let mut step = unit;
    for _ in 0..6 {
        for _ in 0..4 {
            let mut moved = false;
            for sign in [-1.0, 1.0] {
                // Taller or shorter, about the middle of the height.
                let taller = height + sign * step * 2.0;
                let tried = score(taller, low - sign * step, &centers);
                if tried > now + 1e-6 {
                    (height, low, now, moved) = (taller, low - sign * step, tried, true);
                }
                let tried = score(height, low + sign * step, &centers);
                if tried > now + 1e-6 {
                    (low, now, moved) = (low + sign * step, tried, true);
                }
                let tried = score(height + sign * step, low, &centers);
                if tried > now + 1e-6 {
                    (height, now, moved) = (height + sign * step, tried, true);
                }
                for i in 0..centers.len() {
                    let mut there = centers.clone();
                    there[i] += sign * step;
                    let tried = score(height, low, &there);
                    if tried > now + 1e-6 {
                        (centers, now, moved) = (there, tried, true);
                    }
                }
            }
            if !moved {
                break;
            }
        }
        step *= 0.5;
    }

    Some(Placement {
        height,
        bottom: low,
        views: set
            .iter()
            .zip(&shots)
            .zip(&centers)
            .map(|(((view, mask), shot), center)| Placed {
                view: *view,
                center: *center,
                overlap: shot.overlap(mask, height, low, *center),
            })
            .collect(),
    })
}

/// A view of the set and the model on the same grid.
#[derive(Clone, Debug)]
pub struct Overlay {
    pub view: View,
    pub reference: Mask,
    pub model: Mask,
    /// Area both cover over the area either covers.
    pub overlap: f32,
    /// The same with the reference mirrored, at its best place sideways.
    pub mirrored: f32,
    /// Model units for one pixel.
    pixel: f32,
    /// Y of the top edge of the grid.
    top: f32,
    /// Middle of the grid, in the model.
    center: Vec3A,
}

impl Overlay {
    fn half(&self) -> f32 {
        self.pixel * SHOT as f32 * 0.5
    }

    /// Y of the middle of a row.
    fn y(&self, row: f32) -> f32 {
        self.top - row * self.pixel
    }

    /// The point of the model behind a pixel, on the plane through the middle.
    fn point(&self, x: f32, y: f32) -> Vec3A {
        let (dir, up) = self.view.basis();
        let right = dir.cross(up);
        self.center + right * (x * self.pixel - self.half()) + up * (self.half() - y * self.pixel)
    }
}

/// Lays every view of the set over the model, as `placement` says, in one
/// frame that holds both.
pub fn overlays(set: &[(View, &Mask)], program: &Program, placement: &Placement) -> Vec<Overlay> {
    let set = in_order(set);
    let bounds = program.bounds();
    let middle: Vec3A = bounds.center().into();
    let model_half = set
        .iter()
        .map(|(view, _)| crate::fit(program, *view))
        .fold(1e-6, f32::max);
    let top = (placement.bottom + placement.height).max(middle.y + model_half);
    let bottom = placement.bottom.min(middle.y - model_half);
    let mut half = (top - bottom) * 0.5;
    for ((_, mask), placed) in set.iter().zip(&placement.views) {
        let mask = mask.trimmed();
        let width = mask.width as f32 * placement.height / mask.height.max(1) as f32;
        half = half.max(placed.center.abs() + width * 0.5);
    }
    let frame = Frame {
        center: Vec3A::new(middle.x, (top + bottom) * 0.5, middle.z),
        half: half.max(model_half) * 1.04,
    };
    set.iter()
        .zip(&placement.views)
        .map(|((view, mask), placed)| {
            let mask = mask.trimmed();
            let shot = Shot::take(program, *view, frame);
            let theirs = placement.height / mask.height.max(1) as f32;
            let lay = |mask: &Mask, center: f32| {
                let left = center - mask.width as f32 * theirs * 0.5;
                let mut laid = Mask::new(SHOT as usize, SHOT as usize);
                for y in 0..SHOT as usize {
                    let v = shot.top - (y as f32 + 0.5) * shot.pixel;
                    let ry = ((placement.bottom + placement.height - v) / theirs).floor() as i64;
                    for x in 0..SHOT as usize {
                        let u = (x as f32 + 0.5) * shot.pixel - shot.half;
                        let figure = mask.get(((u - left) / theirs).floor() as i64, ry);
                        laid.bits[y * SHOT as usize + x] = figure;
                    }
                }
                laid
            };
            let reference = lay(&mask, placed.center);
            let over = |a: &Mask, b: &Mask| {
                let both = a
                    .bits
                    .iter()
                    .zip(&b.bits)
                    .filter(|(a, b)| **a && **b)
                    .count();
                both as f32 / (a.area() + b.area() - both).max(1) as f32
            };
            let overlap = over(&reference, &shot.mask);
            // The same figure facing the other way, wherever it fits best.
            let flipped = mask.mirrored();
            let mut mirrored = 0.0f32;
            for step in -8..=8 {
                let center = placed.center + step as f32 * placement.height * 0.01;
                mirrored = mirrored.max(shot.overlap(
                    &flipped,
                    placement.height,
                    placement.bottom,
                    center,
                ));
            }
            Overlay {
                view: *view,
                reference,
                model: shot.mask,
                overlap,
                mirrored,
                pixel: shot.pixel,
                top: shot.top,
                center: frame.center,
            }
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The reference has figure where the model has none.
    Missing,
    /// The model has figure where the reference has none.
    Excess,
}

/// Where a difference lies, seen from the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Above,
    Below,
    /// To the left of the image.
    Left,
    /// To the right of the image.
    Right,
    Both,
}

/// How large an outline is in a band, and in how many pieces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub size: f32,
    pub pieces: usize,
}

/// A band of height where reference and model differ. Sizes in model units.
#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    pub view: View,
    pub low: f32,
    pub high: f32,
    pub reference: Span,
    pub model: Span,
    pub kind: Kind,
    /// How much is missing or in excess: the mean over the rows of the band.
    pub amount: f32,
    /// The part in excess, or the one nearest to what is missing.
    pub part: Option<PartId>,
    pub place: Place,
}

/// The bands where each view differs most, the largest first: at most five
/// for a view, and none that differs by less than 0.04 of the height.
pub fn differences(overlays: &[Overlay], program: &Program, height: f32) -> Vec<Vec<Difference>> {
    overlays
        .iter()
        .map(|overlay| differences_of(overlay, program, height))
        .collect()
}

fn differences_of(overlay: &Overlay, program: &Program, height: f32) -> Vec<Difference> {
    let size = SHOT as usize;
    let worth = WORTH * height / overlay.pixel;
    // For each row: pixels missing and pixels in excess.
    let rows: Vec<(usize, usize)> = (0..size)
        .map(|y| {
            let (reference, model) = (overlay.reference.row(y), overlay.model.row(y));
            let missing = reference
                .iter()
                .zip(model)
                .filter(|(r, m)| **r && !**m)
                .count();
            let excess = reference
                .iter()
                .zip(model)
                .filter(|(r, m)| !**r && **m)
                .count();
            (missing, excess)
        })
        .collect();
    let kind_of = |row: (usize, usize)| {
        if (row.0.max(row.1) as f32) < worth {
            None
        } else if row.0 >= row.1 {
            Some(Kind::Missing)
        } else {
            Some(Kind::Excess)
        }
    };
    let model_rows = overlay.model.bounds().map(|b| (b.1, b.3));

    let mut bands: Vec<(usize, usize, Kind, usize)> = Vec::new();
    let mut y = 0;
    while y < size {
        let Some(kind) = kind_of(rows[y]) else {
            y += 1;
            continue;
        };
        let start = y;
        let mut area = 0;
        // A band does not run from over the model into it: the two are
        // different defects.
        let zone = |y: usize| model_rows.map(|(top, bottom)| (y < top, y >= bottom));
        while y < size && kind_of(rows[y]) == Some(kind) && zone(y) == zone(start) {
            area += match kind {
                Kind::Missing => rows[y].0,
                Kind::Excess => rows[y].1,
            };
            y += 1;
        }
        bands.push((start, y, kind, area));
    }
    // Slivers: bands thinner than half of what is worth listing.
    bands.retain(|band| (band.1 - band.0) as f32 >= worth * 0.5);
    bands.sort_by_key(|band| std::cmp::Reverse(band.3));
    bands.truncate(LINES);

    let least = (worth * 0.25).ceil() as usize;
    bands
        .into_iter()
        .map(|(start, end, kind, area)| {
            let span = |mask: &Mask| {
                let extents: Vec<usize> = (start..end)
                    .filter_map(|y| mask.extent(y).map(|(a, b)| b - a))
                    .collect();
                Span {
                    size: extents.iter().sum::<usize>() as f32 / (end - start) as f32
                        * overlay.pixel,
                    pieces: mask.runs((start + end) / 2, least).len(),
                }
            };
            // The pixels of the difference: where they lie and whose they are.
            let mut pixels = Vec::new();
            for y in start..end {
                for x in 0..size {
                    let (r, m) = (
                        overlay.reference.bits[y * size + x],
                        overlay.model.bits[y * size + x],
                    );
                    if (kind == Kind::Missing && r && !m) || (kind == Kind::Excess && m && !r) {
                        pixels.push((x, y));
                    }
                }
            }
            let place = match model_rows {
                Some((top, _)) if end <= top => Place::Above,
                Some((_, bottom)) if start >= bottom => Place::Below,
                _ => {
                    // Against the middle of what both cover in the band.
                    let mut ends: Vec<usize> = Vec::new();
                    for y in start..end {
                        for mask in [&overlay.reference, &overlay.model] {
                            if let Some((a, b)) = mask.extent(y) {
                                ends.extend([a, b]);
                            }
                        }
                    }
                    let middle = (ends.iter().min().copied().unwrap_or(0)
                        + ends.iter().max().copied().unwrap_or(size))
                        / 2;
                    let left = pixels.iter().filter(|(x, _)| *x < middle).count();
                    let right = pixels.len() - left;
                    if left.min(right) * 10 >= pixels.len() * 3 {
                        Place::Both
                    } else if left > right {
                        Place::Left
                    } else {
                        Place::Right
                    }
                }
            };
            Difference {
                view: overlay.view,
                low: overlay.y(end as f32),
                high: overlay.y(start as f32),
                reference: span(&overlay.reference),
                model: span(&overlay.model),
                kind,
                amount: area as f32 / (end - start) as f32 * overlay.pixel,
                part: part_of(overlay, program, kind, &pixels),
                place,
            }
        })
        .collect()
}

/// The part most of the pixels of a difference belong to.
fn part_of(
    overlay: &Overlay,
    program: &Program,
    kind: Kind,
    pixels: &[(usize, usize)],
) -> Option<PartId> {
    let (dir, _) = overlay.view.basis();
    let reach = program.bounds().radius().max(1e-6) * 4.0 + overlay.half() * 2.0;
    let mut votes: Vec<(PartId, usize)> = Vec::new();
    let stride = (pixels.len() / 96).max(1);
    for &(x, y) in pixels.iter().step_by(stride) {
        let behind = overlay.point(x as f32 + 0.5, y as f32 + 0.5);
        let at = match kind {
            // Where the ray through the pixel meets the model.
            Kind::Excess => {
                let origin = behind - dir * reach;
                let mut t = 0.0;
                let mut hit = None;
                for _ in 0..200 {
                    let d = program.eval(origin + dir * t);
                    if d < overlay.pixel * 0.5 {
                        hit = Some(origin + dir * t);
                        break;
                    }
                    t += d * program.step_scale();
                    if t > reach * 2.0 {
                        break;
                    }
                }
                hit
            }
            // The surface nearest to a point with no model in front of it.
            Kind::Missing => {
                let mut p = behind;
                for _ in 0..3 {
                    let d = program.eval(p);
                    p -= program.normal(p, overlay.pixel) * d;
                }
                Some(p)
            }
        };
        let Some(part) = at.and_then(|p| program.leading_part(p)) else {
            continue;
        };
        match votes.iter_mut().find(|(id, _)| *id == part) {
            Some(vote) => vote.1 += 1,
            None => votes.push((part, 1)),
        }
    }
    votes
        .into_iter()
        .max_by_key(|(_, n)| *n)
        .map(|(part, _)| part)
}

/// The answer of a match: the overlaps, the height the reference was laid
/// at and the lines of difference of each view. `name` gives the name of a
/// part.
pub fn match_text(
    overlays: &[Overlay],
    differences: &[Vec<Difference>],
    placement: &Placement,
    name: &dyn Fn(PartId) -> Option<String>,
) -> String {
    let overlaps: Vec<String> = overlays
        .iter()
        .map(|o| format!("{} {:.2}", o.view.side_name(), o.overlap))
        .collect();
    let mut text = format!(
        "overlap: {} (1.00 is the same outline). The reference is laid over the model {:.2} tall, from y {:.2} to y {:.2}.\n",
        overlaps.join(", "),
        placement.height,
        placement.bottom,
        placement.bottom + placement.height
    );
    if differences.iter().all(|lines| lines.is_empty()) {
        text.push_str("the outlines agree at every height\n");
    } else {
        text.push_str("where they differ most, by height in the model (y):\n");
        for (i, (overlay, lines)) in overlays.iter().zip(differences).enumerate() {
            let view = overlay.view;
            // The opposite view shows the same defects mirrored.
            let twin = overlays[..i]
                .iter()
                .zip(differences)
                .find(|(other, _)| Some(other.view) == view.opposite());
            if let Some((other, theirs)) = twin {
                if repeats(lines, theirs, placement.height) {
                    text.push_str(&format!(
                        "{}: as the {}\n",
                        view.side_name(),
                        other.view.side_name()
                    ));
                    continue;
                }
            }
            if lines.is_empty() {
                text.push_str(&format!(
                    "{}: the outlines agree at every height\n",
                    view.side_name()
                ));
                continue;
            }
            text.push_str(&format!("{}\n", view.side_name()));
            for line in lines {
                text.push_str(&format!("  {}\n", line_text(line, name)));
            }
        }
    }
    for overlay in overlays {
        let twin = overlay
            .view
            .opposite()
            .is_some_and(|other| overlays.iter().any(|o| o.view == other));
        if overlay.view.is_profile() && !twin && overlay.mirrored > overlay.overlap + SWAPPED {
            let (now, other) = match overlay.view {
                View::Side => ("right", "left"),
                _ => ("left", "right"),
            };
            text.push_str(&format!(
                "the {now} view agrees more as \"{other}\" ({:.2} against {:.2}): if the figure in it faces the {now} of the picture, set it again as \"{other}\"\n",
                overlay.mirrored, overlay.overlap
            ));
        }
    }
    text.pop();
    text
}

/// True when two views list the same bands, the same way.
fn repeats(ours: &[Difference], theirs: &[Difference], height: f32) -> bool {
    let near = |a: f32, b: f32| (a - b).abs() <= 0.05 * height;
    !ours.is_empty()
        && ours.len() == theirs.len()
        && ours.iter().all(|a| {
            theirs
                .iter()
                .any(|b| a.kind == b.kind && near(a.low, b.low) && near(a.high, b.high))
        })
}

fn line_text(line: &Difference, name: &dyn Fn(PartId) -> Option<String>) -> String {
    let measure = line.view.measure();
    let pieces = |n: usize| format!(" in {}", count(n, "piece"));
    let mut text = format!("y {:.2} to {:.2}: ", line.low, line.high);
    if line.reference.pieces == 0 {
        text.push_str("the reference has nothing");
    } else {
        text.push_str(&format!(
            "the reference is {:.2} {measure}",
            line.reference.size
        ));
        if line.reference.pieces > 1 {
            text.push_str(&pieces(line.reference.pieces));
        }
    }
    if line.model.pieces == 0 {
        text.push_str(", the model has nothing: ");
    } else {
        text.push_str(&format!(", the model {:.2}", line.model.size));
        if line.model.pieces != line.reference.pieces && line.reference.pieces > 0 {
            text.push_str(&pieces(line.model.pieces));
        }
        text.push_str(": ");
    }
    let nothing = line.model.pieces == 0 || line.reference.pieces == 0;
    match line.kind {
        Kind::Missing if nothing => text.push_str("missing"),
        Kind::Missing => text.push_str(&format!("{:.2} missing", line.amount)),
        Kind::Excess if nothing => text.push_str("in excess"),
        Kind::Excess => text.push_str(&format!("{:.2} in excess", line.amount)),
    }
    let part = line.part.and_then(name);
    let side = match (line.place, line.view) {
        (Place::Above | Place::Below, _) => None,
        (Place::Both, View::Side | View::Left) => Some("at the front and at the back"),
        (Place::Both, _) => Some("on both sides"),
        (Place::Left, View::Side) | (Place::Right, View::Left) => Some("towards the front"),
        (Place::Right, View::Side) | (Place::Left, View::Left) => Some("towards the back"),
        (Place::Right, View::Back) | (Place::Left, View::Front) => Some("on the -x side"),
        (Place::Left, _) | (Place::Right, _) => Some("on the +x side"),
    };
    match (line.place, line.kind, part) {
        (Place::Above, _, Some(part)) => text.push_str(&format!(", above `{part}`")),
        (Place::Below, _, Some(part)) => text.push_str(&format!(", below `{part}`")),
        (Place::Above, _, None) => text.push_str(", above the model"),
        (Place::Below, _, None) => text.push_str(", below the model"),
        (_, Kind::Missing, Some(part)) => text.push_str(&format!(", near `{part}`")),
        (_, Kind::Excess, Some(part)) => text.push_str(&format!(", mostly `{part}`")),
        (_, _, None) => {}
    }
    if let Some(side) = side {
        text.push_str(&format!(", {side}"));
    }
    text
}

const WHITE: Rgb<u8> = Rgb([255, 255, 255]);
const INK: Rgb<u8> = Rgb([40, 40, 40]);
const AGREE: Rgb<u8> = Rgb([150, 150, 150]);
const MISSING: Rgb<u8> = Rgb([222, 64, 52]);
const EXCESS: Rgb<u8> = Rgb([52, 96, 222]);

/// 5 x 7 letters and digits: all the drawings need.
fn glyph(c: char) -> [u8; 7] {
    match c.to_ascii_uppercase() {
        'A' => [0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        'B' => [0x1e, 0x11, 0x11, 0x1e, 0x11, 0x11, 0x1e],
        'C' => [0x0e, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0e],
        'E' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x1f],
        'F' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x10],
        'G' => [0x0e, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0f],
        'H' => [0x11, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        'I' => [0x0e, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0e],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1f],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        'R' => [0x1e, 0x11, 0x11, 0x1e, 0x14, 0x12, 0x11],
        'T' => [0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        '1' => [0x04, 0x0c, 0x04, 0x04, 0x04, 0x04, 0x0e],
        '2' => [0x0e, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1f],
        '3' => [0x1e, 0x01, 0x01, 0x0e, 0x01, 0x01, 0x1e],
        '4' => [0x02, 0x06, 0x0a, 0x12, 0x1f, 0x02, 0x02],
        _ => [0; 7],
    }
}

/// Writes `text` with its top left corner at `(x, y)`, each dot `scale` wide.
fn write(image: &mut RgbImage, text: &str, x: i64, y: i64, scale: i64, ink: Rgb<u8>) {
    for (i, c) in text.chars().enumerate() {
        for (row, bits) in glyph(c).into_iter().enumerate() {
            for column in 0..5 {
                if bits & (0x10 >> column) == 0 {
                    continue;
                }
                for dy in 0..scale {
                    for dx in 0..scale {
                        let px = x + (i as i64 * 6 + column) * scale + dx;
                        let py = y + row as i64 * scale + dy;
                        if px >= 0
                            && py >= 0
                            && px < image.width() as i64
                            && py < image.height() as i64
                        {
                            image.put_pixel(px as u32, py as u32, ink);
                        }
                    }
                }
            }
        }
    }
}

/// The picture with a box around each figure and its number over it.
pub fn draw_figures(sheet: &Sheet) -> RgbImage {
    let mut image = sheet.picture.clone();
    let (width, height) = (image.width() as i64, image.height() as i64);
    let scale = (width.max(height) / 300).max(2);
    let red = Rgb([214, 48, 40]);
    for (i, figure) in sheet.figures.iter().enumerate() {
        let (left, top) = (figure.x as i64 - 3, figure.y as i64 - 3);
        let (right, bottom) = (
            (figure.x + figure.mask.width) as i64 + 2,
            (figure.y + figure.mask.height) as i64 + 2,
        );
        let mut dot = |x: i64, y: i64| {
            if x >= 0 && y >= 0 && x < width && y < height {
                image.put_pixel(x as u32, y as u32, red);
            }
        };
        for x in left..=right {
            for thick in 0..2 {
                dot(x, top - thick);
                dot(x, bottom + thick);
            }
        }
        for y in top..=bottom {
            for thick in 0..2 {
                dot(left - thick, y);
                dot(right + thick, y);
            }
        }
        // The number in a corner of the box, on a white plate.
        let (nx, ny) = (left + 2, top + 2);
        for y in ny..ny + 9 * scale {
            for x in nx..nx + 7 * scale {
                if x >= 0 && y >= 0 && x < width && y < height {
                    image.put_pixel(x as u32, y as u32, WHITE);
                }
            }
        }
        write(
            &mut image,
            &(i + 1).to_string(),
            nx + scale,
            ny + scale,
            scale,
            red,
        );
    }
    image
}

/// Each figure that was set as it was cut out, next to the outline read from
/// it, under its name.
pub fn draw_set(sheet: &Sheet, views: &[Option<View>]) -> RgbImage {
    const TALL: u32 = 320;
    const PAD: u32 = 16;
    const HEAD: u32 = 30;
    let mut tiles = Vec::new();
    for (figure, view) in sheet.figures.iter().zip(views) {
        let Some(view) = view else {
            continue;
        };
        let (w, h) = (figure.mask.width as u32, figure.mask.height as u32);
        let wide = (w * TALL).div_ceil(h.max(1)).max(1);
        let mut cut =
            image::imageops::crop_imm(&sheet.picture, figure.x as u32, figure.y as u32, w, h)
                .to_image();
        // Another figure may reach into the box of this one.
        for (x, y, pixel) in cut.enumerate_pixels_mut() {
            if !figure.mask.get(x as i64, y as i64) {
                *pixel = WHITE;
            }
        }
        let cut = image::imageops::resize(&cut, wide, TALL, image::imageops::FilterType::Triangle);
        let outline = figure.mask.scaled(wide as usize, TALL as usize).to_image();
        tiles.push((*view, cut, outline));
    }
    let width: u32 = tiles.iter().map(|t| t.1.width() * 2 + PAD * 3).sum();
    let mut image = RgbImage::from_pixel(width.max(1), TALL + HEAD + PAD, WHITE);
    let mut x = 0;
    for (view, cut, outline) in &tiles {
        write(&mut image, view.side_name(), (x + PAD) as i64, 8, 2, INK);
        image::imageops::replace(&mut image, cut, (x + PAD) as i64, HEAD as i64);
        image::imageops::replace(
            &mut image,
            outline,
            (x + PAD * 2 + cut.width()) as i64,
            HEAD as i64,
        );
        x += cut.width() * 2 + PAD * 3;
    }
    image
}

/// One tile for each view: grey where reference and model agree, red where
/// the reference has figure and the model has none, blue the other way.
pub fn draw_match(overlays: &[Overlay]) -> RgbImage {
    const GAP: u32 = 2;
    let n = overlays.len().max(1) as u32;
    let mut image = RgbImage::from_pixel(n * SHOT + (n - 1) * GAP, SHOT, Rgb([200, 200, 200]));
    for (i, overlay) in overlays.iter().enumerate() {
        let left = i as u32 * (SHOT + GAP);
        for y in 0..SHOT {
            for x in 0..SHOT {
                let at = (y * SHOT + x) as usize;
                let color = match (overlay.reference.bits[at], overlay.model.bits[at]) {
                    (true, true) => AGREE,
                    (true, false) => MISSING,
                    (false, true) => EXCESS,
                    (false, false) => WHITE,
                };
                image.put_pixel(left + x, y, color);
            }
        }
        write(
            &mut image,
            overlay.view.side_name(),
            left as i64 + 8,
            8,
            2,
            INK,
        );
    }
    image
}

/// The model from the front, the right, the back and the left in one row, in
/// clay on a plain background: a reference sheet with a known answer.
pub fn render_turnaround(program: &Program, options: RenderOptions) -> RgbImage {
    let size = options.size.max(1);
    let gap = size / 4;
    let options = RenderOptions {
        mode: Mode::Clay,
        ..options
    };
    let half = if program.is_empty() {
        1.0
    } else {
        SIDES
            .into_iter()
            .map(|view| crate::fit(program, view))
            .fold(0.0, f32::max)
    };
    let plain = crate::to_rgb(crate::BACKGROUND);
    let mut sheet = RgbImage::from_pixel(size * 4 + gap * 3, size, plain);
    for (i, view) in SIDES.into_iter().enumerate() {
        let tile = render(program, view, options, half, None);
        image::imageops::replace(&mut sheet, &tile, (i as u32 * (size + gap)) as i64, 0);
    }
    sheet
}
