# Barro language

A script is a list of `name = expression`. Each name is a part. Shapes are joined smoothly; you never place vertices.

Axes: X right, Y up, Z front (towards the viewer). Units are relative: choose them freely, the real size is given at export.

## Shapes

```
sphere(at: (0, 1, 0), r: 0.5)
ellipsoid(at: (0, 1, 0), size[0.4, 0.5, 0.45])        # radii along X, Y, Z
capsule(from: (0, 0, 0), to: (0, 1, 0), radius[0.3, 0.2])
sweep(spline[(0, 0, 0), (0, 1.2, 0.1), (0, 2, 0)], radius[0.6, 0.7, 0.45])
sweep(from: torso.top, dir: up, len: 0.4, radius[0.25, 0.2])
```

`sweep` is a tube on a smooth curve through the points; `radius[...]` is its profile, spread evenly from start to end (any number of values, or one); a small last one makes a point. For limbs, tails, bodies, stems. `at` defaults to the origin.

## Operations

```
blend(a, b, c, k: 0.15)     # smooth union; k is the fillet radius, k: 0 is a hard junction
blend(body, arm, k: 0.07, at: arm.start, r: 0.2)     # smooth only near a point
blend(wall, drop, k[(drop.top, 0.5), (drop.bottom, 0.05)])     # its own k at each point
blend(head, body, k: 0.2, inward)     # the curve goes into the parts: a groove
carve(a, b, k: 0.03)        # a without b (eye sockets, mouths, holes)
mirror_x(a)                 # a plus its copy on the other side of X
flat_base(a, y: 0.05)       # cut flat at height y, for the print bed
hollow(a, wall: 0.08)       # keep only a shell that thick
a |> blend(b, k: 0.1)       # blend(a, b, k: 0.1)
```

Use `at` and `r` for a limb that lies along the body: soft at the shoulder only. `r` is two to three times `k`.

Use `k[...]` when one side flows and the other folds: a snout, a cheek, a hanging belly. Give 2 to 8 points. For a long curve, `k` is one to two times the radius of the smaller part. With a `mirror_x` pair, both sides get these points.

`inward` sets rounded parts off from each other, as in a caterpillar. Also for one point: `(drop.bottom, 0.2, inward)`. Too large a `k` cuts them apart.

Without `k`, `blend` and `carve` pick a small fillet. Without `y`, `flat_base` cuts a thin slice off the bottom. `hollow` goes last, over the finished model; a carved detail deeper than the wall opens a hole into the hollow.

## Sculpting

Each takes one shape that exists and gives a new one: give the result a new name.

```
bend(tail, angle: 40, towards: up)  # curve it into an arc: the base stays, the tip moves
twist(body, angle: 30)  # turn the top against the base, in degrees (a round limb looks the same)
taper(leg, to: 0.6)  # narrow towards the tip (to: 1.5 widens)
stretch(neck, by: 1.3)  # longer, as wide as before (by: 0.8 shortens)
inflate(head, at: head.local(0.5, -0.2, 0.8), r: 0.2, by: 0.05)  # soft bump: cheek, belly, knuckle (by: -0.05 dents)
pinch(head, from: head.local(-0.4, 0.5, 0.9), to: head.local(0.4, 0.5, 0.9), r: 0.08, by: 0.03)  # sharp ridge: brow, spine, fin edge
crease(head, from: head.local(-0.3, -0.4, 1), to: head.local(0.3, -0.4, 1), r: 0.05, by: 0.015)  # sharp groove: mouth, eyelid, joint, gill
layer(shell, at: shell.top, r: 0.3, by: 0.03)  # flat top, soft edge: plate, belt, cuff (by: -0.03 sinks a panel)
flatten(foot, at: foot.bottom, r: 0.3, by: 0.05)  # press a flat spot
noise(rock, scale: 0.1, amp: 0.01)  # fine relief all over: skin, bark, stone
```

The first four work along the centre line of a `sweep` or `capsule`, start to end, and bottom to top on any other shape; `axis: right` picks another direction. The anchors of a limb (`.end`, `.axis(t)`) follow it.

A brush is a dab (`at:`), a straight stroke (`from:`, `to:`) or a curved one (`spline[p1, p2, p3]`, 2 to 12 points). A stroke is laid on the surface, so a point of the part's box (`local`) is close enough, and it fades out at its two ends. `r` is how far the brush reaches and `by` how far the surface moves there: a quarter of `r` when left out, and at most 0.4 of `r`, 0.2 for `layer` (a deeper one widens the brush and says so); a line of a face wants a third. A brush works on one side: add `both_sides` to repeat it on the other. `crease` sinks and `pinch` raises on their own: their `by` is positive.

Brushes chain, each over the result of the one before. Prefer them to small shapes for what belongs to the surface, like a face:

```
head   = ellipsoid(at: (0, 2, 0), size[0.5, 0.6, 0.5])
cheeks = inflate(head, at: head.local(0.55, -0.25, 0.75), r: 0.22, by: 0.05, both_sides)
brow   = pinch(cheeks, from: head.local(-0.5, 0.35, 0.9), to: head.local(0.5, 0.35, 0.9), r: 0.1, by: 0.03)
face   = crease(brow, spline[head.local(-0.3, -0.4, 0.95), head.local(0, -0.5, 0.95), head.local(0.3, -0.4, 0.95)], r: 0.06, by: 0.02)
```

## Anchors

Place parts relative to other parts instead of computing coordinates:

```
part.top  .bottom  .left  .right  .front  .back    # farthest point of the part on that side
part.center
part.local(u, v, w)     # inside the part's box, each from -1 to 1: local(0, 1, 0) is the top
part.surface(u, v, w)   # on the surface, closest to local(u, v, w): eyes, a nose, spots
part.start  .end  .axis(t)     # sweep and capsule only: along the centre line, t from 0 to 1
```

Directions: `up`, `down`, `left`, `right`, `front`, `back`. Points and numbers do arithmetic: `neck.end + up * 0.35`, `head.local(0.4, 0.2, 0.9)`, `p.x`. A name can also hold a number or a point: `h = 1.2`, `tip = tail.end + back * 0.1`.

## Scene

- Sending a name again replaces that part; everything that uses it follows. Send only what changes.
- The model is the shape no other part uses. Keep exactly one.
- `remove(name)` deletes a part nothing uses.
- A part cannot use itself: give the result a new name.
- A direction (`up`, `left`, ...) cannot name a part.
- There is no rotation: an ellipsoid follows the axes; for a slanted limb use `capsule` or `sweep`.
- `#` starts a comment.
- `target display` on its own line: a model only to look at, so `inspect` asks nothing about printing.

## Example

```
torso  = sweep(spline[(0, 0, 0), (0, 1.2, 0.1), (0, 2, 0)], radius[0.6, 0.7, 0.45])
neck   = sweep(from: torso.top, dir: up, len: 0.4, radius[0.25, 0.2])
head   = ellipsoid(at: neck.end + up * 0.35, size[0.4, 0.5, 0.45])
body   = blend(torso, neck, k: 0.15) |> blend(head, k: 0.1)
eye_l  = sphere(at: head.surface(0.4, 0.2, 1), r: 0.08)
figure = carve(body, mirror_x(eye_l), k: 0.03) |> flat_base()
```
