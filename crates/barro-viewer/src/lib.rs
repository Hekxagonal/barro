//! Live viewer: a local, read-only page that shows what the engine is modelling.
//!
//! The viewer only subscribes to the events of `barro-core`; the core does not
//! know it exists. Small events travel as JSON, meshes as binary frames that
//! the page reads straight into typed arrays. Every revision also goes out at
//! once as the program of its distance field, a few kilobytes that a page
//! with a GPU draws exactly, without waiting for the mesh. Only the newest revision is
//! meshed as it arrives: evals that come while a mesh is being built replace
//! each other. An older revision is meshed when a page asks to see it.
//!
//! The pages cannot change the scene. The one thing a page sends back is the
//! grades a person gives to the models of a sheet: see [`grading`].

mod frame;
pub mod grading;
mod palette;

use std::collections::{HashMap, VecDeque};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use barro_core::{Event, Revision};
use barro_mesh::MeshOptions;
use barro_sdf::{Field, Program, Vec3A};
use rayon::prelude::*;
use rust_embed::RustEmbed;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio::sync::{broadcast, watch};

pub use frame::encode as encode_frame;
pub use frame::encode_sdf as encode_sdf_frame;

pub const DEFAULT_PORT: u16 = 7777;

#[derive(Clone, Copy, Debug)]
pub struct ViewerOptions {
    pub port: u16,
    /// Grid cells along the longest side of the model in the preview mesh.
    pub resolution: u32,
}

impl Default for ViewerOptions {
    fn default() -> Self {
        Self {
            port: DEFAULT_PORT,
            resolution: 112,
        }
    }
}

/// A running viewer.
#[derive(Clone)]
pub struct Viewer {
    pub addr: SocketAddr,
    shared: Arc<Shared>,
}

impl std::fmt::Debug for Viewer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Viewer").field("addr", &self.addr).finish()
    }
}

impl Viewer {
    pub fn url(&self) -> String {
        format!("http://localhost:{}", self.addr.port())
    }
}

#[derive(RustEmbed)]
#[folder = "assets/"]
struct Assets;

/// Events kept for pages that connect (or reconnect) later.
const HISTORY: usize = 300;

/// Revisions a page can go back to.
const REVISIONS: usize = 60;

/// The mesh the page shows of one revision.
#[derive(Clone)]
struct Built {
    frame: Bytes,
    /// The `mesh` message, without its stamp.
    mesh: Value,
}

struct Shared {
    port: u16,
    /// Tells the pages apart one run of the viewer from the next.
    session: u64,
    history: Mutex<(u64, VecDeque<Arc<str>>)>,
    messages: broadcast::Sender<Arc<str>>,
    mesh: watch::Sender<Option<Bytes>>,
    /// The newest revision as a program.
    sdf: watch::Sender<Option<Bytes>>,
    resolution: u32,
    revisions: Mutex<VecDeque<Arc<Revision>>>,
    built: Mutex<HashMap<u32, Built>>,
    /// The `inspect` message of each revision measured or being measured,
    /// without its stamp. `None` inside when the measuring broke.
    inspected: Mutex<HashMap<u32, Measured>>,
    grading: grading::Grading,
}

impl Shared {
    /// Stamps a message, keeps it in the history and sends it to every page.
    fn publish(&self, mut message: Value) {
        let mut history = self.history.lock().unwrap();
        history.0 += 1;
        message["seq"] = json!(history.0);
        message["time"] = json!(now_ms());
        let text: Arc<str> = message.to_string().into();
        if history.1.len() == HISTORY {
            history.1.pop_front();
        }
        history.1.push_back(text.clone());
        let _ = self.messages.send(text);
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Starts the viewer on `localhost`, listening to `events`. Must be called
/// inside a tokio runtime. Returns once the port is open.
pub async fn start(
    events: broadcast::Receiver<Event>,
    options: ViewerOptions,
) -> std::io::Result<Viewer> {
    // Local only: the viewer is not meant to be reachable from other machines.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, options.port)).await?;
    let addr = listener.local_addr()?;
    let shared = Arc::new(Shared {
        port: addr.port(),
        session: now_ms(),
        history: Mutex::new((0, VecDeque::new())),
        messages: broadcast::channel(256).0,
        mesh: watch::channel(None).0,
        sdf: watch::channel(None).0,
        resolution: options.resolution,
        revisions: Mutex::new(VecDeque::new()),
        built: Mutex::new(HashMap::new()),
        inspected: Mutex::new(HashMap::new()),
        grading: grading::Grading::new(),
    });

    let (latest, latest_rx) = watch::channel::<Option<Arc<Revision>>>(None);
    tokio::spawn(pump(events, shared.clone(), latest));
    tokio::spawn(mesher(latest_rx, shared.clone()));

    let app = Router::new()
        .route("/ws", get(upgrade))
        .route("/mesh/{revision}", get(old_mesh))
        .route("/sdf/{revision}", get(old_sdf))
        .route("/grid/{id}", get(grid))
        .route("/inspect/{revision}", get(old_inspect))
        .route("/grade/sheet", get(grading::sheet))
        .route("/grade/sdf/{sheet}/{model}", get(grading::sdf))
        .route("/grade/alone/{sheet}/{model}", get(grading::alone))
        .route("/grade/mesh/{sheet}/{model}", get(grading::mesh))
        .route("/grade/answer", post(grading::answer))
        .fallback(asset)
        .with_state(shared.clone());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Ok(Viewer { addr, shared })
}

/// Turns engine events into messages for the pages.
async fn pump(
    mut events: broadcast::Receiver<Event>,
    shared: Arc<Shared>,
    latest: watch::Sender<Option<Arc<Revision>>>,
) {
    loop {
        match events.recv().await {
            Ok(Event::EvalStarted { script }) => {
                shared.publish(json!({ "type": "eval_started", "script": script }));
            }
            Ok(Event::RevisionCreated {
                script,
                changed,
                revision,
            }) => {
                shared.publish(json!({
                    "type": "revision",
                    "rev": revision.id,
                    "script": script,
                    "changed": changed,
                    "roots": revision.roots,
                    "parts": revision.parts.len(),
                    "empty": revision.shown.is_none(),
                    "warnings": revision.warnings,
                    "eval_ms": revision.eval_ms,
                }));
                {
                    let mut revisions = shared.revisions.lock().unwrap();
                    if revisions.len() == REVISIONS {
                        if let Some(old) = revisions.pop_front() {
                            shared.built.lock().unwrap().remove(&old.id);
                            shared.inspected.lock().unwrap().remove(&old.id);
                        }
                    }
                    revisions.push_back(revision.clone());
                    // An old revision on a mesh that is no longer read
                    // would keep its grid alive only to be gone back to:
                    // the engine lets go of it too. Its mesh, when it was
                    // built, can still be shown.
                    let keep = barro_core::affordable(revisions.iter().rev().map(|r| &**r));
                    let mut keep = keep.into_iter().rev();
                    revisions.retain(|old| {
                        let stays = keep.next().unwrap_or(true);
                        if !stays {
                            shared.inspected.lock().unwrap().remove(&old.id);
                        }
                        stays
                    });
                }
                let program = frame::encode_sdf(revision.id, revision.shown.as_deref());
                shared.sdf.send_replace(Some(Bytes::from(program)));
                let _ = latest.send(Some(revision));
            }
            Ok(Event::EvalFailed { script, errors }) => {
                shared.publish(json!({ "type": "error", "script": script, "errors": errors }));
            }
            // Falling behind only loses log lines; the next revision catches up.
            Err(broadcast::error::RecvError::Lagged(_)) => {}
            Err(broadcast::error::RecvError::Closed) => break,
        }
    }
}

/// The preview mesh of a revision and its frame, stamped with `id`. Heavy.
fn mesh_frame(revision: &Revision, id: u32, resolution: u32) -> (Shown, Vec<u8>) {
    // What is looked at: the model, with the meshes it is built on.
    let (shown, colors, curvature, clay) = match &revision.shown {
        Some(program) => {
            let shown = shown_mesh(revision, resolution);
            let colors = palette::vertex_colors(program, &shown.mesh);
            let curvature = palette::curvature_colors(program, &shown.mesh);
            let clay = palette::clay_colors(program, &shown.mesh);
            (shown, colors, curvature, clay)
        }
        None => Default::default(),
    };
    let frame = frame::encode(id, &shown.mesh, &colors, &curvature, &clay, shown.own);
    (shown, frame)
}

/// What a page is given to draw of a revision as triangles.
#[derive(Default)]
struct Shown {
    mesh: barro_mesh::Mesh,
    /// How many of the indices are of the model itself. The rest, after
    /// them, are of the meshes it is built on.
    own: u32,
    /// The side of a cell of the grid the model was meshed on.
    cell: f32,
    coarse: Option<Coarse>,
}

/// A model with walls the preview is too coarse for: it may show them with
/// holes, or not at all.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Coarse {
    /// How thin the walls are, in model units.
    pub(crate) wall: f32,
    /// The side of a cell of the preview.
    pub(crate) cell: f32,
}

/// A wall under this many cells of the grid it is meshed on comes out with
/// holes: both its sides cross the same cells. Measured on a glove 3 mm
/// thick, which had 45 holes at 1.7 cells and none from 2.5.
const HOLED: f32 = 2.0;
/// The cells a thin wall is given when the model is meshed again for it.
const WALL_CELLS: f32 = 3.0;
/// How much finer than asked a preview gets for its thin walls, at most.
const FINEST: f32 = 3.0;
/// The triangles a preview made finer may have, by what the first one had.
const MOST_TRIANGLES: f32 = 500_000.0;
/// And how long it may take, by how long the first one took.
const LONGEST_MS: f64 = 1500.0;

/// The mesh of the model itself for a page, the side of its cells, and
/// whether its walls are too thin for it.
///
/// A fixed number of cells along the model loses a wall that is thin for
/// its size, such as a glove a few millimetres thick: the model is meshed
/// as asked, its walls are measured on that mesh, and when they are under
/// two cells it is meshed again with three cells in them. A model without
/// thin walls, which is nearly every one, is meshed once as before. The
/// second mesh is held to a number of triangles and to a time a page can
/// wait for. When that does not give the walls even two cells, a finer mesh
/// would cost more and still have the holes: the first one is kept and the
/// page is told what it is too coarse for.
fn model_mesh(program: &Program, resolution: u32) -> (barro_mesh::Mesh, f32, Option<Coarse>) {
    let resolution = resolution.clamp(4, barro_mesh::MAX_RESOLUTION);
    let longest = program.bounds().size().max_element();
    let cell = longest / resolution as f32;
    let started = Instant::now();
    let first = barro_mesh::extract(program, MeshOptions::new(resolution));
    let took = started.elapsed().as_secs_f64() * 1000.0;
    let wall = match thin_wall(program, &first, cell) {
        Some(wall) if wall < HOLED * cell => wall,
        _ => return (first, cell, None),
    };
    // Triangles grow with the square of the cells along a side, and the time
    // with a little more than that. Of a wall under a cell the first mesh
    // has only the share that a sample fell in.
    let whole = first.triangle_count() as f32 * (cell / wall).max(1.0);
    let room = [
        FINEST,
        (MOST_TRIANGLES / whole).sqrt(),
        (LONGEST_MS / took.max(1.0)).powf(0.4) as f32,
        barro_mesh::MAX_RESOLUTION as f32 / resolution as f32,
    ];
    let room = room.into_iter().fold(f32::INFINITY, f32::min);
    if room * wall < HOLED * cell {
        return (first, cell, Some(Coarse { wall, cell }));
    }
    let finer = (WALL_CELLS * cell / wall).min(room);
    let cells = (resolution as f32 * finer).ceil() as u32;
    let mesh = barro_mesh::extract(program, MeshOptions::new(cells));
    (mesh, longest / cells as f32, None)
}

/// How thin the walls of a model are: the thickness that a fiftieth of its
/// surface is under, so that the tip of a horn or the edge of a blade, thin
/// at one place only, does not count as a wall. Measured from a sample of
/// the vertices of `mesh`, by how far a ray going straight in travels before
/// it comes out; it stops where a wall is no longer thin for this mesh.
/// `None` when there is nothing to measure.
fn thin_wall(program: &Program, mesh: &barro_mesh::Mesh, cell: f32) -> Option<f32> {
    const RAYS: usize = 6000;
    let stride = (mesh.positions.len() / RAYS).max(1);
    let mut walls: Vec<f32> = (0..mesh.positions.len())
        .into_par_iter()
        .step_by(stride)
        .map(|i| {
            let inward = -Vec3A::from(mesh.normals[i]);
            // Where both sides of a wall cross one cell, its vertex is in
            // the middle of the wall: back onto the surface first.
            let from = Vec3A::from(mesh.positions[i]);
            let off = program.eval(from);
            let from = from + inward * off.clamp(-cell, cell);
            // Start a little inside, so that the ray does not leave at once.
            let mut t = 0.3 * cell;
            let mut before = None;
            while t < HOLED * cell {
                let d = program.eval(from + inward * t);
                if d >= 0.0 {
                    // Out again: where between the last two looks.
                    if let Some((at, inside)) = before {
                        t = at + (t - at) * inside / (inside - d);
                    }
                    break;
                }
                before = Some((t, d));
                t += (-d).clamp(0.15 * cell, cell);
            }
            t
        })
        .collect();
    if walls.is_empty() {
        return None;
    }
    let at = walls.len() / 50;
    Some(*walls.select_nth_unstable_by(at, f32::total_cmp).1)
}

/// The model and the meshes it is built on, each on a grid of its own and
/// then put together. On one grid a piece that fits a mesh closely would
/// share its cells with it: a shirt a few millimetres off a body is thinner
/// than a cell of the body, and the two surfaces come out as one with holes.
/// Apart, the piece gets cells of its own size and the mesh the cells it
/// was read on.
fn shown_mesh(revision: &Revision, resolution: u32) -> Shown {
    let (mut mesh, cell, coarse) = match &revision.program {
        Some(program) => model_mesh(program, resolution),
        None => Default::default(),
    };
    let own = mesh.indices.len() as u32;
    if let Some(reference) = &revision.reference {
        let read = reference_mesh(reference, resolution);
        let first = mesh.positions.len() as u32;
        mesh.positions.extend(&read.positions);
        mesh.normals.extend(&read.normals);
        mesh.parts.extend(&read.parts);
        mesh.indices.extend(read.indices.iter().map(|i| first + i));
    }
    Shown {
        mesh,
        own,
        cell,
        coarse,
    }
}

/// The preview of the meshes a scene read. They are the same from one
/// revision to the next, so the last one is kept.
fn reference_mesh(reference: &Program, resolution: u32) -> Arc<barro_mesh::Mesh> {
    // The grids are told apart and not held: a mesh no scene reads any
    // more is not kept alive by its preview.
    type Kept = (Vec<f32>, Vec<Weak<Field>>, Arc<barro_mesh::Mesh>);
    static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
    let code = reference.bytecode();
    let same = |(ops, fields, _): &&Kept| {
        *ops == code.ops
            && fields.len() == code.fields.len()
            && fields
                .iter()
                .zip(&code.fields)
                .all(|(a, b)| std::ptr::eq(a.as_ptr(), Arc::as_ptr(b)) && a.strong_count() > 0)
    };
    if let Some((_, _, mesh)) = KEPT.lock().unwrap().as_ref().filter(same) {
        return mesh.clone();
    }
    // As fine as the grid it was read on, which is all there is to show,
    // within twice what the model gets.
    let finest = code
        .fields
        .iter()
        .map(|f| f.cell())
        .fold(f32::INFINITY, f32::min);
    let cells = (reference.bounds().size().max_element() / finest).ceil();
    let cells = (cells as u32).clamp(resolution, 2 * resolution);
    let mesh = Arc::new(barro_mesh::extract(reference, MeshOptions::new(cells)));
    let fields = code.fields.iter().map(Arc::downgrade).collect();
    *KEPT.lock().unwrap() = Some((code.ops, fields, mesh.clone()));
    mesh
}

/// Meshes one revision. Heavy: call it off the async threads.
fn build(revision: &Revision, resolution: u32) -> Built {
    let started = Instant::now();
    let (shown, frame) = mesh_frame(revision, revision.id, resolution);
    let mesh = &shown.mesh;
    let mut used: Vec<u16> = mesh.parts.clone();
    used.sort_unstable();
    used.dedup();
    let parts: Vec<Value> = used
        .iter()
        .filter_map(|&id| {
            let name = revision.parts.get(id as usize)?;
            Some(json!({ "name": name, "color": palette::hex(id) }))
        })
        .collect();
    let message = json!({
        "type": "mesh",
        "rev": revision.id,
        "triangles": mesh.triangle_count(),
        "vertices": mesh.positions.len(),
        "bytes": frame.len(),
        "parts": parts,
        "cell": shown.cell,
        // The walls the mesh is too coarse for, when it is.
        "coarse": shown.coarse.map(|c| json!({ "wall": c.wall, "cell": c.cell })),
        "mesh_ms": started.elapsed().as_secs_f64() * 1000.0,
    });

    Built {
        frame: Bytes::from(frame),
        mesh: message,
    }
}

/// Measures one revision: its `inspect` message, without its stamp. Heavy,
/// and far heavier than its mesh when the model is in loose pieces: call it
/// off the async threads.
fn measure(revision: &Revision) -> Value {
    // The same checks the agent gets from `inspect`, in model units: the
    // viewer does not know the height the piece will be printed at.
    let started = Instant::now();
    let boxes: Vec<barro_inspect::PartBox> = revision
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
    let options = barro_inspect::Options {
        resolution: 96,
        print: revision.target == barro_core::Target::Print,
        ..barro_inspect::Options::default()
    };
    let report = revision
        .program
        .as_ref()
        .and_then(|program| barro_inspect::inspect(program, &revision.parts, &boxes, options));
    json!({
        "type": "inspect",
        "rev": revision.id,
        "report": report,
        "inspect_ms": started.elapsed().as_secs_f64() * 1000.0,
    })
}

/// Builds the preview mesh of the newest revision, off the async threads,
/// and then measures it. The mesh goes out as soon as it is there: the
/// measures can take many times longer, and a revision that arrives while
/// they are taken does not wait for them.
async fn mesher(mut latest: watch::Receiver<Option<Arc<Revision>>>, shared: Arc<Shared>) {
    while latest.changed().await.is_ok() {
        loop {
            // Whatever arrived while the previous mesh was being built is
            // skipped.
            let Some(revision) = latest.borrow_and_update().clone() else {
                break;
            };
            let resolution = shared.resolution;
            let id = revision.id;
            let meshed = revision.clone();
            let built = tokio::task::spawn_blocking(move || build(&meshed, resolution)).await;
            if let Ok(built) = built {
                shared.publish(built.mesh.clone());
                // `send` would drop the frame while no page is connected.
                shared.mesh.send_replace(Some(built.frame.clone()));
                shared.built.lock().unwrap().insert(id, built);
            }
            let measuring = measured(&shared, revision);
            tokio::select! {
                report = measuring => {
                    if let Some(report) = report {
                        shared.publish(report);
                    }
                    break;
                }
                // A newer revision: its mesh first. The measures of this one
                // end on their own and are kept for a page that goes back
                // to it.
                changed = latest.changed() => {
                    if changed.is_err() {
                        return;
                    }
                }
            }
        }
    }
}

/// The revision `id`, when the viewer still keeps it.
fn kept(shared: &Shared, id: u32) -> Option<Arc<Revision>> {
    let revisions = shared.revisions.lock().unwrap();
    revisions.iter().find(|r| r.id == id).cloned()
}

/// The mesh the page shows of a revision it asks for, built now if it was
/// skipped when it arrived. `None` when the revision is gone or never
/// existed.
async fn built(shared: &Arc<Shared>, id: u32) -> Option<Built> {
    if let Some(built) = shared.built.lock().unwrap().get(&id) {
        return Some(built.clone());
    }
    let revision = kept(shared, id)?;
    let resolution = shared.resolution;
    let built = tokio::task::spawn_blocking(move || build(&revision, resolution))
        .await
        .ok()?;
    if kept(shared, id).is_some() {
        shared.built.lock().unwrap().insert(id, built.clone());
    }
    Some(built)
}

/// The same for the measures of a revision.
async fn inspected(shared: &Arc<Shared>, id: u32) -> Option<Value> {
    let revision = kept(shared, id)?;
    measured(shared, revision).await
}

/// The measures of a revision, taken once however many ask: the mesher and
/// a page that got the mesh first wait for the same run. It goes on when
/// whoever asked stops waiting.
async fn measured(shared: &Arc<Shared>, revision: Arc<Revision>) -> Option<Value> {
    let cell = {
        let mut inspected = shared.inspected.lock().unwrap();
        inspected.entry(revision.id).or_default().clone()
    };
    let run = tokio::spawn(async move {
        let measuring = || async {
            tokio::task::spawn_blocking(move || measure(&revision))
                .await
                .ok()
        };
        cell.get_or_init(measuring).await.clone()
    });
    run.await.ok().flatten()
}

/// The measures of one revision, shared by all who wait for them.
type Measured = Arc<tokio::sync::OnceCell<Option<Value>>>;

const GONE: &str = "this revision is no longer kept by the viewer";

async fn old_mesh(State(shared): State<Arc<Shared>>, Path(id): Path<u32>) -> Response {
    match built(&shared, id).await {
        Some(built) => (
            [
                (header::CONTENT_TYPE, "application/octet-stream"),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            built.frame,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, GONE).into_response(),
    }
}

async fn old_sdf(State(shared): State<Arc<Shared>>, Path(id): Path<u32>) -> Response {
    let revision = {
        let revisions = shared.revisions.lock().unwrap();
        revisions.iter().find(|r| r.id == id).cloned()
    };
    match revision {
        Some(revision) => (
            [
                (header::CONTENT_TYPE, "application/octet-stream"),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            frame::encode_sdf(id, revision.shown.as_deref()),
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, GONE).into_response(),
    }
}

/// The samples of a grid the page was told of and does not have. They are
/// named by what is in them, so a page may keep them for good.
async fn grid(State(shared): State<Arc<Shared>>, Path(id): Path<String>) -> Response {
    let found = {
        let revisions = shared.revisions.lock().unwrap();
        let shown = revisions.iter().rev().flat_map(|r| r.fields());
        shown
            .chain(shared.grading.fields())
            .find(|field| frame::grid_name(field) == id)
    };
    let Some(field) = found else {
        return (
            StatusCode::NOT_FOUND,
            "this grid is no longer kept by the viewer",
        )
            .into_response();
    };
    match tokio::task::spawn_blocking(move || frame::encode_grid(&field)).await {
        Ok(samples) => (
            [
                (header::CONTENT_TYPE, "application/octet-stream"),
                (
                    header::CACHE_CONTROL,
                    "private, max-age=31536000, immutable",
                ),
            ],
            samples,
        )
            .into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn old_inspect(State(shared): State<Arc<Shared>>, Path(id): Path<u32>) -> Response {
    match inspected(&shared, id).await {
        Some(report) => (
            [
                (header::CONTENT_TYPE, "application/json"),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            report.to_string(),
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, GONE).into_response(),
    }
}

/// False for a request that a page of another site makes.
fn same_origin(shared: &Shared, headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    let allowed = [
        format!("http://localhost:{}", shared.port),
        format!("http://127.0.0.1:{}", shared.port),
    ];
    allowed.iter().any(|a| origin.as_bytes() == a.as_bytes())
}

async fn upgrade(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    // A page of another site must not read the scene through this socket.
    if !same_origin(&shared, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    ws.on_upgrade(move |socket| client(socket, shared))
}

async fn client(mut socket: WebSocket, shared: Arc<Shared>) {
    // Subscribe before reading the history, so nothing falls in between; the
    // page drops what it gets twice by `seq`.
    let mut messages = shared.messages.subscribe();
    let mut mesh = shared.mesh.subscribe();
    let mut sdf = shared.sdf.subscribe();
    let history: Vec<Arc<str>> = shared.history.lock().unwrap().1.iter().cloned().collect();

    let hello = json!({
        "type": "hello",
        "version": env!("CARGO_PKG_VERSION"),
        "session": shared.session,
    })
    .to_string();
    if socket.send(Message::Text(hello.into())).await.is_err() {
        return;
    }
    for text in history {
        if socket
            .send(Message::Text(text.as_ref().into()))
            .await
            .is_err()
        {
            return;
        }
    }
    let current = sdf.borrow_and_update().clone();
    if let Some(frame) = current {
        if socket.send(Message::Binary(frame)).await.is_err() {
            return;
        }
    }
    let current = mesh.borrow_and_update().clone();
    if let Some(frame) = current {
        if socket.send(Message::Binary(frame)).await.is_err() {
            return;
        }
    }

    loop {
        tokio::select! {
            message = messages.recv() => match message {
                Ok(text) => {
                    if socket.send(Message::Text(text.as_ref().into())).await.is_err() {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => break,
            },
            changed = mesh.changed() => {
                if changed.is_err() {
                    break;
                }
                let frame = mesh.borrow_and_update().clone();
                if let Some(frame) = frame {
                    if socket.send(Message::Binary(frame)).await.is_err() {
                        break;
                    }
                }
            }
            changed = sdf.changed() => {
                if changed.is_err() {
                    break;
                }
                let frame = sdf.borrow_and_update().clone();
                if let Some(frame) = frame {
                    if socket.send(Message::Binary(frame)).await.is_err() {
                        break;
                    }
                }
            }
            incoming = socket.recv() => match incoming {
                // Read-only: whatever the page sends is ignored.
                Some(Ok(_)) => {}
                _ => break,
            },
        }
    }
}

async fn asset(uri: Uri) -> Response {
    let path = match uri.path().trim_start_matches('/') {
        "" => "index.html",
        "grade" => "grade.html",
        path => path,
    };
    let Some(file) = Assets::get(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("wgsl") => "text/wgsl; charset=utf-8",
        _ => "text/plain; charset=utf-8",
    };
    (
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        file.data.into_owned(),
    )
        .into_response()
}
