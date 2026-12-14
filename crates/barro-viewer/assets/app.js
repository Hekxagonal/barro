// Barro viewer: read-only. Listens to the engine over a WebSocket, shows the
// newest revision in 3D and the log of every eval.

import * as THREE from 'three';
import { OrbitControls } from '/vendor/OrbitControls.js';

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

const CLAY = new THREE.Color(0xcda88f);
const material = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.78, metalness: 0 });
const wireMaterial = new THREE.MeshBasicMaterial({ color: 0x000000, wireframe: true, transparent: true, opacity: 0.22 });
const model = new THREE.Mesh(new THREE.BufferGeometry(), material);
const wire = new THREE.Mesh(model.geometry, wireMaterial);
model.visible = wire.visible = false;
scene.add(model, wire);

const controls = new OrbitControls(camera, canvas);
controls.addEventListener('change', draw);

let pending = false;
function draw() {
  if (pending) return;
  pending = true;
  requestAnimationFrame(() => {
    pending = false;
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
function frame() {
  const sphere = model.geometry.boundingSphere;
  if (!sphere || !(sphere.radius > 0)) return;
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

// Frame layout: see crates/barro-viewer/src/frame.rs.
function showMesh(buffer) {
  const view = new DataView(buffer);
  if (buffer.byteLength < 16 || view.getUint32(0, true) !== 0x52524142) return;
  const vertices = view.getUint32(8, true);
  const indices = view.getUint32(12, true);
  let offset = 16;
  const positions = new Float32Array(buffer, offset, vertices * 3);
  offset += vertices * 12;
  const normals = new Float32Array(buffer, offset, vertices * 3);
  offset += vertices * 12;
  const rgba = new Uint8Array(buffer, offset, vertices * 4);
  offset += vertices * 4;
  const index = new Uint32Array(buffer, offset, indices);

  // The palette is sRGB; the renderer works in linear light.
  const colors = new Float32Array(vertices * 3);
  for (let i = 0; i < vertices; i++) {
    colors[i * 3] = SRGB_TO_LINEAR[rgba[i * 4]];
    colors[i * 3 + 1] = SRGB_TO_LINEAR[rgba[i * 4 + 1]];
    colors[i * 3 + 2] = SRGB_TO_LINEAR[rgba[i * 4 + 2]];
  }

  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.BufferAttribute(positions, 3));
  geometry.setAttribute('normal', new THREE.BufferAttribute(normals, 3));
  geometry.setAttribute('color', new THREE.BufferAttribute(colors, 3));
  geometry.setIndex(new THREE.BufferAttribute(index, 1));
  geometry.computeBoundingSphere();
  geometry.computeBoundingBox();

  model.geometry.dispose();
  model.geometry = wire.geometry = geometry;
  const empty = indices === 0;
  model.visible = !empty;
  wire.visible = !empty && $('opt-wire').checked;
  $('hint').hidden = !empty;
  $('hint').textContent = 'The scene is empty.';

  if (!empty) {
    // The grid sits on y = 0 and grows with the model, in round steps.
    const box = geometry.boundingBox;
    const reach = Math.max(Math.abs(box.min.x), Math.abs(box.max.x), Math.abs(box.min.z), Math.abs(box.max.z), 0.5);
    const size = Math.ceil(reach * 2.4);
    grid.scale.setScalar(size);
    axes.scale.setScalar(Math.max(geometry.boundingSphere.radius * 0.35, 0.1));
    if (!framed) frame();
  }
  draw();
}

$('opt-parts').addEventListener('change', (e) => {
  material.vertexColors = e.target.checked;
  material.color.copy(e.target.checked ? new THREE.Color(0xffffff) : CLAY);
  material.needsUpdate = true;
  $('legend').hidden = !e.target.checked;
  draw();
});
$('opt-wire').addEventListener('change', (e) => {
  wire.visible = e.target.checked && model.visible;
  draw();
});
$('btn-frame').addEventListener('click', frame);
window.addEventListener('keydown', (e) => {
  if (e.key.toLowerCase() === 'f' && !e.ctrlKey && !e.metaKey && !e.altKey) frame();
});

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
      $('stats').hidden = false;
      $('stat-rev').textContent = m.rev;
      $('stat-eval').textContent = ms(m.eval_ms);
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
      const legend = $('legend');
      legend.replaceChildren(
        ...m.parts.map((p) => {
          const li = el('li');
          const dot = el('i');
          dot.style.background = p.color;
          li.append(dot, document.createTextNode(p.name));
          return li;
        }),
      );
      break;
    }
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
    if (typeof event.data !== 'string') return showMesh(event.data);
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
