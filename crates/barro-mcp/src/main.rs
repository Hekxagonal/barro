//! MCP server of Barro, over stdio.
//!
//! Seven tools: `eval` changes the scene, `view` shows it, `inspect` measures
//! it, `history` goes back and compares, `export` writes the mesh,
//! `reference` takes pictures of what the model should be and `guide` gives
//! the part of the language reference on one group of operations. With the
//! viewer there is an eighth, `grade`, which puts models side by side on a page
//! and brings back the grades a person gives them. Standard output belongs to
//! the protocol: nothing else is ever printed there.

use std::collections::HashSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use barro_core::{Changes, Engine, LoadedMesh, Meshes, Placing, Revision};
use barro_inspect::{inspect_against, Against, PartBox, Report};
use barro_lang::Diagnostic;
use barro_mesh::export::{export, export_in_place, ExportOptions, Format, Piece};
use barro_mesh::import::{usual_up, Placement, Region};
use barro_mesh::library::Library;
use barro_render::outline::{self, Mask, OutlineError};
use barro_render::{
    part_color_name, png, render_compare, render_grid, render_grid_close, Mode, RenderOptions, View,
};
use barro_viewer::grading::{Answer, Candidate, Criterion, Sheet, MAX_CRITERIA, MAX_MODELS, SCALE};
use barro_viewer::{Viewer, ViewerOptions, DEFAULT_PORT};
use base64::Engine as _;
use clap::Parser;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, ServerCapabilities, ServerConfig};
use rmcp::{tool, tool_handler, tool_router, ServerHandler, ServiceExt};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// MCP server of Barro: an agent models organic shapes, looks at them,
/// measures them and exports them for 3D printing.
#[derive(Parser)]
#[command(name = "barro-mcp", version)]
struct Cli {
    /// Folder for exported files and the saved scene [default: a new folder in the temp directory]
    #[arg(long, value_name = "DIR")]
    out_dir: Option<PathBuf>,
    /// Also opens the live viewer on a local page
    #[arg(long)]
    viewer: bool,
    /// Port of the viewer
    #[arg(long, default_value_t = DEFAULT_PORT, requires = "viewer")]
    port: u16,
}

const INTRO: &str = "\
Barro models organic shapes for 3D printing from named parts joined smoothly; the engine turns them into a closed mesh. The language is in the description of `eval`; `guide` explains the groups of operations listed at the end of this text.

Model a cartoon unless the user asks for a realistic figure: big head, short soft body, thick limbs, few clear features.

How to work:
1. `eval` the main masses. Place parts with the anchors of other parts, not with computed coordinates.
2. Look: `view` gives front, side, three-quarter and top in one image. Judge proportions first (`mode: \"silhouette\"`). With pictures of the subject set by `reference`, `mode: \"match\"` shows where the outline is off.
3. `eval` only the parts that change. Go from big to small: masses, junctions, then what makes the subject recognisable (a face, paws, fingers, fins), then sculpting on the joined model. Read the `guide` of a group before its first operation.
4. Review before you stop: look closely at each small feature (`view` with `focus: \"mouth\"`, the name of its part), name the three things that most keep the model from looking like the subject, fix what `eval` can fix and `view` again. A defect you could list for the user is one to fix now.
5. `inspect` with the height in millimetres and fix what it lists. It only judges printing.
6. `export` when the views show a finished model and `inspect` has nothing to fix.

An error changes nothing in the scene. `history` compares revisions and goes back to one.

Tell the user when it matters: files go to a folder on the machine where this server runs (give the path if you cannot read it); the output is one solid shape, without colour, texture or rig.

";

/// Claude Code cuts the instructions of a server and the description of a tool
/// at this many characters, without telling the agent. So only the core of the
/// language reference goes into the description of `eval`; the instructions
/// list the groups of operations, and `guide` gives the text of each, which as
/// the result of a tool is not cut.
#[cfg(test)]
const CLIENT_LIMIT: usize = 4096;

/// The groups of operations `guide` explains. Each is the section of the
/// language reference with that heading, and its first paragraph is the line
/// of the list in the instructions. The words say that a line of a script
/// uses the group.
const TOPICS: &[(&str, &[&str])] = &[
    ("junctions", &["k[", "inward"]),
    ("deformations", &["bend(", "twist(", "taper(", "grab("]),
    (
        "brushes",
        &[
            "inflate(", "pinch(", "crease(", "layer(", "flatten(", "smooth(",
        ],
    ),
    ("relief", &["noise("]),
    ("coils", &["turns:", "amplitude"]),
    ("locks", &["lock(", "width"]),
    ("copies", &["copies:"]),
    ("meshes", &["mesh(", "offset(", "keep("]),
];

const GROUPS: &str = "\
## More operations

`guide` with the name of a group gives its parameters, limits and examples:

";

/// The sections of the reference, each with the topic it belongs to: its
/// heading in small letters when that is one of `TOPICS`.
fn sections() -> Vec<(Option<&'static str>, &'static str)> {
    let spec = barro_lang::SPEC;
    let mut starts: Vec<usize> = spec.match_indices("\n## ").map(|(at, _)| at + 1).collect();
    starts.insert(0, 0);
    starts.push(spec.len());
    starts
        .windows(2)
        .map(|pair| {
            let text = &spec[pair[0]..pair[1]];
            let heading = text.lines().next().unwrap_or_default();
            let name = heading.trim_start_matches("## ").to_lowercase();
            let topic = TOPICS
                .iter()
                .map(|(topic, _)| *topic)
                .find(|topic| heading.starts_with("## ") && *topic == name);
            (topic, text)
        })
        .collect()
}

/// The reference without the groups: what the description of `eval` carries.
fn core_spec() -> String {
    sections()
        .into_iter()
        .filter(|(topic, _)| topic.is_none())
        .map(|(_, text)| text)
        .collect()
}

/// The text of one group, as `guide` returns it.
fn topic_text(topic: &str) -> Option<&'static str> {
    sections()
        .into_iter()
        .find(|(name, _)| *name == Some(topic))
        .map(|(_, text)| text.trim_end())
}

/// The groups, one line each: the first paragraph of its section.
fn topic_list() -> String {
    let mut out = String::new();
    for (topic, _) in TOPICS {
        let summary = topic_text(topic)
            .and_then(|text| text.split("\n\n").nth(1))
            .unwrap_or_default();
        out += &format!("- \"{topic}\": {summary}\n");
    }
    out
}

/// The group a line of a script uses, when it uses one.
fn topic_of(line: &str) -> Option<&'static str> {
    let code = line.split('#').next().unwrap_or_default();
    TOPICS
        .iter()
        .find(|(_, words)| words.iter().any(|word| code.contains(word)))
        .map(|(topic, _)| *topic)
}

fn instructions() -> String {
    format!("{INTRO}{GROUPS}{}", topic_list())
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
struct EvalParams {
    /// Script in the Barro language: one `name = expression` per line.
    script: String,
    /// Replace the whole scene by this script instead of adding to it. Default false.
    #[serde(default)]
    replace: bool,
    /// Also return the image of the four views, as `view` does. Default false.
    #[serde(default)]
    view: bool,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
struct GuideParams {
    /// The group: "junctions", "deformations", "brushes", "relief", "coils", "locks", "copies" or "meshes". Leave out to list them.
    #[serde(default)]
    topic: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
struct ViewParams {
    /// Show only this part instead of the whole model.
    #[serde(default)]
    part: Option<String>,
    /// Look closely at this part, in place on the model: the four views are centred on it. For a brush (`crease`, `pinch`, ...), that is where its strokes are.
    #[serde(default)]
    focus: Option<String>,
    /// Side of each of the four views, in pixels (128 to 1024). Default 384.
    #[serde(default)]
    size: Option<u32>,
    /// What the image shows: "clay" (default, lit surface), "silhouette" (black on white, for proportions), "parts" (each named part in its own colour), "curvature" (bumps in red, creases in blue) or "match" (the outline of the model over the pictures set with `reference`).
    #[serde(default)]
    mode: Option<String>,
    /// Also draw, in grey, the meshes read with `mesh`. Default true; false shows the model alone.
    #[serde(default)]
    mesh: Option<bool>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
struct ReferenceParams {
    /// The picture: a PNG or JPEG file on the machine where this server runs. A relative path is looked for in the output folder first.
    #[serde(default)]
    file: Option<String>,
    /// Your word that the figures pass the check the look asks for. Needed, with `views`, to set.
    #[serde(default)]
    checked: Option<bool>,
    /// One word for each figure found, from left to right: "front", "left", "right", "back", or "skip" for a figure seen from another angle.
    #[serde(default)]
    views: Option<Vec<String>>,
    /// Forget every view that is set.
    #[serde(default)]
    clear: Option<bool>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
struct InspectParams {
    /// Height the piece will be printed at, in millimetres. Needed for sizes in mm and for the thin wall check, unless a mesh of the scene gives its real size with `mm`.
    #[serde(default)]
    height_mm: Option<f32>,
    /// Measure only this part instead of the whole model.
    #[serde(default)]
    part: Option<String>,
    /// Thinnest wall the printer makes, in millimetres. Default 1.2 (FDM).
    #[serde(default)]
    min_wall_mm: Option<f32>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
struct HistoryParams {
    /// "list" (default) shows the revisions; "diff" compares two; "revert" makes the scene what it was at `revision`.
    #[serde(default)]
    action: Option<String>,
    /// For "revert": the revision to go back to. For "diff": the older side (default: the one before the current).
    #[serde(default)]
    revision: Option<u32>,
    /// For "diff": the newer side (default: the current revision).
    #[serde(default)]
    against: Option<u32>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
struct ExportParams {
    /// File format: "stl" or "3mf" for printing (millimetres, Z up, sitting on the bed), "glb" or "obj" for other 3D programs (Y up).
    format: String,
    /// Height of the piece in millimetres. Width and depth follow. Leave it out when a mesh of the scene gives its real size with `mm`: the size comes from it.
    #[serde(default)]
    height_mm: Option<f32>,
    /// File name without extension. Default: the name of the model.
    #[serde(default)]
    name: Option<String>,
    /// Export only this part instead of the whole model: by itself, `height_mm` tall, unless `in_place` is true.
    #[serde(default)]
    part: Option<String>,
    /// With `part`: write it where it is in the model and at the scale of the whole model, so `height_mm` is the height of the whole model. Default false.
    #[serde(default)]
    in_place: Option<bool>,
    /// Write each shape of the scene that is not joined to another as an object of its own, in place and at the scale of the whole model: one named object for each in a "glb", "obj" or "3mf", one file for each in "stl". `resolution`, `cell_mm` and `triangles` are then for each of them. For a model printed in pieces, or hair kept apart from the head. Default false.
    #[serde(default)]
    each_part: Option<bool>,
    /// Mesh detail: grid cells along the longest side (32 to 512). Default 200.
    #[serde(default)]
    resolution: Option<u32>,
    /// Side of a grid cell in millimetres, instead of `resolution`: the same detail whatever the size of the piece, such as 0.4 for every part of a kit.
    #[serde(default)]
    cell_mm: Option<f32>,
    /// Most triangles in the file. Beyond it the mesh is thinned where the surface is flat, keeping the shape. Default 100000; 0 keeps every triangle.
    #[serde(default)]
    triangles: Option<usize>,
    /// Also write the meshes read with `mesh`, as one object with the model. Default false: they are what the model was built on, not the model. `height_mm` is then the height of both together.
    #[serde(default)]
    with_mesh: Option<bool>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
struct GradedModel {
    /// Name shown above the model, and the one its grades come back under.
    name: String,
    /// What the model is a version of, such as "mouse". Models of the same group share a row of the page, under that heading, and a name only has to be new within its group.
    #[serde(default)]
    group: Option<String>,
    /// A scene file in the Barro language (`.barro`). A relative path is looked for in the output folder first. A `mesh(...)` in it is read from the folder of the scene.
    #[serde(default)]
    file: Option<String>,
    /// The scene itself, instead of `file`. A `mesh(...)` in it is read from the output folder.
    #[serde(default)]
    script: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
struct WantedGrade {
    /// Name of the grade, such as "shape".
    name: String,
    /// What it measures and what a low and a high grade mean, shown to the user.
    #[serde(default)]
    description: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
struct GradeParams {
    /// The models to put side by side, 1 to 48. Leave out to read the answer for the models already there.
    #[serde(default)]
    models: Option<Vec<GradedModel>>,
    /// The grades the user gives to each model, 1 to 8. Needed with `models`.
    #[serde(default)]
    grades: Option<Vec<WantedGrade>>,
    /// Heading of the page, such as what the models are.
    #[serde(default)]
    title: Option<String>,
    /// Seconds to wait for the user to send the grades, up to 3600. Default 0 with `models`, 300 without.
    #[serde(default)]
    wait_s: Option<u32>,
}

struct State {
    engine: Engine,
    /// Told the agent where the viewer is yet?
    viewer_announced: bool,
    /// Scenes the agent got a picture of, as the whole model.
    seen: HashSet<String>,
    /// Asked the agent to review the shape yet?
    review_asked: bool,
    /// The groups whose `guide` the agent has read.
    guides: HashSet<&'static str>,
    /// Told the agent that the surface is sculpted yet?
    sculpting_told: bool,
    /// The sheet put up for grading: its number and the names of its grades.
    grading: Option<(u32, Vec<String>)>,
    /// The views of the reference: four at most, one for each side. They
    /// belong to the session, not to the scene: no revision holds them.
    references: Vec<Reference>,
}

/// One view of what the model should be.
#[derive(Clone)]
struct Reference {
    view: View,
    /// The figure, cut to its box.
    mask: Mask,
    /// Name of the file it came from.
    file: String,
}

/// A picture at a size worth sending: at most 1024 pixels on its longer side.
fn for_agent(picture: image::RgbImage) -> image::RgbImage {
    const LONG: u32 = 1024;
    let long = picture.width().max(picture.height());
    if long <= LONG {
        return picture;
    }
    image::imageops::resize(
        &picture,
        (picture.width() * LONG / long).max(1),
        (picture.height() * LONG / long).max(1),
        image::imageops::FilterType::Triangle,
    )
}

fn refused(error: &OutlineError) -> CallToolResult {
    failure(format!("error: {error}\n  fix: {}", error.help()))
}

const MATCH_LEGEND: &str = "image: one tile for each view of the reference, the model drawn from that side. Grey: reference and model agree. Red: the reference has figure here and the model does not (clay is missing). Blue: the model has figure here and the reference does not (clay in excess). Heights (y) and sizes are in the units of the script. The outline says nothing about what is inside it: judge eyes, mouths and creases with the other modes.";

#[derive(Clone)]
struct Barro {
    state: Arc<Mutex<State>>,
    out_dir: Arc<PathBuf>,
    /// Reads the meshes of the scenes, and keeps their fields.
    meshes: Arc<dyn Meshes>,
    /// The output folder is the default one in the temp directory.
    temporary: bool,
    viewer: Option<Viewer>,
    /// The tools this server offers: `grade` only with the viewer.
    router: ToolRouter<Self>,
    started: Instant,
}

fn text(result: impl Into<String>) -> CallToolResult {
    CallToolResult::success(vec![ContentBlock::text(result)])
}

fn failure(result: impl Into<String>) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(result)])
}

const EMPTY_SCENE: &str = "error: the scene is empty\n  fix: define a part first with `eval`";

/// One diagnostic in a few plain lines: where, what, how to fix.
fn describe(diagnostic: &Diagnostic) -> String {
    let mut place = Vec::new();
    if let Some(line) = diagnostic.line {
        place.push(format!("line {line}"));
    }
    if let Some(part) = &diagnostic.part {
        place.push(format!("part `{part}`"));
    }
    let kind = match diagnostic.severity {
        barro_lang::Severity::Error => "error",
        barro_lang::Severity::Warning => "warning",
    };
    let mut out = if place.is_empty() {
        format!("{kind}: {}", diagnostic.message)
    } else {
        format!("{kind} ({}): {}", place.join(", "), diagnostic.message)
    };
    if let Some(help) = &diagnostic.help {
        out += &format!("\n  fix: {help}");
    }
    out
}

fn model_of(revision: &Revision) -> String {
    match revision.roots.as_slice() {
        [] if !revision.references.is_empty() => "a mesh to build on and no model yet".to_string(),
        [] => "the scene has no shape".to_string(),
        [one] => format!("model `{one}`"),
        many => format!("{} separate shapes, no single model", many.len()),
    }
}

/// A model with enough parts for detail to have begun, joined, and with no
/// sculpting in it: the moment to say that the surface is sculpted.
fn wants_sculpting(revision: &Revision) -> bool {
    let shapes = revision.nodes.iter().flatten().count();
    let sculpted = revision
        .scene
        .lines()
        .any(|line| matches!(topic_of(line), Some("brushes" | "deformations" | "relief")));
    shapes >= 8 && revision.roots.len() == 1 && revision.scene.contains("blend(") && !sculpted
}

fn describe_revision(revision: &Revision) -> String {
    let mut out = format!("revision {}: {}", revision.id, model_of(revision));
    if let Some(program) = &revision.program {
        let bounds = program.bounds();
        let size = bounds.size();
        out += &format!(
            "\nsize: about {:.2} wide (X), {:.2} tall (Y), {:.2} deep (Z); y from {:.2} to {:.2}",
            size.x, size.y, size.z, bounds.min.y, bounds.max.y
        );
    }
    out += &format!("\nparts: {}", revision.parts.join(", "));
    for mesh in &revision.meshes {
        let [w, h, d] = mesh.size;
        out += &format!(
            "\nmesh `{}`: {} ({} triangles, {} bytes, hash {}), here {w:.2} wide, {h:.2} tall, {d:.2} deep; 1 unit here is {:.4} of the file, whose {} is up (`up`); nothing thinner than {:.4} is kept (`detail`){}. ",
            mesh.part, mesh.file, mesh.triangles, mesh.bytes, mesh.hash, mesh.unit, mesh.up_name(), mesh.cell, mesh.region_note()
        );
        out += &if revision.references.contains(&mesh.part) {
            format!(
                "It is a reference, in grey: build on it (`{0}.top`, `on: {0}`) and measure against it; it is not part of the model. Work on the mesh itself (`inflate({0}, ...)`, `blend({0}, ...)`) and it becomes clay",
                mesh.part
            )
        } else {
            "The model is made of it: it is clay, a part like any other, and is exported as it is kept here, without the detail under a cell and without the triangles, UVs or rig of the file".to_string()
        };
        if let Some(scale) = mesh.mm_per_unit {
            out += &format!(
                ". It gives its real size (`mm`): 1 unit is {scale:.4} mm, so `inspect` and `export` need no `height_mm`"
            );
        }
    }
    for warning in &revision.warnings {
        out += "\n";
        out += &describe(warning);
    }
    out
}

/// Says in a few words whether the mesh is ready to slice.
/// Writes one part, or each shape of the scene, where it is in the model:
/// what `--in-place` and `--each-part` of the command line do.
fn export_parts(
    revision: &Revision,
    params: &ExportParams,
    path: &Path,
    options: ExportOptions,
) -> Result<String, String> {
    let whole = revision.program_of(None).map_err(|d| describe(&d))?;
    if let Some(conflict) = params
        .height_mm
        .and_then(|given| revision.other_height(&whole, given, "`height_mm`"))
    {
        return Err(conflict);
    }
    let names: Vec<&str> = match &params.part {
        Some(part) => vec![part.as_str()],
        None => revision.roots.iter().map(String::as_str).collect(),
    };
    let mut programs = Vec::with_capacity(names.len());
    for name in &names {
        programs.push(revision.program_of(Some(name)).map_err(|d| describe(&d))?);
    }
    let pieces: Vec<Piece> = names
        .iter()
        .zip(&programs)
        .map(|(name, program)| Piece { name, program })
        .collect();
    let done = export_in_place(&pieces, &whole, path, options)
        .map_err(|e| format!("error: could not export to {}: {e}", path.display()))?;
    let mut out = String::new();
    for file in &done.files {
        out += &format!("wrote {}\n", file.display());
    }
    let (mut open, mut pinched) = (false, false);
    for (name, report) in &done.parts {
        out += &format!(
            "part `{name}`: {:.1} x {:.1} x {:.1} mm (width, depth, height), {} triangles{}, {}\n",
            report.size_mm[0],
            report.size_mm[1],
            report.size_mm[2],
            report.triangles,
            report
                .thinned_from
                .map(|from| format!(" (thinned from {from})"))
                .unwrap_or_default(),
            closure(report)
        );
        open |= report.open_edges > 0;
        pinched |= report.pinched_edges > 0;
    }
    out += &format!(
        "{} in place, at {:.4} mm per unit: put together they are the model",
        match done.parts.len() {
            1 => "1 part".to_string(),
            n => format!("{n} parts"),
        },
        done.mm_per_unit
    );
    if open {
        out += "\n  fix: export again with a smaller `cell_mm` or a higher `resolution`, or thicken the thinnest parts";
    } else if pinched {
        out += "\n  fix: slicers usually repair this; another `resolution` usually removes it";
    }
    if params.each_part == Some(true) && done.parts.len() == 1 {
        out += &format!(
            "\nnote: the scene is one shape, `{}`: `each_part` writes the shapes that are not joined to another",
            names[0]
        );
    }
    Ok(out)
}

fn closure(report: &barro_mesh::export::Report) -> String {
    let loose = report
        .loose()
        .map(|loose| format!(", {loose}"))
        .unwrap_or_default();
    closed(report) + &loose
}

fn closed(report: &barro_mesh::export::Report) -> String {
    if report.open_edges > 0 {
        format!(
            "NOT watertight: {} open edges, a slicer may refuse it",
            report.open_edges
        )
    } else if report.pinched_edges > 0 {
        format!(
            "closed, but the surface touches itself along {} edges",
            report.pinched_edges
        )
    } else {
        "watertight".to_string()
    }
}

/// A file name that stays inside the output folder whatever was asked.
fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    if cleaned.chars().all(|c| c == '_') {
        "model".to_string()
    } else {
        cleaned
    }
}

/// Said once, when the model first has nothing to fix for printing: agents
/// tend to export right after that.
const REVIEW: &str = "before exporting, review the shape, which this check does not judge: look at the last views and name the three things that most keep the model from looking like the subject; fix what `eval` can fix, `view` again, then export";

const GRID_LEGEND: &str = "views: front (top left), right side (top right), three-quarter (bottom left), top (bottom right). All four at the same scale. Y is up; in the front view +X is to the right.";

fn grid_image(
    revision: &Revision,
    part: Option<&str>,
    size: u32,
    mode: Mode,
) -> Result<Vec<u8>, String> {
    Ok(grid_image_close(revision, part, None, size, mode, true)?.0)
}

/// The four views, of everything or close around the part `focus`; then also
/// how many times closer that is.
fn grid_image_close(
    revision: &Revision,
    part: Option<&str>,
    focus: Option<&str>,
    size: u32,
    mode: Mode,
    meshes: bool,
) -> Result<(Vec<u8>, Option<f32>), String> {
    let program = if meshes {
        revision.shown_of(part)
    } else {
        revision.program_of(part)
    }
    .map_err(|diagnostic| describe(&diagnostic))?;
    let options = RenderOptions {
        size,
        supersample: 2,
        mode,
    };
    let Some(focus) = focus else {
        return Ok((png(&render_grid(&program, options)), None));
    };
    let place = revision
        .region_of(focus)
        .map_err(|diagnostic| describe(&diagnostic))?;
    let (image, closer) = render_grid_close(&program, options, &place);
    Ok((png(&image), Some(closer)))
}

/// What the colours of a mode mean, for the text next to the image.
fn mode_legend(revision: &Revision, mode: Mode) -> String {
    match mode {
        Mode::Clay => String::new(),
        Mode::Silhouette => " Silhouette: only the outline, to judge proportions.".to_string(),
        Mode::Curvature => {
            " Curvature: red is a bump or ridge, blue is a crease or dent, grey is smooth. A blue line where two parts meet means the junction is sharp: raise `k`."
                .to_string()
        }
        Mode::Parts => {
            let legend: Vec<String> = revision
                .parts
                .iter()
                .enumerate()
                .filter(|(i, name)| {
                    revision.nodes[*i].is_some() && !revision.references.contains(name)
                })
                .map(|(i, name)| format!("{name} = {}", part_color_name(i as u16)))
                .collect();
            format!(
                " Colour by part ({}); colours repeat after twelve parts.",
                legend.join(", ")
            )
        }
    }
}

/// What the grey in an image is, when the meshes that were read are in it.
fn mesh_legend(revision: &Revision, drawn: bool) -> String {
    if !drawn || revision.references.is_empty() {
        return String::new();
    }
    format!(
        " Grey is what `mesh` read ({}): it is built on and measured against, and is not part of the model; `mesh: false` hides it.",
        revision.references.join(", ")
    )
}

fn image(png: &[u8]) -> ContentBlock {
    ContentBlock::image(
        base64::engine::general_purpose::STANDARD.encode(png),
        "image/png",
    )
}

/// Measures the model of `revision`, or one of its parts.
fn measure(
    revision: &Revision,
    part: Option<&str>,
    options: barro_inspect::Options,
) -> Result<Report, String> {
    let program = revision
        .program_of(part)
        .map_err(|diagnostic| describe(&diagnostic))?;
    if let Some(conflict) = options
        .height_mm
        .and_then(|given| revision.other_height(&program, given, "`height_mm`"))
    {
        return Err(conflict);
    }
    let options = barro_inspect::Options {
        mm_per_unit: revision.mm_per_unit,
        ..options
    };
    let parts: Vec<PartBox> = revision
        .parts
        .iter()
        .zip(&revision.nodes)
        .filter_map(|(name, node)| {
            Some(PartBox {
                name: name.clone(),
                bounds: node.as_ref()?.bounds(),
            })
        })
        .filter(|listed| part.is_none_or(|only| only == listed.name))
        .collect();
    let against = revision.against(part).map(|program| Against {
        program,
        names: &revision.references,
    });
    inspect_against(&program, &revision.parts, &parts, options, against)
        .ok_or_else(|| "error: the model has no surface to measure".to_string())
}

fn list_changes(changes: &Changes) -> String {
    let mut lines = Vec::new();
    for (label, names) in [
        ("added", &changes.added),
        ("removed", &changes.removed),
        ("redefined", &changes.redefined),
    ] {
        if !names.is_empty() {
            lines.push(format!("{label}: {}", names.join(", ")));
        }
    }
    if lines.is_empty() {
        "the two scenes are the same".to_string()
    } else {
        lines.join("\n")
    }
}

#[tool_router]
impl Barro {
    #[tool(
        description = "Runs a script on the scene. All or nothing: on an error the scene does not change and the answer says what to fix. Send only the parts that change."
    )]
    async fn eval(&self, Parameters(params): Parameters<EvalParams>) -> CallToolResult {
        let input = json!(params);
        let this = self.clone();
        self.run("eval", input, move || {
            let (result, announce, unread, tell) = {
                let mut state = this.state.lock().unwrap_or_else(|e| e.into_inner());
                let result = if params.replace {
                    state.engine.load(&params.script)
                } else {
                    state.engine.eval(&params.script)
                };
                let announce = result.is_ok() && !state.viewer_announced;
                state.viewer_announced |= announce;
                let unread: Vec<&str> = TOPICS
                    .iter()
                    .map(|(topic, _)| *topic)
                    .filter(|topic| !state.guides.contains(topic))
                    .collect();
                let tell = match &result {
                    Ok(revision) => {
                        !state.sculpting_told
                            && unread.contains(&"brushes")
                            && wants_sculpting(revision)
                    }
                    Err(_) => false,
                };
                state.sculpting_told |= tell;
                (result, announce, unread, tell)
            };
            let revision = match result {
                Ok(revision) => revision,
                Err(errors) => {
                    let mut out: Vec<String> = errors.iter().map(describe).collect();
                    // An error in an operation of a group not read yet points to it.
                    let mut topics: Vec<&str> = errors
                        .iter()
                        .filter_map(|error| {
                            let line = error.line?.checked_sub(1)? as usize;
                            topic_of(params.script.lines().nth(line)?)
                        })
                        .filter(|topic| unread.contains(topic))
                        .collect();
                    topics.sort_unstable();
                    topics.dedup();
                    for topic in topics {
                        out.push(format!(
                            "parameters and examples: guide(topic: \"{topic}\")"
                        ));
                    }
                    out.push("the scene did not change".to_string());
                    return failure(out.join("\n"));
                }
            };
            let mut out = describe_revision(&revision);
            if tell {
                out += "\nnote: what belongs to the surface (cheeks, a brow, the line of a mouth, a plate) is sculpted on the joined model, not built from more small shapes: guide(topic: \"brushes\") shows how";
            }
            this.save_scene(&revision, &mut out);
            if let (true, Some(url)) = (announce, this.viewer.as_ref().map(Viewer::url)) {
                out += &format!(
                    "\nlive viewer: {url} (a page only reachable from the machine where this server runs; tell the user)"
                );
            }
            if !params.view || revision.program.is_none() {
                return text(out);
            }
            match grid_image(&revision, None, 384, Mode::Clay) {
                Ok(png) => {
                    this.mark_seen(&revision);
                    CallToolResult::success(vec![
                        ContentBlock::text(format!("{out}\n{GRID_LEGEND}")),
                        image(&png),
                    ])
                }
                Err(e) => text(format!("{out}\n{e}")),
            }
        })
        .await
    }

    #[tool(
        description = "Gives the part of the language reference on one group of operations, with parameters, limits and examples: \"junctions\" (a fillet that changes from place to place), \"deformations\" (`bend`, `twist`, `taper`, `grab`), \"brushes\" (`inflate`, `pinch`, `crease`, `layer`, `flatten`, `smooth`), \"relief\" (`noise` and its patterns), \"coils\" (a `sweep` wound around its line, as a coil or a flat wave, with `turns` and `amplitude`), \"locks\" (`lock`, strands side by side, and a `sweep` with `width`, a flat band), \"copies\" (a `sweep` or a `lock` repeated about an axis, with variation) or \"meshes\" (`mesh`, a model made elsewhere to build on, with `offset` and `keep` for a piece that fits it). Read a group before the first use of one of its operations. Without `topic`, lists the groups."
    )]
    async fn guide(&self, Parameters(params): Parameters<GuideParams>) -> CallToolResult {
        let input = json!(params);
        let wanted = params.topic.map(|topic| topic.trim().to_lowercase());
        let result = match wanted.as_deref() {
            None | Some("") => text(format!(
                "groups of operations, each read with guide(topic: \"name\"):\n{}",
                topic_list()
            )),
            Some(wanted) => {
                let found = TOPICS
                    .iter()
                    .map(|(topic, _)| *topic)
                    .find(|topic| *topic == wanted)
                    .and_then(|topic| Some((topic, topic_text(topic)?)));
                match found {
                    Some((topic, reference)) => {
                        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                        state.guides.insert(topic);
                        text(reference)
                    }
                    None => failure(format!(
                        "error: there is no group `{wanted}`\n  fix: one of\n{}",
                        topic_list()
                    )),
                }
            }
        };
        self.log("guide", input, &result, Instant::now());
        result
    }

    #[tool(
        description = "Shows the model as one image with four views at the same scale: front, right side, three-quarter and top. Use it after every meaningful change. `focus` looks closely at one part in place, to check a small feature such as a mouth or an eye; `part` shows a single part alone; `mode` picks silhouette, colour by part or curvature instead of the lit surface, or \"match\", which lays the outline of the model over the pictures set with `reference` and lists where they differ.",
        annotations(read_only_hint = true)
    )]
    async fn view(&self, Parameters(params): Parameters<ViewParams>) -> CallToolResult {
        let input = json!(params);
        let Some(revision) = self.current() else {
            return failure(EMPTY_SCENE);
        };
        let mode = match params.mode.as_deref().map(str::trim) {
            Some(name) if name.eq_ignore_ascii_case("match") => {
                return self.view_match(revision, params).await
            }
            None | Some("") => Mode::Clay,
            Some(name) => match Mode::from_name(name) {
                Some(mode) => mode,
                None => {
                    return failure(format!(
                        "error: unknown mode `{name}`\n  fix: use \"clay\", \"silhouette\", \"parts\", \"curvature\" or \"match\""
                    ))
                }
            },
        };
        let size = params.size.unwrap_or(384).clamp(128, 1024);
        let this = self.clone();
        self.run("view", input, move || {
            let focus = params.focus.as_deref().map(str::trim).filter(|f| !f.is_empty());
            let meshes = params.mesh.unwrap_or(true);
            match grid_image_close(&revision, params.part.as_deref(), focus, size, mode, meshes) {
                Ok((png, closer)) => {
                    if params.part.is_none() && focus.is_none() {
                        this.mark_seen(&revision);
                    }
                    let what = match &params.part {
                        Some(part) => format!("part `{part}`"),
                        None => format!("revision {}", revision.id),
                    };
                    let what = match (focus, closer) {
                        (Some(focus), Some(closer)) => format!(
                            "{what}, close on `{focus}` ({closer:.1} times closer than the whole model; the four views are centred on it, and in some of them another part may be in front)"
                        ),
                        _ => what,
                    };
                    CallToolResult::success(vec![
                        ContentBlock::text(format!(
                            "{what}. {GRID_LEGEND}{}{}",
                            mode_legend(&revision, mode),
                            mesh_legend(&revision, params.part.is_none() && meshes)
                        )),
                        image(&png),
                    ])
                }
                Err(e) => failure(e),
            }
        })
        .await
    }

    #[tool(
        description = "Takes pictures of what the model should be, so that `view` with `mode: \"match\"` can compare outlines. It is for 3D renders of one object seen straight from the front, the left, the right or the back, on a plain or transparent background: one sheet with several views in a row, or one file for each view. Not for drawings, photographs or any other angle.\n\nThe picture must be a PNG or JPEG file on the machine where this server runs: give its path in `file`. A picture the user only pasted into the chat cannot be read: ask them to save it and say where.\n\nTwo calls, so that you look before you set:\n1. `reference(file: \"sheet.png\")` only shows: the picture, with a number over each figure found, and the check to make.\n2. `reference(file: \"sheet.png\", checked: true, views: [\"front\", \"right\", \"back\"])` sets them: one word for each figure, from left to right, and \"skip\" for a figure from another angle. It answers with each outline as it was read and with the proportions of each view as numbers: take the sizes of the first masses from those numbers, widths from the front and depths from the side.\n\nLeft and right are named by where the figure faces in the picture: in \"right\" it faces the left edge (the side view of `view`), in \"left\" the right edge. A set needs three or four different views and can come from several files; a view set again replaces the one before. Only set figures that are renders of the same object in the same pose: when they are not, tell the user why and model from what you see.\n\n`reference()` says what is set; `reference(clear: true)` forgets it. The set belongs to the session: `history` does not change it."
    )]
    async fn reference(&self, Parameters(params): Parameters<ReferenceParams>) -> CallToolResult {
        let input = json!(params);
        let this = self.clone();
        self.run("reference", input, move || this.reference_call(params))
            .await
    }

    #[tool(
        description = "Measures the model and checks it for printing: size, volume, pieces that do not touch, thinnest wall, places that would print in mid-air, parts that need supports, whether it stands on the bed, symmetry and the place and size of every part. Give `height_mm` to get millimetres and the thin wall check; a scene whose mesh gives its real size (`mm`) needs none. `issues` lists what to fix; empty means ready to export. `notes` are for the person who prints, not defects. A scene with `target display` is not checked for printing.",
        annotations(read_only_hint = true)
    )]
    async fn inspect(&self, Parameters(params): Parameters<InspectParams>) -> CallToolResult {
        let input = json!(params);
        let Some(revision) = self.current() else {
            return failure(EMPTY_SCENE);
        };
        if let Some(height) = params.height_mm {
            if !(height.is_finite() && height > 0.0 && height <= 2000.0) {
                return failure(format!(
                    "error: `height_mm` must be between 0 and 2000, got {height}\n  fix: give the height of the printed piece, such as 80"
                ));
            }
        }
        let options = barro_inspect::Options {
            height_mm: params.height_mm,
            min_wall_mm: params
                .min_wall_mm
                .filter(|w| w.is_finite() && *w > 0.0)
                .unwrap_or(barro_inspect::DEFAULT_MIN_WALL_MM),
            print: revision.target == barro_core::Target::Print,
            ..barro_inspect::Options::default()
        };
        let this = self.clone();
        self.run("inspect", input, move || {
            let report = match measure(&revision, params.part.as_deref(), options) {
                Ok(report) => report,
                Err(e) => return failure(e),
            };
            let mut out = match report.issues.len() {
                0 if !report.print_checks => "nothing to fix (the scene says `target display`: nothing about printing was checked; `target print` turns the checks on)".to_string(),
                0 if params.part.is_none() && this.ask_for_review() => format!("nothing to fix for printing\n{REVIEW}"),
                0 => "nothing to fix for printing (this does not say the model looks finished: check the views)".to_string(),
                1 => "1 thing to fix:".to_string(),
                n => format!("{n} things to fix:"),
            };
            for issue in &report.issues {
                out += &format!("\n- {issue}");
            }
            for note in &report.notes {
                out += &format!("\nnote: {note}");
            }
            if let Some(mesh) = revision.meshes.iter().find(|m| m.mm_per_unit.is_some()) {
                out += &format!(
                    "\nnote: the millimetres come from `{}`, which gives its real size with `mm`",
                    mesh.part
                );
            } else if params.height_mm.is_none() && report.print_checks {
                out += "\nnote: without `height_mm` sizes are in model units and thin walls are not checked";
            }
            let json = serde_json::to_string(&report).unwrap_or_default();
            text(format!("{out}\n{json}"))
        })
        .await
    }

    #[tool(
        description = "The revisions of the scene. \"list\" shows them with what each one changed; \"diff\" compares two (image of both at the same scale, parts that changed, size and volume); \"revert\" makes the scene what it was at a revision, as a new revision, so nothing is lost."
    )]
    async fn history(&self, Parameters(params): Parameters<HistoryParams>) -> CallToolResult {
        let input = json!(params);
        let this = self.clone();
        self.run("history", input, move || {
            match params.action.as_deref().map(str::trim).unwrap_or("list") {
                "" | "list" => this.history_list(),
                "revert" => this.history_revert(params.revision),
                "diff" => this.history_diff(params.revision, params.against),
                other => failure(format!(
                    "error: unknown action `{other}`\n  fix: use \"list\", \"diff\" or \"revert\""
                )),
            }
        })
        .await
    }

    #[tool(
        description = "Writes the model as a mesh file, scaled to the given height in millimetres (or to the real size a mesh of the scene gives with `mm`), and reports where it is, its size and whether it is watertight. \"stl\" and \"3mf\" are ready for a slicer. Run `inspect` first."
    )]
    async fn export(&self, Parameters(params): Parameters<ExportParams>) -> CallToolResult {
        let input = json!(params);
        let Some(revision) = self.current() else {
            return failure(EMPTY_SCENE);
        };
        let Some(format) = Format::from_extension(params.format.trim().trim_start_matches('.'))
        else {
            return failure(format!(
                "error: unknown format `{}`\n  fix: use \"stl\", \"3mf\", \"glb\" or \"obj\"",
                params.format
            ));
        };
        let height_mm = match (params.height_mm, revision.mm_per_unit) {
            (Some(height), _) if !(height.is_finite() && height > 0.0 && height <= 2000.0) => {
                return failure(format!(
                    "error: `height_mm` must be between 0 and 2000, got {height}\n  fix: give the height of the printed piece, such as 80"
                ));
            }
            (Some(height), _) => height,
            // The size comes from the mesh: see `mm_per_unit` below.
            (None, Some(_)) => 0.0,
            (None, None) => {
                return failure(
                    "error: `height_mm` is missing\n  fix: give the height of the printed piece, such as 80; only a scene with a mesh that gives its real size, with `mm`, needs none",
                );
            }
        };
        let name = params
            .name
            .clone()
            .or_else(|| params.part.clone())
            .or_else(|| revision.roots.first().cloned())
            .unwrap_or_default();
        let path = self
            .out_dir
            .join(format!("{}.{}", safe_name(&name), format.extension()));
        let options = ExportOptions {
            format,
            height_mm,
            mm_per_unit: revision.mm_per_unit,
            resolution: params.resolution.unwrap_or(200).clamp(32, 512),
            cell_mm: params.cell_mm,
            max_triangles: Some(params.triangles.unwrap_or(100_000)).filter(|t| *t > 0),
        };
        let (each_part, in_place) = (
            params.each_part == Some(true),
            params.in_place == Some(true),
        );
        // The same pairs the command line refuses.
        let clash = if params.cell_mm.is_some() && params.resolution.is_some() {
            Some(
                "`cell_mm` and `resolution` both say how fine the mesh is\n  fix: give one of them",
            )
        } else if each_part && params.part.is_some() {
            Some("`each_part` writes every shape of the scene, and `part` names one\n  fix: give `part` with `in_place: true` for one part in its place, or `each_part` alone for all of them")
        } else if in_place && params.part.is_none() {
            Some("`in_place` needs the `part` to write\n  fix: name it in `part`, or use `each_part: true` for every shape of the scene")
        } else if params.with_mesh == Some(true) && (each_part || in_place) {
            Some("`with_mesh` writes the model and its meshes as one object, which `each_part` and `in_place` do not\n  fix: leave `with_mesh` out")
        } else {
            None
        };
        if let Some(clash) = clash {
            return failure(format!("error: {clash}"));
        }
        if each_part || in_place {
            let name = params
                .name
                .clone()
                .or_else(|| params.part.clone())
                .unwrap_or_else(|| "parts".to_string());
            let path = self
                .out_dir
                .join(format!("{}.{}", safe_name(&name), format.extension()));
            let temporary = self.temporary;
            let unseen = !self.was_seen(&revision);
            return self
                .run("export", input, move || {
                    let mut out = match export_parts(&revision, &params, &path, options) {
                        Ok(out) => out,
                        Err(why) => return failure(why),
                    };
                    if unseen {
                        out += &format!(
                            "\nwarning: nobody has looked at revision {}, the one in this file\n  fix: `view` it, and export again if something has to change",
                            revision.id
                        );
                    }
                    if temporary {
                        out += "\nnote: this is a temporary folder that the system may clean; copy the file somewhere the user keeps things, or tell them the path";
                    }
                    text(out)
                })
                .await;
        }
        let temporary = self.temporary;
        let unseen = params.part.is_none() && !self.was_seen(&revision);
        self.run("export", input, move || {
            let together = params.with_mesh == Some(true) && !revision.references.is_empty();
            let program = if together {
                revision.shown_of(params.part.as_deref())
            } else {
                revision.program_of(params.part.as_deref())
            };
            let program = match program {
                Ok(program) => program,
                Err(diagnostic) => return failure(describe(&diagnostic)),
            };
            if let Some(conflict) = params
                .height_mm
                .and_then(|given| revision.other_height(&program, given, "`height_mm`"))
            {
                return failure(conflict);
            }
            match export(&program, &path, options) {
                Ok(report) => {
                    let mut out = format!(
                        "wrote {}\nsize: {:.1} x {:.1} x {:.1} mm (width, depth, height)\n{} triangles{}, {} bytes, {}",
                        path.display(),
                        report.size_mm[0],
                        report.size_mm[1],
                        report.size_mm[2],
                        report.triangles,
                        report
                            .thinned_from
                            .map(|from| format!(" (thinned from {from})"))
                            .unwrap_or_default(),
                        report.bytes,
                        closure(&report)
                    );
                    if report.open_edges > 0 {
                        out += "\n  fix: export again with a higher `resolution`, or thicken the thinnest parts";
                    } else if report.pinched_edges > 0 {
                        out += "\n  fix: slicers usually repair this; another `resolution` usually removes it";
                    }
                    if together && params.part.is_none() {
                        let coarsest = revision
                            .meshes
                            .iter()
                            .filter(|m| revision.references.contains(&m.part))
                            .map(|m| m.cell)
                            .fold(0.0, f32::max);
                        out += &format!(
                            "\nnote: the file also holds {}, as it is kept here: nothing of it thinner than {:.3} units is there. For its every detail, join this piece to the original file in the program that made it",
                            revision.references.join(", "),
                            coarsest
                        );
                    } else if !revision.references.is_empty() && params.part.is_none() {
                        out += &format!(
                            "\nnote: {} is not in the file: it is what the model was built on. `with_mesh: true` writes both together",
                            revision.references.join(", ")
                        );
                    }
                    if revision.roots.len() > 1 && params.part.is_none() {
                        out += &format!(
                            "\nwarning: the file holds {} separate shapes; join them with `blend` for one piece",
                            revision.roots.len()
                        );
                    }
                    if unseen {
                        out += &format!(
                            "\nwarning: nobody has looked at revision {}, the one in this file\n  fix: `view` it, and export again if something has to change",
                            revision.id
                        );
                    }
                    if temporary {
                        out += "\nnote: this is a temporary folder that the system may clean; copy the file somewhere the user keeps things, or tell them the path";
                    }
                    text(out)
                }
                Err(e) => failure(format!("error: could not export to {}: {e}", path.display())),
            }
        })
        .await
    }

    #[tool(
        description = "Asks the user to grade models side by side. With `models` (each a name and a scene `file`) and `grades` (the names of the grades wanted, each with an optional description), puts them all on one page of the live viewer, models of the same `group` in the same row, where the user turns the models, gives every grade from 1 to 5 in steps of 0.5, writes notes and sends. Give the user the address it returns. Called without `models`, waits for the answer and returns it; a grade the user left out comes back as not graded. New models replace the ones on the page."
    )]
    async fn grade(&self, Parameters(params): Parameters<GradeParams>) -> CallToolResult {
        let input = json!(params);
        let started = Instant::now();
        let result = self.ask_or_read(params).await;
        self.log("grade", input, &result, started);
        result
    }
}

/// One grade as people write it: `4`, `3.5`.
fn grade_text(grade: Option<f32>) -> String {
    match grade {
        Some(grade) if grade.fract() == 0.0 => format!("{grade:.0}"),
        Some(grade) => format!("{grade:.1}"),
        None => "not graded".to_string(),
    }
}

/// What the user sent, for the agent: a line for each model, then the same as JSON.
fn describe_answer(answer: &Answer, criteria: &[String]) -> String {
    let mut out = format!(
        "the user graded {} (from {} to {}, higher is better)",
        match answer.models.len() {
            1 => "1 model".to_string(),
            n => format!("{n} models"),
        },
        SCALE.0,
        SCALE.1
    );
    for model in &answer.models {
        let grades: Vec<String> = criteria
            .iter()
            .zip(&model.grades)
            .map(|(name, grade)| format!("{name} {}", grade_text(*grade)))
            .collect();
        let group = model.group.as_ref().map(|g| format!("{g} / "));
        out += &format!(
            "\n{}{}: {}",
            group.unwrap_or_default(),
            model.name,
            grades.join(", ")
        );
        if !model.note.is_empty() {
            out += &format!("\n  note: {}", model.note);
        }
    }
    if !answer.comment.is_empty() {
        out += &format!("\ncomment: {}", answer.comment);
    }
    let models: Vec<serde_json::Value> = answer
        .models
        .iter()
        .map(|model| {
            let grades: serde_json::Map<String, serde_json::Value> = criteria
                .iter()
                .zip(&model.grades)
                .map(|(name, grade)| (name.clone(), json!(grade)))
                .collect();
            json!({ "name": model.name, "group": model.group, "grades": grades, "note": model.note })
        })
        .collect();
    format!(
        "{out}\n{}",
        json!({ "models": models, "comment": answer.comment })
    )
}

impl Barro {
    /// `grade`: puts a sheet up when there are models, then waits for the answer.
    async fn ask_or_read(&self, params: GradeParams) -> CallToolResult {
        let Some(viewer) = self.viewer.clone() else {
            return failure(
                "error: grading needs the live viewer\n  fix: start the server with `--viewer`",
            );
        };
        let asking = params.models.is_some();
        let mut out = String::new();
        if let Some(models) = params.models {
            let this = self.clone();
            let (grades, title) = (params.grades.unwrap_or_default(), params.title);
            let sheet =
                tokio::task::spawn_blocking(move || this.sheet(models, grades, title)).await;
            let sheet = match sheet {
                Ok(Ok(sheet)) => sheet,
                Ok(Err(why)) => return failure(format!("{why}\nnothing was put on the page")),
                Err(e) => return failure(format!("internal error: {e}")),
            };
            let criteria: Vec<String> = sheet.criteria.iter().map(|c| c.name.clone()).collect();
            let count = sheet.models.len();
            let id = viewer.ask(sheet);
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.grading = Some((id, criteria));
            out = format!(
                "{count} {} to grade at {} (a page only reachable from the machine where this server runs)\ngive the user that address and ask them to grade and press \"Send to the agent\"",
                if count == 1 { "model is" } else { "models are" },
                viewer.grading_url()
            );
        }
        let criteria = {
            let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            match &state.grading {
                Some((id, criteria)) if viewer.asked() == Some(*id) => criteria.clone(),
                _ => {
                    return failure(
                        "error: there are no models on the grading page\n  fix: call `grade` with `models` and `grades` first",
                    )
                }
            }
        };
        let wait = params
            .wait_s
            .unwrap_or(if asking { 0 } else { 300 })
            .min(3600);
        match viewer.answer(Duration::from_secs(wait.into())).await {
            Some(answer) => text(describe_answer(&answer, &criteria)),
            None if asking => text(format!(
                "{out}\nthen call `grade` without `models` to read the answer; it waits for it"
            )),
            None => text(format!(
                "the user has not sent the grades yet (waited {wait} s) at {}\ncall `grade` again without `models` to keep waiting, or ask the user",
                viewer.grading_url()
            )),
        }
    }

    /// Builds every model of a sheet. An error names the model it is in.
    fn sheet(
        &self,
        models: Vec<GradedModel>,
        grades: Vec<WantedGrade>,
        title: Option<String>,
    ) -> Result<Sheet, String> {
        if models.is_empty() || models.len() > MAX_MODELS {
            return Err(format!(
                "error: `models` must have 1 to {MAX_MODELS} models, got {}\n  fix: grade the rest on another call, after this answer",
                models.len()
            ));
        }
        if grades.is_empty() || grades.len() > MAX_CRITERIA {
            return Err(format!(
                "error: `grades` must name 1 to {MAX_CRITERIA} grades, got {}\n  fix: such as [{{\"name\": \"shape\", \"description\": \"how much it looks like the subject\"}}]",
                grades.len()
            ));
        }
        let mut criteria: Vec<Criterion> = Vec::new();
        for grade in grades {
            let name = grade.name.trim().to_string();
            if name.is_empty() || criteria.iter().any(|c| c.name == name) {
                return Err(format!(
                    "error: every grade needs a name of its own, got `{name}` empty or twice\n  fix: rename it"
                ));
            }
            let description = grade.description.map(|d| d.trim().to_string());
            criteria.push(Criterion {
                name,
                description: description.filter(|d| !d.is_empty()),
            });
        }
        let mut candidates: Vec<Candidate> = Vec::new();
        // A scene in a file reads its meshes from the folder it is in, as
        // the command line does; one given as a script has no folder, and
        // reads them from the output folder, as `eval` does. Scenes of one
        // folder share what they read.
        let mut folders: Vec<(PathBuf, Arc<dyn Meshes>)> = Vec::new();
        for model in models {
            let name = model.name.trim().to_string();
            let group = model.group.map(|g| g.trim().to_string());
            let group = group.filter(|g| !g.is_empty());
            let twice = |c: &Candidate| c.name == name && c.group == group;
            if name.is_empty() || candidates.iter().any(twice) {
                return Err(format!(
                    "error: every model needs a name of its own in its group, got `{name}` empty or twice\n  fix: rename it, the grades come back under that name"
                ));
            }
            let (script, meshes) = match (model.file, model.script) {
                (Some(file), None) => {
                    let (script, path) = self.read_scene(&name, &file)?;
                    let folder = match path.parent() {
                        Some(folder) if !folder.as_os_str().is_empty() => folder.to_path_buf(),
                        _ => PathBuf::from("."),
                    };
                    let known = folders.iter().find(|(known, _)| *known == folder);
                    let meshes = match known {
                        Some((_, meshes)) => meshes.clone(),
                        None if folder == *self.out_dir => self.meshes.clone(),
                        None => {
                            let meshes: Arc<dyn Meshes> =
                                Arc::new(Files(Library::new(folder.clone())));
                            folders.push((folder, meshes.clone()));
                            meshes
                        }
                    };
                    (script, meshes)
                }
                (None, Some(script)) => (script, self.meshes.clone()),
                _ => {
                    return Err(format!(
                        "error: model `{name}` needs either `file` or `script`\n  fix: give the path of its `.barro` scene in `file`"
                    ))
                }
            };
            let revision = Engine::with_meshes(meshes)
                .load(&script)
                .map_err(|errors| {
                    let mut lines = vec![format!("error: model `{name}` does not build")];
                    lines.extend(errors.iter().map(describe));
                    lines.join("\n")
                })?;
            if revision.program.is_none() {
                return Err(format!(
                    "error: model `{name}` has no shape\n  fix: its scene must define at least one part"
                ));
            }
            candidates.push(Candidate {
                name,
                group,
                revision,
            });
        }
        Ok(Sheet {
            title: title
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty()),
            models: candidates,
            criteria,
        })
    }

    /// The scene in `file` and where it was read from: in the output folder
    /// when the path is relative and it is there, else where the path says.
    fn read_scene(&self, model: &str, file: &str) -> Result<(String, PathBuf), String> {
        let inside = self.out_dir.join(file);
        let path = if Path::new(file).is_relative() && inside.is_file() {
            inside
        } else {
            PathBuf::from(file)
        };
        let fix = format!(
            "  fix: give the path of a `.barro` scene; the one of this session is {}",
            self.out_dir.join("scene.barro").display()
        );
        match std::fs::metadata(&path) {
            Ok(found) if found.len() > 1_000_000 => {
                return Err(format!(
                "error: the file of model `{model}`, {}, is not a scene: it has {} bytes\n{fix}",
                path.display(),
                found.len()
            ))
            }
            _ => {}
        }
        match std::fs::read_to_string(&path) {
            Ok(script) => Ok((script, path)),
            Err(e) => Err(format!(
                "error: could not read the file of model `{model}`, {}: {e}\n{fix}",
                path.display()
            )),
        }
    }

    /// The picture in `file`: in the output folder when the path is relative
    /// and it is there, else where the path says.
    fn picture_path(&self, file: &str) -> PathBuf {
        let inside = self.out_dir.join(file);
        if Path::new(file).is_relative() && inside.is_file() {
            inside
        } else {
            PathBuf::from(file)
        }
    }

    fn reference_call(&self, params: ReferenceParams) -> CallToolResult {
        if params.clear == Some(true) {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.references.clear();
            return text("the reference is cleared: no view is set");
        }
        let file = params.file.as_deref().map(str::trim).unwrap_or("");
        if file.is_empty() {
            if params.checked.is_some() || params.views.is_some() {
                return refused(&OutlineError::Unchecked);
            }
            let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.references.is_empty() {
                return text(
                    "no reference is set. Look at a picture first: reference(file: \"sheet.png\")",
                );
            }
            let listed: Vec<String> = outline::SIDES
                .iter()
                .filter_map(|side| state.references.iter().find(|r| r.view == *side))
                .map(|r| format!("{} (from {})", r.view.side_name(), r.file))
                .collect();
            let n = listed.len();
            return text(format!(
                "set: {}. {}",
                listed.join(", "),
                if n >= 3 {
                    "The set is whole: compare with `view`, `mode: \"match\"`.".to_string()
                } else {
                    format!("{n} of at least 3 views: add another with `reference`.")
                }
            ));
        }
        let path = self.picture_path(file);
        let name = path
            .file_name()
            .map_or_else(|| file.to_string(), |n| n.to_string_lossy().into_owned());
        let sheet = match outline::open(&path).and_then(|image| outline::figures(&image, &name)) {
            Ok(sheet) => sheet,
            Err(error) => return refused(&error),
        };
        let words = match (params.checked, &params.views) {
            (None | Some(false), None) => {
                return CallToolResult::success(vec![
                    ContentBlock::text(outline::look_text(&sheet, file)),
                    image(&png(&for_agent(outline::draw_figures(&sheet)))),
                ]);
            }
            (Some(true), Some(words)) => words,
            _ => return refused(&OutlineError::Unchecked),
        };
        let views = match outline::name_views(words, sheet.figures.len(), &name) {
            Ok(views) => views,
            Err(error) => return refused(&error),
        };
        let mut added = Vec::new();
        let mut notes = String::new();
        let set: Vec<Reference> = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            for (figure, view) in sheet.figures.iter().zip(&views) {
                let Some(view) = *view else { continue };
                state.references.retain(|r| r.view != view);
                state.references.push(Reference {
                    view,
                    mask: figure.mask.clone(),
                    file: name.clone(),
                });
                added.push((view, figure.mask.height()));
            }
            state.references.clone()
        };
        if added.is_empty() {
            return text("every figure was skipped: nothing was set");
        }
        // The outlines as read, for a person to look at later.
        for (figure, view) in sheet.figures.iter().zip(&views) {
            let Some(view) = view else { continue };
            let saved = self
                .out_dir
                .join(format!("reference-{}.png", view.side_name()));
            if let Err(e) = figure.mask.to_image().save(&saved) {
                notes += &format!(
                    "\nwarning: could not save the outline to {}: {e}",
                    saved.display()
                );
            }
        }
        let masks: Vec<(View, &Mask)> = set.iter().map(|r| (r.view, &r.mask)).collect();
        CallToolResult::success(vec![
            ContentBlock::text(format!(
                "{}\nimage: each figure as it was cut out, next to the outline read from it.{notes}",
                outline::set_text(&masks, &added, &name)
            )),
            image(&png(&outline::draw_set(&sheet, &views))),
        ])
    }

    /// `view` with `mode: "match"`: the model over the reference.
    async fn view_match(&self, revision: Arc<Revision>, params: ViewParams) -> CallToolResult {
        let input = json!(params);
        let set = {
            let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.references.clone()
        };
        self.run("view", input, move || {
            let named = |name: &Option<String>| name.as_deref().is_some_and(|n| !n.trim().is_empty());
            if named(&params.part) || named(&params.focus) {
                return failure(
                    "error: `mode: \"match\"` compares the whole model\n  fix: leave `part` and `focus` out",
                );
            }
            let masks: Vec<(View, &Mask)> = set.iter().map(|r| (r.view, &r.mask)).collect();
            if let Err(error) = outline::whole(&masks) {
                return refused(&error);
            }
            let Some(program) = revision.program.as_ref() else {
                return refused(&OutlineError::EmptyModel);
            };
            let Some(placement) = outline::fit(&masks, program) else {
                return refused(&OutlineError::EmptyModel);
            };
            let overlays = outline::overlays(&masks, program, &placement);
            let differences = outline::differences(&overlays, program, placement.height);
            let name = |part: u16| revision.parts.get(part as usize).cloned();
            CallToolResult::success(vec![
                ContentBlock::text(format!(
                    "revision {} against the reference.\n{}\n{MATCH_LEGEND}",
                    revision.id,
                    outline::match_text(&overlays, &differences, &placement, &name)
                )),
                image(&png(&outline::draw_match(&overlays))),
            ])
        })
        .await
    }

    /// The tools, with the language reference in the description of `eval`.
    fn tools() -> ToolRouter<Self> {
        let mut router = Self::tool_router();
        if let Some(eval) = router.map.get_mut("eval") {
            let what = eval.attr.description.take().unwrap_or_default();
            eval.attr.description = Some(format!("{what}\n\n{}", core_spec()).into());
        }
        router
    }

    /// Without the viewer there is no page to grade on, so no `grade`: the
    /// agent is not offered a tool that can only fail.
    fn router_for(viewer: bool) -> ToolRouter<Self> {
        let mut router = Self::tools();
        if !viewer {
            router.remove_route("grade");
        }
        router
    }

    fn current(&self) -> Option<Arc<Revision>> {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.engine.current().cloned()
    }

    /// The agent got a picture of the whole model as it is in `revision`.
    fn mark_seen(&self, revision: &Revision) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.seen.insert(revision.scene.clone());
    }

    fn was_seen(&self, revision: &Revision) -> bool {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.seen.contains(&revision.scene)
    }

    /// True the first time only: asked after every check, the review would
    /// never end.
    fn ask_for_review(&self) -> bool {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        !std::mem::replace(&mut state.review_asked, true)
    }

    fn save_scene(&self, revision: &Revision, out: &mut String) {
        let scene = self.out_dir.join("scene.barro");
        if let Err(e) = std::fs::write(&scene, format!("{}\n", revision.scene)) {
            *out += &format!(
                "\nwarning: could not save the scene to {}: {e}",
                scene.display()
            );
        }
    }

    fn history_list(&self) -> CallToolResult {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let revisions = state.engine.revisions();
        if revisions.is_empty() {
            return text("no revision yet: run a script with `eval`");
        }
        let lines: Vec<String> = revisions
            .iter()
            .map(|revision| {
                let changed = if revision.changed.is_empty() {
                    String::new()
                } else {
                    format!("; changed: {}", revision.changed.join(", "))
                };
                format!(
                    "{}{}: {}, {} parts{changed}",
                    revision.id,
                    if revision.id as usize == revisions.len() {
                        " (current)"
                    } else {
                        ""
                    },
                    model_of(revision),
                    revision.parts.len()
                )
            })
            .collect();
        text(lines.join("\n"))
    }

    fn history_revert(&self, revision: Option<u32>) -> CallToolResult {
        let Some(id) = revision else {
            return failure(
                "error: \"revert\" needs `revision`\n  fix: call history with action \"list\" to see them",
            );
        };
        let result = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.engine.revert(id)
        };
        match result {
            Ok(revision) => {
                let mut out = format!(
                    "the scene is back to what it was at revision {id}\n{}",
                    describe_revision(&revision)
                );
                self.save_scene(&revision, &mut out);
                text(out)
            }
            Err(errors) => failure(errors.iter().map(describe).collect::<Vec<_>>().join("\n")),
        }
    }

    fn history_diff(&self, revision: Option<u32>, against: Option<u32>) -> CallToolResult {
        let (old, new) = {
            let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let Some(current) = state.engine.current().map(|r| r.id) else {
                return failure(EMPTY_SCENE);
            };
            let new_id = against.unwrap_or(current);
            let old_id = revision.unwrap_or(new_id.saturating_sub(1));
            if old_id == 0 {
                return failure(
                    "error: there is no earlier revision to compare with\n  fix: give `revision` and `against`",
                );
            }
            // An old revision on a mesh reads its file again: see
            // `Engine::restored`.
            let pair = state
                .engine
                .restored(old_id)
                .and_then(|old| Ok((old, state.engine.restored(new_id)?)));
            match pair {
                Ok(pair) => pair,
                Err(errors) => {
                    return failure(errors.iter().map(describe).collect::<Vec<_>>().join("\n"))
                }
            }
        };
        let mut out = format!(
            "from revision {} to revision {}\n{}",
            old.id,
            new.id,
            list_changes(&Changes::between(&old, &new))
        );
        let (Some(before), Some(after)) = (&old.program, &new.program) else {
            return text(format!("{out}\none of the two has no shape to show"));
        };
        let quick = barro_inspect::Options {
            resolution: 64,
            ..barro_inspect::Options::default()
        };
        if let (Ok(a), Ok(b)) = (measure(&old, None, quick), measure(&new, None, quick)) {
            let percent = |from: f32, to: f32| {
                if from.abs() > 1e-9 {
                    format!(" ({:+.0}%)", (to / from - 1.0) * 100.0)
                } else {
                    String::new()
                }
            };
            out += &format!(
                "\nheight: {} -> {}{}\nwidth: {} -> {}{}\nvolume: {} -> {}{}\npieces: {} -> {}\nthings to fix: {} -> {}",
                a.size[1], b.size[1], percent(a.size[1], b.size[1]),
                a.size[0], b.size[0], percent(a.size[0], b.size[0]),
                a.volume, b.volume, percent(a.volume, b.volume),
                a.pieces.len(), b.pieces.len(),
                a.issues.len(), b.issues.len(),
            );
        }
        let options = RenderOptions {
            size: 320,
            supersample: 2,
            mode: Mode::Clay,
        };
        let picture = png(&render_compare(before, after, options));
        self.mark_seen(&old);
        self.mark_seen(&new);
        CallToolResult::success(vec![
            ContentBlock::text(format!(
                "{out}\nimage: revision {} in the top row, revision {} in the bottom row; front on the left, three-quarter on the right; same scale.",
                old.id, new.id
            )),
            image(&picture),
        ])
    }

    /// Runs the heavy part of a tool off the async threads and records the
    /// call in the session log. A panic becomes an error result.
    async fn run(
        &self,
        tool: &'static str,
        input: serde_json::Value,
        work: impl FnOnce() -> CallToolResult + Send + 'static,
    ) -> CallToolResult {
        let started = Instant::now();
        let result = match tokio::task::spawn_blocking(work).await {
            Ok(result) => result,
            Err(e) => failure(format!("internal error: {e}")),
        };
        self.log(tool, input, &result, started);
        result
    }

    /// Appends one line to `session.jsonl`: what was called, with what, and how
    /// it went.
    /// It is what the agent evaluation reads; failing to write it is not an
    /// error of the tool.
    fn log(&self, tool: &str, input: serde_json::Value, result: &CallToolResult, started: Instant) {
        let failed = result.is_error == Some(true);
        let first_line = result
            .content
            .first()
            .and_then(|block| serde_json::to_value(block).ok())
            .and_then(|value| Some(value.get("text")?.as_str()?.lines().next()?.to_string()));
        let images = result
            .content
            .iter()
            .filter_map(|block| serde_json::to_value(block).ok())
            .filter(|value| value["type"] == "image")
            .count();
        let entry = json!({
            "at_ms": self.started.elapsed().as_millis() as u64,
            "tool": tool,
            "input": input,
            "ok": !failed,
            "ms": started.elapsed().as_millis() as u64,
            "images": images,
            "says": first_line,
        });
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.out_dir.join("session.jsonl"));
        if let Ok(mut file) = file {
            let _ = writeln!(file, "{entry}");
        }
    }
}

#[tool_handler(router = self.router)]
impl ServerHandler for Barro {
    fn get_info(&self) -> ServerConfig {
        let mut info = ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_instructions(instructions());
        info.server_info.name = "barro".to_string();
        info.server_info.version = env!("CARGO_PKG_VERSION").to_string();
        info
    }
}

fn session_dir() -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    std::env::temp_dir()
        .join("barro")
        .join(format!("session-{stamp}"))
}

/// Reads the meshes of a scene from the disk: the engine never does.
struct Files(Library);

impl Meshes for Files {
    fn load(&self, file: &str, placing: &Placing) -> Result<LoadedMesh, String> {
        let kind = Path::new(file).extension().and_then(|e| e.to_str());
        let placement = Placement {
            height: placing.height,
            up: placing
                .up
                .unwrap_or_else(|| usual_up(kind.unwrap_or_default())),
            turn: placing.turn.to_radians(),
            detail: placing.detail,
            only: placing.only.map(|only| Region {
                low: only.low,
                high: only.high,
                at: only.at,
            }),
        };
        let read = self.0.load(file, placement)?;
        Ok(LoadedMesh::new(
            read.field,
            read.file,
            read.bytes,
            read.hash,
            read.triangles,
            read.unit,
            placement.up,
            read.size,
            read.notes,
        )
        .of_region(read.region))
    }
}

fn prepare(dir: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    // Not `canonicalize`: on Windows it gives `\\?\` paths, which people and
    // other programs trip on.
    std::path::absolute(dir)
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    let temporary = cli.out_dir.is_none();
    let requested = cli.out_dir.unwrap_or_else(session_dir);
    let out_dir = match prepare(&requested) {
        Ok(dir) => dir,
        Err(e) => {
            eprintln!(
                "error: could not use the folder {}: {e}",
                requested.display()
            );
            return std::process::ExitCode::FAILURE;
        }
    };
    let meshes: Arc<dyn Meshes> = Arc::new(Files(Library::new(out_dir.clone())));
    let engine = Engine::with_meshes(meshes.clone());
    let viewer = if cli.viewer {
        let options = ViewerOptions {
            port: cli.port,
            ..ViewerOptions::default()
        };
        match barro_viewer::start(engine.subscribe(), options).await {
            Ok(viewer) => Some(viewer),
            Err(e) => {
                eprintln!(
                    "error: could not open the viewer on port {}: {e}. Try another one with --port",
                    cli.port
                );
                return std::process::ExitCode::FAILURE;
            }
        }
    } else {
        None
    };
    eprintln!("barro-mcp: files go to {}", out_dir.display());

    let server = Barro {
        state: Arc::new(Mutex::new(State {
            engine,
            viewer_announced: false,
            guides: HashSet::new(),
            sculpting_told: false,
            seen: HashSet::new(),
            review_asked: false,
            grading: None,
            references: Vec::new(),
        })),
        out_dir: Arc::new(out_dir),
        meshes,
        temporary,
        router: Barro::router_for(viewer.is_some()),
        viewer,
        started: Instant::now(),
    };
    let running = match server.serve(rmcp::transport::stdio()).await {
        Ok(running) => running,
        Err(e) => {
            eprintln!("error: could not start the MCP server: {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    if let Err(e) = running.waiting().await {
        eprintln!("error: the MCP server stopped: {e}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_the_agent_reads_first_fits_the_client() {
        let length = |text: &str| text.encode_utf16().count();
        let whole = length(&instructions());
        assert!(whole <= CLIENT_LIMIT, "the instructions are {whole} long");
        // Some versions of the client cut at half of it: the workflow survives.
        assert!(length(INTRO) <= CLIENT_LIMIT / 2);
        let mut descriptions = String::new();
        for tool in Barro::tools().list_all() {
            let description = tool.description.unwrap_or_default();
            assert!(
                length(&description) <= CLIENT_LIMIT,
                "{}: {}",
                tool.name,
                length(&description)
            );
            descriptions.push_str(&description);
        }
        // Between the description of `eval` and the guides, no line of the
        // reference is missing.
        let mut all = descriptions;
        for (topic, _) in TOPICS {
            all += topic_text(topic).unwrap_or_else(|| panic!("no section for {topic}"));
        }
        for line in barro_lang::SPEC.lines() {
            assert!(all.contains(line), "{line}");
        }
    }

    #[test]
    fn every_operation_is_in_the_core_or_in_the_line_of_its_group() {
        let first = format!("{}{}", instructions(), core_spec());
        for name in barro_lang::OPERATIONS {
            assert!(
                first.contains(&format!("`{name}`")) || first.contains(&format!("{name}(")),
                "{name}"
            );
        }
        // The words that point an error to a group are operations of that group.
        for (topic, words) in TOPICS {
            let text = topic_text(topic).unwrap();
            for word in *words {
                assert!(text.contains(word), "{topic}: {word}");
            }
            for word in *words {
                assert_eq!(topic_of(&format!("a = {word}b)")), Some(*topic));
            }
        }
        assert_eq!(topic_of("a = sphere(r: 1)  # then crease(a)"), None);
    }
}
