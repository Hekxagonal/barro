---
name: barro
description: Model organic shapes for 3D printing with the Barro MCP tools (eval, view, inspect, history, export, reference, guide). Use when asked to model, sculpt or print a figure, creature, character, plant or any rounded object, from words or from pictures of it, and the Barro tools are available.
---

# Modelling with Barro

Barro turns a short script of named, smoothly joined parts into a closed mesh. You sculpt by describing structure, then looking. The language reference comes with the server: the shapes, the basic operations and the anchors in the description of `eval`, and each group of further operations (junctions, deformations, brushes, relief, coils, locks, copies, meshes) from `guide`, which the server's instructions list. Read the guide of a group before its first operation: it has the parameters and limits this text leaves out. This is how to use it well.

## Requirements

- The Barro MCP server must be connected (tools `eval`, `view`, `inspect`, `history`, `export`, `reference`, `guide`).
- Exported files are written on the computer where the server runs. An agent that has no access to that computer can still model and see the views, but cannot hand over the mesh: give the person the path that `export` returns.

## Style

Model a **cartoon** unless the person asks for something realistic: a big head, a short soft body, thick limbs, few features and all of them clear. It suits smooth joints, reads at print size and leaves nothing thin to break. Choose once and keep to it: a cartoon head on realistic legs looks like a mistake. Do not ask which style; say in the answer that the model is a cartoon and that a realistic one is possible.

- Exaggerate what names the subject (the ears of a rabbit, the beak of a duck) and leave out the rest. Ribs, knuckles and folds do not belong, and neither does what nobody asked for: a mushroom has no face unless the person wants one.
- Nothing thinner than a tenth of the body: legs, tails and arms are thick tubes with round ends.
- Every part sinks into its neighbour by a third or more and is joined with a soft `k`. A part that only touches looks stuck on.
- A limb that lies along the body (arms on a belly, a folded wing) is soft at its root only: `blend(body, mirror_x(arm), k: 0.07, at: arm.start, r: 0.2)`. With a plain `k` it melts into the body for its whole length.
- A part that flows out of its neighbour on one side and folds on the other takes a `k` for each place: a snout that slopes from the forehead and tucks under the chin, a hanging cheek or belly. `blend(head, snout, k[(snout.top, 0.2), (snout.bottom, 0.03)])`. Most junctions need one `k`; use this where the two sides should look different, and check that the wide side has not buried a small feature next to it, such as a nose.
- Two rounded parts that should read as two (segments of a caterpillar, a head resting on a body, a scoop on a cone) are joined with the curve turned into them: `blend(head, body, k: 0.2, inward)`. It leaves a narrow neck between them: sink the parts deeper into each other, and when the answer says they no longer touch, lower `k`, unless you meant to separate them.

## The loop

1. **Decide the pose and the size first.** Which way does it face (+Z is the front)? What sits on the bed (the lowest part, cut by `flat_base`)? Pick the total height in your own units (2 or 3 is comfortable) and derive everything from the tables below.
2. **Main masses only.** Three to six parts: torso, head, limbs as plain `sweep`s or `ellipsoid`s, joined by `blend`. No face, no fingers. `eval` it.
3. **Check the silhouette.** `view` with `mode: "silhouette"`. If the outline does not read as the subject from the front and the side, fix proportions now: a limb that is too short or too long by moving the points of its `sweep`, a mass that should stick out or hang with `grab` (see the recipes). Detail never rescues a bad silhouette.
4. **Junctions.** Look at the clay view. A neck or a shoulder that looks pinched needs a larger `k`; a shape that melted into its neighbour needs a smaller one, or a `blend` with `at:` and `r:` that is soft in one place. One that should flow above and fold below needs `k[...]`. A warning that the fillet is too wide means the parts have lost their shape: lower `k`. `mode: "curvature"` shows sharp junctions as blue lines.
5. **Detail, biggest first.** Ears, muzzle, hands, tail tip; then eyes, mouth, small bumps. Send only the parts that change. After each group, `view`.
   Do not skip this step: a figure with no face, paws or fingers is a draft. Two or three rounds of detail are normal.
6. **Sculpt what shapes cannot give.** A curled tail or a leaning neck is `bend`; a snout or a limb that narrows is `taper`; a snout that should stick out more, a cheek that sits too high or a belly that should hang is `grab`, which pulls what is near a point on the joined model, so no part has to be placed again. Cheeks, a belly or a muscle are `inflate` at an anchor; a brow or a spine is `pinch`; a plate of a shell, a belt, a cuff or a hem is `layer`, a band with a flat top (a negative `by` sinks a panel); a fold, an eyelid, a mouth or the line between two toes is `crease`: straight with `from:`/`to:`, curved with `spline[...]` through three or more points (see the recipes). Add `both_sides` to a brush that is on one side of a symmetric model. On a joined model a stroke runs over every part it meets: `within: body` keeps it to one of them, so a gill stops where the fin begins and a relief stays off the face. A junction that stayed hard or a line that came out too sharp is fixed where it was made: a wider `k` in that `blend`, a wider and shallower stroke. A tuft, a short horn or the tip of an ear that grows out of a mass is not pulled out of it: it is a short `sweep` that starts inside the mass and narrows to its tip, joined with a `k` about as wide as its base. A skin that has a texture is part of the subject, and one line gives it, last and on the joined model: the scales of a dragon, a fish, a snake or a lizard are `noise(..., pattern: scales, within: body)`, the plates of a shell or of a crocodile, the patches of a giraffe and cracked mud are `pattern: cells`, warts and studs are `pattern: bumps`, ribs and gills of a mushroom are `pattern: stripes`; rough skin, bark or stone is `noise` alone. Read `guide` "relief" first, keep it small, and keep it off the face with `within`. `view` after each one: a brush has a size (`r:`) and a strength (`by:`), and the first guess is rarely right.
7. **Review before you stop.** The four views show the whole figure, where a mouth is a few pixels: look closely at every small feature first, with `view` and `focus: "mouth"` (the name of the part that made it; for a brush, the views go to its strokes). A groove that breaks up, an eye that sticks out or a feature on one side only shows there. So does a hard line where a limb, a wing or a snout meets the body: give that `blend` a wider `k`. Then look at the last views as a critic and name the three things that most keep the model from looking like the subject: plain tubes where there should be joints, a face without a mouth, a part out of proportion. Fix what `eval` can fix and `view` again. Do this at least once, and again while a round still finds something that shows at print size. A defect you could list for the person is one to fix now, not to report.
8. **Make it printable.** Skip this step for a model the person will only look at or render: send `target display` in an `eval` and `inspect` asks nothing about printing. Otherwise end the model with `flat_base()`. Run `inspect` with the print height and fix every issue it lists (see below). Repeat until it says there is nothing to fix, or until what is left is a deliberate choice you will tell the person about. `inspect` only judges printing; whether the model is finished is for you to see in the views.
9. **Export** as `3mf` or `stl` at that height. The file has at most 100,000 triangles unless `triangles` says otherwise; detail is kept where the surface curves. A model that is several shapes not joined to each other (a kit printed in pieces, hair kept apart from the head) is written with `each_part: true`: each shape as an object of its own, in its place and at the scale of the whole model, so the pieces fit together again; `part` with `in_place: true` does it for one part. `cell_mm` gives the detail as the side of a cell in millimetres instead of `resolution`, the same for every piece whatever its size. If the answer warns that nobody has looked at the exported revision, `view` it: a late fix for printing can spoil the shape.

If a change made things worse, `history` with `action: "diff"` shows both versions side by side and `action: "revert"` goes back.

## Habits that avoid errors

- Place parts with anchors (`head.top`, `arm.end`, `body.local(0.5, 0.2, 0.9)`), not with coordinates worked out by hand. When the torso moves, everything follows.
- One side only, then `mirror_x`. Model the left arm, eye and ear at positive X and mirror them.
- There is no rotation. A slanted limb is a `capsule` or a `sweep` between two points; an `ellipsoid` and a `box` always follow the axes.
- What has flat faces is a `box`: a crate, a book, a gift, a plinth, a brick, the body of a robot or a car. `size` is its half-sizes, as for an `ellipsoid`, and `round` the radius of its edges: leave it out for a soft toy-like edge, give a small one (`round: 0.02`) for a crisp object, and `round: 0` only when a sharp edge is what is asked, since it prints and looks harder than the rest of the model.
- `up`, `down`, `left`, `right`, `front` and `back` are directions and cannot name a part. Name sides with a suffix: `leg_front`, `leg_hind`, `ear_l`, `fin_back`.
- A part cannot use itself. Give every result a new name (`body2 = blend(body, tail)` is wrong if you meant to keep `body`; write `torso`, then `body = blend(torso, tail)`).
- Keep exactly one final shape that nothing else uses. Join loose ends with `blend`.
- Embossed detail (spots, scales, a nose) is a small shape blended with a small `k`. Engraved detail with a shape of its own (an eye socket, a nostril) is a small shape carved out. A line on the surface, raised or sunk, is a brush: `pinch` or `crease` follows the surface between its points and fades out at its two ends, so it reads as a drawn line and not as a slot. A line of a face wants a narrow brush, `r` about a twentieth of the head, and `by` about a third of `r`.
- Deform a part before joining it, and say where from: `bend(tail, angle: 60, towards: up)` bends the tail alone, and what is placed at `tail.end` follows the bent tip. Bending the whole body moves everything in it.
- Brush the mirrored model, not one half: `mirror_x` joins a shape with its copy, and the copy fills what a `crease` or `flatten` removed. A brush on the middle line, or one with `both_sides` after `mirror_x`, is the way.
- Features need to survive the printer: at 60 mm tall, anything thinner than about 2% of the height will be under 1.2 mm.

## Recipes

Small scenes that run on their own, in the cartoon style. They show how parts are placed and joined: take the idea and change sizes, ears, muzzle and pose until it is your subject, not this one.

A sitting animal, here a bear cub. Body, then haunches and paws as one side under `mirror_x`, then the head, and the face last:

```
body   = sweep(spline[(0, 0.2, -0.06), (0, 0.36, -0.03), (0, 0.52, 0.02)], radius[0.24, 0.22, 0.16])
thigh  = ellipsoid(at: (0.16, 0.16, 0.01), size[0.11, 0.14, 0.16])
foot   = ellipsoid(at: thigh.local(0.2, -0.8, 1), size[0.07, 0.05, 0.11])
arm    = sweep(spline[(0.12, 0.43, 0.08), (0.14, 0.32, 0.19), (0.07, 0.28, 0.26)], radius[0.065, 0.055, 0.055])
tail   = sphere(at: (0, 0.17, -0.27), r: 0.07)
head   = ellipsoid(at: (0, 0.72, 0.05), size[0.25, 0.22, 0.22])
snout  = ellipsoid(at: head.local(0, -0.3, 0.85), size[0.13, 0.1, 0.1])
ear    = ellipsoid(at: head.local(0.72, 0.78, -0.1), size[0.1, 0.1, 0.06])
low    = blend(thigh, foot, k: 0.04)
masses = blend(body, mirror_x(low), k: 0.05) |> blend(mirror_x(arm), k: 0.05, at: arm.start, r: 0.14) |> blend(tail, k: 0.03) |> blend(head, k: 0.06)
inner  = ellipsoid(at: ear.front + up * 0.025 + right * 0.02 + front * 0.01, size[0.06, 0.06, 0.03])
cupped = carve(ear, inner, k: 0.02)
formed = blend(masses, snout, k: 0.06) |> blend(mirror_x(cupped), k: 0.03)
nose   = sphere(at: snout.surface(0, 0.6, 1), r: 0.035)
eye    = ellipsoid(at: head.surface(0.42, 0.2, 1), size[0.035, 0.052, 0.03])
smile  = crease(formed, spline[snout.surface(-0.7, -0.05, 1), snout.surface(0, -0.5, 1), snout.surface(0.7, -0.05, 1)], r: 0.022, by: 0.008)
cub    = blend(smile, nose, k: 0.006) |> blend(mirror_x(eye), k: 0.006) |> flat_base(y: 0)
```

What the face above relies on: eyes are tall domes, half of each inside the head, wide apart and at mid height or lower; no pupils, which turn into cones. What sits on a surface is placed with `surface(u, v, w)`, never with `local`: it is the place of the surface closest to that point of the box, on a joined shape too, so the centre of an eye, a nose or a spot lands exactly there and half of it shows. A fourth number moves it out (`head.surface(0.4, 0.2, 1, 0.01)`) or in, when negative. The hollow of an ear sits towards its outer tip, with a rim left all around: one that reaches the head opens a slit there. The mouth is a narrow `crease` along a `spline[...]` of three `surface` points, so it is a real curve that fades at its two ends. A cat or a rabbit has two small puffs under the nose instead of a snout: `mirror_x(ellipsoid(at: head.local(0.2, -0.38, 0.88), size[0.065, 0.05, 0.05]))`.

A standing animal, here a lamb without its details. Short thick legs, the head in front of the body and above it, with no neck to see:

```
body   = ellipsoid(at: (0, 0.4, -0.08), size[0.25, 0.23, 0.33])
head   = ellipsoid(at: (0, 0.68, 0.24), size[0.27, 0.25, 0.24])
leg_front = sweep(spline[(0.13, 0.34, 0.1), (0.135, 0.16, 0.11), (0.135, 0.05, 0.12)], radius[0.1, 0.085, 0.09])
leg_hind  = sweep(spline[(0.14, 0.36, -0.26), (0.145, 0.16, -0.27), (0.145, 0.05, -0.25)], radius[0.13, 0.095, 0.09])
tail   = sphere(at: body.local(0, 0.4, -1), r: 0.08)
ear    = sweep(spline[head.local(0.75, 0.35, -0.1), head.local(1.15, 0.2, -0.05), head.local(1.4, -0.1, 0)], radius[0.06, 0.07, 0.045])
lamb   = blend(body, head, k: 0.12) |> blend(mirror_x(leg_front), mirror_x(leg_hind), k: 0.06) |> blend(tail, k: 0.04) |> blend(mirror_x(ear), k: 0.03) |> flat_base(y: 0)
```

Fins, wings and leaves are flat ellipsoids, and `bend` gives them their sweep. A tail fin is two lobes that share a root, not a disc:

```
body   = ellipsoid(at: (0, 0.5, 0), size[0.3, 0.32, 0.6])
root   = sweep(spline[body.local(0, 0, -0.6), body.local(0, 0.1, -1), body.local(0, 0.15, -1.2)], radius[0.22, 0.13, 0.08])
lobe_u = bend(ellipsoid(at: root.end + up * 0.17 + back * 0.08, size[0.055, 0.25, 0.14]), angle: 50, towards: back)
lobe_d = ellipsoid(at: root.end + down * 0.12 + back * 0.1, size[0.055, 0.18, 0.13])
fin    = bend(ellipsoid(at: body.local(0, 1, 0), size[0.055, 0.2, 0.22]), angle: 45, towards: back)
tailed = blend(body, root, k: 0.12) |> blend(blend(lobe_u, lobe_d, k: 0.04), k: 0.06) |> blend(fin, k: 0.06)
```

A groove such as a gill is cut before the fins next to it are joined, one brush on each side, and keeps a gap to the eye in front and the fin behind: a groove that meets another part reads as damage.

The long ears of a rabbit are blades, not tubes: a flat ellipsoid, hollowed while it is still upright, then leaned with `bend`. A `sweep` is always round, so it cannot be thin from the side:

```
head   = ellipsoid(at: (0, 0.5, 0), size[0.27, 0.24, 0.24])
blade  = ellipsoid(at: head.local(0.42, 1.6, -0.25), size[0.085, 0.25, 0.055])
hollow = ellipsoid(at: blade.front + up * 0.04, size[0.045, 0.15, 0.025])
ear    = bend(carve(blade, hollow, k: 0.015), angle: 20, towards: right)
puff   = ellipsoid(at: head.local(0.2, -0.38, 0.86), size[0.075, 0.06, 0.06])
nose   = sphere(at: head.surface(0, -0.2, 1), r: 0.03)
eye    = ellipsoid(at: head.surface(0.45, 0.15, 1), size[0.04, 0.06, 0.03])
rabbit = blend(head, mirror_x(ear), k: 0.04) |> blend(mirror_x(puff), k: 0.03) |> blend(nose, k: 0.008) |> blend(mirror_x(eye), k: 0.006)
```

A shell with plates. Each plate is a `layer`, a raised patch with a flat top, not grooves drawn around it; `within: shell` stops a plate where the head or a leg begins. A belt, a cuff or the segments of a belly are the same brush along a stroke (`from:`, `to:` or `spline[...]`):

```
shell  = ellipsoid(at: (0, 0.45, 0), size[0.6, 0.4, 0.7])
head   = sphere(at: shell.local(0, -0.1, 1.2), r: 0.22)
turtle = blend(shell, head, k: 0.08)
crown  = layer(turtle, at: shell.top, r: 0.26, by: 0.035, within: shell)
plate  = layer(crown, at: shell.surface(0, 0.6, 0.75), r: 0.21, by: 0.03, within: shell)
sides  = layer(plate, at: shell.surface(0.75, 0.6, 0.25), r: 0.21, by: 0.03, both_sides, within: shell)
plated = layer(sides, at: shell.surface(0.65, 0.6, -0.55), r: 0.21, by: 0.03, both_sides, within: shell)
```

A skin covered by a pattern is one line on the joined model, where drawing each plate or scale would take dozens. `within` keeps it to the body, `along` is where the scales point, and `amp` stays small, a tenth of `scale` or so:

```
body   = ellipsoid(at: (0, 0.5, 0), size[0.4, 0.5, 0.35])
head   = sphere(at: body.local(0, 1.1, 0.5), r: 0.24)
dragon = blend(body, head, k: 0.1)
scaly  = noise(dragon, pattern: scales, scale: 0.09, amp: 0.009, along: down, within: body)
```

For a shell, `noise(turtle, pattern: cells, scale: 0.2, amp: 0.02, within: shell)` covers it with plates of uneven size; a few large plates placed by hand are the `layer` recipe above.

A mass that the views show to sit wrong is moved in place, without working out new coordinates: `grab` pulls a region of the joined model, as a thumb would in clay:

```
body   = ellipsoid(at: (0, 0.5, 0), size[0.4, 0.42, 0.6])
neck   = sweep(from: body.local(0, 0.5, 0.7), dir: up, len: 0.6, radius[0.17, 0.13])
head   = sphere(at: neck.end + up * 0.12, r: 0.28)
joined = blend(body, neck, head, k: 0.1)
snout  = grab(joined, at: head.front, r: 0.24, by: front * 0.09)
figure = grab(snout, at: body.bottom + front * 0.3, r: 0.4, by: down * 0.12)
```

A mushroom. The stem widens into a foot, the cap is hollowed from below with `carve`, and the spots are balls set a third of their radius into the cap with the fourth number of `surface`, of two or three sizes, all around. Join the stem with a plain `blend`: `inward` cuts a groove where the stem should flow into the cap:

```
stem   = sweep(from: (0, 0, 0), dir: up, len: 0.62, radius[0.22, 0.14, 0.12, 0.15])
cap    = ellipsoid(at: stem.end + up * 0.12, size[0.52, 0.34, 0.52])
under  = ellipsoid(at: cap.bottom + up * 0.02, size[0.46, 0.2, 0.46])
top    = carve(cap, under, k: 0.1)
body   = blend(stem, top, k: 0.07)
spot1  = sphere(at: cap.surface(0.25, 0.6, 0.75, -0.03), r: 0.09)
spot2  = sphere(at: cap.surface(-0.6, 0.5, 0.3, -0.02), r: 0.065)
spot3  = sphere(at: cap.surface(0.75, 0.45, -0.2, -0.025), r: 0.075)
spot4  = sphere(at: cap.surface(-0.2, 0.7, -0.7, -0.03), r: 0.09)
spot5  = sphere(at: cap.surface(-0.1, 1, 0.1, -0.02), r: 0.06)
mushroom = blend(body, spot1, spot2, spot3, spot4, spot5, k: 0.02) |> flat_base(y: 0)
```

An open hand, the palm facing +Z. The palm and the wrist are flat ellipsoids: a round tube as wide as the palm is a ball from the side. The fingers fan out with air between them and lean forward at the tips; the thumb starts low on the side and is joined wide above, where the web is, and tight below. Folds are wide, shallow creases, `by` about a fifth of `r`:

```
palm   = ellipsoid(at: (0, 0.62, 0), size[0.32, 0.3, 0.13])
wrist  = ellipsoid(at: (0, 0.2, 0), size[0.2, 0.32, 0.12])
index  = sweep(spline[palm.local(-0.62, 0.6, 0), palm.local(-0.8, 1.5, 0.1), palm.local(-0.92, 2.2, 0.4)], radius[0.1, 0.095, 0.08])
middle = sweep(spline[palm.local(-0.1, 0.7, 0), palm.local(-0.12, 1.7, 0.1), palm.local(-0.12, 2.5, 0.4)], radius[0.105, 0.1, 0.085])
ring   = sweep(spline[palm.local(0.42, 0.65, 0), palm.local(0.55, 1.55, 0.1), palm.local(0.65, 2.25, 0.4)], radius[0.1, 0.095, 0.08])
little = sweep(spline[palm.local(0.82, 0.35, 0), palm.local(1.1, 1.1, 0.1), palm.local(1.3, 1.7, 0.4)], radius[0.09, 0.085, 0.07])
thumb  = sweep(spline[palm.local(-0.7, -0.4, 0.2), palm.local(-1.35, 0, 0.6), palm.local(-1.7, 0.6, 0.9)], radius[0.125, 0.11, 0.09])
base   = blend(palm, wrist, k: 0.1) |> blend(index, middle, ring, little, k: 0.035)
whole  = blend(base, thumb, k[(thumb.start + up * 0.12, 0.2), (thumb.start + down * 0.12, 0.08)])
pad    = inflate(whole, at: palm.surface(-0.45, -0.35, 1), r: 0.2, by: 0.03)
line   = crease(pad, spline[palm.surface(-0.7, 0.3, 1), palm.surface(-0.1, 0.12, 1), palm.surface(0.75, 0.25, 1)], r: 0.045, by: 0.008)
hand   = flat_base(line, y: 0)
```

Hair with a fringe. A cap of hair, a little larger than the head and cut away over the face, is the body of the hair, so no scalp shows between the locks. Every lock starts at the crown and lies on the cap: the back and the sides are one line with its `copies`, with the gap of the fan over the face, and the fringe is a second, shorter line with its own copies in that gap. Hair that all leaves one point needs no seam. Do not draw a lock down one side and mirror it: each lock then meets its mirror head-on at the middle of the head, and a row of them is a stack of arches over the forehead. Hair with a parting is the other way to have no seam: one line `along` the parting with `both_sides`, whose copies leave it to one side and the other in turn, and a fringe `along` the hairline, written at its middle (`sides = lock(spline[scalp.top, (0.5, 0.78, 0), (0.82, 0.1, -0.05), (0.8, -0.8, -0.1)], strands: 3, width[0.2, 0.24, 0.05], on: cap, copies: 14, along[scalp.local(0, 0.93, 0.5), scalp.top, scalp.local(0, 0.8, -0.65), scalp.local(0, 0.3, -1)], both_sides, vary: 0.3)` and `fringe = lock(spline[(0, 0.86, 0.45), (0, 0.62, 0.78), (0, 0.4, 0.86)], strands: 3, width[0.14, 0.16, 0.05], on: cap, copies: 7, along[(-0.45, 0.72, 0.35), (0, 0.86, 0.5), (0.45, 0.72, 0.35)], vary: 0.3)` in place of `mane` and `fringe` below)

```
head   = ellipsoid(at: (0, 0, 0), size[0.7, 0.9, 0.8])
scalp  = ellipsoid(at: (0, 0.12, -0.08), size[0.74, 0.86, 0.82])
window = ellipsoid(at: (0, -0.25, 0.55), size[0.62, 0.8, 0.6])
cap    = carve(scalp, window, k: 0.05)
mane   = lock(spline[head.top, (0, 0.6, -0.75), (0, -0.2, -0.9), (0, -0.9, -0.8)], strands: 3, width[0.2, 0.24, 0.05], turns: 2.5, amplitude[0, 0.05], flat, towards: right, on: cap, copies: 11, around: head.center, spread: 250, vary: 0.3)
fringe = lock(spline[head.top, (0, 0.75, 0.6), (0, 0.4, 0.84)], strands: 3, width[0.16, 0.26, 0.08], towards: right, on: cap, copies: 5, around: head.center, spread: 100, vary: 0.3)
eye    = sphere(at: head.local(0.35, 0, 0.95), r: 0.07)
girl   = blend(head, cap, k: 0.03) |> blend(mane, fringe, k: 0.02) |> blend(mirror_x(eye), k: 0.01)
```

## Fixing what `inspect` lists

| It says | Do |
| --- | --- |
| separate pieces | move the named part until it overlaps its neighbour, and `blend` them |
| a note of stretches thinner than a cell, or an export "in N separate pieces" | nothing is out of place: a part there is thinner than the grid. Thicken it for a print, or export with a smaller cell |
| nothing flat touches the bed / only a sliver | end with `flat_base()`, or cut higher with `flat_base(y: ...)`; give a round belly a foot or a base disc |
| may tip over | widen what touches the bed, lower the heavy parts, or lean the pose back over the feet |
| stands on the bed by a small patch of its own / small patches each carry a part | a part that reaches the bed alone and goes far before it joins the rest (a staff, a tail lying low, toes, a paw under a long leg, the end of a tentacle): cut the base a little higher so its patch widens or joins the next one, thicken its end, or stand everything on a base disc; a brim is the choice of the person who prints |
| walls as thin as … | thicken the named part (fins, ears, tails, fingers) or print taller |
| would start printing in mid-air | connect the named part downwards (an arm resting on the hip, a chin on the chest), tilt it upwards from where it attaches, or tell the person it needs supports |
| overhang over a quarter of the surface | prefer shapes that widen upwards slowly; a pose lying on its back or belly often prints better |

Printing with supports is a valid choice for a figure with spread arms. Say so instead of deforming the model.

`inspect` also gives `notes`: they are not defects. `prints with supports under ...` names the parts whose underside is nearly flat (a hat brim, a chin, a raised arm); `overhang.supports` has the area and the height of each. Pass it on to the person when you hand over the file. Change the model for it only when it costs nothing in shape: a brim that slopes down more, an arm that rests on the body.

## Proportions

Fractions of the total height `H` to the top of the head, ears not counted. Starting points for a cartoon: change them to suit the subject, on purpose.

### Character (about 2.5 heads)

| Part | Size | Where |
| --- | --- | --- |
| head | 0.42 tall, 0.46 wide, 0.40 deep | centre at 0.79 |
| torso | a pear: radius 0.15 at the hips to 0.11 at the shoulders | from 0.28 to 0.56 |
| arm | 0.27 long, radius 0.05 to 0.04 | from the shoulder at 0.52, out to the side |
| hand | a ball of radius 0.06 with a thumb; three thick fingers if it is open | |
| leg | 0.22 long, radius 0.075 to 0.06 | 0.09 either side |
| foot | 0.24 long, 0.15 wide, 0.11 tall | pointing to +Z |
| eyes | 0.07 wide, 0.10 tall | 0.08 either side, at mid height of the head |

### Animal on four legs, standing

| Part | Size | Where |
| --- | --- | --- |
| body | 0.66 long, 0.46 tall, 0.50 wide | centre at 0.40 |
| head | 0.54 wide, 0.50 tall, 0.48 deep | centre at 0.68, in front of the body |
| legs | radius 0.09, a third of `H` visible at most | 0.13 either side |
| paws | 0.19 wide, 0.20 long, 0.11 tall | ahead of the leg |
| muzzle | 0.26 wide, 0.19 tall; flatter for a cat, longer for a fox | lower half of the face |
| tail | radius 0.06 to 0.045, never thinner | from the top of the rump |

Sitting: the body is an upright pear 0.48 wide, straight front legs 0.085 either side, haunches as two ellipsoids low at the sides, feet ahead of them, the tail lying on the bed against the body.

Ears name the animal: cones for a cat or a fox (a `sweep` whose radius goes from 0.11 to 0.02), hanging lobes for a dog, long blades for a rabbit (the recipe above), discs for a mouse or a bear. A `sweep` narrows all the way to its end, so a small last radius makes the point of a tail, a horn or a claw. A tail that curls, a spring or a spiral horn is a `sweep` with `turns` and `amplitude` (the guide of "coils"), and a wavy lock or ribbon is the same with `flat`, not points of a helix or a wave worked out by hand. Strands of hair side by side are one `lock` (the guide of "locks"), not one `sweep` for each strand, and `on: head` keeps a lock or a sweep out of the head, so its points need only be near the surface. A ribbon, a strap, a leaf or a flat lock of cartoon hair is a `sweep` with `width` (the same guide): a band, flat and smooth, where a squashed `ellipsoid` cannot follow a curve. Many of one thing around a centre (locks all over a head, a mane, tentacles, petals) are one line with `copies`, `around` and `vary` (the guide of "copies"), not a line written out for each; for a print, keep its tube as thick as any tail and the coil close to the body.

### Other subjects

- **Fish:** body 1 long, 0.8 tall, 0.7 wide; tail fin two thirds of the height of the body; a fin on the back, one on each side. Cut the belly flat so that it stands.
- **Bird:** a round body with the head almost as wide on top, a short thick beak, wings pressed to the sides, feet as two flat ovals or none.
- **Tree, mushroom, plant:** a thick stem that widens into a foot; the crown or cap wide and round, its underside hollowed or flat. The mushroom recipe shows it.
- **Hand:** a round palm, 0.4 of the length; a thumb and three or four fat fingers with round ends, a third of the palm wide, spread so that there is air between them, joined with a small `k`. The hand recipe shows it.

## Realistic, only when asked

### Human, standing (realistic, about 7.5 heads)

| Part | Size | Where |
| --- | --- | --- |
| head | 0.13 tall, 0.09 wide, 0.11 deep | top at 1.0 |
| neck | 0.04 long, radius 0.03 | chin at 0.87 |
| shoulders | 0.26 wide in total | at 0.82 |
| torso (shoulders to crotch) | 0.30 long; chest 0.10 deep, waist 0.17 wide | waist at 0.62, crotch at 0.50 |
| hips | 0.19 wide | at 0.53 |
| upper arm / forearm | 0.17 / 0.15 long; radius 0.03 to 0.02 | elbow at 0.63, wrist at 0.48 |
| hand | 0.10 long | fingertips at 0.38 |
| thigh / shin | 0.24 / 0.22 long; radius 0.05 to 0.03 | knee at 0.27, ankle at 0.04 |
| foot | 0.15 long, 0.06 wide | pointing to +Z |

A finger is not a tube. Knuckles on the back, folds on the palm side, a nail at the tip (the palm faces +Z):

```
finger   = sweep(spline[(0, 0, 0), (0, 0.5, 0.02), (0, 0.95, 0.1)], radius[0.1, 0.095, 0.08])
knuckle1 = inflate(finger, at: finger.axis(0.36) + back * 0.1, r: 0.14, by: 0.02)
knuckle2 = inflate(knuckle1, at: finger.axis(0.7) + back * 0.1, r: 0.12, by: 0.015)
fold1    = crease(knuckle2, from: finger.axis(0.36) + left * 0.07 + front * 0.1, to: finger.axis(0.36) + right * 0.07 + front * 0.1, r: 0.05, by: 0.01)
fold2    = crease(fold1, from: finger.axis(0.7) + left * 0.06 + front * 0.1, to: finger.axis(0.7) + right * 0.06 + front * 0.1, r: 0.05, by: 0.01)
nail     = ellipsoid(at: finger.axis(0.95) + back * 0.07, size[0.05, 0.075, 0.025])
finished = blend(fold2, nail, k: 0.008)
```

The hind leg of a dog or a cat bends twice: knee forward, hock back. The line between two toes is a `crease`, made before `mirror_x` while the paw is all on one side:

```
body   = ellipsoid(at: (0, 0.85, 0), size[0.17, 0.2, 0.55])
leg    = sweep(spline[(0.14, 0.8, -0.36), (0.14, 0.5, -0.26), (0.14, 0.26, -0.46), (0.14, 0.04, -0.4)], radius[0.13, 0.09, 0.045, 0.045])
paw    = ellipsoid(at: leg.end + front * 0.05, size[0.06, 0.045, 0.085])
hind   = blend(leg, paw, k: 0.03)
toe1   = crease(hind, from: paw.local(-0.33, 0.7, 0.6), to: paw.local(-0.33, -0.3, 1), r: 0.022, by: 0.008)
toe2   = crease(toe1, from: paw.local(0.33, 0.7, 0.6), to: paw.local(0.33, -0.3, 1), r: 0.022, by: 0.008)
animal = blend(body, mirror_x(toe2), k: 0.08)
```

## From a picture

When the person has pictures of what they want, `reference` reads them and `view` with `mode: "match"` lays the outline of the model over them. It works for **3D renders of one object seen straight from the front, a side and the back, on a plain background**: a turnaround sheet. It compares outlines only.

0. **Is the subject an organic shape?** A table, a chair, a shelf, a machine part: flat faces, straight edges and exact sizes are not what Barro models, with or without a picture. Say in one line that Barro would give a soft, rounded version of it and that [Sculta](https://github.com/wrong-nebula/sculta) is the engine for that kind of shape; promise nothing about pictures there. Go on only if the person wants the soft version. A subject that is partly both is judged by what dominates; when in doubt, ask.
1. **Look.** The picture has to be a file on the machine of the server: when it was only pasted into the chat, ask the person to save it and give the path. `reference(file: "sheet.png")` shows it with a number on each figure found and the check to make: renders, not drawings or photographs; the same object in the same pose in every figure; each one straight from the front, the left, the right or the back. Count the figures: when two views came out as one figure, or a prop as a figure of its own, the fix is another picture.
2. **When the check fails, or there are fewer than three views,** do not set it. Tell the person what is wrong and offer the request below, to take to an image model with their own picture; model by eye meanwhile if they want.
3. **Set.** `reference(file: "sheet.png", checked: true, views: ["front", "right", "back"])`, one word for each figure from left to right, `"skip"` for one from another angle. In `"right"` the figure faces the left edge of the picture; in `"left"` it faces the right edge.
4. **Say to yourself what the subject is, and what the outline cannot tell:** everything inside it. Eyes, a mouth, a belt, the line between an arm and the body it lies on.
5. **First masses from the numbers.** The answer of the set gives the width (from the front) and the depth (from the side) at each tenth of the height, as shares of the height, and says where the figure is in two pieces (ears, legs, an arm away from the body). Pick the total height, multiply, and build the masses with those sizes instead of the look of the picture.
6. **`view` with `mode: "match"`** after the masses and after each round. Grey is agreement, red is clay missing, blue is clay in excess; the text lists the bands that differ most, with heights and sizes in your units and the part to look at. Fix the largest first. A model very far from the reference may be laid at the wrong place: trust the numbers of step 5 until the masses are there.
7. **Know when to stop chasing the outline.** A line is only listed when a band is off by more than 0.04 of the height, so "the outlines agree at every height" is the end of it. The views of a generated sheet do not agree perfectly with each other either: when the set says that two views of the picture do not agree well, differences of that size are not errors of the model. Do not spend rounds on the last hundredths of the overlap: on a model against its own sheet it is 0.99, and on a different figure of the same kind about 0.6 to 0.7. Then do the inside by eye, as always, with `focus` and the other modes: a matching outline with a wrong face is a wrong model.

The side whose parts differ (a staff in one hand, a bag on one hip) cannot use `mirror_x` for those parts, and `match` will show them on the wrong side if they are mirrored: check the front and the back tiles.

### The request for an image model

Write the request for the case at hand; do not hand this one over as it is. **Find out first what the model is for,** from the conversation or by asking. The example is for a character meant for a game, or to be posed later, with the person's picture attached:

```text
Use the attached image as the character reference. Create a 3D character turnaround sheet of this same character, as a clean 3D render.

LAYOUT
- One single image, landscape 3:2, with exactly three full-body views of the character in one horizontal row, in this order from left to right:
  1. FRONT view, facing the camera.
  2. RIGHT SIDE view, a strict profile with the character facing the LEFT edge of the image.
  3. BACK view, facing away from the camera.
- All three views are the exact same character, same proportions, same pose, same size.
- All three stand on the same invisible baseline: feet at the same level, tops of the heads at the same level.
- Wide empty space between the views. The figures must not touch or overlap each other, and nothing may touch the edges of the image. Leave a clear margin all around.

CAMERA
- Orthographic camera, no perspective, no foreshortening.
- Camera exactly level with the middle of the character. Not from above, not from below.
- Each view is turned by exactly 90 degrees from the previous one. No three-quarter views.

POSE
- Neutral standing pose, upright, symmetrical, weight on both feet.
- A-pose: arms straight, held about 40 degrees away from the body, with a clear gap between each arm and the torso. Hands open, clear of the hips. Legs straight and slightly apart, with a clear gap between them.
- Head straight, looking forward. No tilt, no lean, no action, no expression pose.
- Nothing held in the hands.

STYLE
- Stylised cartoon 3D model, as if sculpted in smooth matte clay: big simple rounded shapes, thick limbs, few clear features.
- One single uniform mid-grey clay colour for the whole character. No textures, no patterns, no colours from the reference.
- Simplify hair, fur, clothes and accessories into solid chunky shapes that are part of the body. No loose strands, no thin or floating pieces, no separate props.
- Keep what makes the character recognisable: overall proportions, head shape, ears, tail, main features of the face.

BACKGROUND AND LIGHT
- Pure flat white background (#FFFFFF), the same everywhere.
- No floor, no ground line, no horizon, no cast shadows, no contact shadows, no reflections, no gradient, no vignette.
- Soft even studio light, just enough shading to read the 3D form.

DO NOT INCLUDE
- No text, labels, letters, numbers, arrows, grid, frame, border, watermark or logo.
- No extra views, no close-ups, no head studies, no colour swatches, no other objects or characters.
```

**Keep in every request,** because the engine needs it to cut the sheet apart and compare:

- a 3D render of one object, the same in every view, in the same pose;
- views only from the front, a side and the back, each turned by exactly 90 degrees, the side view named by where it faces;
- an orthographic, level camera;
- one row, wide space between the views and a margin all around: figures that touch are cut out as one, and one that reaches the border is refused;
- the same baseline and the same height;
- one mid-tone colour on pure white: a white or very light part is read as background;
- no floor, no shadows, no text.

**Adapt:**

- **The pose.** A piece to print keeps the pose of the person's picture: replace the POSE block by "exactly the pose of the reference", add "a small visible gap wherever a limb comes close to the body" when the pose allows it, and "thick enough to print, nothing thinner than a finger of the character, standing firmly on its own feet or on a flat base". A model for a game, or one to be posed later, gets the A-pose of the example. A kept pose is harder: limbs across the body are not in the outline, and a pose that is not symmetrical loses `mirror_x`. Say so.
- **The number of views.** Three, or four with the left side when the two sides of the subject differ.
- **The style,** when the person asked for a realistic figure, and how much is simplified: keep a hat or a prop as a solid, thick piece when it is what the person cares about.
- **What to keep recognisable:** name the features of this subject in the last line of STYLE.
- **The shape of the image:** wider than 3:2 for four views or for a long animal, whose side view must not be shrunk to fit.
- **With no picture to attach,** the first line describes the subject in words instead.

For an **organic object** (a jacket, a shoe, a plush toy, a fruit) the request changes more: "three orthographic views of this object", "top" and "bottom" for head and feet, and the FRONT view named by what it shows ("the side with the zip"), since an object may have no front; tell the person which side you took. POSE becomes ARRANGEMENT. When the picture shows the object folded, closed, rolled or packed, **suggest once that it be asked for opened,** and say why: the model comes out in the arrangement of the sheet, and the outline of the opened object shows its parts. A jacket "as if worn by an invisible body standing upright, sleeves held about 40 degrees away from the sides, not folded, no hanger, no mannequin". The person decides; write "exactly as arranged in the reference" if they want it folded. Ask for cloth, shells and anything thin or hollow as "a solid, thick form, with no view into the inside", and tell the person that the model will be solid.

**When the sheet comes back wrong:** image models often add labels and a shadow all the same. The follow-up to send is *remove all text and all shadows, keep everything else identical*. Suggest making two or three sheets and keeping the one whose views agree most.

## On a model made elsewhere

When the person has a model already (a body to dress, a scan, a part something must fit) and wants a piece made on it, read it with `mesh` instead of modelling it again; the guide of "meshes" has the parameters. The file has to be on the machine where the server runs: ask for its path.

1. Read it alone first, `body = mesh("C:/models/body.stl", height: 1.7)`, and `view` it. What `eval` answers says its size, the scale and which way was taken as up. Lying down or showing its back, fix it with `up` and `turn` before anything else: every part after that hangs on it.
2. It has no parts: there is no `body.head`. Point at places with `body.local(u, v, w)` and `body.surface(u, v, w)`, and check where they landed with a `view`. Lay bands, straps and locks on it with `on: body`.
3. A piece that must fit (a shirt, a helmet, a ring, a tooth against its neighbours) is the mesh moved out and cut: `carve(keep(offset(body, by: thickness + gap), inside: zone), offset(body, by: gap), k: 0)`, where `zone` is a simple shape around the place of the piece. A piece modelled freely and only cut, `carve(piece, offset(body, by: gap), k: 0)`, fits the same way.
4. When the person knows the real size of what the file shows, give it: `mesh("body.glb", height: 1.7, mm: 1700)` is a body of 1.7 m. `inspect` and `export` then need no `height_mm` and the piece comes out at the size of the body: a `height_mm` of the piece alone would scale the body with it (a shirt asked for at 300 mm makes the body 1.35 m). Without `mm`, `height_mm` is the height of the model, not of the mesh.
5. `inspect` says how deep the model goes into the mesh, or the smallest gap, in millimetres when it has `mm` or a `height_mm`. Take the gap from the scale it reports: 0.2 to 0.4 mm for a printed part that slides on. The numbers are no finer than the `precision` it gives; when that is coarser than the gap wanted, read the mesh with a higher `detail`, or read only the piece of it that matters, as in the next step.
6. A small piece of a large mesh (a hand, an ear, a tooth of a jaw) is read again on its own: a whole body has cells of 7 to 13 mm, and a glove made on it is a mitten. Keep the whole mesh to point at, put a simple shape around the piece and read the same file with `only`: `zone = sphere(at: body.local(0.95, 0.02, 0), r: 0.12)`, then `hand = mesh("body.glb", height: 1.7, only: zone, detail: 256)`, with the same `height`, `mm`, `up`, `turn` and `at` as the whole. Build on `hand` and cut with the same `zone`: `carve(keep(offset(hand, by: 0.004), inside: zone), offset(hand, by: 0.001), k: 0)`. Past the box `hand` ends in a flat stump: nothing is built or measured there, and anchors come from `body`, not from `hand`.
7. To change the model itself instead of making a piece for it, work on the mesh: `figure = inflate(body, at: body.local(0, 0.3, 1), r: 0.15, by: 0.05)`, a `blend` of it with new parts, `carve(body, ...)`, a deformation. It is then clay, a part of the model like any other, and is exported. Tell the person what that costs: the file that comes out is a new mesh of the surface as it is kept here, without what is thinner than a cell (fingers and thin edges of a whole body at the default `detail`) and without the UVs, materials, rig or triangles of the original. For a small change on a detailed model, a piece made here and joined to the original in the program that made it keeps all of that. A piece made on the sculpted figure (`offset(figure, ...)`) does not show the figure: join them at the end, `blend(figure, shirt, k: 0)`, as the warning of `eval` says.
8. Hair, fur or a mane for a head that was read goes on a stand-in, not on the mesh: a line with `on: body` follows the ears and the eye sockets and comes out lumpy. Fit an `ellipsoid` to the head in the views, a little larger than it, lay the locks on it (`on: skull`, `copies`, `around: skull.center`, or `along[...]` a parting with points of the stand-in), join them to that same shape as the cap, open the face with a `carve`, and cut the whole by the mesh moved in a little: `carve(hair, offset(body, by: -0.004), k: 0)`, so the hair and the head fuse in a print. The guide of "meshes" has the lines. Check the fit from the front, the side and the top before the locks: a stand-in that is too small lets the ears through.
9. Left alone, the mesh is grey in the views and is not in the file `export` writes: the model is the piece. `view` with `mesh: false` shows the piece alone, which is how its inside is checked. `export` with `with_mesh: true` writes both, the mesh as it is kept here, without what is thinner than a cell.

## Asking the person to choose

Only when the server has the `grade` tool (it runs with its viewer). To let the person compare variants, or to have a set of models graded, save each one as a `.barro` scene and call `grade` with `models` (a name and the `file` of each, or its `script`; give versions of the same thing the same `group` and they share a row) and `grades` (the name of each grade and what it means, such as shape and finish). A model built on a mesh is drawn on it, in grey; a `mesh("...")` in a `file` is read from the folder of that file, and in a `script` from the output folder. Give the person the address it returns, then call `grade` without `models`: it waits for the answer. Grades go from 1 to 5; one the person skipped comes back as not graded. Read the notes before the numbers: they say what to change.
