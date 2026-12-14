//! `barro`: runs a `.barro` script through the same engine the MCP server uses.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use barro_core::{Engine, Revision};
use barro_mesh::export::{export, ExportOptions, Format};
use barro_render::{render_grid, RenderOptions};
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
    /// Writes the mesh; the extension picks the format: .stl, .3mf, .glb or .obj
    #[arg(long, value_name = "FILE", requires = "height")]
    export: Option<PathBuf>,
    /// Height of the exported piece, in millimetres
    #[arg(long, value_name = "MM")]
    height: Option<f32>,
    /// Grid cells along the longest side of the exported mesh
    #[arg(long, default_value_t = 200, value_name = "CELLS")]
    resolution: u32,
    /// Shows and exports only this part instead of the whole model
    #[arg(long, value_name = "NAME")]
    part: Option<String>,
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
        Command::Run(run) => match run_command(run) {
            Ok(code) => code,
            Err(message) => {
                eprintln!("error: {message}");
                ExitCode::FAILURE
            }
        },
    }
}

fn run_command(run: Run) -> Result<ExitCode, String> {
    let mut engine = Engine::new();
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
                done &= write_view(&revision, run.part.as_deref(), path, run.size);
            }
            if let (Some(path), Some(height)) = (&run.export, run.height) {
                done &= write_mesh(&revision, run, path, height);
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
        [] => "empty scene".to_string(),
        [one] => format!("model `{one}`"),
        many => format!("{} unused parts", many.len()),
    };
    format!(
        "revision {}: {model}, {} parts, eval in {:.1} ms",
        revision.id,
        revision.parts.len(),
        revision.eval_ms
    )
}

fn write_view(revision: &Revision, part: Option<&str>, path: &Path, size: u32) -> bool {
    let program = match revision.program_of(part) {
        Ok(program) => program,
        Err(diagnostic) => {
            eprint!("{}", diagnostic.render(std::io::stderr().is_terminal()));
            return false;
        }
    };
    let started = Instant::now();
    let options = RenderOptions {
        size: size.clamp(16, 4096),
        ..RenderOptions::default()
    };
    let image = render_grid(&program, options);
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

fn write_mesh(revision: &Revision, run: &Run, path: &Path, height_mm: f32) -> bool {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let Some(format) = Format::from_extension(extension) else {
        eprintln!(
            "error: cannot tell the format of {}: use the extension .stl, .3mf, .glb or .obj",
            path.display()
        );
        return false;
    };
    let program = match revision.program_of(run.part.as_deref()) {
        Ok(program) => program,
        Err(diagnostic) => {
            eprint!("{}", diagnostic.render(std::io::stderr().is_terminal()));
            return false;
        }
    };
    let options = ExportOptions {
        format,
        height_mm,
        resolution: run.resolution.clamp(16, 1024),
    };
    let started = Instant::now();
    match export(&program, path, options) {
        Ok(report) => {
            println!(
                "mesh in {}: {:.1} x {:.1} x {:.1} mm (width, depth, height), {} triangles, {} ({:.0} ms)",
                path.display(),
                report.size_mm[0],
                report.size_mm[1],
                report.size_mm[2],
                report.triangles,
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
