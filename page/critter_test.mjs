/* Checks that the critter maker of the page and the engine agree.
 *
 *     node page/critter_test.mjs target/release/barro
 *
 * Each critter is exported by the engine from the script the page shows, and
 * the corners of that mesh must lie on the surface the page draws. The mesh of
 * the page must be closed, for the STL. */
import {execFileSync} from 'node:child_process';
import {mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join} from 'node:path';
import {fileURLToPath} from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const Critter = new Function(readFileSync(join(here, 'critter.js'), 'utf8') + '\nreturn Critter;')();
const barro = process.argv[2];
if (!barro) throw Error('usage: node page/critter_test.mjs <barro binary>');

const {START, SLIDERS} = Critter;
const ends = side => Object.fromEntries(SLIDERS.map(s => [s[0], s[side]]));
const cases = [
  ...[0, 1, 2, 3, 4].map(ears => ({...START, ears, tail: ears % 3, mood: ears % 3})),
  ...[0, 1, 2, 3, 4].map(ears => ({...START, ...ends(2), ears, tail: (ears + 1) % 3, mood: ears % 3})),
  ...[0, 1, 2, 3, 4].map(ears => ({...START, ...ends(3), ears, tail: (ears + 2) % 3, mood: ears % 3})),
];
const dir = mkdtempSync(join(tmpdir(), 'critter-'));
let failed = 0;
for (const c of cases) {
  const {code, field} = Critter.build(c), name = Critter.pack(c);
  writeFileSync(join(dir, 'c.barro'), code + '\n');
  const said = execFileSync(barro, ['run', join(dir, 'c.barro'), '--export', join(dir, 'c.obj'), '--height', '60', '--inspect'], {encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe']});
  const report = JSON.parse(said.slice(said.indexOf('\n{') + 1, said.lastIndexOf('}') + 1));
  const start = Date.now(), m = Critter.mesh(field, .011), ms = Date.now() - start, {lo, hi, size} = Critter.box(m);

  const v = readFileSync(join(dir, 'c.obj'), 'utf8').split('\n').filter(l => l.startsWith('v ')).map(l => l.split(/\s+/).slice(1, 4).map(Number));
  const low = [0, 1, 2].map(e => v.reduce((a, p) => Math.min(a, p[e]), 1e9)), high = [0, 1, 2].map(e => v.reduce((a, p) => Math.max(a, p[e]), -1e9));
  const up = high[1] - low[1] > 59 && high[1] - low[1] < 61 ? 1 : 2, deep = 3 - up, s = size[1] / (high[up] - low[up]);
  const turn = up === 1 ? 1 : -1, mid = (high[deep] + low[deep]) / 2;
  const off = v.map(p => Math.abs(field((p[0] - (low[0] + high[0]) / 2) * s, (p[up] - low[up]) * s, (p[deep] - mid) * s * turn + (lo[2] + hi[2]) / 2)) * 60 / size[1]).sort((a, b) => a - b);
  const p99 = off[Math.floor(off.length * .99)];

  const edges = new Map();
  for (let t = 0; t < m.tri.length; t += 3) for (let e = 0; e < 3; e++) {
    const a = m.tri[t + e], b = m.tri[t + (e + 1) % 3], k = Math.min(a, b) * 1e7 + Math.max(a, b);
    edges.set(k, (edges.get(k) || 0) + (a < b ? 1 : -1));
  }
  const open = [...edges.values()].filter(n => n).length;
  let volume = 0;
  for (let t = 0; t < m.tri.length; t += 3) {
    const [a, b, d] = [0, 1, 2].map(e => [...m.pos.subarray(3 * m.tri[t + e], 3 * m.tri[t + e] + 3)]);
    volume += (a[0] * (b[1] * d[2] - b[2] * d[1]) + a[1] * (b[2] * d[0] - b[0] * d[2]) + a[2] * (b[0] * d[1] - b[1] * d[0])) / 6;
  }
  const cm3 = volume * (60 / size[1]) ** 3 / 1000;
  const good = p99 < .15 && open === 0 && Math.abs(cm3 / report.volume_cm3 - 1) < .02;
  if (!good) failed++;
  console.log(`${good ? 'ok  ' : 'FAIL'} ${name}  99% within ${p99.toFixed(3)} mm, worst ${off.at(-1).toFixed(3)}, open edges ${open}, ${cm3.toFixed(1)} cm3 (engine ${report.volume_cm3}), ${m.tri.length / 3} triangles in ${ms} ms, pieces ${report.pieces.length}, wall ${report.wall.min_mm}, mid-air ${report.overhang.island_count}, bed ${report.base.contact_share}`);
}
rmSync(dir, {recursive: true});
if (failed) { console.error(`${failed} of ${cases.length} critters do not match`); process.exit(1); }
console.log(`${cases.length} critters match the engine`);
