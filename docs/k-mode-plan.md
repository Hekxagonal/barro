# Plan: a fillet that changes around the junction

Status: implemented. The person approved the pictures on 2026-12-17. Written on 2026-12-17 against commit `49e4af5`. Line references are by name, not by number. Numbers marked *(prototype)* come from a Python copy of the field, not from the engine.

## What it is for

A `blend` has one `k` for the whole junction. The owner of the project wants one that differs from side to side: two balls joined with a long soft curve on one side and a tight fold on the other, like a drop running down a wall. The scene gives a few points, each with its own `k`, and the engine works out the fillet in between.

```
wall = ellipsoid(at: (0, 0, -0.5), size[1.2, 1.6, 0.5])
drop = sphere(at: (0, -0.45, 0.2), r: 0.5)
both = blend(wall, drop, k[(drop.top, 1.0), (drop.bottom, 0.06)])
```

Where it helps in a cartoon: the bridge of a snout that flows into the forehead and folds under the chin, a cheek, a belly that hangs, the root of a tail or a fin.

### Why the modes of today do not do it

| Mode | Result on the drop |
| --- | --- |
| `k: 0.06` | tight all around |
| `k: 1.0` | soft all around, also below |
| `k: 1.0, at: drop.top, r: 1.0` | the profile comes close, but a ring shows where the spot ends, and the rest is always hard: no small fillet below |
| two `blend`s in a chain | no: the second one joins the drop with a shape that already contains it and swells its whole surface |

### What it does not do

It changes the fillet only. Away from the junction a ball stays a ball: it does not sag, stretch or drip. A drop that hangs more needs another shape (a `sweep`, an `ellipsoid`, `bend`, `inflate`).

## Language

`k` of `blend` takes either a number, as today, or a list of `(point, k)`:

```
blend(a, b, k[(point, k), (point, k), ...])
blend(a, b, k: [(point, k), (point, k)])     # the same: `name[...]` is short for `name: [...]`
```

The parser needs no change: it already reads lists of tuples, and an anchor is a valid item of a tuple. The work is in `build.rs`.

- **2 to 8 points.** Coordinates or anchors. They do not have to lie on the surface.
- **No defaults inside the list:** every point carries its `k`. `k: 0` at a point is allowed and means a hard junction there. A `blend` without `k` keeps the default it has.
- **With more than two shapes,** `blend(a, b, c, k[...])` uses the same points at every joint, as `at`/`r` does.
- **Not together with `at`/`r`,** and only in `blend`.

### A mirrored pair

`blend(body, mirror_x(cheek), k[(cheek.top, 0.2), (cheek.bottom, 0.03)])` gives the same fillet on both sides. The language layer adds the reflected points to the list (so up to 16 reach the core) when all of these hold:

1. every point off the plane `x = 0` is on the same side of it, and there is at least one; a point counts as on the plane within `1e-3` of the largest distance between two points;
2. for each of those points, `same_on_both_sides(field, point, r)` is true for both shapes, with `r` the distance to the nearest other point given.

Points on the plane are not duplicated. Someone who wants the two sides of a symmetric shape to differ gives a point on each side, and rule 1 leaves the list alone. Say this in a comment in the code; do not spend characters of the spec on it.

Adding points was chosen over folding space with `abs(x)`, which leaves a kink on the plane. It also needs no flag in the instruction.

### Errors and warnings

All carry the span of the offending item, or of the `k` argument when no single item is at fault.

| Case | Message | Help |
| --- | --- | --- |
| 0 or 1 point | ``error: `k[...]` needs 2 to 8 points, got 1`` | ``for one fillet all around use `k: 0.1`; for one soft place, `k: 0.1, at: arm.start, r: 0.3` `` |
| more than 8 | ``error: `k[...]` takes 2 to 8 points, got 9`` | ``keep the points where the fillet changes; it is even between them`` |
| item is not a pair (`k[0.1, 0.2]`) | ``error: each item of `k[...]` is a point and its fillet`` | ``example: blend(wall, drop, k[(drop.top, 0.5), (drop.bottom, 0.05)])`` |
| first of the pair is not a point, second not a number | the messages of `point` and `number`, as they are | as they are |
| negative `k` | the message of `not_negative`, as it is | as it is |
| two points in the same place (closer than `1e-4` of the largest distance, or all together) | ``error: two points of `k[...]` are in the same place`` | ``give one `k` for each place`` |
| the fillet changes too fast (`fade > 1`, see "Ray steps") | ``error: the fillet goes from 1 to 0 in too short a distance (0.1)`` with the values of the pair with the largest difference per distance | ``move those two points apart, or bring their `k` closer`` |
| with `at` or `r` | ``error: `k[...]` already says where the junction is soft, so `at` and `r` do not go with it`` | ``drop `at` and `r`, or give a single `k` `` |
| `carve(a, b, k[...])` | ``error: only `blend` takes a `k` for each point`` | ``give `carve` one number: `k: 0.03` `` |

Warning, when a point is farther than the largest distance between two points from one of the two surfaces at every joint: ``a point of `k[...]` is far from where the parts meet, so its fillet hardly shows``, help ``put the points on the edge of the junction, such as `drop.top` ``. Test it with the larger of the two absolute distances, as `reached` does for a spot.

## The field

Let `p_i`, `k_i` be the points (reflections included), `n` their number.

**Once, when the program is compiled,** solve for weights `c_i` and a base `a`, in `f64`:

```
s     = 0.1 * smallest distance between two points
phi(d) = sqrt(d^2 + s^2)

a + sum_j c_j * phi(|p_i - p_j|) = k_i     for every i
sum_j c_j = 0
```

It is a symmetric system of `n + 1` unknowns, 17 at most: Gaussian elimination with partial pivoting, about 20 lines, no dependency. Distinct points always give a solution (multiquadric interpolation). When all `k_i` are equal the solution is `c = 0`, `a = k`.

**At a point `p`:**

```
raw  = a + sum_i c_i * phi(|p - p_i|)
low  = min(k_i),  high = max(k_i)
K(p) = smax(smin(raw, 1.2 * high, 0.2 * high), 0, low)
d    = smin(da, db, K(p))
```

`smin` and `smax` are the ones of `ops.rs`. The soft limits keep `K` between 0 and `1.2 * high` and do nothing between `low` and `high`, so **`K` is exactly `k_i` at each point**. Beyond the outer points `K` stays near their value instead of returning to an average.

`mix` and the colours in the shader take the same `K(p)` through `share`.

### What was tried first

Pictures and scripts are in the notes folder of the session that wrote this; the results that matter *(prototype)*:

- **Average weighted by `1 / d^2`:** fine with two points, but the value goes flat around each point. Eight points in a ring gave a visibly wavy edge (0.107 away from an even change over a range of 0.9; the chosen formula: 0.02).
- **The same average, softened:** either still wavy or no longer the values that were asked for.
- **A hard `clamp(raw, low, high)`:** faint lines on the soft side, where the limit starts. Hence the soft limits.

## Safety

### Bounds and pruning

`K(p) <= 1.2 * high`. Store that number, `reach = 1.2 * high`, as the `k` of the node and use it everywhere the widest fillet counts:

- `Node::bounds`: `expanded(reach / 6)`, through the existing line;
- `max_k` in `emit`, which feeds the `far` of `run` and the `slack` of the shader. With that, `eval_near` keeps its promise for the same reason as today: a sweep replaced by its box is too far to take part in any fillet;
- the early exit: when `|da - db| >= reach` the fillet is zero, so skip the sum over the points.

### Ray steps

The field now also changes because `K` does. For `smin`, the derivative by `k` is `h^3 / 6 + h^2 (1 - h) / 2`, at most `1/6`. Each `phi` changes by at most 1 per unit, and the soft limits never speed it up, so:

```
fade    = sum_i |c_i| / 6
stretch = max(stretch(a), stretch(b)) + fade
```

This is a proven bound, not an estimate. On 300 random sets it was 1.9 times the real maximum (median; 6.4 at worst) *(prototype)*; for the drop above it is 0.17, so rays take 0.85 of the step.

`stretch` is floored by `step_scale >= 0.1`, beyond which steps are no longer safe, so one junction is limited to `fade <= 1` by the error above. Expose `pub fn fillet_fade(points: &[(Vec3, f32)]) -> f32` from `barro-sdf` for the language to check it, after reflecting the points. The same function feeds `stretch`.

The `fade` of nested `blend`s adds up, as that of spots does. A chain of many steep junctions gets slow; more than about nine at the limit would pass the floor. Not solved here (see "Open risks").

### Mirroring and warps

- `mirrored_x` flips each point. The weights are solved from the points, so nothing else changes.
- Under a warp, the points live in the space of the `blend`, before the deformation, like `at` of a spot: the fillet bends with the shape. `stretch` multiplies the whole sum, as it does now.

## Code, by file

**`barro-sdf/src/lib.rs`**

- Replace `spot: Option<Spot>` of `Node::Blend` with `soft: Soft`:

  ```rust
  pub enum Soft {
      Everywhere,
      At(Spot),
      /// A fillet for each of these places, changing evenly between them.
      Points(Vec<(Vec3, f32)>),
  }
  ```

- `Node::blend_points(a, b, points)` sets `k` to `1.2 * high`. `debug_assert!` on 2 to 16 points.
- Update `mirrored_x`. `bounds`, `warps` and `depth` need no change.

**`barro-sdf/src/fillet.rs`** (new)

- `struct Fillet { base, round, low, high, points: Vec<(Vec3A, f32)> }`, with `Fillet::fit(&[(Vec3, f32)])`, `fade()`, and an inline function for `K(p)` that takes a slice, so `run` can call it on the program's list. `round` is `s * s`.

**`barro-sdf/src/program.rs`**

- `Op::BlendPoints { k, first, count, base, round, low, high }`; `Op` is `Copy`, so the points and weights go in a new `pins: Vec<(Vec3A, f32)>` of `Program`.
- `emit`, `run` (in the arm that handles `Blend` and `BlendAt`), `stretch`.
- Bytecode, **instruction 18**, with its line in the table of `bytecode()`:

  | opcode | instruction | s0, s1 | a | b | c |
  | --- | --- | --- | --- | --- | --- |
  | 18 | blend with a fillet per point | reach, | first record, count, base, round | low, high | |

- Records after the cones and the segments, in the same list, 12 numbers each: `x, y, z, weight`, then zeros. `first` is `cones.len() + segments.len() + first`. Document it in `barro-viewer/src/frame.rs`, which describes the records.

**`barro-viewer/assets/sdf.wgsl`**

```wgsl
// The fillet at `p` of a blend with one for each point, the same as `fillet.rs`.
fn fillet(p: vec3f, a: vec4f, low: f32, high: f32) -> f32 {
  var k = a.z;
  let first = i32(a.x);
  for (var j = first; j < first + i32(a.y); j++) {
    let pin = records[3 * j];
    let away = p - pin.xyz;
    k += pin.w * sqrt(dot(away, away) + a.w);
  }
  k = smin(k, 1.2 * high, 0.2 * high);
  return -smin(-k, 0.0, low);
}
```

`case 5, 17` becomes `case 5, 17, 18`; for 18, `k = fillet(...)` only when `other.w - near.w < h.z`, otherwise 0. `sdf.js` needs no change: it already passes the records through.

**`barro-lang/src/build.rs`**

- In `"blend"`: read `k` as a number or a list, check, reflect, build. Keep the branch of a plain number exactly as it is.
- `fillet` (shared with `carve` and others) answers the error for lists.

## How agents learn it

**`spec.md`**, under "Operations": one line in the block and one paragraph after the one on `at` and `r`.

```
blend(wall, drop, k[(drop.top, 0.5), (drop.bottom, 0.05)])     # its own k at each point, even in between
```

> Use `k[...]` when one side flows and the other folds: a snout, a cheek, a hanging belly. Give 2 to 8 points; with a `mirror_x` pair both sides get them. For a long curve, `k` is as large as the radius of the smaller part, or up to twice that.

That is 350 characters. It goes into the description of `eval`, which is at about 3720 of 4096. The test `everything_the_agent_reads_first_fits_the_client` decides; if it fails, shorten this text first.

The advice on the size comes from the pictures: on a ball of radius 0.5, `k` 0.5 gives a modest slope and 1.0 a long one *(prototype)*.

**`skills/barro/SKILL.md`**

- One bullet beside the one on limbs that lie along the body: when to use `k[...]`, with the snout as the example. Say also when not to: most junctions need one `k`.
- In the step on junctions, name it next to `at:`/`r:`.
- Do not put it into the recipes until a person has seen it on a scene and approved it.

## Tests

`barro-sdf/tests/sdf.rs`:

1. `K` is exactly `k_i` at each point (within `1e-4` of `high`), for 2, 4 and 8 points and for a reflected set of 16.
2. The drop: at `drop.bottom` the field equals the one of a plain `k: 0.06`, and at `drop.top` the one of a plain `k: 1.0`; halfway between, it is strictly between the two.
3. All values equal gives the same field as a plain `blend`, within `1e-5`.
4. `0 <= K <= 1.2 * high` over scattered points, with random sets.
5. Ray steps: like `a_spot_keeps_the_ray_steps_safe`, with a set near `fade = 1`, on two equal overlapping shapes (parallel surfaces are the worst case: there the whole `fade` reaches the field).
6. `eval_near` equals `eval` inside the band, with a `sweep` on one side; add the new node to `sculpted()` so the grid and deformation tests cover it as well.
7. `bounds` contain the surface.
8. `mirrored_x` of the node is the mirror image of its field, and inside a `bend` the fillet follows the shape.
9. Bytecode: opcodes up to 18, records in multiples of 12, and `first`/`count` inside the list when the program also has sweeps and strokes.

`barro-lang/tests/lang.rs`: the example builds without warnings; both ways of writing it agree; a mirrored pair is the same on both sides; points on both sides are left alone; one case for each row of the table of errors; the warning.

`barro-viewer/tests/viewer.rs` validates the shader as it is. That says nothing about the drawing: in a browser, compare Exact and Mesh on the drop and on a mirrored pair.

Then the three checks of `AGENTS.md`.

## Trying it without paid sessions

Work on a copy of the saved scenes; do not edit the rounds. Build apart when an evaluation may be using `target/release`:

```
cargo build --release -p barro-cli --target-dir target/k-mode
target/k-mode/release/barro run <scene> --view <png> --size 768
```

Copy into `eval-runs/k-points/` and draw each scene as it was and with one change:

| Scene | Change to try |
| --- | --- |
| the drop and two balls, as above | the reference for the effect |
| `cartoon-opus/01-a-mouse` | in `masses`, the snout: `k: 0.08` to `k[(snout.top, 0.2), (snout.bottom, 0.03)]` |
| `cartoon-opus/02-a-rabbit` | in `face`, the pair of cheeks: `k: 0.03` to `k[(puff.top, 0.1), (puff.bottom, 0.015)]` |
| `cartoon-opus/03-a-fish` | in `fish`, the root of the tail: `k: 0.12` to `k[(root.top, 0.25), (root.bottom, 0.05)]` |

The values are starting points. Look at clay and at `--mode curvature`, which shows a line the clay view may hide. Time the views before and after; the sum runs only inside the fillet, so expect little on the CPU. **The owner decides on the pictures** before the skill recommends the mode.

Done when the checks pass, Exact and Mesh agree in the browser, the owner has approved the pictures, and `docs/status.md` says so.

## Left out

- **A list in `carve`,** or a default `k` for a point.
- **Rules by direction** ("soft above, tight below") without points: the anchors already say it.
- **Sagging, dripping, melting.** The mud monster is another subject.
- **Combining it with `at`/`r`.** A point with `k: 0` covers most of that.

## Open risks

- **Agents may not use it, or may use it everywhere.** Only a paid round shows it; the owner decides whether and when.
- **Large values also swell.** A `k` of 1 moves the surface by up to 0.17 where the parts run side by side. It also grows the bounding box, so `local(...)` on the joined part shifts outwards, more than with the small `k` of today.
- **A mirrored pair keeps a faint line in the middle** where two wide fillets meet. It is there today with a wide plain `k`, because `mirror_x` joins the copies first; this mode makes wide fillets more common.
- **Between several points `K` can leave the range of its neighbours,** down to 0 or up to `1.2 * high`. The prototype did not show it in the shape; look for it with four points or more.
- **Many steep junctions in one model** slow the rays, and past the floor of `step_scale` could leave holes. The same is true of spots. If it shows up, take the largest `fade` among junctions that do not overlap instead of the sum.
- **The GPU runs in `f32`.** Two points very close together give large weights that cancel out; the limit on `fade` keeps them small. Compare Exact and Mesh with points at the limit.
