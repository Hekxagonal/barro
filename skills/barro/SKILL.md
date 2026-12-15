---
name: barro
description: Model organic shapes for 3D printing with the Barro MCP tools (eval, view, inspect, history, export). Use when asked to model, sculpt or print a figure, creature, character, plant or any rounded object, and the Barro tools are available.
---

# Modelling with Barro

Barro turns a short script of named, smoothly joined parts into a closed mesh. You sculpt by describing structure, then looking. The language reference comes with the server: in the description of `eval`, and the part on sculpting in the server's instructions. This is how to use it well.

## Requirements

- The Barro MCP server must be connected (tools `eval`, `view`, `inspect`, `history`, `export`).
- Exported files are written on the computer where the server runs. An agent that has no access to that computer can still model and see the views, but cannot hand over the mesh: give the person the path that `export` returns.

## The loop

1. **Decide the pose and the size first.** Which way does it face (+Z is the front)? What sits on the bed (the lowest part, cut by `flat_base`)? Pick the total height in your own units (2 or 3 is comfortable) and derive everything from the tables below.
2. **Main masses only.** Three to six parts: torso, head, limbs as plain `sweep`s or `ellipsoid`s, joined by `blend`. No face, no fingers. `eval` it.
3. **Check the silhouette.** `view` with `mode: "silhouette"`. If the outline does not read as the subject from the front and the side, fix proportions now. Detail never rescues a bad silhouette.
4. **Junctions.** Look at the clay view. A neck or a shoulder that looks pinched needs a larger `k`; a shape that melted into its neighbour needs a smaller one. `mode: "curvature"` shows sharp junctions as blue lines.
5. **Detail, biggest first.** Ears, muzzle, hands, tail tip; then eyes, mouth, small bumps. Send only the parts that change. After each group, `view`.
   Do not skip this step: a figure with no face, paws or fingers is a draft. Two or three rounds of detail are normal.
6. **Sculpt what shapes cannot give.** A curled tail or a leaning neck is `bend`; a snout or a limb that narrows is `taper`. Cheeks, a belly or a muscle are `inflate` at an anchor; a brow or a spine is `pinch` along `from:`/`to:`; a mouth, an eyelid or the line between two toes is `crease`. `noise` for skin, bark or stone comes last, small, and only where the subject calls for it. `view` after each one: a brush has a size (`r:`) and a strength (`by:`), and the first guess is rarely right.
7. **Review before you stop.** Look at the last views as a critic and name the three things that most keep the model from looking like the subject: plain tubes where there should be joints, a face without a mouth, a part out of proportion. Fix what `eval` can fix and `view` again. Do this at least once, and again while a round still finds something that shows at print size. A defect you could list for the person is one to fix now, not to report.
8. **Make it printable.** End the model with `flat_base()`. Run `inspect` with the print height and fix every issue it lists (see below). Repeat until it says there is nothing to fix, or until what is left is a deliberate choice you will tell the person about. `inspect` only judges printing; whether the model is finished is for you to see in the views.
9. **Export** as `3mf` or `stl` at that height. The file has at most 100,000 triangles unless `triangles` says otherwise; detail is kept where the surface curves. If the answer warns that nobody has looked at the exported revision, `view` it: a late fix for printing can spoil the shape.

If a change made things worse, `history` with `action: "diff"` shows both versions side by side and `action: "revert"` goes back.

## Habits that avoid errors

- Place parts with anchors (`head.top`, `arm.end`, `body.local(0.5, 0.2, 0.9)`), not with coordinates worked out by hand. When the torso moves, everything follows.
- One side only, then `mirror_x`. Model the left arm, eye and ear at positive X and mirror them.
- There is no rotation. A slanted limb is a `capsule` or a `sweep` between two points; an `ellipsoid` always follows the axes.
- `up`, `down`, `left`, `right`, `front` and `back` are directions and cannot name a part. Name sides with a suffix: `leg_front`, `leg_hind`, `ear_l`, `fin_back`.
- A part cannot use itself. Give every result a new name (`body2 = blend(body, tail)` is wrong if you meant to keep `body`; write `torso`, then `body = blend(torso, tail)`).
- Keep exactly one final shape that nothing else uses. Join loose ends with `blend`.
- Embossed detail (spots, scales, a nose) is a small shape blended with a small `k`. Engraved detail with a shape of its own (an eye socket, a nostril) is a small shape carved out. A line on the surface, raised or sunk, is a brush: `pinch` or `crease` with `from:` and `to:` follows the surface between the two points.
- Deform a part before joining it, and say where from: `bend(tail, angle: 60, towards: up)` bends the tail alone, and what is placed at `tail.end` follows the bent tip. Bending the whole body moves everything in it.
- Brush the mirrored model, not one half: `mirror_x` joins a shape with its copy, and the copy fills what a `crease` or `flatten` removed. A brush on the middle line, or two brushes after `mirror_x`, is the way.
- Features need to survive the printer: at 60 mm tall, anything thinner than about 2% of the height will be under 1.2 mm.

## Recipes for detail

What models most often lack when they stop too early. Each recipe is a small scene that runs on its own: copy the idea, rename the parts and keep the sizes in proportion to the part they sit on.

A finger is not a tube. Knuckles on the back, folds on the palm side, a nail at the tip (the palm faces +Z):

```
finger   = sweep(spline[(0, 0, 0), (0, 0.5, 0.02), (0, 0.95, 0.1)], radius[0.1, 0.095, 0.08])
knuckle1 = inflate(finger, at: finger.axis(0.36) + back * 0.1, r: 0.14, by: 0.02)
knuckle2 = inflate(knuckle1, at: finger.axis(0.7) + back * 0.1, r: 0.12, by: 0.015)
fold1    = crease(knuckle2, from: finger.axis(0.36) + left * 0.07 + front * 0.1, to: finger.axis(0.36) + right * 0.07 + front * 0.1, r: 0.04, by: 0.015)
fold2    = crease(fold1, from: finger.axis(0.7) + left * 0.06 + front * 0.1, to: finger.axis(0.7) + right * 0.06 + front * 0.1, r: 0.04, by: 0.015)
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

A muzzle with a nose, cheeks, a lip line and a mouth, and eyes that sit in sockets. A stroke may start in the groove of another one:

```
skull  = ellipsoid(at: (0, 2, 0), size[0.5, 0.5, 0.48])
snout  = ellipsoid(at: skull.local(0, -0.3, 0.9), size[0.22, 0.17, 0.2])
head   = blend(skull, snout, k: 0.12)
nose   = ellipsoid(at: snout.local(0, 0.55, 0.85), size[0.08, 0.055, 0.05])
muzzle = blend(head, nose, k: 0.015)
cheek1 = inflate(muzzle, at: skull.local(0.6, -0.3, 0.7), r: 0.2, by: 0.04)
cheek2 = inflate(cheek1, at: skull.local(-0.6, -0.3, 0.7), r: 0.2, by: 0.04)
lip    = crease(cheek2, from: snout.local(0, 0.3, 1), to: snout.local(0, -0.35, 1), r: 0.05, by: 0.018)
mouth1 = crease(lip, from: snout.local(0, -0.35, 1), to: snout.local(0.75, -0.2, 0.6), r: 0.05, by: 0.018)
mouth2 = crease(mouth1, from: snout.local(0, -0.35, 1), to: snout.local(-0.75, -0.2, 0.6), r: 0.05, by: 0.018)
socket = sphere(at: skull.local(0.4, 0.2, 0.88), r: 0.1)
eye    = sphere(at: skull.local(0.4, 0.2, 0.78), r: 0.09)
face   = carve(mouth2, mirror_x(socket), k: 0.02) |> blend(mirror_x(eye), k: 0.005)
```

## Fixing what `inspect` lists

| It says | Do |
| --- | --- |
| separate pieces | move the named part until it overlaps its neighbour, and `blend` them |
| nothing flat touches the bed / only a sliver | end with `flat_base()`, or cut higher with `flat_base(y: ...)`; give a round belly a foot or a base disc |
| may tip over | widen what touches the bed, lower the heavy parts, or lean the pose back over the feet |
| walls as thin as … | thicken the named part (fins, ears, tails, fingers) or print taller |
| would start printing in mid-air | connect the named part downwards (an arm resting on the hip, a chin on the chest), tilt it upwards from where it attaches, or tell the person it needs supports |
| overhang over a quarter of the surface | prefer shapes that widen upwards slowly; a pose lying on its back or belly often prints better |

Printing with supports is a valid choice for a figure with spread arms. Say so instead of deforming the model.

## Proportions

All values are fractions of the total height `H` unless noted. They are starting points: exaggerate on purpose, not by accident.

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

### Cartoon character (about 3 heads)

| Part | Size | Where |
| --- | --- | --- |
| head | 0.36 tall, 0.34 wide, 0.32 deep | top at 1.0 |
| neck | hidden or 0.02 long | at 0.64 |
| torso | 0.32 long, 0.26 wide, 0.22 deep; widest low (pear) | from 0.62 to 0.30 |
| arm | 0.26 long, radius 0.04 | from the shoulder at 0.58 |
| hand | sphere of radius 0.05 | |
| leg | 0.26 long, radius 0.05 | from 0.30 down |
| foot | 0.16 long, 0.10 wide, 0.06 tall | |
| eyes | radius 0.04 to 0.06, set 0.08 either side of the centre | halfway up the head |

A chibi figure is 2 heads tall: head 0.5, body and legs sharing the rest.

### Quadruped, standing (cat or dog; `H` is the height at the shoulder, length runs along Z)

| Part | Size | Where |
| --- | --- | --- |
| body | 1.1 long, 0.40 tall, 0.32 wide; chest deeper than belly | spine at 0.85 to 0.90 |
| neck | 0.30 long, radius 0.13 to 0.10, rising forward at about 45 degrees | from the front of the body |
| head | 0.36 long, 0.30 wide, 0.28 tall | centre at 1.15 high, 0.25 ahead of the chest |
| muzzle | 0.16 long, 0.14 wide (cat: 0.08 long) | front of the head, lower half |
| ears | 0.13 tall, 0.10 wide | top of the head, 0.10 either side |
| front leg (`leg_front`) | 0.62 long, radius 0.07 to 0.045 | under the chest, 0.12 either side |
| hind leg (`leg_hind`) | 0.60 long, thigh radius 0.11 tapering to 0.045; knee forward, hock back | under the hips, 0.13 either side |
| paw | 0.12 long, 0.09 wide, 0.06 tall | |
| tail | 0.7 to 0.9 long, radius 0.05 to 0.02 | from the top of the rump |

Sitting: keep the front legs straight, fold the hind legs into two ellipsoids beside the belly, tilt the spine to about 60 degrees with a `sweep`, and let the tail wrap forward on the bed.

### Other subjects

- **Fish:** body ellipsoid 1 long, 0.45 tall, 0.25 wide; tail fin 0.3 long, 0.5 tall, thin (not under 2% of the length); dorsal fin a third of the length. Lying on its side prints without supports.
- **Bird:** body an egg 1 long tilted up at the front; head 0.35 of the body length; beak 0.15; legs are too thin to print upright under 80 mm: sit the bird on its belly or on a base.
- **Tree, mushroom, plant:** trunk or stem as a `sweep` that widens into a foot; crown or cap as blended ellipsoids; avoid thin branches.
- **Hand:** palm 0.5 of the hand length, 0.45 wide, 0.14 thick; middle finger 0.5 long, others 0.9, 0.95 and 0.75 of it; thumb from the side of the palm at 45 degrees; finger radius 0.05 to 0.04.
