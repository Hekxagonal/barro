/* The critter maker of the project page: choices in, a Barro script and a mesh
 * out. The distances and the joins are the ones of crates/barro-sdf (ops.rs,
 * program.rs) and the curve is the one of crates/barro-lang/src/spline.rs, so
 * the script draws the same critter in the engine. page/critter_test.mjs
 * compares the two. No DOM here: it also runs in Node. */
const Critter = (() => {
  const EARS = ['Bear', 'Mouse', 'Cat', 'Rabbit', 'Dog'];
  const TAILS = ['Ball', 'Long', 'Curly'];
  const MOODS = ['Happy', 'Surprised', 'Grumpy'];
  /* id, label, lowest, highest; all in percent of the usual size */
  const SLIDERS = [
    ['head', 'Head', 85, 125], ['ear', 'Ears', 70, 140], ['eye', 'Eyes', 70, 150],
    ['cheek', 'Cheeks', 0, 130], ['snout', 'Snout', 70, 140], ['belly', 'Belly', 85, 125],
    ['soft', 'Softness', 0, 160],
  ];
  const START = {ears: 0, tail: 0, mood: 0, head: 100, ear: 100, eye: 100, cheek: 60, snout: 100, belly: 100, soft: 100};

  const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
  const len = a => Math.hypot(a[0], a[1], a[2]);

  function catmull(p0, p1, p2, p3, t) {
    const knot = (a, b) => Math.max(Math.sqrt(len(sub(b, a))), 1e-6);
    const t1 = knot(p0, p1), t2 = t1 + knot(p1, p2), t3 = t2 + knot(p2, p3), u = t1 + (t2 - t1) * t;
    const mix = (a, b, ta, tb) => a.map((v, i) => v * ((tb - u) / (tb - ta)) + b[i] * ((u - ta) / (tb - ta)));
    const a1 = mix(p0, p1, 0, t1), a2 = mix(p1, p2, t1, t2), a3 = mix(p2, p3, t2, t3);
    return mix(mix(a1, a2, 0, t2), mix(a2, a3, t1, t3), t1, t2);
  }

  function radiusAt(r, t) {
    if (r.length === 1) return r[0];
    if (r.length === 2) return r[0] + (r[1] - r[0]) * t;
    const n = r.length, u = t * (n - 1), i = Math.min(Math.floor(u), n - 2), f = u - i;
    const m = i => { if (i === 0) return r[1] - r[0]; if (i === n - 1) return r[n - 1] - r[n - 2];
      const p = r[i] - r[i - 1], q = r[i + 1] - r[i]; if (p * q <= 0) return 0;
      const most = 3 * Math.min(Math.abs(p), Math.abs(q)); return Math.min(Math.max(.5 * (p + q), -most), most); };
    const f2 = f * f, f3 = f2 * f;
    return r[i] + m(i) * (f3 - 2 * f2 + f) + (r[i + 1] - r[i]) * (3 * f2 - 2 * f3) + m(i + 1) * (f3 - f2);
  }

  function sample(points, radii) {
    const spans = points.length - 1, knots = radii.length - 1;
    if (spans === 1 && knots <= 1) return [[points[0], radii[0]], [points[1], radii[knots]]];
    const at = i => i < 0 ? points[0].map((v, e) => v * 2 - points[1][e])
      : i > spans ? points[spans].map((v, e) => v * 2 - points[spans - 1][e]) : points[i];
    const line = [points[0]];
    if (spans === 1) line.push(points[1]);
    else for (let i = 0; i < spans; i++) for (let s = 1; s <= 24; s++) line.push(catmull(at(i - 1), at(i), at(i + 1), at(i + 2), s / 24));
    const long = [0];
    for (let i = 1; i < line.length; i++) long.push(long[i - 1] + len(sub(line[i], line[i - 1])));
    /* The tube at even steps, then its cones: half spread evenly along the
     * length and half where the outline turns, as in `sample` of spline.rs. */
    const N = 256, fine = [], out = [], total = long[long.length - 1];
    for (let i = 0, c = 0; i <= N; i++) {
      const t = i / N, goal = t * total;
      while (c + 2 < long.length && long[c + 1] < goal) c++;
      const f = Math.min(Math.max((goal - long[c]) / Math.max(long[c + 1] - long[c], 1e-12), 0), 1);
      fine.push([line[c].map((v, e) => v + (line[c + 1][e] - v) * f), radiusAt(radii, t)]);
    }
    const step = total / N, head = i => { const d = sub(fine[i + 1][0], fine[i][0]), l = len(d) || 1; return d.map(v => v / l); };
    const slope = i => Math.atan((fine[i + 1][1] - fine[i][1]) / step), turned = Array(N + 1).fill(0);
    for (let i = 1; i < N; i++) { const p = head(i - 1), q = head(i);
      turned[i] = turned[i - 1] + Math.acos(Math.min(1, p[0] * q[0] + p[1] * q[1] + p[2] * q[2])) + Math.abs(slope(i) - slope(i - 1)); }
    const turn = turned[N] = turned[N - 1], least = spans === 1 ? knots * 6 : Math.max(spans * 12, knots * 6);
    const count = Math.min(Math.max(least, Math.ceil(turn / .05), 1), 128), measure = i => turn > 1e-4 ? .5 * i / N + .5 * turned[i] / turn : i / N;
    for (let i = 0, c = 0; i < count; i++) {
      const goal = i / count;
      while (c + 2 <= N && measure(c + 1) < goal) c++;
      const l = measure(c), f = Math.min(Math.max((goal - l) / Math.max(measure(c + 1) - l, 1e-12), 0), 1), [a, b] = [fine[c], fine[c + 1]];
      out.push([a[0].map((v, e) => v + (b[0][e] - v) * f), a[1] + (b[1] - a[1]) * f]);
    }
    out.push(fine[N]);
    return out;
  }

  function ellipsoid(c, r) {
    const [a, b, d] = c, i = 1 / r[0], j = 1 / r[1], k = 1 / r[2], least = Math.min(...r);
    return (x, y, z) => {
      x = (x - a) * i; y = (y - b) * j; z = (z - d) * k;
      const k0 = Math.sqrt(x * x + y * y + z * z);
      x *= i; y *= j; z *= k;
      const k1 = Math.sqrt(x * x + y * y + z * z);
      return k1 < 1e-9 ? -least : k0 * (k0 - 1) / k1;
    };
  }

  /* Away from its box a sweep answers with the distance to the box: a lower
   * bound, and farther than any join reaches. */
  function sweep(points, radii) {
    const chain = sample(points, radii), cones = [], lo = [9, 9, 9], hi = [-9, -9, -9];
    for (const [p, r] of chain) for (let e = 0; e < 3; e++) { lo[e] = Math.min(lo[e], p[e] - r); hi[e] = Math.max(hi[e], p[e] + r); }
    for (let i = 1; i < chain.length; i++) {
      const [a, ra] = chain[i - 1], [b, rb] = chain[i], d = sub(b, a), l = len(d);
      if (l <= Math.abs(ra - rb) + 1e-6) { const [c, r] = ra >= rb ? [a, ra] : [b, rb]; cones.push([...c, 0, 1, 0, 0, r, r, 0, 1]); }
      else { const s = (ra - rb) / l; cones.push([...a, d[0] / l, d[1] / l, d[2] / l, l, ra, rb, s, Math.sqrt(1 - s * s)]); }
    }
    return (x, y, z) => {
      const bx = Math.max(lo[0] - x, x - hi[0], 0), by = Math.max(lo[1] - y, y - hi[1], 0), bz = Math.max(lo[2] - z, z - hi[2], 0);
      const far = Math.sqrt(bx * bx + by * by + bz * bz);
      if (far > .2) return far;
      let best = 9;
      for (const c of cones) {
        const px = x - c[0], py = y - c[1], pz = z - c[2], h = px * c[3] + py * c[4] + pz * c[5];
        const pp = px * px + py * py + pz * pz, w = Math.sqrt(Math.max(pp - h * h, 0)), k = h * c[10] - w * c[9];
        const d = k < 0 ? Math.sqrt(pp) - c[7] : k > c[10] * c[6] ? Math.sqrt(w * w + (h - c[6]) ** 2) - c[8] : w * c[10] + h * c[9] - c[7];
        if (d < best) best = d;
      }
      return best;
    };
  }

  const smin = (a, b, k) => { const m = a < b ? a : b, h = k - Math.abs(a - b); return h > 0 ? m - h * h * h / (6 * k * k) : m; };
  const blend = (f, g, k) => (x, y, z) => smin(f(x, y, z), g(x, y, z), k);
  const carve = (f, g, k) => (x, y, z) => -smin(-f(x, y, z), g(x, y, z), k);
  const mirror = f => (x, y, z) => Math.min(f(x, y, z), f(-x, y, z));
  const blendAt = (f, g, k, at, r) => {
    const fade = (x, y, z) => { const t = Math.min(Math.max(2 - 2 * Math.hypot(x - at[0], y - at[1], z - at[2]) / r, 0), 1); return t * t * (3 - 2 * t); };
    return (x, y, z) => { const a = f(x, y, z), b = g(x, y, z);
      return Math.abs(a - b) < k ? smin(a, b, k * (1 - (1 - fade(x, y, z)) * (1 - fade(-x, y, z)))) : Math.min(a, b); };
  };

  /* The critter: every line of the script next to the same thing in numbers. */
  function build(choice) {
    const c = {...START, ...choice}, lines = [], of = id => c[id] / 100;
    const n = v => String(+v.toFixed(3)), v3 = p => `(${p.map(n).join(', ')})`, rnd = p => p.map(v => +v.toFixed(3));
    const say = (name, text) => lines.push(`${name.padEnd(6)} = ${text}`);
    const oval = (name, at, size, words) => {
      at = words ? at : rnd(at); size = rnd(size);
      say(name, `ellipsoid(at: ${words || v3(at)}, size[${size.map(n).join(', ')}])`);
      return {f: ellipsoid(at, size), local: (u, v, w) => [at[0] + u * size[0], at[1] + v * size[1], at[2] + w * size[2]]};
    };
    const tube = (name, points, radii, words) => {
      if (!words) points = points.map(rnd);
      radii = rnd(radii);
      say(name, `sweep(spline[${(words || points.map(v3)).join(', ')}], radius[${radii.map(n).join(', ')}])`);
      return {f: sweep(points, radii), start: points[0]};
    };
    const word = (part, u, v, w) => `${part}.local(${n(u)}, ${n(v)}, ${n(w)})`;
    const soft = k => +(k * of('soft')).toFixed(3);
    const b = of('belly'), h = of('head'), e = of('ear'), s = of('snout'), out = (b - 1) * .2;

    const body = tube('body', [[0, .2, -.06], [0, .36, -.03], [0, .52, .02]], [.24 * b, .22 * b, .16]);
    const thigh = oval('thigh', [.16 * b, .16, .01 + out / 2], [.11, .14, .16]);
    const foot = oval('foot', thigh.local(.2, -.8, 1), [.07, .05, .11], word('thigh', .2, -.8, 1));
    const arm = tube('arm', [[.12 * b, .43, .08], [.14 * b, .32, .19 + out], [.07, .28, .26 + out]], [.065, .055, .055]);
    const z = -.06 - .24 * b;
    const tail = c.tail === 0 ? oval('tail', [0, .17, z + .03], [.07, .07, .07])
      : c.tail === 1 ? tube('tail', [[0, .12, z + .08], [0, .055, z - .1], [0, .055, z - .24]], [.06, .055, .045])
      : tube('tail', [[0, .12, z + .08], [0, .08, z - .1], [0, .25, z - .18], [0, .37, z - .08]], [.06, .05, .045, .045]);
    const head = oval('head', [0, .5 + .22 * h, .05], [.25 * h, .22 * h, .22 * h]);
    const snout = oval('snout', head.local(0, -.3, .85), [.13 * s, .1 * s, .1 * s], word('head', 0, -.3, .85));

    let ear, earText = 'ear';
    if (c.ears < 2) {
      const big = c.ears === 1, at = big ? [.72, .85, -.2] : [.72, .78, -.1], r = big ? .15 : .1, q = big ? .105 : .06;
      const disc = oval('disc', head.local(...at), [r * e, r * e, .07], word('head', ...at));
      const dip = oval('dip', disc.local(0, .1, 1.1), [q * e, q * e, .03], word('disc', 0, .1, 1.1));
      say('ear', 'carve(disc, dip, k: 0.025)');
      ear = carve(disc.f, dip.f, .025);
    } else if (c.ears === 2) {
      const p = head.local(.5, .6, 0), q = head.local(.78, 1 + .62 * e, -.05);
      ear = tube('ear', [p, q], [.1, .022], [word('head', .5, .6, 0), word('head', .78, +(1 + .62 * e).toFixed(3), -.05)]).f;
    } else if (c.ears === 3) {
      const p = head.local(.35, .75, -.2), up = (x, y, d) => [p[0] + x, p[1] + y * e, p[2] + d];
      const blade = tube('blade', [p, up(.06, .2, .03), up(.12, .42, 0)], [.065, .085, .075, .045]);
      const dip = tube('dip', [up(.035, .13, .105), up(.07, .24, .12), up(.1, .34, .09)], [.03, .045, .025]);
      say('ear', 'carve(blade, dip, k: 0.025)');
      ear = carve(blade.f, dip.f, .025);
    } else {
      const at = [[.72, .5, -.1], [1.12, .3, 0], [1.2, +(.1 - .62 * e).toFixed(3), .05]];
      ear = tube('ear', at.map(p => head.local(...p)), [.06, .085, .06], at.map(p => word('head', ...p))).f;
    }

    const eyeAt = [.42, .2, .85], g = of('eye');
    const eye = oval('eye', head.local(...eyeAt), [.035 * g, .052 * g, .03], word('head', ...eyeAt));
    const nose = oval('nose', snout.local(0, .6, .85), [.038, .03, .035], word('snout', 0, .6, .85));
    let mouth;
    if (c.mood === 1) mouth = oval('mouth', snout.local(0, -.32, .95), [.034, .04, .04], word('snout', 0, -.32, .95)).f;
    else {
      const side = c.mood ? -.45 : -.1, mid = c.mood ? -.1 : -.5, at = [[-.6, side, .75], [0, mid, c.mood ? .97 : .86], [.6, side, .75]];
      mouth = tube('mouth', at.map(p => snout.local(...p)), [.018], at.map(p => word('snout', ...p))).f;
    }

    say('low', `blend(thigh, foot, k: ${n(soft(.04))})`);
    let text = `blend(body, mirror_x(low), k: ${n(soft(.05))}) |> blend(mirror_x(arm), k: ${n(soft(.05))}, at: arm.start, r: 0.14) |> blend(tail, k: ${n(soft(.04))}) |> blend(head, k: ${n(soft(.07))})`;
    say('masses', text);
    let f = blend(body.f, mirror(blend(thigh.f, foot.f, soft(.04))), soft(.05));
    f = blendAt(f, mirror(arm.f), soft(.05), arm.start, .14);
    f = blend(blend(f, tail.f, soft(.04)), head.f, soft(.07));
    f = blend(f, snout.f, soft(.06));
    text = `blend(masses, snout, k: ${n(soft(.06))})`;
    if (c.cheek > 4) {
      const q = of('cheek'), at = [.45, -.35, .66];
      const cheek = oval('cheek', head.local(...at), [.09 * q, .075 * q, .08 * q], word('head', ...at));
      f = blend(f, mirror(cheek.f), soft(.05));
      text += ` |> blend(mirror_x(cheek), k: ${n(soft(.05))})`;
    }
    f = blend(f, mirror(ear), soft(.03));
    say('formed', `${text} |> blend(mirror_x(${earText}), k: ${n(soft(.03))})`);
    say('critter', 'carve(formed, mouth, k: 0.024) |> blend(nose, k: 0.02) |> blend(mirror_x(eye), k: 0.02) |> flat_base(y: 0)');
    f = blend(blend(carve(f, mouth, .024), nose.f, .02), mirror(eye.f), .02);
    const whole = f;
    return {field: (x, y, z) => Math.max(whole(x, y, z), -y), code: lines.join('\n')};
  }

  /* Surface nets on a grid of `step`. The critter is the same on both sides of
   * X, so half of the field is enough; blocks far from the surface are skipped. */
  const BOX = {x: .58, y0: -.03, y1: 1.78, z0: -.72, z1: .5};
  function mesh(field, step) {
    const half = Math.ceil(BOX.x / step), nx = 2 * half + 1, ny = Math.ceil((BOX.y1 - BOX.y0) / step) + 1, nz = Math.ceil((BOX.z1 - BOX.z0) / step) + 1;
    const X = i => (i - half) * step, Y = j => BOX.y0 + j * step, Z = k => BOX.z0 + k * step;
    const d = new Float32Array(nx * ny * nz).fill(1), id = (i, j, k) => i + nx * (j + ny * k), B = 6, reach = B * step * .87 * 1.6;
    for (let k0 = 0; k0 < nz; k0 += B) for (let j0 = 0; j0 < ny; j0 += B) for (let i0 = half; i0 < nx; i0 += B) {
      const m = field(X(i0 + B / 2 - .5), Y(j0 + B / 2 - .5), Z(k0 + B / 2 - .5)), near = Math.abs(m) < reach;
      for (let k = k0; k < Math.min(k0 + B, nz); k++) for (let j = j0; j < Math.min(j0 + B, ny); j++) for (let i = i0; i < Math.min(i0 + B, nx); i++)
        d[id(i, j, k)] = d[id(2 * half - i, j, k)] = near ? field(X(i), Y(j), Z(k)) : m;
    }
    const cell = new Int32Array(d.length).fill(-1), pos = [], tri = [];
    const off = [0, 1, nx, nx + 1, nx * ny, nx * ny + 1, nx * ny + nx, nx * ny + nx + 1];
    const edges = [[0, 1], [2, 3], [4, 5], [6, 7], [0, 2], [1, 3], [4, 6], [5, 7], [0, 4], [1, 5], [2, 6], [3, 7]];
    for (let k = 0; k < nz - 1; k++) for (let j = 0; j < ny - 1; j++) for (let i = 0; i < nx - 1; i++) {
      const at = id(i, j, k);
      let mask = 0;
      for (let q = 0; q < 8; q++) if (d[at + off[q]] < 0) mask |= 1 << q;
      if (!mask || mask === 255) continue;
      let x = 0, y = 0, z = 0, count = 0;
      for (const [a, b] of edges) if ((mask >> a & 1) !== (mask >> b & 1)) {
        const da = d[at + off[a]], t = da / (da - d[at + off[b]]);
        x += (a & 1) + t * ((b & 1) - (a & 1)); y += (a >> 1 & 1) + t * ((b >> 1 & 1) - (a >> 1 & 1)); z += (a >> 2) + t * ((b >> 2) - (a >> 2)); count++;
      }
      cell[at] = pos.length / 3;
      pos.push(X(i + x / count), Math.max(Y(j + y / count), 0), Z(k + z / count));
    }
    /* Put each corner on the surface itself: thin grooves come out clean. */
    for (let i = 0; i < pos.length; i += 3) for (let turn = 0; turn < 2; turn++) {
      const [x, y, z] = [pos[i], pos[i + 1], pos[i + 2]], e = step * .15;
      if (y < step) break;
      const f = field(x, y, z), g = [field(x + e, y, z) - field(x - e, y, z), field(x, y + e, z) - field(x, y - e, z), field(x, y, z + e) - field(x, y, z - e)].map(v => v / (2 * e));
      const go = Math.max(Math.min(f / Math.max(g[0] ** 2 + g[1] ** 2 + g[2] ** 2, .25), step * .5), -step * .5);
      for (let a = 0; a < 3; a++) pos[i + a] -= g[a] * go;
    }
    const quad = (a, b, c, e, flip) => flip ? tri.push(a, c, b, b, c, e) : tri.push(a, b, c, b, e, c);
    for (let k = 1; k < nz - 1; k++) for (let j = 1; j < ny - 1; j++) for (let i = 1; i < nx - 1; i++) {
      const at = id(i, j, k), inside = d[at] < 0, v = nx * ny;
      if (inside !== d[at + 1] < 0) quad(cell[at - nx - v], cell[at - v], cell[at - nx], cell[at], !inside);
      if (inside !== d[at + nx] < 0) quad(cell[at - 1 - v], cell[at - 1], cell[at - v], cell[at], !inside);
      if (inside !== d[at + v] < 0) quad(cell[at - 1 - nx], cell[at - nx], cell[at - 1], cell[at], !inside);
    }
    return {pos: new Float32Array(pos), tri: new Uint32Array(tri)};
  }

  function box(m) {
    const lo = [9, 9, 9], hi = [-9, -9, -9];
    for (let i = 0; i < m.pos.length; i++) { const e = i % 3; lo[e] = Math.min(lo[e], m.pos[i]); hi[e] = Math.max(hi[e], m.pos[i]); }
    return {lo, hi, size: sub(hi, lo)};
  }

  /* Binary STL, standing on its base, `height` millimetres tall. */
  function stl(m, height) {
    const {lo, size} = box(m), s = height / size[1], count = m.tri.length / 3;
    const out = new DataView(new ArrayBuffer(84 + 50 * count));
    'Made with the Barro critter maker'.split('').forEach((ch, i) => out.setUint8(i, ch.charCodeAt(0)));
    out.setUint32(80, count, true);
    const at = i => [m.pos[3 * i] * s, -m.pos[3 * i + 2] * s, (m.pos[3 * i + 1] - lo[1]) * s];
    for (let t = 0, o = 84; t < count; t++, o += 50) {
      const [a, b, c] = [0, 1, 2].map(e => at(m.tri[3 * t + e])), u = sub(b, a), v = sub(c, a);
      const nor = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]], l = len(nor) || 1;
      [nor.map(x => x / l), a, b, c].flat().forEach((x, i) => out.setFloat32(o + 4 * i, x, true));
    }
    return out.buffer;
  }

  /* A critter as a short text for links, such as 0-0-0-100-100-100-60-100-100-100. */
  const KEYS = ['ears', 'tail', 'mood', ...SLIDERS.map(s => s[0])];
  const pack = c => KEYS.map(k => c[k]).join('-');
  function unpack(text) {
    const v = String(text || '').split('-').map(Number);
    if (v.length !== KEYS.length || !v.every(Number.isInteger)) return null;
    const top = [EARS.length, TAILS.length, MOODS.length], c = {};
    for (let i = 0; i < KEYS.length; i++) {
      const [lo, hi] = i < 3 ? [0, top[i] - 1] : SLIDERS[i - 3].slice(2);
      if (v[i] < lo || v[i] > hi) return null;
      c[KEYS[i]] = v[i];
    }
    return c;
  }
  const random = () => Object.fromEntries([['ears', EARS.length], ['tail', TAILS.length], ['mood', MOODS.length]]
    .map(([k, n]) => [k, Math.floor(Math.random() * n)])
    .concat(SLIDERS.map(([k, , lo, hi]) => [k, Math.round(k === 'soft' ? 60 + Math.random() * 100 : lo + Math.random() * (hi - lo))])));

  return {EARS, TAILS, MOODS, SLIDERS, START, build, mesh, box, stl, pack, unpack, random};
})();
