// Barro viewer: read-only. Listens to the engine over a WebSocket, shows the
// newest revision in 3D, the checks of the model and the log of every eval.
// Older revisions are asked for over HTTP when the timeline is used.
//
// The model is drawn in one of two ways. Exact: the program of its distance
// field runs on the GPU (sdf.js), which shows the true surface as soon as the
// eval ends. Mesh: the triangles the engine sends a moment later, the only
// way without WebGPU, and the one used for the wireframe and for comparing.
// While the camera moves, Exact shows the mesh too: walking the rays again for
// every step of a drag is more than a GPU can do for a model with many parts.

import * as THREE from 'three';
import { OrbitControls } from '/vendor/OrbitControls.js';
import { createRenderer, describe, isProgram } from '/sdf.js';

const $ = (id) => document.getElementById(id);
const nf = new Intl.NumberFormat('en-US');
const ms = (v) => `${new Intl.NumberFormat('en-US', { maximumFractionDigits: v < 10 ? 1 : 0 }).format(v)} ms`;

// ---------------------------------------------------------------- viewport

const canvas = $('canvas');
const viewport = $('viewport');
const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: true });
renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));

const scene = new THREE.Scene();
const camera = new THREE.PerspectiveCamera(35, 1, 0.01, 1000);
camera.position.set(1.6, 1.2, 3);

scene.add(new THREE.HemisphereLight(0xfff4e8, 0x2b2623, 1.15));
const key = new THREE.DirectionalLight(0xffffff, 1.9);
const fill = new THREE.DirectionalLight(0xdfe8ff, 0.55);
// The lights follow the camera, so the model is always lit from the viewer's side.
camera.add(key, fill);
key.position.set(-1.2, 1.6, 2);
fill.position.set(2, -0.4, 1);
scene.add(camera);

const grid = new THREE.GridHelper(1, 10, 0x6f665e, 0x443f3b);
grid.material.transparent = true;
grid.material.opacity = 0.6;
const axes = new THREE.AxesHelper(1);
scene.add(grid, axes);

// The clay of sdf.wgsl, in linear light: the mesh stands in for the exact
// surface while the camera moves, and must not change colour.
const CLAY = new THREE.Color().setRGB(0.72, 0.58, 0.49);
const material = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.78, metalness: 0 });
const wireMaterial = new THREE.MeshBasicMaterial({ color: 0x000000, wireframe: true, transparent: true, opacity: 0.22 });
const inkMaterial = new THREE.MeshBasicMaterial({ color: 0x000000 });
const model = new THREE.Mesh(new THREE.BufferGeometry(), material);
const wire = new THREE.Mesh(model.geometry, wireMaterial);
// The revision being compared with, standing to the left of the model.
const other = new THREE.Mesh(new THREE.BufferGeometry(), material);
model.visible = wire.visible = other.visible = false;
scene.add(model, wire, other);

const controls = new OrbitControls(camera, canvas);
controls.addEventListener('change', () => {
  if (held) moving = true;
  // The exact picture is of the old camera: the mesh stands in for it.
  if (exact && meshReady()) standIn(true);
  draw();
});
controls.addEventListener('start', () => {
  held = true;
  clearTimeout(settling);
});
controls.addEventListener('end', () => {
  held = false;
  clearTimeout(settling);
  // The wheel ends after every notch: wait for the last one.
  settling = setTimeout(() => {
    if (!moving) return;
    moving = false;
    draw();
  }, SETTLE_MS);
});

// The GPU renderer, when this browser has one; `exact` says it is in use.
const sdfCanvas = $('canvas-sdf');
let gpu = null;
let exact = false;
// Rays cost more than triangles: this many pixels at most, stretched to fit.
const EXACT_PIXELS = 1.4e6;
// The same while the camera moves and there is no mesh to show yet.
const MOVING_PIXELS = 0.06e6;
const SETTLE_MS = 150;
let held = false; // the person has hold of the camera
let moving = false; // and it moved; stays on until it settles
let settling = 0;
let coarse = false; // the picture being drawn is one of a moving camera
let again = false; // the camera moved on while it was drawn
let meshRev = 0; // the revision whose mesh is in `model`

const meshReady = () => meshRev === (shown ?? live) && model.geometry.userData.empty === false;

// Shows the mesh in place of the exact picture, or takes it away.
function standIn(on) {
  model.visible = on;
  sdfCanvas.hidden = on;
}

function drawExact() {
  if (moving && meshReady()) {
    standIn(true);
    gpu.cancel();
    return;
  }
  // Without a mesh, coarse pictures follow the camera, each drawn whole.
  if (moving && coarse && gpu.busy) {
    again = true;
    return;
  }
  coarse = moving;
  again = false;
  const scale = Math.min(1, Math.sqrt((moving ? MOVING_PIXELS : EXACT_PIXELS) / (canvas.width * canvas.height)));
  const size = [canvas.width, canvas.height].map((n) => Math.max(1, Math.round(n * scale)));
  gpu.render(camera, mode(), ...size).then((done) => {
    if (!done || !exact) return;
    standIn(false);
    renderer.render(scene, camera);
    if (again) draw();
  });
}

let pending = false;
function draw() {
  if (pending) return;
  pending = true;
  requestAnimationFrame(() => {
    pending = false;
    if (exact) drawExact();
    renderer.render(scene, camera);
  });
}

new ResizeObserver(() => {
  const { clientWidth: w, clientHeight: h } = viewport;
  if (!w || !h) return;
  renderer.setSize(w, h, false);
  camera.aspect = w / h;
  camera.updateProjectionMatrix();
  draw();
}).observe(viewport);

let framed = false;
const extent = new THREE.Box3(); // of what is shown
function frame() {
  const sphere = new THREE.Sphere();
  const box = extent;
  if (box.isEmpty()) return;
  box.getBoundingSphere(sphere);
  if (!(sphere.radius > 0)) return;
  // Three-quarter view from the front (+Z), a bit to the right and above.
  const dir = new THREE.Vector3(0.5, 0.36, 1).normalize();
  const distance = (sphere.radius / Math.sin(THREE.MathUtils.degToRad(camera.fov / 2))) * 1.12;
  controls.target.copy(sphere.center);
  camera.position.copy(sphere.center).addScaledVector(dir, distance);
  camera.near = distance / 200;
  camera.far = distance * 50;
  camera.updateProjectionMatrix();
  controls.update();
  framed = true;
  draw();
}

const SRGB_TO_LINEAR = Float32Array.from({ length: 256 }, (_, i) => {
  const c = i / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
});

// What is on screen: `shown` is the revision in the viewport (null follows
// the newest), `compared` the one standing next to it (null for none).
let live = 0;
let shown = null;
let compared = null;
const frames = new Map(); // revision -> ArrayBuffer of the mesh
const programs = new Map(); // revision -> ArrayBuffer of the distance field
const reports = new Map(); // revision -> report of the checks, or null
const legends = new Map(); // revision -> parts of the legend
const KEPT = 16;

const revisionOf = (buffer) => new DataView(buffer).getUint32(4, true);

function linear(rgba, vertices) {
  // The palette is sRGB; the renderer works in linear light.
  const colors = new Float32Array(vertices * 3);
  for (let i = 0; i < vertices; i++) {
    colors[i * 3] = SRGB_TO_LINEAR[rgba[i * 4]];
    colors[i * 3 + 1] = SRGB_TO_LINEAR[rgba[i * 4 + 1]];
    colors[i * 3 + 2] = SRGB_TO_LINEAR[rgba[i * 4 + 2]];
  }
  return new THREE.BufferAttribute(colors, 3);
}

// Frame layout: see crates/barro-viewer/src/frame.rs.
function geometryOf(buffer) {
  const view = new DataView(buffer);
  if (buffer.byteLength < 16 || view.getUint32(0, true) !== 0x52524142) return null;
  const vertices = view.getUint32(8, true);
  const indices = view.getUint32(12, true);
  let offset = 16;
  const positions = new Float32Array(buffer, offset, vertices * 3);
  offset += vertices * 12;
  const normals = new Float32Array(buffer, offset, vertices * 3);
  offset += vertices * 12;
  const parts = new Uint8Array(buffer, offset, vertices * 4);
  offset += vertices * 4;
  const curvature = new Uint8Array(buffer, offset, vertices * 4);
  offset += vertices * 4;
  const index = new Uint32Array(buffer, offset, indices);
  offset += indices * 4;
  // Only a model built on a mesh that was read has this: the clay, and the
  // grey of that mesh.
  const clay = buffer.byteLength >= offset + vertices * 4 && vertices > 0 ? new Uint8Array(buffer, offset, vertices * 4) : null;

  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.BufferAttribute(positions, 3));
  geometry.setAttribute('normal', new THREE.BufferAttribute(normals, 3));
  geometry.userData = {
    parts: linear(parts, vertices),
    curvature: linear(curvature, vertices),
    clay: clay && linear(clay, vertices),
    empty: indices === 0,
  };
  geometry.setAttribute('color', colorsOf(geometry.userData, mode()));
  geometry.setIndex(new THREE.BufferAttribute(index, 1));
  geometry.computeBoundingSphere();
  geometry.computeBoundingBox();
  return geometry;
}

const mode = () => $('opt-mode').value;

// The colours of a mesh in a mode: in clay, only one built on a mesh that
// was read has any.
const colorsOf = (data, m) => (m === 'curvature' ? data.curvature : m === 'parts' ? data.parts : (data.clay ?? data.parts));

function applyMode() {
  const m = mode();
  const flat = m === 'silhouette';
  model.material = other.material = flat ? inkMaterial : material;
  // The clay has colours of its own when a mesh that was read is in it.
  const greyed = !flat && m === 'clay' && Boolean(model.geometry.userData.clay);
  material.vertexColors = m === 'parts' || m === 'curvature' || greyed;
  material.color.copy(material.vertexColors ? new THREE.Color(0xffffff) : CLAY);
  material.needsUpdate = true;
  for (const mesh of [model, other]) {
    const data = mesh.geometry.userData;
    if (data.parts) mesh.geometry.setAttribute('color', colorsOf(data, m));
  }
  viewport.classList.toggle('light', flat);
  grid.visible = axes.visible = !flat;
  wire.visible = !flat && $('opt-wire').checked && model.visible;
  $('legend').hidden = m !== 'parts';
  draw();
}

async function frameOf(rev) {
  if (frames.has(rev)) return frames.get(rev);
  const response = await fetch(`/mesh/${rev}`);
  if (!response.ok) return null;
  const buffer = await response.arrayBuffer();
  keep(rev, buffer);
  return buffer;
}

function keep(rev, buffer, kept = frames) {
  kept.set(rev, buffer);
  for (const old of kept.keys()) {
    if (kept.size <= KEPT) break;
    if (old !== rev && old !== (shown ?? live) && old !== compared) kept.delete(old);
  }
}

async function programOf(rev) {
  if (programs.has(rev)) return programs.get(rev);
  const response = await fetch(`/sdf/${rev}`).catch(() => null);
  if (!response?.ok) return null;
  const buffer = await response.arrayBuffer();
  if (!isProgram(buffer)) return null;
  keep(rev, buffer, programs);
  return buffer;
}

// The grid sits on y = 0 and grows with what is shown, in round steps.
function fitGrid(radius) {
  const reach = Math.max(Math.abs(extent.min.x), Math.abs(extent.max.x), Math.abs(extent.min.z), Math.abs(extent.max.z), 0.5);
  grid.scale.setScalar(Math.ceil(reach * 2.4));
  axes.scale.setScalar(Math.max(radius * 0.35, 0.1));
}

// Puts the mesh of a revision in `model`, for when the camera moves.
async function prepareMesh(rev) {
  if (meshRev === rev) return;
  const buffer = await frameOf(rev).catch(() => null);
  if (!buffer || !exact || meshRev === rev || rev !== (shown ?? live)) return;
  const geometry = geometryOf(buffer);
  if (!geometry) return;
  setMesh(rev, geometry);
  if (moving) draw();
}

function setMesh(rev, geometry) {
  model.geometry.dispose();
  model.geometry = wire.geometry = geometry;
  meshRev = rev;
}

// The walls a mesh is too coarse for, by revision: the engine says so with
// the mesh. The page says it while the mesh is what is looked at, so that a
// hole in a thin wall is not taken for one of the model.
const coarseOf = new Map();
const short = (n) => Number(n.toPrecision(2)).toString();

function showCoarse() {
  const coarse = coarseOf.get(shown ?? live);
  const note = $('coarse');
  note.hidden = !coarse || exact || model.geometry.userData.empty !== false;
  if (note.hidden) return;
  const truth = gpu && !gpu.lost ? 'Surface: Exact shows the model as it is.' : 'The pictures of `view` and an export show the model as it is.';
  note.textContent = `This mesh is coarser than the model: walls about ${short(coarse.wall)} thick, in cells of ${short(coarse.cell)}, may show with holes or not at all. ${truth}`;
}

function showExact(rev, program) {
  const info = describe(program);
  // The samples of a mesh that was read may still be on their way: the
  // picture is drawn when they are here.
  const set = gpu.setProgram(program);
  if (set instanceof Promise) set.then((ready) => ready && rev === (shown ?? live) && draw());
  exact = !info.empty;
  other.visible = false;
  // The mesh, when it is already here, shows until the exact picture is done.
  standIn(exact && meshReady());
  if (!exact) sdfCanvas.hidden = true;
  else prepareMesh(rev);
  $('caption').hidden = true;
  $('hint').hidden = !info.empty;
  $('hint').textContent = 'The scene is empty.';
  if (!info.empty) {
    extent.set(new THREE.Vector3(...info.min), new THREE.Vector3(...info.max));
    fitGrid(extent.getBoundingSphere(new THREE.Sphere()).radius);
  }
  applyMode();
  showLegend(rev);
  showCoarse();
  showChecks(rev);
  showTimeline();
  if (!info.empty && (!framed || show.layout !== '')) frame();
  show.layout = '';
  draw();
}

let showing = 0; // guards against an older request finishing last
async function show() {
  const turn = ++showing;
  const rev = shown ?? live;
  if (gpu && !gpu.lost && $('opt-surface').value === 'exact' && !$('opt-wire').checked && !compared) {
    const program = await programOf(rev);
    if (turn !== showing) return;
    if (program) return showExact(rev, program);
  }
  const [main, side] = await Promise.all([frameOf(rev), compared ? frameOf(compared) : null]);
  if (turn !== showing) return;
  exact = false;
  gpu?.cancel();
  sdfCanvas.hidden = true;
  const geometry = main && geometryOf(main);
  if (!geometry) {
    if (rev) $('hint').textContent = `Revision ${rev} is no longer kept by the viewer.`;
    $('hint').hidden = !rev;
    return;
  }
  setMesh(rev, geometry);
  showCoarse();
  const empty = geometry.userData.empty;
  model.visible = !empty;
  $('hint').hidden = !empty;
  $('hint').textContent = 'The scene is empty.';

  const sideGeometry = side && geometryOf(side);
  other.geometry.dispose();
  other.geometry = sideGeometry ?? new THREE.BufferGeometry();
  other.visible = Boolean(sideGeometry) && !sideGeometry.userData.empty;
  if (other.visible && !empty) {
    // Side by side on X, feet on the same floor, a gap of a fifth between.
    const a = sideGeometry.boundingBox;
    const b = geometry.boundingBox;
    const gap = Math.max(a.max.x - a.min.x, b.max.x - b.min.x) * 0.2;
    other.position.x = b.min.x - gap - a.max.x;
  }
  const caption = $('caption');
  caption.hidden = !other.visible;
  caption.textContent = `left: revision ${compared} · right: revision ${rev}`;

  if (!empty) {
    extent.setFromObject(model);
    if (other.visible) extent.union(new THREE.Box3().setFromObject(other));
    fitGrid(geometry.boundingSphere.radius);
  }
  applyMode();
  showLegend(rev);
  showChecks(rev);
  showTimeline();
  const layout = `${other.visible ? compared : ''}`;
  if (!empty && (!framed || layout !== show.layout)) frame();
  show.layout = layout;
  draw();
}

function showLegend(rev) {
  $('legend').replaceChildren(
    ...(legends.get(rev) ?? []).map((p) => {
      const li = el('li');
      const dot = el('i');
      dot.style.background = p.color;
      li.append(dot, document.createTextNode(p.name));
      return li;
    }),
  );
}

$('opt-mode').addEventListener('change', applyMode);
// The wireframe is of the mesh: asking for it changes what is drawn.
$('opt-wire').addEventListener('change', show);
$('opt-surface').addEventListener('change', show);
$('btn-frame').addEventListener('click', frame);
window.addEventListener('keydown', (e) => {
  if (e.target instanceof HTMLSelectElement) return;
  if (e.key.toLowerCase() === 'f' && !e.ctrlKey && !e.metaKey && !e.altKey) frame();
});

// ---------------------------------------------------------------- timeline

const changes = new Map(); // revision -> names of the parts it changed

function showTimeline() {
  const current = shown ?? live;
  $('timeline-bar').hidden = live === 0;
  $('btn-live').hidden = shown === null;
  for (const button of $('timeline').querySelectorAll('button')) {
    const rev = Number(button.dataset.rev);
    button.setAttribute('aria-pressed', String(rev === current));
    button.classList.toggle('compared', rev === compared);
  }
}

function addRevision(rev, changed) {
  changes.set(rev, changed);
  const list = $('timeline');
  const stick = list.scrollWidth - list.scrollLeft - list.clientWidth < 40;
  const button = el('button', null, String(rev));
  button.type = 'button';
  button.dataset.rev = rev;
  button.title = changed.length ? `Revision ${rev}: changed ${changed.join(', ')}` : `Revision ${rev}`;
  button.addEventListener('click', () => {
    shown = rev === live ? null : rev;
    show();
  });
  const li = el('li');
  li.append(button);
  list.append(li);
  if (stick) list.scrollLeft = list.scrollWidth;
  $('compare').append(new Option(`revision ${rev}`, rev));
}

$('btn-live').addEventListener('click', () => {
  shown = null;
  show();
});
$('compare').addEventListener('change', (e) => {
  compared = Number(e.target.value) || null;
  show();
});

// ------------------------------------------------------------------ checks

const num = (v) => new Intl.NumberFormat('en-US', { maximumFractionDigits: 2 }).format(v);
const percent = (v) => `${new Intl.NumberFormat('en-US', { maximumFractionDigits: 1 }).format(v * 100)}%`;

async function showChecks(rev) {
  if (!reports.has(rev)) {
    const response = await fetch(`/inspect/${rev}`).catch(() => null);
    if (response?.ok) reports.set(rev, (await response.json()).report);
    if (rev !== (shown ?? live)) return;
  }
  const report = reports.get(rev);
  const box = $('checks');
  $('checks-rev').textContent = rev ? `· revision ${rev}` : '';
  if (!report) {
    box.replaceChildren(el('p', 'empty', 'This revision has no shape to measure.'));
    return;
  }
  const rows = [
    ['Size', `${num(report.size[0])} wide · ${num(report.size[1])} tall · ${num(report.size[2])} deep`],
    ['Volume', num(report.volume)],
    ['Pieces', report.pieces.length, report.pieces.length > 1],
    ['Closed cavities', report.cavities],
    ['Thinnest wall', `${num(report.wall.min)}${report.wall.part ? ` in ${report.wall.part}` : ''}`],
    ['Overhang', `${percent(report.overhang.area_share)} of the surface`, report.overhang.area_share > 0.25],
    ['Starts in mid-air', report.overhang.island_count, report.overhang.island_count > 0],
    ['Needs supports under', report.overhang.supports.length ? report.overhang.supports.map((s) => s.part).join(', ') : 'nothing'],
    ['Bed contact', `${percent(report.base.contact_share)} of the footprint`, report.base.contact_share < 0.03],
    ['Stands', report.base.stands ? 'yes' : 'no', !report.base.stands],
    ['Mirrored on X', report.symmetry.mirrored_x ? 'yes' : `no (off by ${num(report.symmetry.deviation)})`],
  ];
  // A model that is not made to be printed is not marked for what a printer minds.
  const printing = report.print_checks;
  const always = ['Pieces'];
  const dl = el('dl');
  for (const [name, value, bad] of rows) {
    dl.append(el('dt', null, name), el('dd', bad && (printing || always.includes(name)) ? 'bad' : null, String(value)));
  }
  const nodes = [dl];
  if (report.issues.length) {
    const ul = el('ul');
    for (const issue of report.issues) ul.append(el('li', null, issue));
    nodes.push(ul);
  } else {
    nodes.push(el('p', 'fine', 'Nothing to fix.'));
  }
  nodes.push(el('p', 'note', printing
    ? 'In model units. Thin walls are checked when the agent inspects with a height in millimetres.'
    : 'In model units. The scene says target display: nothing about printing is checked.'));
  box.replaceChildren(...nodes);
}

// --------------------------------------------------------------------- log

const entries = $('entries');
let open = null; // the entry of the eval that is running
const byRevision = new Map();

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function newEntry(script, time) {
  $('log-empty')?.remove();
  const stick = entries.scrollHeight - entries.scrollTop - entries.clientHeight < 40;
  const entry = el('article', 'entry');
  const header = el('header');
  const badge = el('span', 'badge', 'evaluating');
  const meta = el('span', 'meta');
  const when = el('time', null, new Date(time).toLocaleTimeString('en-US'));
  header.append(badge, meta, when);
  entry.append(header, el('pre', null, script.trim() || '(empty script)'));
  entries.append(entry);
  if (stick) entries.scrollTop = entries.scrollHeight;
  return { entry, badge, meta, parts: {} };
}

function setMeta(item) {
  item.meta.textContent = Object.values(item.parts).join(' · ');
}

function addDiagnostics(item, list) {
  if (!list?.length) return;
  const ul = el('ul', 'diags');
  for (const d of list) {
    const li = el('li', d.severity);
    const where = [d.severity === 'warning' ? 'warning' : 'error'];
    if (d.line) where.push(`line ${d.line}`);
    if (d.part) where.push(d.part);
    li.append(el('span', 'where', where.join(' · ')), document.createTextNode(d.message));
    if (d.help) li.append(el('span', 'help', d.help));
    ul.append(li);
  }
  item.entry.append(ul);
  entries.scrollTop = entries.scrollHeight;
}

function onMessage(m) {
  switch (m.type) {
    case 'eval_started':
      open = newEntry(m.script, m.time);
      break;
    case 'revision': {
      const item = open ?? newEntry(m.script, m.time);
      open = null;
      item.entry.dataset.state = m.warnings.length ? 'warn' : 'ok';
      item.badge.textContent = `revision ${m.rev}`;
      item.parts.eval = `eval ${ms(m.eval_ms)}`;
      setMeta(item);
      addDiagnostics(item, m.warnings);
      byRevision.set(m.rev, item);
      live = m.rev;
      addRevision(m.rev, m.changed ?? []);
      showTimeline();
      $('stats').hidden = false;
      $('stat-rev').textContent = m.rev;
      $('stat-eval').textContent = ms(m.eval_ms);
      // The exact surface does not wait for the mesh.
      if (gpu && shown === null) show();
      break;
    }
    case 'error': {
      const item = open ?? newEntry(m.script, m.time);
      open = null;
      item.entry.dataset.state = 'err';
      const n = m.errors.length;
      item.badge.textContent = n === 1 ? '1 error' : `${n} errors`;
      item.parts.note = 'the scene did not change';
      setMeta(item);
      addDiagnostics(item, m.errors);
      break;
    }
    case 'mesh': {
      const item = byRevision.get(m.rev);
      if (item) {
        item.parts.mesh = `mesh ${ms(m.mesh_ms)}`;
        item.parts.tris = `${nf.format(m.triangles)} triangles`;
        setMeta(item);
      }
      $('stat-tris').textContent = nf.format(m.triangles);
      $('stat-mesh').textContent = ms(m.mesh_ms);
      legends.set(m.rev, m.parts);
      if (m.coarse) coarseOf.set(m.rev, m.coarse);
      if (m.rev === (shown ?? live)) showLegend(m.rev);
      showCoarse();
      break;
    }
    case 'grading':
      // The agent put models up for grading, on a page of their own.
      $('to-grade').hidden = false;
      $('to-grade').textContent = m.models === 1 ? '1 model to grade' : `${m.models} models to grade`;
      break;
    case 'inspect':
      reports.set(m.rev, m.report);
      if (m.rev === (shown ?? live)) showChecks(m.rev);
      break;
  }
}

// --------------------------------------------------------------- connection

const status = $('status');
function setStatus(state, text) {
  status.dataset.state = state;
  status.lastElementChild.textContent = text;
}

let session = null;
let lastSeq = 0;

function connect() {
  const socket = new WebSocket(`ws://${location.host}/ws`);
  socket.binaryType = 'arraybuffer';
  socket.onopen = () => setStatus('open', 'connected');
  socket.onmessage = (event) => {
    if (typeof event.data !== 'string') {
      const rev = revisionOf(event.data);
      if (isProgram(event.data)) {
        keep(rev, event.data, programs);
        if (gpu && shown === null && rev === live) show();
        return;
      }
      keep(rev, event.data);
      // The exact surface is already on screen; the mesh waits for the camera
      // to move.
      if (exact && !compared) {
        if (rev === (shown ?? live)) prepareMesh(rev);
        return;
      }
      // Following the newest: show it. Looking at an older one: stay there.
      if (shown === null || compared === rev) show();
      return;
    }
    const m = JSON.parse(event.data);
    if (m.type === 'hello') {
      // A new engine process starts a new log; a reconnection to the same one
      // only receives again what the page already has.
      if (session !== null && session !== m.session) location.reload();
      session = m.session;
      return;
    }
    if (m.seq <= lastSeq) return;
    lastSeq = m.seq;
    onMessage(m);
  };
  socket.onclose = () => {
    setStatus('closed', 'disconnected, retrying');
    setTimeout(connect, 1000);
  };
}

connect();
draw();

createRenderer(sdfCanvas).then((made) => {
  if (!made) return;
  gpu = made;
  $('surface').hidden = false;
  if (live) show();
});
