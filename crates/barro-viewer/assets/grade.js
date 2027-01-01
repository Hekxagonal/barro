// Barro grading page: the models an agent put up, side by side, with the
// grades it asked for under each. Models of the same group share a row, and
// everything is sent at once, at the end. What the person sends goes back to the
// agent; nothing here changes the scene.
//
// Each model is drawn like in the viewer: exactly, from the program of its
// distance field on the GPU (sdf.js), or as its mesh where there is no WebGPU
// and while the camera moves, when the rays are more than a GPU can follow.
//
// A model built on a mesh that was read (a shirt on a body) is drawn with
// that mesh, in grey, and looked at from where the model itself is. The
// person can leave the mesh out; that is only a way of looking, and nothing
// of it is sent.

import * as THREE from 'three';
import { OrbitControls } from '/vendor/OrbitControls.js';
import { createGpu, createRenderer, describe, isProgram } from '/sdf.js';

const $ = (id) => document.getElementById(id);

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

const mode = () => $('opt-mode').value;
const surface = () => $('opt-surface').value;
// Whether the meshes the models are built on are drawn with them.
const reference = () => $('opt-reference').checked;

let sheet = null; // what /grade/sheet answered
let cards = [];
// What the person has filled in: grades[model][criterion] is a number or null.
let filled = { grades: [], notes: [], comment: '' };

// ------------------------------------------------------------------ drawing

const DIRECTION = new THREE.Vector3(0.5, 0.36, 1).normalize();
// The clay of sdf.wgsl, in linear light: the mesh stands in for the exact
// surface while the camera moves, and must not change colour.
const CLAY = new THREE.Color().setRGB(0.72, 0.58, 0.49);
const EXACT_PIXELS = 0.6e6; // for each model: rays cost more than triangles
// The same while the camera moves and the mesh is not here yet.
const MOVING_PIXELS = 0.03e6;
const SETTLE_MS = 150;
let settling = 0;
let held = null; // the card whose camera the person has hold of
let gpu = null;
let webgl = null; // one renderer for every mesh, copied into the canvas of each card

const SRGB_TO_LINEAR = Float32Array.from({ length: 256 }, (_, i) => {
  const c = i / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
});

function linear(rgba, vertices) {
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
  // Only a model built on a mesh that was read has these: the clay with the
  // grey of that mesh, and how many of the indices are of the model itself.
  const built = vertices > 0 && buffer.byteLength >= offset + vertices * 4 + 4;
  const clay = built ? new Uint8Array(buffer, offset, vertices * 4) : null;
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.BufferAttribute(positions, 3));
  geometry.setAttribute('normal', new THREE.BufferAttribute(normals, 3));
  geometry.userData = {
    parts: linear(parts, vertices),
    curvature: linear(curvature, vertices),
    clay: clay && linear(clay, vertices),
    own: built ? view.getUint32(offset + vertices * 4, true) : indices,
  };
  geometry.setAttribute('color', geometry.userData.parts);
  geometry.setIndex(new THREE.BufferAttribute(index, 1));
  return geometry;
}

// A long sheet has many models: only the ones on screen are drawn, and one
// that scrolls into view is drawn then.
const onScreen = new IntersectionObserver((entries) => {
  for (const entry of entries) {
    const card = cards.find((c) => c.view === entry.target);
    if (!card) continue;
    card.visible = entry.isIntersecting;
    if (card.visible) draw(card);
  }
}, { rootMargin: '200px' });

function draw(card) {
  if (card.pending || !card.visible) return;
  card.pending = true;
  requestAnimationFrame(() => {
    card.pending = false;
    const { clientWidth, clientHeight } = card.view;
    if (!clientWidth || !clientHeight) return;
    const ratio = Math.min(window.devicePixelRatio, 2);
    const width = Math.round(clientWidth * ratio);
    const height = Math.round(clientHeight * ratio);
    card.camera.aspect = width / height;
    card.camera.updateProjectionMatrix();
    const exact = card.exact && surface() === 'exact';
    if (exact && !(card.moving && card.scene)) return drawExact(card, width, height);
    if (!card.scene) return;
    card.exact?.cancel();
    drawMesh(card, width, height);
    card.exactCanvas.hidden = true;
  });
}

function drawExact(card, width, height) {
  // Without a mesh, coarse pictures follow the camera, each drawn whole.
  if (card.moving && card.coarse && card.exact.busy) {
    card.again = true;
    return;
  }
  card.coarse = card.moving;
  card.again = false;
  const scale = Math.min(1, Math.sqrt((card.moving ? MOVING_PIXELS : EXACT_PIXELS) / (width * height)));
  const size = [width, height].map((n) => Math.max(1, Math.round(n * scale)));
  card.exact.render(card.camera, mode(), ...size).then((done) => {
    if (!done || surface() !== 'exact') return;
    card.meshCanvas.getContext('2d').clearRect(0, 0, card.meshCanvas.width, card.meshCanvas.height);
    card.exactCanvas.hidden = false;
    if (card.again) draw(card);
    // What the next turn of the camera shows.
    meshScene(card);
  });
}

function drawMesh(card, width, height) {
  const canvas = card.meshCanvas;
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
  }
  webgl.setSize(width, height, false);
  webgl.render(card.scene, card.camera);
  const context = canvas.getContext('2d');
  context.clearRect(0, 0, width, height);
  context.drawImage(webgl.domElement, 0, 0);
}

function hold(card) {
  held = card;
  clearTimeout(settling);
}

// The camera was let go: once it settles, what moved is drawn exactly again.
function release() {
  held = null;
  clearTimeout(settling);
  // The wheel ends after every notch: wait for the last one.
  settling = setTimeout(() => {
    for (const card of cards) {
      if (!card.moving) continue;
      card.moving = false;
      draw(card);
    }
  }, SETTLE_MS);
}

const drawAll = () => cards.forEach(draw);

function resetView(card) {
  const distance = (card.radius / Math.sin(THREE.MathUtils.degToRad(card.camera.fov / 2))) * 1.12;
  card.controls.target.copy(card.center);
  card.camera.position.copy(card.center).addScaledVector(DIRECTION, distance);
  card.camera.near = distance / 200;
  card.camera.far = distance * 50;
  card.camera.updateProjectionMatrix();
  card.controls.update();
}

// Gives every other model the view of `from`, each around its own centre and
// at its own size, so that models of different sizes still fill their cards.
let following = false;
function follow(from) {
  if (following) return;
  if (held === from) from.moving = true;
  if (!$('opt-link').checked) return draw(from);
  following = true;
  const offset = from.camera.position.clone().sub(from.controls.target).divideScalar(from.radius);
  const moved = from.controls.target.clone().sub(from.center).divideScalar(from.radius);
  for (const card of cards) {
    if (card === from || !card.radius) continue;
    card.controls.target.copy(card.center).addScaledVector(moved, card.radius);
    card.camera.position.copy(card.controls.target).addScaledVector(offset, card.radius);
    card.controls.update();
    if (held === from) card.moving = true;
  }
  following = false;
  drawAll();
}

function dress(card) {
  const m = mode();
  card.view.classList.toggle('light', m === 'silhouette');
  if (!card.mesh) return;
  const data = card.mesh.geometry.userData;
  // In clay, the mesh a model is built on is grey: the clay then has
  // colours of its own. Left out, what is drawn is all clay.
  const greyed = m === 'clay' && Boolean(data.clay) && reference();
  const colored = m === 'parts' || m === 'curvature' || greyed;
  card.mesh.material = m === 'silhouette' ? card.ink : card.material;
  card.material.vertexColors = colored;
  card.material.color.copy(colored ? new THREE.Color(0xffffff) : CLAY);
  card.material.needsUpdate = true;
  card.mesh.geometry.setAttribute('color', m === 'curvature' ? data.curvature : m === 'parts' ? data.parts : (data.clay ?? data.parts));
  // The triangles of the model come first, those of the mesh after them.
  card.mesh.geometry.setDrawRange(0, reference() ? Infinity : data.own);
}

// Gives the exact picture of a card the model with the mesh it is built on,
// or the model alone when the person left the mesh out.
async function showProgram(card) {
  if (!card.exact) return;
  const turn = (card.turn = (card.turn ?? 0) + 1);
  let program = card.whole;
  if (!reference() && sheet.models[card.index].reference) {
    card.alone ??= fetch(`/grade/alone/${sheet.sheet}/${card.index}`)
      .then((response) => (response.ok ? response.arrayBuffer() : null))
      .catch(() => null);
    const alone = await card.alone;
    if (alone && isProgram(alone)) program = alone;
    else card.alone = null; // it can be asked for again
  }
  if (turn !== card.turn || card.program === program) return;
  card.program = program;
  // The samples of a mesh may still be on their way.
  await card.exact.setProgram(program);
}

function applyMode() {
  cards.forEach(dress);
  drawAll();
}

// Asks for the mesh of a model, once; the answer says whether it is here.
function meshScene(card) {
  card.meshing ??= buildScene(card).then((made) => {
    if (made) dress(card);
    else card.meshing = null; // it can be asked for again
    if (card.moving) draw(card);
    return made;
  });
  return card.meshing;
}

async function buildScene(card) {
  const response = await fetch(`/grade/mesh/${sheet.sheet}/${card.index}`).catch(() => null);
  const geometry = response?.ok ? geometryOf(await response.arrayBuffer()) : null;
  if (!geometry) return false;
  webgl ??= new THREE.WebGLRenderer({ antialias: true, alpha: true });
  card.material = new THREE.MeshStandardMaterial({ vertexColors: false, color: CLAY, roughness: 0.78, metalness: 0 });
  card.ink = new THREE.MeshBasicMaterial({ color: 0x000000 });
  card.mesh = new THREE.Mesh(geometry, card.material);
  card.scene = new THREE.Scene();
  card.scene.add(new THREE.HemisphereLight(0xfff4e8, 0x2b2623, 1.15));
  const key = new THREE.DirectionalLight(0xffffff, 1.9);
  const fill = new THREE.DirectionalLight(0xdfe8ff, 0.55);
  key.position.set(-1.2, 1.6, 2);
  fill.position.set(2, -0.4, 1);
  card.camera.add(key, fill);
  card.scene.add(card.camera, card.mesh);
  return true;
}

async function load(card) {
  const hint = card.view.querySelector('.hint');
  const response = await fetch(`/grade/sdf/${sheet.sheet}/${card.index}`).catch(() => null);
  const program = response?.ok ? await response.arrayBuffer() : null;
  if (!program || !isProgram(program)) {
    hint.textContent = 'Could not load this model. Reload the page.';
    return;
  }
  const info = describe(program);
  if (info.empty) {
    hint.textContent = 'This model has no shape.';
    return;
  }
  // A model built on a mesh is looked at where the model is: a glove on a
  // whole body would otherwise be a speck.
  const [low, high] = sheet.models[card.index].box ?? [info.min, info.max];
  const box = new THREE.Box3(new THREE.Vector3(...low), new THREE.Vector3(...high));
  const sphere = box.getBoundingSphere(new THREE.Sphere());
  card.center = sphere.center;
  card.radius = sphere.radius;
  const exact = gpu && (await createRenderer(card.exactCanvas, gpu));
  if (exact) {
    card.exact = exact;
    card.whole = program;
    await showProgram(card);
  } else if (!(await meshScene(card))) {
    hint.textContent = 'Could not draw this model.';
    return;
  }
  hint.hidden = true;
  // The others keep the view the person may have turned them to.
  following = true;
  resetView(card);
  following = false;
  dress(card);
  draw(card);
}

// ------------------------------------------------------------------- grades

const draftKey = () => `barro-grade:${sheet.session}:${sheet.sheet}`;

function saveDraft() {
  try {
    localStorage.setItem(draftKey(), JSON.stringify(filled));
  } catch {
    // Without storage the page still works; a reload then starts over.
  }
}

function readDraft() {
  try {
    const draft = JSON.parse(localStorage.getItem(draftKey()));
    if (draft?.grades?.length === sheet.models.length) return draft;
  } catch {
    // Not a draft of this page.
  }
  return null;
}

function progress() {
  const given = filled.grades.flat().filter((g) => g !== null).length;
  const all = sheet.models.length * sheet.criteria.length;
  $('progress').textContent = given === all ? 'every grade given' : `${given} of ${all} grades given`;
  const anything = given > 0 || filled.comment.trim() || filled.notes.some((n) => n.trim());
  $('btn-send').disabled = !anything;
  cards.forEach((card, i) => {
    card.root.dataset.done = String(filled.grades[i].every((g) => g !== null));
  });
  for (const row of document.querySelectorAll('.group')) {
    row.dataset.done = String([...row.querySelectorAll('.card')].every((c) => c.dataset.done === 'true'));
  }
}

function changed() {
  $('sent').textContent = '';
  saveDraft();
  progress();
}

// One row: the name of the grade, a button for each whole grade and one for
// the half. Pressing the chosen grade again takes it back.
function mark(model, index) {
  const criterion = sheet.criteria[index];
  const [low, high] = sheet.scale;
  const row = el('div', 'mark');
  const name = el('span', 'name', criterion.name);
  if (criterion.description) name.title = criterion.description;
  const steps = el('div', 'steps');
  steps.setAttribute('role', 'group');
  steps.setAttribute('aria-label', `${criterion.name} of ${label(sheet.models[model])}`);
  const whole = [];
  for (let value = low; value <= high; value++) {
    const button = el('button', null, String(value));
    button.type = 'button';
    button.addEventListener('click', () => {
      const now = filled.grades[model][index];
      filled.grades[model][index] = now !== null && Math.floor(now) === value ? null : value;
      update();
      changed();
    });
    whole.push([value, button]);
    steps.append(button);
  }
  const half = el('button', 'half', '½');
  half.type = 'button';
  half.title = 'Half a point more';
  half.addEventListener('click', () => {
    const now = filled.grades[model][index];
    filled.grades[model][index] = now % 1 ? Math.floor(now) : now + 0.5;
    update();
    changed();
  });
  steps.append(half);

  function update() {
    const now = filled.grades[model][index];
    for (const [value, button] of whole) button.setAttribute('aria-pressed', String(now !== null && Math.floor(now) === value));
    half.setAttribute('aria-pressed', String(now !== null && now % 1 !== 0));
    half.disabled = now === null || now >= high;
  }
  update();
  row.append(name, steps);
  return row;
}

const label = (model) => (model.group ? `${model.group}, ${model.name}` : model.name);

function build() {
  document.title = sheet.title ? `${sheet.title} · Barro grading` : 'Barro · grading';
  $('title').textContent = sheet.title ?? '';
  $('scale-low').textContent = sheet.scale[0];
  $('scale-high').textContent = sheet.scale[1];
  $('nothing').hidden = true;
  $('about').hidden = $('send').hidden = $('options').hidden = false;
  $('reference').hidden = !sheet.models.some((model) => model.reference);

  const described = sheet.criteria.filter((c) => c.description);
  $('criteria').replaceChildren(...described.flatMap((c) => [el('dt', null, c.name), el('dd', null, c.description)]));

  const draft = readDraft();
  const sent = sheet.answer;
  filled = draft ?? {
    grades: sheet.models.map((_, i) => sent?.models[i].grades.slice() ?? sheet.criteria.map(() => null)),
    notes: sheet.models.map((_, i) => sent?.models[i].note ?? ''),
    comment: sent?.comment ?? '',
  };
  if (sent && !draft) $('sent').textContent = 'Sent. You can change the grades and send again.';

  cards = sheet.models.map((model, index) => {
    const root = el('article', 'card');
    const view = el('div', 'view');
    const meshCanvas = el('canvas');
    const exactCanvas = el('canvas', 'exact');
    view.append(meshCanvas, exactCanvas, el('p', 'hint', 'Loading…'));
    const marks = el('div', 'marks');
    marks.append(...sheet.criteria.map((_, c) => mark(index, c)));
    const note = el('textarea');
    note.rows = 2;
    note.maxLength = 2000;
    note.placeholder = 'Notes on this model (optional)';
    note.setAttribute('aria-label', `Notes on ${label(model)}`);
    note.value = filled.notes[index];
    note.addEventListener('input', () => {
      filled.notes[index] = note.value;
      changed();
    });
    const noteBox = el('div', 'note');
    noteBox.append(note);
    root.append(el('h3', null, model.name), view, marks, noteBox);

    const camera = new THREE.PerspectiveCamera(35, 1, 0.01, 1000);
    const controls = new OrbitControls(camera, meshCanvas);
    const card = { index, root, view, meshCanvas, exactCanvas, camera, controls, center: new THREE.Vector3(), radius: 0, visible: false };
    controls.addEventListener('change', () => follow(card));
    controls.addEventListener('start', () => hold(card));
    controls.addEventListener('end', release);
    // The page scrolls with the wheel; a model zooms only with Ctrl held.
    view.addEventListener('wheel', (e) => !e.ctrlKey && e.stopPropagation(), { capture: true });
    new ResizeObserver(() => draw(card)).observe(view);
    return card;
  });
  // One row for each group, in the order the groups first appear.
  const rows = new Map();
  cards.forEach((card, i) => {
    const group = sheet.models[i].group ?? '';
    if (!rows.has(group)) rows.set(group, []);
    rows.get(group).push(card.root);
  });
  onScreen.disconnect();
  $('cards').replaceChildren(...[...rows].map(([group, members]) => {
    const row = el('section', 'group');
    const line = el('div', 'cards');
    line.append(...members);
    if (group) row.append(el('h2', null, group));
    row.append(line);
    return row;
  }));
  cards.forEach((card) => onScreen.observe(card.view));
  $('comment').value = filled.comment;
  progress();
  cards.forEach(load);
}

$('comment').addEventListener('input', () => {
  filled.comment = $('comment').value;
  changed();
});
$('opt-mode').addEventListener('change', applyMode);
// The mesh of a model is only asked for when it is wanted.
$('opt-surface').addEventListener('change', async () => {
  if (surface() === 'mesh') await Promise.all(cards.filter((c) => c.radius && !c.scene).map(meshScene));
  applyMode();
});
$('opt-reference').addEventListener('change', async () => {
  await Promise.all(cards.map(showProgram));
  applyMode();
});
$('btn-reset').addEventListener('click', () => {
  following = true;
  cards.filter((c) => c.radius).forEach(resetView);
  following = false;
  drawAll();
});

$('btn-send').addEventListener('click', async () => {
  const note = $('sent');
  note.className = '';
  note.textContent = 'Sending…';
  const body = {
    sheet: sheet.sheet,
    comment: filled.comment,
    models: sheet.models.map((_, i) => ({ grades: filled.grades[i], note: filled.notes[i] })),
  };
  const response = await fetch('/grade/answer', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  }).catch(() => null);
  if (response?.ok) {
    const time = new Date().toLocaleTimeString('en-US', { hour: '2-digit', minute: '2-digit' });
    note.textContent = `Sent to the agent at ${time}. You can change the grades and send again.`;
    return;
  }
  note.className = 'failed';
  note.textContent = response ? `Not sent: ${await response.text()}` : 'Not sent: the viewer is not answering. Is the agent still running?';
});

// --------------------------------------------------------------- connection

async function open() {
  const response = await fetch('/grade/sheet').catch(() => null);
  const next = response?.ok ? await response.json() : null;
  if (!next) {
    $('nothing').hidden = false;
    return;
  }
  sheet = next;
  build();
}

const status = $('status');
function setStatus(state, text) {
  status.dataset.state = state;
  status.lastElementChild.textContent = text;
}

let session = null;
function connect() {
  const socket = new WebSocket(`ws://${location.host}/ws`);
  socket.binaryType = 'arraybuffer';
  socket.onopen = () => setStatus('open', 'connected');
  socket.onmessage = (event) => {
    if (typeof event.data !== 'string') return;
    const m = JSON.parse(event.data);
    if (m.type === 'hello') {
      if (session !== null && session !== m.session) location.reload();
      session = m.session;
    } else if (m.type === 'grading' && sheet && m.sheet > sheet.sheet) {
      // Other models to grade: start over with them.
      location.reload();
    } else if (m.type === 'grading' && !sheet) {
      open();
    }
  };
  socket.onclose = () => {
    setStatus('closed', 'disconnected, retrying');
    setTimeout(connect, 1000);
  };
}

gpu = await createGpu();
$('surface').hidden = !gpu;
await open();
connect();
