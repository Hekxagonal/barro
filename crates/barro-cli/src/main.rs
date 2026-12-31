//! `barro`: runs a `.barro` script through the same engine the MCP server uses.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use barro_core::{Engine, LoadedMesh, Meshes, Placing, Revision};
use barro_mesh::export::{export, export_in_place, ExportOptions, Format, Piece, Report};
use barro_mesh::import::{usual_up, Placement, Region};
use barro_mesh::library::Library;
use barro_render::outline::{self, Mask, OutlineError};
use barro_render::{render_grid, render_grid_close, render_turnaround, Mode, RenderOptions, View};
use barro_viewer::{ViewerOptions, DEFAULT_PORT};
use clap::{Parser, Subcommand};
use notify::{RecursiveMode, Watcher};

#[derive(Parser)]
#[command(
    name = "barro",
    version,
    about = "Organic modelling from structure and intent."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Evaluates a .barro script
    Run(Run),
    /// Prints the language reference
    Spec,
    /// Looks at a reference picture: the figures found in it and, with --views, their proportions
    Reference {
        /// A PNG or JPEG picture with views of one object on a plain or transparent background
        file: PathBuf,
        /// The view of each figure, from left to right: front, right, back, left or skip
        #[arg(long, value_name = "VIEWS", value_delimiter = ',')]
        views: Vec<String>,
        /// Writes a PNG: the picture with its figures numbered or, with --views, each one next to its outline
        #[arg(long, value_name = "PNG")]
        out: Option<PathBuf>,
    },
    /// Summarises the session logs the MCP server writes (session.jsonl)
    EvalReport {
        /// Output folders of MCP sessions, or a folder that holds them
        #[arg(required = true)]
        dirs: Vec<PathBuf>,
    },
}

#[derive(clap::Args)]
struct Run {
    /// The script to evaluate
    file: PathBuf,
    /// Writes a PNG with the four views (front, side, three-quarter and top)
    #[arg(long, value_name = "PNG")]
    view: Option<PathBuf>,
    /// Side of each view of the PNG, in pixels
    #[arg(long, default_value_t = 512, value_name = "PX")]
    size: u32,
    /// What the PNG shows: clay, silhouette, parts or curvature; match lays the model over --reference
    #[arg(long, default_value = "clay", value_name = "MODE")]
    mode: String,
    /// A reference picture and the view of each of its figures, as sheet.png=front,right,back; it can be given again for another file
    #[arg(long, value_name = "FILE=VIEWS")]
    reference: Vec<String>,
    /// Writes a PNG with the model from the front, the right, the back and the left in one row: a reference sheet of it
    #[arg(long, value_name = "PNG")]
    turnaround: Option<PathBuf>,
    /// Prints the measures and the print checks as JSON; in millimetres with --height, or when a mesh of the scene gives its real size with `mm`
    #[arg(long)]
    inspect: bool,
    /// Writes the mesh; the extension picks the format: .stl, .3mf, .glb or .obj
    #[arg(long, value_name = "FILE")]
    export: Option<PathBuf>,
    /// Height of the piece, in millimetres; not needed when a mesh of the scene gives its real size with `mm`
    #[arg(long, value_name = "MM")]
    height: Option<f32>,
    /// Grid cells along the longest side of the exported mesh
    #[arg(long, default_value_t = 200, value_name = "CELLS")]
    resolution: u32,
    /// Side of a grid cell of the exported mesh, in millimetres, instead of --resolution: the same detail whatever the size of the piece
    #[arg(long, value_name = "MM", conflicts_with = "resolution")]
    cell: Option<f32>,
    /// Most triangles of the exported mesh: beyond it, flat areas are thinned; 0 keeps them all
    #[arg(long, default_value_t = 100_000, value_name = "COUNT")]
    triangles: usize,
    /// Shows and exports only this part instead of the whole model
    #[arg(long, value_name = "NAME")]
    part: Option<String>,
    /// With --part and --export: writes the part where it is in the model and at the scale of the whole model, so --height is the height of the whole model
    #[arg(long, requires = "part", requires = "export")]
    in_place: bool,
    /// Exports each shape of the scene that is not joined to another as an object of its own, in place and at the scale of the whole model; --resolution and --triangles are for each of them
    #[arg(long, requires = "export", conflicts_with = "part")]
    each_part: bool,
    /// Draws the views close around this part, in place on the model
    #[arg(long, value_name = "NAME")]
    focus: Option<String>,
    /// Leaves the meshes read with `mesh` out of the views: they are drawn in grey otherwise
    #[arg(long)]
    no_mesh: bool,
    /// With --export: also writes the meshes read with `mesh`, as one object with the model; --height is then the height of both together
    #[arg(long, requires = "export", conflicts_with_all = ["each_part", "in_place"])]
    with_mesh: bool,
    /// Opens the live viewer on a local page
    #[arg(long)]
    viewer: bool,
    /// Port of the viewer
    #[arg(long, default_value_t = DEFAULT_PORT)]
    port: u16,
    /// Opens the viewer page in the default browser
    #[arg(long, requires = "viewer")]
    open: bool,
    /// Evaluates again whenever the file is saved
    #[arg(long)]
    watch: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Spec => {
            print!("{}", barro_lang::SPEC);
            ExitCode::SUCCESS
        }
        Command::EvalReport { dirs } => eval_report(&dirs),
        Command::Reference { file, views, out } => match reference_command(&file, &views, out) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => fail(&error),
        },
        Command::Run(run) => match run_command(run) {
            Ok(code) => code,
            Err(message) => {
                eprintln!("error: {message}");
                ExitCode::FAILURE
            }
        },
    }
}

/// Prints an error of a reference the way the engine prints its own.
fn complain(error: &OutlineError) {
    eprintln!("error: {error}\n  help: {}", error.help());
}

fn fail(error: &OutlineError) -> ExitCode {
    complain(error);
    ExitCode::FAILURE
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into(),
    )
}

/// The look and the set of one picture, with no scene.
fn reference_command(
    file: &Path,
    views: &[String],
    out: Option<PathBuf>,
) -> Result<(), OutlineError> {
    let name = file_name(file);
    let sheet = outline::figures(&outline::open(file)?, &name)?;
    let image = if views.is_empty() {
        println!("{}", outline::look_text(&sheet, &name));
        outline::draw_figures(&sheet)
    } else {
        let views = outline::name_views(views, sheet.figures.len(), &name)?;
        let named: Vec<(View, &Mask)> = sheet
            .figures
            .iter()
            .zip(&views)
            .filter_map(|(figure, view)| Some(((*view)?, &figure.mask)))
            .collect();
        let added: Vec<(View, usize)> = named.iter().map(|(v, m)| (*v, m.height())).collect();
        println!("{}", outline::set_text(&named, &added, &name));
        outline::draw_set(&sheet, &views)
    };
    if let Some(out) = out {
        match image.save(&out) {
            Ok(()) => println!("picture in {}", out.display()),
            Err(e) => eprintln!("error: could not write {}: {e}", out.display()),
        }
    }
    Ok(())
}

/// Reads every `--reference FILE=VIEWS` into one set; a view given again
/// replaces the one before.
fn read_references(specs: &[String]) -> Result<Vec<(View, Mask)>, OutlineError> {
    let mut set: Vec<(View, Mask)> = Vec::new();
    for spec in specs {
        let (file, words) = spec.rsplit_once('=').ok_or(OutlineError::Unchecked)?;
        let words: Vec<&str> = words.split(',').collect();
        let path = Path::new(file);
        let name = file_name(path);
        let sheet = outline::figures(&outline::open(path)?, &name)?;
        let views = outline::name_views(&words, sheet.figures.len(), &name)?;
        for (figure, view) in sheet.figures.into_iter().zip(views) {
            let Some(view) = view else { continue };
            set.retain(|(v, _)| *v != view);
            set.push((view, figure.mask));
        }
    }
    Ok(set)
}

/// Draws the model over the reference and prints where they differ.
fn write_match(revision: &Revision, run: &Run, path: &Path) -> bool {
    if run.part.is_some() || run.focus.is_some() {
        eprintln!(
            "error: --mode match compares the whole model\n  help: leave --part and --focus out"
        );
        return false;
    }
    let started = Instant::now();
    let done = (|| {
        let set = read_references(&run.reference)?;
        let set: Vec<(View, &Mask)> = set.iter().map(|(v, m)| (*v, m)).collect();
        outline::whole(&set)?;
        let program = revision
            .program_of(None)
            .map_err(|_| OutlineError::EmptyModel)?;
        let placement = outline::fit(&set, &program).ok_or(OutlineError::EmptyModel)?;
        let overlays = outline::overlays(&set, &program, &placement);
        let differences = outline::differences(&overlays, &program, placement.height);
        let name = |part: u16| revision.parts.get(part as usize).cloned();
        println!(
            "{}",
            outline::match_text(&overlays, &differences, &placement, &name)
        );
        Ok::<_, OutlineError>(outline::draw_match(&overlays))
    })();
    match done {
        Ok(image) => match image.save(path) {
            Ok(()) => {
                println!(
                    "match in {} ({:.0} ms)",
                    path.display(),
                    started.elapsed().as_secs_f64() * 1000.0
                );
                true
            }
            Err(e) => {
                eprintln!("error: could not write {}: {e}", path.display());
                false
            }
        },
        Err(error) => {
            complain(&error);
            false
        }
    }
}

fn write_turnaround(revision: &Revision, run: &Run, path: &Path) -> bool {
    let program = match revision.program_of(run.part.as_deref()) {
        Ok(program) => program,
        Err(diagnostic) => {
            eprint!("{}", diagnostic.render(std::io::stderr().is_terminal()));
            return false;
        }
    };
    let options = RenderOptions {
        size: run.size.clamp(16, 4096),
        ..RenderOptions::default()
    };
    match render_turnaround(&program, options).save(path) {
        Ok(()) => {
            println!("turnaround in {}: front, right, back, left", path.display());
            true
        }
        Err(e) => {
            eprintln!("error: could not write {}: {e}", path.display());
            false
        }
    }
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

/// An engine whose scenes read their meshes from `folder`.
fn engine_in(folder: Option<&Path>) -> Engine {
    let folder = match folder {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    Engine::with_meshes(std::sync::Arc::new(Files(Library::new(folder))))
}

fn run_command(run: Run) -> Result<ExitCode, String> {
    let mut engine = engine_in(run.file.parent());
    let stay = run.viewer || run.watch;

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("could not start the runtime: {e}"))?;

    if run.viewer {
        let options = ViewerOptions {
            port: run.port,
            ..ViewerOptions::default()
        };
        let viewer = runtime
            .block_on(barro_viewer::start(engine.subscribe(), options))
            .map_err(|e| {
                format!(
                    "could not open the viewer on port {}: {e}. Try another one with --port",
                    run.port
                )
            })?;
        println!("viewer at {}", viewer.url());
        if run.open {
            open_browser(&viewer.url());
        }
    }

    let ok = evaluate(&mut engine, &run);
    if !stay {
        return Ok(if ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }

    if run.watch {
        // The watcher lives on its own thread; Ctrl+C ends the process.
        let (tx, rx) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |event| {
            let _ = tx.send(event);
        })
        .map_err(|e| format!("could not watch the file: {e}"))?;
        // Editors often save by replacing the file, so watch its folder.
        let folder = match run.file.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
            _ => PathBuf::from("."),
        };
        watcher
            .watch(&folder, RecursiveMode::NonRecursive)
            .map_err(|e| format!("could not watch {}: {e}", folder.display()))?;
        println!("watching {} (Ctrl+C to quit)", run.file.display());
        std::thread::spawn(move || {
            let _watcher = watcher;
            let mut last = std::fs::read_to_string(&run.file).ok();
            while let Ok(event) = rx.recv() {
                if !touches(&event, &run.file) {
                    continue;
                }
                // One save is several events; wait for them to settle.
                let quiet = Duration::from_millis(60);
                let mut until = Instant::now() + quiet;
                while let Ok(more) =
                    rx.recv_timeout(until.saturating_duration_since(Instant::now()))
                {
                    if touches(&more, &run.file) {
                        until = Instant::now() + quiet;
                    }
                }
                let now = std::fs::read_to_string(&run.file).ok();
                if now.is_some() && now != last {
                    last = now;
                    println!();
                    evaluate(&mut engine, &run);
                }
            }
        });
    } else {
        println!("Ctrl+C to quit");
        // Keep the engine (and with it the event channel) alive.
        std::mem::forget(engine);
    }

    runtime
        .block_on(tokio::signal::ctrl_c())
        .map_err(|e| format!("could not wait for Ctrl+C: {e}"))?;
    Ok(ExitCode::SUCCESS)
}

fn touches(event: &notify::Result<notify::Event>, file: &Path) -> bool {
    match event {
        Ok(event) => event
            .paths
            .iter()
            .any(|p| p.file_name() == file.file_name()),
        Err(_) => false,
    }
}

/// Loads the file as the whole scene and reports. True when it evaluated.
fn evaluate(engine: &mut Engine, run: &Run) -> bool {
    let script = match std::fs::read_to_string(&run.file) {
        Ok(script) => script,
        Err(e) => {
            eprintln!("error: could not read {}: {e}", run.file.display());
            return false;
        }
    };
    let color = std::io::stderr().is_terminal();
    match engine.load(&script) {
        Ok(revision) => {
            for warning in &revision.warnings {
                eprint!("{}", warning.render(color));
            }
            println!("{}", summary(&revision));
            let mut done = true;
            if let Some(path) = &run.view {
                done &= if run.mode.eq_ignore_ascii_case("match") {
                    write_match(&revision, run, path)
                } else {
                    write_view(&revision, run, path)
                };
            }
            if let Some(path) = &run.turnaround {
                done &= write_turnaround(&revision, run, path);
            }
            if run.inspect {
                done &= print_inspect(&revision, run);
            }
            if let Some(path) = &run.export {
                done &= match (run.height, revision.mm_per_unit) {
                    (None, None) => {
                        eprintln!("error: --export needs --height, the height of the piece in millimetres: no mesh of the scene gives its real size with `mm`");
                        false
                    }
                    // With a mesh that gives its size the height is not read.
                    (height, _) => write_mesh(&revision, run, path, height.unwrap_or(0.0)),
                };
            }
            done
        }
        Err(errors) => {
            for error in &errors {
                eprint!("{}", error.render(color));
            }
            let n = errors.len();
            eprintln!(
                "{} in {}; the scene did not change",
                if n == 1 {
                    "1 error".to_string()
                } else {
                    format!("{n} errors")
                },
                run.file.display()
            );
            false
        }
    }
}

fn summary(revision: &Revision) -> String {
    let model = match revision.roots.as_slice() {
        [] if !revision.references.is_empty() => "a mesh to build on and no model yet".to_string(),
        [] => "empty scene".to_string(),
        [one] => format!("model `{one}`"),
        many => format!("{} unused parts", many.len()),
    };
    let mut out = format!(
        "revision {}: {model}, {} parts, eval in {:.1} ms",
        revision.id,
        revision.parts.len(),
        revision.eval_ms
    );
    for mesh in &revision.meshes {
        let [w, h, d] = mesh.size;
        out += &format!(
            "\nmesh `{}`: {} ({} triangles, hash {}), here {w:.2} wide, {h:.2} tall, {d:.2} deep; 1 unit here is {:.4} of the file, whose {} is up; nothing thinner than {:.4} is kept{}; {}",
            mesh.part,
            mesh.file,
            mesh.triangles,
            mesh.hash,
            mesh.unit,
            mesh.up_name(),
            mesh.cell,
            mesh.region_note(),
            if revision.references.contains(&mesh.part) {
                "a reference, not part of the model"
            } else {
                "the model is made of it"
            }
        );
        if let Some(scale) = mesh.mm_per_unit {
            out += &format!("; 1 unit is {scale:.4} mm, so --height is not needed");
        }
    }
    out
}

fn write_view(revision: &Revision, run: &Run, path: &Path) -> bool {
    let Some(mode) = Mode::from_name(&run.mode) else {
        eprintln!(
            "error: unknown mode `{}`: use clay, silhouette, parts, curvature or match",
            run.mode
        );
        return false;
    };
    let program = if run.no_mesh {
        revision.program_of(run.part.as_deref())
    } else {
        revision.shown_of(run.part.as_deref())
    };
    let program = match program {
        Ok(program) => program,
        Err(diagnostic) => {
            eprint!("{}", diagnostic.render(std::io::stderr().is_terminal()));
            return false;
        }
    };
    let started = Instant::now();
    let options = RenderOptions {
        size: run.size.clamp(16, 4096),
        mode,
        ..RenderOptions::default()
    };
    let image = match &run.focus {
        None => render_grid(&program, options),
        Some(focus) => match revision.region_of(focus) {
            Ok(place) => render_grid_close(&program, options, &place).0,
            Err(diagnostic) => {
                eprint!("{}", diagnostic.render(std::io::stderr().is_terminal()));
                return false;
            }
        },
    };
    match image.save(path) {
        Ok(()) => {
            println!(
                "views in {} (render in {:.0} ms)",
                path.display(),
                started.elapsed().as_secs_f64() * 1000.0
            );
            true
        }
        Err(e) => {
            eprintln!("error: could not write {}: {e}", path.display());
            false
        }
    }
}

fn print_inspect(revision: &Revision, run: &Run) -> bool {
    let program = match revision.program_of(run.part.as_deref()) {
        Ok(program) => program,
        Err(diagnostic) => {
            eprint!("{}", diagnostic.render(std::io::stderr().is_terminal()));
            return false;
        }
    };
    let parts: Vec<barro_inspect::PartBox> = revision
        .parts
        .iter()
        .zip(&revision.nodes)
        .filter_map(|(name, node)| {
            Some(barro_inspect::PartBox {
                name: name.clone(),
                bounds: node.as_ref()?.bounds(),
            })
        })
        .collect();
    if let Some(conflict) = run
        .height
        .and_then(|given| revision.other_height(&program, given, "--height"))
    {
        eprintln!("{conflict}");
        return false;
    }
    let options = barro_inspect::Options {
        height_mm: run.height,
        mm_per_unit: revision.mm_per_unit,
        print: revision.target == barro_core::Target::Print,
        ..barro_inspect::Options::default()
    };
    let against = revision
        .against(run.part.as_deref())
        .map(|program| barro_inspect::Against {
            program,
            names: &revision.references,
        });
    let Some(report) =
        barro_inspect::inspect_against(&program, &revision.parts, &parts, options, against)
    else {
        eprintln!("error: the model has no surface to measure");
        return false;
    };
    for issue in &report.issues {
        eprintln!("to fix: {issue}");
    }
    for note in &report.notes {
        eprintln!("note: {note}");
    }
    if !report.print_checks {
        eprintln!(
            "note: the scene says `target {}`: nothing about printing was checked",
            revision.target.name()
        );
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&report).unwrap_or_default()
    );
    true
}

/// One MCP session, read from its `session.jsonl`.
#[derive(Default)]
struct Session {
    evals: u32,
    evals_ok: u32,
    calls: u32,
    views: u32,
    inspects: u32,
    exports_ok: u32,
    seconds: f64,
    /// Tokens the agent wrote and what the session cost, when `eval/run.py`
    /// left its result next to the log.
    output_tokens: Option<u64>,
    cost_usd: Option<f64>,
    /// Times a reference was set, and the views named by the last of them.
    sets: u32,
    named: Vec<String>,
    /// Times `view` was asked to compare with the reference.
    matches: u32,
    /// Groups of operations read with `guide`.
    guides: u32,
    /// Sculpting operations in the scene that was left.
    sculpted: usize,
}

/// What a sculpting operation looks like in a scene.
const SCULPTING: &[&str] = &[
    "bend(", "twist(", "taper(", "grab(", "inflate(", "pinch(", "crease(", "layer(", "flatten(",
    "noise(",
];

fn read_session(log: &Path) -> Option<Session> {
    let text = std::fs::read_to_string(log).ok()?;
    let mut session = Session::default();
    for line in text.lines() {
        let Ok(entry) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let ok = entry["ok"] == true;
        session.calls += 1;
        match entry["tool"].as_str() {
            Some("eval") => {
                session.evals += 1;
                session.evals_ok += ok as u32;
                session.views += (entry["images"].as_u64().unwrap_or(0) > 0) as u32;
            }
            // An eval that asked for the image is a look too.
            Some("view") => {
                session.views += 1;
                let mode = entry["input"]["mode"].as_str().unwrap_or("");
                session.matches += (ok && mode.trim().eq_ignore_ascii_case("match")) as u32;
            }
            Some("reference") => {
                let input = &entry["input"];
                if let (true, true, Some(views)) =
                    (ok, input["checked"] == true, input["views"].as_array())
                {
                    session.sets += 1;
                    session.named = views
                        .iter()
                        .map(|view| view.as_str().unwrap_or("").trim().to_ascii_lowercase())
                        .collect();
                }
            }
            Some("guide") => session.guides += (ok && entry["input"]["topic"].is_string()) as u32,
            Some("history") => {}
            Some("inspect") => session.inspects += 1,
            Some("export") => session.exports_ok += ok as u32,
            _ => {}
        }
        if let Some(at) = entry["at_ms"].as_f64() {
            session.seconds = session.seconds.max(at / 1000.0);
        }
    }
    // The result of a headless session, as `claude -p --output-format json`
    // prints it.
    let result = std::fs::read_to_string(log.with_file_name("claude.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    // Input tokens are left out: nearly all of them are the client's own
    // prompt read again from cache on every turn, which says nothing of Barro.
    if let Ok(scene) = std::fs::read_to_string(log.with_file_name("scene.barro")) {
        session.sculpted = scene
            .lines()
            .map(|line| line.split('#').next().unwrap_or_default())
            .map(|code| {
                SCULPTING
                    .iter()
                    .map(|op| code.matches(op).count())
                    .sum::<usize>()
            })
            .sum();
    }
    if let Some(result) = &result {
        session.output_tokens = result["usage"]["output_tokens"].as_u64();
        session.cost_usd = result["total_cost_usd"].as_f64();
    }
    (session.calls > 0).then_some(session)
}

/// The picture `eval/run.py` gave a session and the true view of each figure.
fn given_reference(dir: &Path) -> Option<(String, Vec<String>)> {
    let text = std::fs::read_to_string(dir.join("reference.json")).ok()?;
    let given: serde_json::Value = serde_json::from_str(&text).ok()?;
    let views = given["views"]
        .as_array()?
        .iter()
        .filter_map(|view| Some(view.as_str()?.trim().to_ascii_lowercase()))
        .collect();
    Some((given["file"].as_str()?.to_string(), views))
}

/// How well the scene a session left agrees with its picture, read with the
/// true views: the overlap of each view, as `--mode match` gives it.
fn final_overlaps(dir: &Path, file: &str, views: &[String]) -> Option<String> {
    let script = std::fs::read_to_string(dir.join("scene.barro")).ok()?;
    let revision = engine_in(Some(dir)).load(&script).ok()?;
    let program = revision.program.as_ref()?;
    let spec = format!("{}={}", dir.join(file).display(), views.join(","));
    let set = read_references(&[spec]).ok()?;
    let set: Vec<(View, &Mask)> = set.iter().map(|(v, m)| (*v, m)).collect();
    let placement = outline::fit(&set, program)?;
    let overlaps: Vec<String> = outline::overlays(&set, program, &placement)
        .iter()
        .map(|overlay| format!("{} {:.2}", overlay.view.side_name(), overlay.overlap))
        .collect();
    Some(overlaps.join(", "))
}

fn eval_report(dirs: &[PathBuf]) -> ExitCode {
    // A folder given may be a session itself or hold one folder per session.
    let mut logs = Vec::new();
    for dir in dirs {
        if dir.join("session.jsonl").is_file() {
            logs.push(dir.join("session.jsonl"));
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut inner: Vec<PathBuf> = entries
            .filter_map(|entry| Some(entry.ok()?.path().join("session.jsonl")))
            .filter(|log| log.is_file())
            .collect();
        inner.sort();
        logs.extend(inner);
    }
    let sessions: Vec<(PathBuf, Session)> = logs
        .into_iter()
        .filter_map(|log| Some((log.parent()?.to_path_buf(), read_session(&log)?)))
        .collect();
    if sessions.is_empty() {
        eprintln!("error: no session.jsonl with tool calls was found in the folders given");
        return ExitCode::FAILURE;
    }
    println!(
        "session                          evals  clean  looks  guides  sculpted  inspects  exported  minutes  out tokens    usd"
    );
    let (mut evals, mut clean, mut exported) = (0, 0, 0);
    let (mut tokens, mut cost, mut counted) = (0, 0.0, 0u64);
    for (dir, session) in &sessions {
        let name = dir.file_name().map_or_else(
            || dir.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        println!(
            "{name:<32} {:>5}  {:>5}  {:>5}  {:>6}  {:>8}  {:>8}  {:>8}  {:>7.1}  {:>10}  {:>5}",
            session.evals,
            session.evals_ok,
            session.views,
            session.guides,
            session.sculpted,
            session.inspects,
            if session.exports_ok > 0 { "yes" } else { "no" },
            session.seconds / 60.0,
            session
                .output_tokens
                .map_or_else(|| "-".to_string(), |t| t.to_string()),
            session
                .cost_usd
                .map_or_else(|| "-".to_string(), |c| format!("{c:.2}"))
        );
        if let Some(t) = session.output_tokens {
            tokens += t;
            cost += session.cost_usd.unwrap_or(0.0);
            counted += 1;
        }
        evals += session.evals;
        clean += session.evals_ok;
        exported += (session.exports_ok > 0) as u32;
    }
    let share = |part: u32, whole: u32| {
        if whole == 0 {
            0.0
        } else {
            part as f64 / whole as f64 * 100.0
        }
    };
    println!(
        "\n{} sessions; scripts that ran without error: {clean} of {evals} ({:.0}%); sessions that exported: {exported} of {} ({:.0}%); {:.1} evals per session",
        sessions.len(),
        share(clean, evals),
        sessions.len(),
        share(exported, sessions.len() as u32),
        evals as f64 / sessions.len() as f64
    );
    // Sessions that were given a picture: what they did with it. A count,
    // not a grade: the outline says nothing of what is inside it.
    let given: Vec<_> = sessions
        .iter()
        .filter_map(|(dir, session)| Some((dir, session, given_reference(dir)?)))
        .collect();
    if !given.is_empty() {
        println!(
            "\nsession                          sets  views named  matches  overlap of the model left, with the true views"
        );
        for (dir, session, (file, views)) in &given {
            let name = dir.file_name().map_or_else(
                || dir.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            );
            let named = if session.sets == 0 {
                "not set"
            } else if session.named == *views {
                "as listed"
            } else {
                "otherwise"
            };
            println!(
                "{name:<32} {:>4}  {named:>11}  {:>7}  {}",
                session.sets,
                session.matches,
                final_overlaps(dir, file, views).unwrap_or_else(|| "-".to_string())
            );
        }
    }
    if let Some(average) = tokens.checked_div(counted) {
        println!(
            "per session, over {counted} sessions: {average} tokens written, {:.2} USD",
            cost / counted as f64
        );
    }
    ExitCode::SUCCESS
}

fn write_mesh(revision: &Revision, run: &Run, path: &Path, height_mm: f32) -> bool {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let Some(format) = Format::from_extension(extension) else {
        eprintln!(
            "error: cannot tell the format of {}: use the extension .stl, .3mf, .glb or .obj",
            path.display()
        );
        return false;
    };
    let options = ExportOptions {
        format,
        height_mm,
        mm_per_unit: revision.mm_per_unit,
        resolution: run.resolution.clamp(16, 1024),
        cell_mm: run.cell,
        max_triangles: (run.triangles > 0).then_some(run.triangles),
    };
    if run.each_part || run.in_place {
        return write_parts(revision, run, path, options);
    }
    let program = if run.with_mesh {
        revision.shown_of(run.part.as_deref())
    } else {
        revision.program_of(run.part.as_deref())
    };
    let program = match program {
        Ok(program) => program,
        Err(diagnostic) => {
            eprint!("{}", diagnostic.render(std::io::stderr().is_terminal()));
            return false;
        }
    };
    if let Some(conflict) = run
        .height
        .and_then(|given| revision.other_height(&program, given, "--height"))
    {
        eprintln!("{conflict}");
        return false;
    }
    let started = Instant::now();
    match export(&program, path, options) {
        Ok(report) => {
            println!(
                "mesh in {}: {}, {} mm per unit ({:.0} ms)",
                path.display(),
                mesh_line(&report),
                scale_text(report.mm_per_unit),
                started.elapsed().as_secs_f64() * 1000.0
            );
            true
        }
        Err(e) => {
            eprintln!("error: could not write {}: {e}", path.display());
            false
        }
    }
}

/// The scale with six digits, as `--inspect` gives it.
fn scale_text(mm_per_unit: f32) -> String {
    let decimals = (5 - mm_per_unit.abs().log10().floor() as i32).clamp(0, 9) as usize;
    format!("{mm_per_unit:.decimals$}")
}

/// The size of a mesh that was written, its triangles and whether it is closed.
fn mesh_line(report: &Report) -> String {
    format!(
        "{:.1} x {:.1} x {:.1} mm (width, depth, height), {} triangles{}, {}{}",
        report.size_mm[0],
        report.size_mm[1],
        report.size_mm[2],
        report.triangles,
        report
            .thinned_from
            .map(|from| format!(" (thinned from {from})"))
            .unwrap_or_default(),
        if report.watertight {
            "watertight".to_string()
        } else if report.open_edges > 0 {
            format!("NOT watertight ({} open edges)", report.open_edges)
        } else {
            format!(
                "closed, {} edges where the surface touches itself",
                report.pinched_edges
            )
        },
        report
            .loose()
            .map(|loose| format!(", {loose}"))
            .unwrap_or_default()
    )
}

/// Writes one part, or each shape of the scene, where it is in the model.
fn write_parts(revision: &Revision, run: &Run, path: &Path, options: ExportOptions) -> bool {
    let complain = |diagnostic: &barro_lang::Diagnostic| {
        eprint!("{}", diagnostic.render(std::io::stderr().is_terminal()));
        false
    };
    let whole = match revision.program_of(None) {
        Ok(program) => program,
        Err(diagnostic) => return complain(&diagnostic),
    };
    if let Some(conflict) = run
        .height
        .and_then(|given| revision.other_height(&whole, given, "--height"))
    {
        eprintln!("{conflict}");
        return false;
    }
    let names: Vec<&str> = match &run.part {
        Some(part) => vec![part.as_str()],
        None => revision.roots.iter().map(String::as_str).collect(),
    };
    let mut programs = Vec::with_capacity(names.len());
    for name in &names {
        match revision.program_of(Some(name)) {
            Ok(program) => programs.push(program),
            Err(diagnostic) => return complain(&diagnostic),
        }
    }
    let pieces: Vec<Piece> = names
        .iter()
        .zip(&programs)
        .map(|(name, program)| Piece { name, program })
        .collect();
    let started = Instant::now();
    match export_in_place(&pieces, &whole, path, options) {
        Ok(done) => {
            for (name, report) in &done.parts {
                println!("part `{name}`: {}", mesh_line(report));
            }
            let parts = match done.parts.len() {
                1 => "1 part".to_string(),
                n => format!("{n} parts"),
            };
            let place = match done.files.as_slice() {
                [one] => one.display().to_string(),
                [first, .., last] => format!(
                    "{} files, {} to {}",
                    done.files.len(),
                    first.display(),
                    file_name(last)
                ),
                [] => path.display().to_string(),
            };
            println!(
                "{parts} in {place}: in place, {} mm per unit ({:.0} ms)",
                scale_text(done.mm_per_unit),
                started.elapsed().as_secs_f64() * 1000.0
            );
            if run.each_part && done.parts.len() == 1 {
                eprintln!(
                    "note: the scene is one shape, `{}`: --each-part writes the shapes that are not joined to another",
                    names[0]
                );
            }
            true
        }
        Err(e) => {
            eprintln!("error: could not write {}: {e}", path.display());
            false
        }
    }
}

fn open_browser(url: &str) {
    let result = if cfg!(target_os = "windows") {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(url).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(url).spawn()
    };
    if result.is_err() {
        eprintln!("warning: could not open the browser; open {url}");
    }
}
