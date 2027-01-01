// Draws the model straight from its distance field: one ray per pixel walks
// the field until it meets the surface. No mesh.
//
// The field is the program the engine compiled, sent as plain numbers; `map`
// below runs it the way `barro_sdf::Program::run` does. The two must agree:
// a change to one is a change to the other. The layout of an instruction is
// documented in `Program::bytecode`.

struct Uniforms {
  world_from_clip: mat4x4f,
  cam_pos: vec4f,   // w: what to show (0 clay, 1 parts, 2 silhouette, 3 curvature)
  cam_right: vec4f, // w: number of instructions
  cam_up: vec4f,    // w: step scale
  cam_dir: vec4f,   // w: how far brushes and relief move the surface
  box_min: vec4f,   // w: slack of the sweep boxes
  box_max: vec4f,   // w: 1 / smallest taper scale
  screen: vec4f,    // width, height, angle of a pixel, 1 with a mesh that was read
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var<storage, read> ops: array<vec4f>;
@group(0) @binding(2) var<storage, read> records: array<vec4f>;
// The samples of the meshes that were read: `Field::packed` in `barro_sdf`.
@group(0) @binding(3) var<storage, read> samples: array<u32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  // One triangle that covers the screen.
  let x = f32(i32(i & 1u) * 4 - 1);
  let y = f32(i32(i >> 1u) * 4 - 1);
  return vec4f(x, y, 0.0, 1.0);
}

const TAU = 6.2831853;
// Where the flat top of a band ends: `LAYER_TOP` in `barro_sdf`.
const LAYER_TOP = 0.6;
// A grab: the steepest its weight gets and the corrections it makes, as
// `GRAB_SLOPE` in `barro_sdf`; `GRAB_STEPS` there is the four steps of `unwarp`.
const GRAB_SLOPE = 1.54;

// The colours of `barro_render::part_color`, in the same order.
fn part_color(part: f32) -> vec3f {
  var palette = array<vec3f, 12>(
    vec3f(0.851, 0.541, 0.373), vec3f(0.373, 0.620, 0.851), vec3f(0.561, 0.749, 0.416),
    vec3f(0.788, 0.498, 0.769), vec3f(0.878, 0.741, 0.333), vec3f(0.345, 0.741, 0.690),
    vec3f(0.851, 0.435, 0.490), vec3f(0.553, 0.561, 0.878), vec3f(0.722, 0.627, 0.478),
    vec3f(0.435, 0.769, 0.549), vec3f(0.890, 0.608, 0.659), vec3f(0.604, 0.702, 0.788),
  );
  // A mesh that was read: `REFERENCE` in `barro_sdf`, in its grey.
  if (part > 65534.5) {
    return pow(vec3f(0.557, 0.580, 0.612), vec3f(2.2));
  }
  // In clay everything else is clay.
  if (u.cam_pos.w < 0.5) {
    return vec3f(0.72, 0.58, 0.49);
  }
  return pow(palette[i32(part) % 12], vec3f(2.2));
}

// The sample `i` of the field whose samples start at the word `first`.
fn sample_of(first: i32, i: i32, least: f32, step: f32) -> f32 {
  let word = samples[first + i / 2];
  return least + f32((word >> u32(16 * (i % 2))) & 0xffffu) * step;
}

// `Field::eval` in `barro_sdf`: read between the eight samples around `p`,
// and outside the grid a lower bound that joins what is read on its faces.
fn grid(p: vec3f, h: vec4f, a: vec4f, b: vec4f, c: vec4f) -> f32 {
  let first = i32(h.z) * 512;
  let last = b.xyz - vec3f(1.0);
  let q = (p - a.xyz) / a.w;
  let inside = clamp(q, vec3f(0.0), last);
  let low = min(floor(inside), last - vec3f(1.0));
  let f = inside - low;
  let nx = i32(b.x);
  let layer = nx * i32(b.y);
  let i = i32(low.x) + nx * i32(low.y) + layer * i32(low.z);
  let x00 = mix(sample_of(first, i, b.w, c.x), sample_of(first, i + 1, b.w, c.x), f.x);
  let x10 = mix(sample_of(first, i + nx, b.w, c.x), sample_of(first, i + nx + 1, b.w, c.x), f.x);
  let x01 = mix(sample_of(first, i + layer, b.w, c.x), sample_of(first, i + layer + 1, b.w, c.x), f.x);
  let x11 = mix(sample_of(first, i + layer + nx, b.w, c.x), sample_of(first, i + layer + nx + 1, b.w, c.x), f.x);
  let d = mix(mix(x00, x10, f.y), mix(x01, x11, f.y), f.z);
  let outside = length((q - inside) * a.w);
  if (outside > 0.0) {
    return max(outside + h.w, d - outside);
  }
  return d;
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
  if (k <= 0.0) {
    return min(a, b);
  }
  let h = max(k - abs(a - b), 0.0) / k;
  return min(a, b) - h * h * h * k / 6.0;
}

// A fillet for a positive `k`, a groove for a negative one: `ops::join`.
fn join(a: f32, b: f32, k: f32) -> f32 {
  if (k < 0.0) {
    return 2.0 * min(a, b) - smin(a, b, -k);
  }
  return smin(a, b, k);
}

// How much of the other side of a blend shows: 0 away from the fillet, 1/2
// in its middle.
fn share(k: f32, gap: f32) -> f32 {
  if (k <= 0.0) {
    return 0.0;
  }
  let h = max(k - gap, 0.0) / k;
  return 0.5 * h * h;
}

// How much of a fillet there is at `p`, the same as `ops::spot`.
fn fade(p: vec3f, at: vec3f, radius: f32) -> f32 {
  let t = clamp(2.0 - 2.0 * length(p - at) / radius, 0.0, 1.0);
  return t * t * (3.0 - 2.0 * t);
}

fn spot(p: vec3f, at: vec3f, radius: f32, mirrored: bool) -> f32 {
  let here = fade(p, at, radius);
  if (!mirrored) {
    return here;
  }
  return 1.0 - (1.0 - here) * (1.0 - fade(p, vec3f(-at.x, at.yz), radius));
}

// The fillet at `p` of a blend with one for each point, the same as
// `Curve::at` in `fillet.rs`.
// a: first record, count, base, rounding; b: the limits and their softness.
fn fillet(p: vec3f, a: vec4f, b: vec4f) -> f32 {
  var k = a.z;
  let first = i32(a.x);
  for (var j = first; j < first + i32(a.y); j++) {
    let pin = records[3 * j];
    let away = p - pin.xyz;
    k += pin.w * sqrt(dot(away, away) + a.w);
  }
  k = smin(k, b.z, b.w);
  return -smin(-k, -b.x, b.y);
}

// Two spheres and the cone tangent to both.
// a: start and length; b: axis and start radius; c: end radius, sine, cosine.
fn cone(p: vec3f, a: vec4f, b: vec4f, c: vec4f) -> f32 {
  let pa = p - a.xyz;
  let y = dot(pa, b.xyz);
  let x = length(pa - b.xyz * y);
  let k = y * c.z - x * c.y;
  if (k < 0.0) {
    return length(pa) - b.w;
  }
  if (k > c.z * a.w) {
    return length(pa - b.xyz * a.w) - c.x;
  }
  return x * c.z + y * c.y - b.w;
}

// A point to a straight edge: the square of the distance to its nearest
// point, and the radius there.
fn edge(p: vec3f, a: vec4f, b: vec4f) -> vec2f {
  let along = b.xyz - a.xyz;
  let len2 = dot(along, along);
  var t = 0.0;
  if (len2 > 1e-12) {
    t = clamp(dot(p - a.xyz, along) / len2, 0.0, 1.0);
  }
  let off = p - (a.xyz + along * t);
  return vec2f(dot(off, off), a.w + (b.w - a.w) * t);
}

// A triangle with a radius at each corner, a piece of a shell: how far the
// point is from the nearest point of it, less the radius there.
fn tri(p: vec3f, a: vec4f, b: vec4f, c: vec4f) -> f32 {
  let ab = b.xyz - a.xyz;
  let ac = c.xyz - a.xyz;
  let ap = p - a.xyz;
  let n = cross(ab, ac);
  let n2 = dot(n, n);
  if (n2 > 1e-14) {
    let wc = dot(cross(ab, ap), n) / n2;
    let wb = dot(cross(ap, ac), n) / n2;
    if (wb >= 0.0 && wc >= 0.0 && wb + wc <= 1.0) {
      return abs(dot(ap, n)) / sqrt(n2) - (a.w + (b.w - a.w) * wb + (c.w - a.w) * wc);
    }
  }
  var near = edge(p, a, b);
  let bc = edge(p, b, c);
  if (bc.x < near.x) {
    near = bc;
  }
  let ca = edge(p, c, a);
  if (ca.x < near.x) {
    near = ca;
  }
  return sqrt(near.x) - near.y;
}

fn hash(x: i32, y: i32, z: i32, seed: u32) -> u32 {
  var h = (bitcast<u32>(x) * 0x8da6b343u) ^ (bitcast<u32>(y) * 0xd8163841u)
    ^ (bitcast<u32>(z) * 0xcb1ab31fu) ^ (seed * 0x9e3779b9u);
  h ^= h >> 15u;
  h *= 0x2c1b3c6du;
  h ^= h >> 12u;
  h *= 0x297a2d39u;
  return h ^ (h >> 15u);
}

fn gradient(cell: vec3i, f: vec3f, corner: vec3i, seed: u32) -> f32 {
  let h = hash(cell.x + corner.x, cell.y + corner.y, cell.z + corner.z, seed) & 15u;
  let d = f - vec3f(corner);
  let a = select(d.y, d.x, h < 8u);
  let b = select(select(d.z, d.x, h == 12u || h == 14u), d.y, h < 4u);
  return select(-a, a, (h & 1u) == 0u) + select(-b, b, (h & 2u) == 0u);
}

// Gradient noise, the same as `barro_sdf::noise`.
fn noise(p: vec3f, seed: u32) -> f32 {
  let lattice = floor(p);
  let f = p - lattice;
  let cell = vec3i(lattice);
  let t = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
  let x00 = mix(gradient(cell, f, vec3i(0, 0, 0), seed), gradient(cell, f, vec3i(1, 0, 0), seed), t.x);
  let x10 = mix(gradient(cell, f, vec3i(0, 1, 0), seed), gradient(cell, f, vec3i(1, 1, 0), seed), t.x);
  let x01 = mix(gradient(cell, f, vec3i(0, 0, 1), seed), gradient(cell, f, vec3i(1, 0, 1), seed), t.x);
  let x11 = mix(gradient(cell, f, vec3i(0, 1, 1), seed), gradient(cell, f, vec3i(1, 1, 1), seed), t.x);
  return mix(mix(x00, x10, t.y), mix(x01, x11, t.y), t.z);
}

// The nearest and the second nearest of the points scattered one per cell,
// and where the nearest is, as `scattered` of `barro_sdf`.
struct Scattered {
  first: f32,
  second: f32,
  site: vec3f,
}

fn scattered(p: vec3f, seed: u32, jitter: f32) -> Scattered {
  let lattice = floor(p);
  let cell = vec3i(lattice);
  var out = Scattered(3.4e38, 3.4e38, p);
  for (var dz = -1; dz <= 1; dz++) {
    for (var dy = -1; dy <= 1; dy++) {
      for (var dx = -1; dx <= 1; dx++) {
        let h = hash(cell.x + dx, cell.y + dy, cell.z + dz, seed);
        let spread = vec3f(f32(h & 1023u), f32((h >> 10u) & 1023u), f32((h >> 20u) & 1023u)) / 1023.0;
        let at = lattice + vec3f(f32(dx), f32(dy), f32(dz)) + 0.5 + (spread - 0.5) * jitter;
        let d = length(p - at);
        if (d < out.first) {
          out.second = out.first;
          out.first = d;
          out.site = at;
        } else if (d < out.second) {
          out.second = d;
        }
      }
    }
  }
  return out;
}

// What a relief adds to the distance, the same as `barro_sdf::relief`.
fn relief(pattern: i32, p: vec3f, along: vec3f, seed: u32) -> f32 {
  if (pattern == 1) {
    let s = scattered(p, seed, 1.0);
    return 1.0 - smoothstep(0.0, 0.3, s.second - s.first);
  }
  if (pattern == 2) {
    let s = scattered(p, seed, 0.5);
    let t = min(s.first / 0.42, 1.0);
    return -(1.0 - t * t) * (1.0 - t * t);
  }
  if (pattern == 3) {
    return -cos(6.2831855 * dot(p, along));
  }
  if (pattern == 4) {
    let s = scattered(p, seed, 0.6);
    let rise = clamp(dot(p - s.site, along) + 0.5, 0.0, 1.0);
    return -smoothstep(0.0, 0.25, s.second - s.first) * rise;
  }
  return noise(p, seed);
}

// Where a warp takes its point from, in the frame of the warp (x across,
// y along the axis). Returns the point and how much distances scale there.
fn unwarp(code: i32, q: vec3f, len: f32, s1: f32, to: f32) -> vec4f {
  if (code == 9) {
    let angle = -s1 * clamp(q.y / len, 0.0, 1.0);
    let s = sin(angle);
    let c = cos(angle);
    return vec4f(q.x * c - q.z * s, q.y, q.x * s + q.z * c, 1.0);
  }
  if (code == 10) {
    let radius = len / s1;
    let dx = radius - q.x;
    let dy = q.y;
    var phi = atan2(dy, dx);
    if (phi < 0.0) {
      // Behind the base or past the tip, whichever is closer around.
      let turn = phi + TAU;
      if (turn - s1 < TAU - turn) {
        phi = turn;
      } else {
        return vec4f(q, 1.0);
      }
    }
    if (phi <= s1) {
      return vec4f(radius - length(vec2f(dx, dy)), phi * radius, q.z, 1.0);
    }
    let s = sin(s1);
    let c = cos(s1);
    return vec4f(radius - (dx * c + dy * s), len + dy * c - dx * s, q.z, 1.0);
  }
  if (code == 20) {
    // `GRAB_STEPS` corrections, written out: a loop here, inside the loops
    // of the march, is more than some drivers compile.
    let c1 = grab_back(q, q, len, s1);
    let c2 = grab_back(q, c1, len, s1);
    let c3 = grab_back(q, c2, len, s1);
    return vec4f(grab_back(q, c3, len, s1), 1.0 - GRAB_SLOPE * s1 / len);
  }
  let scale = s1 + (to - s1) * clamp(q.y / len, 0.0, 1.0);
  return vec4f(q.x / scale, q.y, q.z / scale, scale);
}

// One correction of the way back through a grab: where `q` came from, given
// the last guess `c`.
fn grab_back(q: vec3f, c: vec3f, len: f32, by: f32) -> vec3f {
  let t = length(c) / len;
  let w = max(1.0 - t * t, 0.0);
  return q - vec3f(0.0, by * w * w, 0.0);
}

// The field at `p`: rgb is the colour of the parts there, w the distance.
// Exact wherever the distance is below `band`; farther away it keeps its
// sign and is never beyond the true distance.
fn map(start: vec3f, band: f32) -> vec4f {
  var stack: array<vec4f, 32>;
  var warps: array<vec4f, 8>;
  // For each open warp: how far the point is from what it moves, how much
  // it squeezes space there, and how fast that grows with the distance.
  var slacks: array<vec3f, 8>;
  // How much of the next brush or relief its mask lets through.
  var weight = 1.0;
  // For each open smooth: the point it is at and how much of it there is
  // there; where it starts in the program, its step and how many times what
  // it averages ran; the colour and the distance at the point itself; and
  // the sum of the distances.
  var smooth_at: array<vec4f, 4>;
  var smooth_run: array<vec3f, 4>;
  var smooth_first: array<vec4f, 4>;
  var smooth_sum: array<f32, 4>;
  var smoothing = 0;
  var top = 0;
  var open = 0;
  var p = start;
  let far = band * u.box_max.w + u.box_min.w;
  let count = i32(u.cam_right.w);
  for (var i = 0; i < count; i++) {
    let h = ops[4 * i];
    let a = ops[4 * i + 1];
    let b = ops[4 * i + 2];
    let c = ops[4 * i + 3];
    let code = i32(h.x);
    switch code {
      case 1 {
        stack[top] = vec4f(part_color(h.y), length(p - a.xyz) - a.w);
        top++;
      }
      case 2 {
        let s = (p - a.xyz) * b.xyz;
        let k0 = length(s);
        let k1 = length(s * b.xyz);
        var d = -a.w;
        if (k1 >= 1e-12) {
          d = k0 * (k0 - 1.0) / k1;
          if (k0 < 1.0) {
            // Inside, never farther than the way out along each axis.
            let squares = s * s;
            let others = vec3f(squares.x + squares.y + squares.z) - squares;
            let out = (sqrt(max(vec3f(1.0) - others, vec3f(0.0))) - abs(s)) / b.xyz;
            d = max(d, -min(out.x, min(out.y, out.z)));
          }
        }
        stack[top] = vec4f(part_color(h.y), d);
        top++;
      }
      case 3 {
        stack[top] = vec4f(part_color(h.y), cone(p, a, b, c));
        top++;
      }
      case 4 {
        // Far from the box of the sweep, the distance to the box will do.
        var d = length(max(max(a.xyz - p, p - b.xyz), vec3f(0.0)));
        if (d <= far) {
          d = 3.4e38;
          let first = i32(h.z);
          let last = first + i32(h.w);
          // A group of 8 cones whose box is farther than the nearest
          // so far cannot be the nearest; farther than matters, its box
          // will do.
          var box = 3 * i32(c.x);
          for (var g = first; g < last; g += 8) {
            let out = length(max(max(records[box].xyz - p, p - records[box + 1].xyz), vec3f(0.0)));
            box += 3;
            if (out > 0.0 && out >= d) {
              continue;
            }
            if (out > far) {
              d = min(d, out);
              continue;
            }
            for (var j = g; j < min(g + 8, last); j++) {
              d = min(d, cone(p, records[3 * j], records[3 * j + 1], records[3 * j + 2]));
            }
          }
        }
        stack[top] = vec4f(part_color(h.y), d);
        top++;
      }
      case 19 {
        // A shell: as a sweep, with triangles for cones.
        var d = length(max(max(a.xyz - p, p - b.xyz), vec3f(0.0)));
        if (d <= far) {
          d = 3.4e38;
          let first = i32(h.z);
          let last = first + i32(h.w);
          // A group of 8 triangles whose box is farther than the nearest
          // so far cannot be the nearest; farther than matters, its box
          // will do.
          var box = 3 * i32(c.x);
          for (var g = first; g < last; g += 8) {
            let out = length(max(max(records[box].xyz - p, p - records[box + 1].xyz), vec3f(0.0)));
            box += 3;
            if (out > 0.0 && out >= d) {
              continue;
            }
            if (out > far) {
              d = min(d, out);
              continue;
            }
            for (var j = g; j < min(g + 8, last); j++) {
              d = min(d, tri(p, records[3 * j], records[3 * j + 1], records[3 * j + 2]));
            }
          }
        }
        stack[top] = vec4f(part_color(h.y), d);
        top++;
      }
      case 5, 17, 18 {
        let y = stack[top - 1];
        let x = stack[top - 2];
        top--;
        var near = y;
        var other = x;
        if (x.w <= y.w) {
          near = x;
          other = y;
        }
        var k = h.z;
        if (code == 17) {
          k *= spot(p, a.xyz, a.w, h.w > 0.5);
        } else if (code == 18) {
          if (other.w - near.w < k) {
            k = fillet(p, a, b);
          } else {
            k = 0.0;
          }
        }
        stack[top - 1] = vec4f(mix(near.rgb, other.rgb, share(k, other.w - near.w)), join(x.w, y.w, k));
      }
      case 22 {
        stack[top] = vec4f(part_color(h.y), grid(p, h, a, b, c));
        top++;
      }
      case 25 {
        // A box with round edges: b is its half-size less their radius.
        let q = abs(p - a.xyz) - b.xyz;
        let d = length(max(q, vec3f(0.0))) + min(max(q.x, max(q.y, q.z)), 0.0) - a.w;
        stack[top] = vec4f(part_color(h.y), d);
        top++;
      }
      case 6 {
        let y = stack[top - 1];
        let x = stack[top - 2];
        top--;
        // Inside the cavity the surface belongs to the carving shape.
        let cut = vec4f(y.rgb, -y.w);
        var near = cut;
        var other = x;
        if (x.w >= cut.w) {
          near = x;
          other = cut;
        }
        stack[top - 1] = vec4f(mix(near.rgb, other.rgb, share(h.z, near.w - other.w)), -smin(-x.w, -cut.w, h.z));
      }
      case 7 {
        stack[top - 1].w = max(stack[top - 1].w, h.z - p.y);
      }
      case 8 {
        let d = stack[top - 1].w;
        stack[top - 1].w = max(d, -(d + h.z));
      }
      case 23 {
        stack[top - 1].w -= h.z;
        if (h.y >= 0.0) {
          stack[top - 1] = vec4f(part_color(h.y), stack[top - 1].w);
        }
      }
      case 24 {
        top--;
        stack[top - 1].w = max(stack[top - 1].w, stack[top].w);
      }
      case 9, 10, 11, 20 {
        let x = b.xyz;
        let y = c.xyz;
        let z = cross(x, y);
        let local = p - a.xyz;
        let at = vec3f(dot(local, x), dot(local, y), dot(local, z));
        let q = unwarp(code, at, h.z, h.w, a.w);
        warps[open] = vec4f(p, q.w);
        if (code == 20) {
          let t = min(length(q.xyz) / h.z, 1.0);
          slacks[open] = vec3f(
            max(length(at) - h.z, 0.0),
            h.w / h.z * 4.0 * t * (1.0 - t * t),
            8.0 * h.w / (h.z * h.z * q.w),
          );
        } else {
          slacks[open] = vec3f(0.0, 1.0 - q.w, 0.0);
        }
        open++;
        p = a.xyz + x * q.x + y * q.y + z * q.z;
      }
      case 12 {
        warps[open] = vec4f(p, 1.0);
        slacks[open] = vec3f(0.0);
        open++;
        p.x = -p.x;
      }
      case 13 {
        open--;
        p = warps[open].xyz;
        let d = stack[top - 1].w;
        // Nothing moved within `slack.x` of here: that much of the distance
        // read is true. The rest is squeezed as it is here, and more the
        // further it goes, up to the most the warp does.
        let slack = slacks[open];
        let near = min(abs(d), slack.x);
        let rest = abs(d) - near;
        let squeeze = min(slack.y + slack.z * rest, 1.0 - warps[open].w);
        stack[top - 1].w = (near + rest * (1.0 - squeeze)) * select(1.0, -1.0, d < 0.0);
      }
      case 26 {
        let pa = p - a.xyz;
        let along = clamp(dot(pa, b.xyz) * b.w, 0.0, 1.0);
        let t = min(length(pa - b.xyz * along) / h.z, 1.0);
        smooth_at[smoothing] = vec4f(p, (1.0 - t * t) * (1.0 - t * t));
        smooth_run[smoothing] = vec3f(f32(i), h.w, 0.0);
        smooth_sum[smoothing] = 0.0;
        smoothing++;
      }
      case 27 {
        let s = smoothing - 1;
        let here = stack[top - 1];
        let ran = i32(smooth_run[s].z);
        // Away from the stroke, what ran once is the answer; too far from the
        // surface for the average to matter, it is within a step of this.
        if (smooth_at[s].w <= 0.0) {
          smoothing--;
        } else if (ran == 0 && abs(here.w) > far) {
          stack[top - 1].w = here.w - smooth_run[s].y * sign(here.w);
          smoothing--;
        } else {
          if (ran == 0) {
            smooth_first[s] = here;
          }
          smooth_sum[s] += here.w;
          smooth_run[s].z += 1.0;
          if (ran < 6) {
            let side = select(-smooth_run[s].y, smooth_run[s].y, ran % 2 == 0);
            var around = smooth_at[s].xyz;
            around[ran / 2] += side;
            p = around;
            top--;
            i = i32(smooth_run[s].x);
          } else {
            p = smooth_at[s].xyz;
            let first = smooth_first[s];
            stack[top - 1] = vec4f(first.xyz, first.w + smooth_at[s].w * (smooth_sum[s] / 7.0 - first.w));
            smoothing--;
          }
        }
      }
      case 21 {
        top--;
        let e = clamp((stack[top].w - h.z) * h.w, 0.0, 1.0);
        weight = 1.0 - e * e * (3.0 - 2.0 * e);
      }
      case 14 {
        // A stroke: the closest of its segments.
        var nearest = 3.4e38;
        let first = i32(a.x);
        for (var j = first; j < first + i32(a.y); j++) {
          let begin = records[3 * j];
          let along = records[3 * j + 1].xyz;
          let pa = p - begin.xyz;
          let on = along * clamp(dot(pa, along) * begin.w, 0.0, 1.0);
          nearest = min(nearest, dot(pa - on, pa - on));
        }
        let t = sqrt(nearest) / h.z;
        if (t < 1.0) {
          // Round at the stroke for a bump, pointed for a ridge or a groove,
          // flat with a soft edge for a band.
          let v = 1.0 - select(t * t, t, h.y > 0.5);
          var shape = v * v;
          if (h.y > 1.5) {
            let e = max((t - LAYER_TOP) / (1.0 - LAYER_TOP), 0.0);
            shape = 1.0 - e * e * (3.0 - 2.0 * e);
          }
          // A stroke that fades grows from nothing at its two ends (`b` and
          // `c`), along its first and its last segment.
          var whole = 1.0;
          if (b.w > 0.0) {
            let last = first + i32(a.y) - 1;
            let reach = 1.2 * max(h.z, 1.0 / b.w);
            let into = records[3 * first + 1].xyz * sqrt(records[3 * first].w);
            let back = -records[3 * last + 1].xyz * sqrt(records[3 * last].w);
            whole = min(
              stroke_end(p - b.xyz, into, b.w, reach),
              stroke_end(p - c.xyz, back, b.w, reach),
            );
          }
          stack[top - 1].w += weight * h.w * shape * whole;
        }
        weight = 1.0;
      }
      case 15 {
        // A disc on the plane, fading out a little above it.
        let pa = p - b.xyz;
        let above = dot(pa, c.xyz);
        let t = length(pa - c.xyz * above) / h.z;
        let high = (above / h.z - 1.0) * 2.0;
        if (t < 1.0 && high < 1.0) {
          let g = max(high, 0.0);
          let soft = (1.0 - t * t) * (1.0 - t * t) * (1.0 - g * g * (3.0 - 2.0 * g));
          let d = stack[top - 1].w;
          stack[top - 1].w = d + weight * soft * (max(d, above + h.w) - d);
        }
        weight = 1.0;
      }
      case 16 {
        let d = stack[top - 1].w;
        if (abs(d) <= far) {
          stack[top - 1].w = d + weight * h.w * relief(i32(a.y), p * h.z, b.xyz, u32(a.x));
        } else {
          stack[top - 1].w = d - abs(h.w) * sign(d);
        }
        weight = 1.0;
      }
      default {
      }
    }
  }
  return stack[0];
}

// How much of a stroke there is near one of its ends, the same as
// `stroke_end` in `barro_sdf`.
fn stroke_end(q: vec3f, into: vec3f, inv_fade: f32, reach: f32) -> f32 {
  return max(
    smoothstep(0.0, 1.0, dot(q, into) * inv_fade),
    smoothstep(0.0, 1.0, length(q) / reach - 1.0),
  );
}

fn normal_at(p: vec3f, h: f32) -> vec3f {
  // Four samples at the corners of a tetrahedron. In a loop, so the field
  // is written into the shader once here and not four times: every call of
  // `map` is a copy of it, and some drivers refuse a shader with many.
  var sum = vec3f(0.0);
  for (var i = 0; i < 4; i++) {
    let k = vec3f(
      select(-1.0, 1.0, i == 0 || i == 3),
      select(-1.0, 1.0, i >= 2),
      select(-1.0, 1.0, i == 1 || i == 3),
    );
    sum += k * map(p + k * h, 3.4e38).w;
  }
  return normalize(sum);
}

// How open the space around a point of the surface is, the same as
// `openness` in `barro_render`.
fn openness(p: vec3f, n: vec3f, radius: f32) -> f32 {
  var closed = 0.0;
  for (var i = 0; i < 6; i++) {
    var lean = vec3f(0.0);
    lean[i / 2] = select(-0.9, 0.9, i % 2 == 0);
    let dir = normalize(n + lean);
    let rise = dot(dir, n);
    for (var j = 1; j <= 3; j++) {
      let reach = radius * 0.09 * f32(j);
      let room = map(p + dir * reach, reach * rise).w / (reach * rise);
      closed += rise * (0.5 - 0.5 * clamp(room, -1.0, 1.0)) / f32(j);
    }
  }
  return clamp(1.0 - closed * 0.16, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) frag: vec4f) -> @location(0) vec4f {
  let ndc = vec2f(frag.x / u.screen.x * 2.0 - 1.0, 1.0 - frag.y / u.screen.y * 2.0);
  let near = u.world_from_clip * vec4f(ndc, -1.0, 1.0);
  let far = u.world_from_clip * vec4f(ndc, 1.0, 1.0);
  let origin = near.xyz / near.w;
  let dir = normalize(far.xyz / far.w - origin);

  // Only the stretch of the ray inside the box of the model can hit it.
  let safe = select(dir, vec3f(1e-9), abs(dir) < vec3f(1e-9));
  let t0 = (u.box_min.xyz - origin) / safe;
  let t1 = (u.box_max.xyz - origin) / safe;
  let lo = min(t0, t1);
  let hi = max(t0, t1);
  let enter = max(max(lo.x, lo.y), max(lo.z, 0.0));
  let leave = min(min(hi.x, hi.y), hi.z);
  if (leave <= enter) {
    return vec4f(0.0);
  }

  let scale = u.cam_up.w;
  var t = enter;
  var before = enter;
  var hit = false;
  var eps = 1e-5;
  for (var i = 0; i < 200; i++) {
    eps = max(t * u.screen.z * 0.5, 1e-6);
    let d = map(origin + dir * t, eps * 4.0).w;
    if (d < 0.0 && t > before) {
      // A brush or the relief raised the surface inside the step: it is
      // between the last point outside and this one.
      var inside = t;
      for (var j = 0; j < 10; j++) {
        let middle = 0.5 * (before + inside);
        if (map(origin + dir * middle, eps * 4.0).w < 0.0) {
          inside = middle;
        } else {
          before = middle;
        }
      }
      t = before;
      hit = true;
      break;
    }
    if (d < eps) {
      hit = true;
      break;
    }
    before = t;
    t += d * scale;
    if (t > leave) {
      break;
    }
  }
  // Out of steps before the end of the box: the ray grazes the surface.
  if (!hit && t > leave) {
    return vec4f(0.0);
  }

  let mode = i32(u.cam_pos.w);
  if (mode == 2) {
    return vec4f(0.0, 0.0, 0.0, 1.0);
  }
  let p = origin + dir * t;
  let h = max(eps * 2.0, 1e-5);
  let n = normal_at(p, h);
  let radius = 0.5 * length(u.box_max.xyz - u.box_min.xyz);

  // The light of the renders the agent sees: fixed to the camera, a key from
  // the upper left, a soft fill from the other side, sky and ground.
  let up = u.cam_up.xyz;
  let right = u.cam_right.xyz;
  let view = u.cam_dir.xyz;
  let key = normalize(up * 0.75 - right * 0.45 - view * 0.8);
  let fill = normalize(right * 0.8 - up * 0.2 - view * 0.5);
  let diffuse = max(dot(n, key), 0.0) * 0.62 + max(dot(n, fill), 0.0) * 0.16;
  let ambient = 0.24 + 0.10 * dot(n, up);
  let light = (ambient + diffuse) * openness(p, n, radius);

  var color = vec3f(0.72, 0.58, 0.49) * light * 1.12;
  var here = vec4f(0.0);
  if (mode == 1 || mode == 3 || (mode == 0 && u.screen.w > 0.5)) {
    here = map(p, 3.4e38);
  }
  if (mode == 0 && u.screen.w > 0.5) {
    // The clay, and the grey of a mesh that was read.
    color = here.rgb * light * 1.12;
  }
  if (mode == 1) {
    color = here.rgb * light * 1.25;
  } else if (mode == 3) {
    // The Laplacian of a distance field is twice the mean curvature: ridges
    // in red, creases in blue, in model radii. A deformation leaves a field
    // that is a distance times a factor that changes from place to place,
    // so what the field does along the normal is taken out (`along`) and
    // the rest is divided by how fast it grows there (`slope`).
    let s = h * 2.0;
    var sum = -6.0 * here.w;
    var along = -2.0 * here.w;
    var slope = 0.0;
    for (var i = 0; i < 8; i++) {
      var shift = n * select(-s, s, i == 6);
      if (i < 6) {
        shift = vec3f(0.0);
        shift[i / 2] = select(-s, s, i % 2 == 0);
      }
      let d = map(p + shift, 3.4e38).w;
      if (i < 6) {
        sum += d;
      } else {
        along += d;
        slope += select(-d, d, i == 6);
      }
    }
    let bend = tanh((sum - along) / (s * max(slope, 0.2 * s)) * radius / 14.0);
    let flat = vec3f(0.62);
    let tint = select(vec3f(0.08, 0.22, 0.85), vec3f(0.85, 0.12, 0.08), bend >= 0.0);
    color = mix(flat, tint, abs(bend)) * (0.55 + 0.45 * light);
  }
  return vec4f(pow(clamp(color, vec3f(0.0), vec3f(1.0)), vec3f(1.0 / 2.2)), 1.0);
}
