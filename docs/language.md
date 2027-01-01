# The parameters of the language

What every name between the parentheses means: `k`, `at`, `r` and the others. This page is for people. The short manual that an agent reads is [crates/barro-lang/spec.md](../crates/barro-lang/spec.md), printed by `barro spec`; when the two disagree, that one and the engine are right, and this page needs fixing.

Every block marked `barro` below is a whole scene, and a test builds each of them.

## Before the parameters

- **Axes:** X is right, Y is up, Z is the front, towards the viewer.
- **Units are relative.** Pick any scale: the real size, in millimetres, is given when the model is measured or exported.
- **A value is a number, a point or a shape.** A point is `(x, y, z)` or an anchor of a part, such as `head.top`. Points and numbers do arithmetic: `neck.end + up * 0.35`.
- **A parameter has a name** (`k: 0.1`) **or is a list** (`size[0.4, 0.5, 0.45]`). The shapes an operation works on come first, without a name.

### What the model is for

A line `target print` or `target display`, usually the first of the file, says what the scene is made for. It is not a part and takes no `=`.

| Line | Means |
| --- | --- |
| `target print` | A piece for a 3D printer. `inspect` asks for a flat base on the bed, walls a printer can make, nothing that starts in mid-air and no thin part standing alone on the bed, and notes what needs supports. This is the default: a scene without the line is a piece to print. |
| `target display` | A model only to be looked at. `inspect` still measures everything and still reports pieces that do not touch, and says nothing about printing. |

```
target display
ball = sphere(at: (0, 0.5, 0), r: 0.5)
```

The line stays with the scene: the engine writes it back at the top of the scene it keeps, and sending the other line changes it. Any other word is an error.

Some names mean something different from one function to the next. The table says where:

| Name | In a shape | In `blend` | In a brush | Elsewhere |
| --- | --- | --- | --- | --- |
| `at` | its centre | where the junction is soft | where a dab touches | |
| `r` | radius of a sphere | how far the soft junction reaches | how far the brush reaches | |
| `from`, `to` | the two ends of a capsule; `from` is the start of a straight `sweep` | | the two ends of a stroke | in `taper`, how wide the start and the tip become |

## Shapes

```barro
ball  = sphere(at: (0, 1, 0), r: 0.5)
egg   = ellipsoid(at: (1.5, 1, 0), size[0.4, 0.5, 0.45])
crate = box(at: (-1.5, 1, 0), size[0.4, 0.5, 0.45], round: 0.05)
bone  = capsule(from: (3, 0.3, 0), to: (3, 1.5, 0), radius[0.3, 0.2])
tail  = sweep(spline[(4.5, 0.3, 0), (4.5, 1.2, 0.3), (4.5, 2, 0)], radius[0.3, 0.35, 0.15])
neck  = sweep(from: egg.top, dir: up, len: 0.4, radius[0.2, 0.15])
all   = blend(ball, egg, crate, bone, tail, neck, k: 0)
```

| Parameter | In | Means |
| --- | --- | --- |
| `at` | `sphere`, `ellipsoid`, `box` | The centre. The origin when left out. |
| `r` | `sphere` | The radius; it has to be given. |
| `size[x, y, z]` | `ellipsoid`, `box` | The three radii of an ellipsoid, the three half-sizes of a box, from its centre to its faces: half the width, half the height, half the depth, so the two fill the same space. They follow the axes; there is no rotation. It has to be given. |
| `round` | `box` | The radius of its edges and corners, from 0, a sharp box, to the smallest of `size`, which rounds the thinnest side all the way (a box of three equal sizes is then a sphere). Left out, it is 0.2 of the smallest of `size`. The faces stay where `size` puts them. |
| `from`, `to` | `capsule` | The centres of its two round ends. |
| `radius[...]` | `capsule`, `sweep` | The thickness along the way, spread evenly from start to end. One or two values for a capsule, any number for a sweep. A sweep draws a smooth curve through its values that never passes them and keeps its slope up to each end, so a small last value gives a tip that narrows to a point. `radius: 0.2` or `r: 0.2` is one thickness all along. |
| `spline[...]` | `sweep` | The points the tube passes through, as a smooth curve. |
| `from`, `dir`, `len` | `sweep` | A straight tube instead of a curve: where it starts, which way it goes and how long it is. |
| `turns` | `sweep` | Winds the tube around its line instead of laying it on it: how many times it goes around from start to end. From -10 to 10, not zero, and it need not be whole; a negative number winds the other way. Always with `amplitude`. The coil starts above the line, or in front of a line that starts upright. Turns closer than the tube is thick (the length of the line divided by `turns`, under twice the radius) join into one ribbed body, with a warning. |
| `amplitude` | `sweep` | How far from its line a coiled tube goes. `amplitude: 0.1` is one distance all along; `amplitude[0, 0.1, 0.04]` is a profile spread evenly from start to end, like `radius[...]`: no value below zero and at least one above. A first value of 0 starts the coil on the line. |

| `flat` | `sweep` | With `turns` and `amplitude`: a wave in one plane instead of a coil. The tube swings to one side of its line and to the other, `turns` whole waves from start to end, and begins on the line. |
| `towards` | `sweep` | With `turns` and `amplitude`: the side a coil starts on, or a wave swings to first. Any direction that is not along the line where it starts; without it, up, or front for a line that starts upright. |
| `phase` | `sweep` | With `turns` and `amplitude`: degrees added to the turn. A coil starts that far around its line, so coils on one line with `phase` 0, 120 and 240 are a rope; a wave starts that far into its swing, at a crest with 90. |

| `strands` | `lock` | How many strands lie side by side, 2 to 24; 5 when left out. |
| `width` | `lock` | From the first strand to the last, across the line. One value, or a profile spread evenly from start to end like `radius[...]`: no value below zero and at least one above. A small last value gathers the strands into a tip. It has to be given. |
| `radius[...]` | `lock` | The thickness of each strand, as for a sweep. Left out, 0.6 of the distance between two strands where the lock is widest, so that neighbours touch and leave a groove. |
| `twist` | `lock` | Degrees the ribbon turns over about its line from start to end. |
| `on` | `sweep`, `lock` | A shape the line lies on: wherever the centre of the tube, or of a strand, would be inside it or nearer than `lift`, it is moved out to that distance, the way the shape's field grows. Where the line is clear of the shape it stays as given. A `lock` or a band lies flat on the shape: where its middle is on it, its width goes along the surface, across the line, and `towards` does not count; clear of the shape, by more than its width, it keeps the lie it had where it left, carried along the line, so `towards` counts only for one that never comes near the shape. A ringlet (`turns` without `flat`) keeps its strands along the line it goes around. The shape is what its name stands for on that line of the script. |
| `lift` | `sweep`, `lock` | How far the centre of the tube stays out of the shape of `on`, zero or more. Left out, half the radius there, so the tube is half sunk and joins the shape. It needs `on`. |

`lock` takes its line as a `sweep` does, and `turns`, `amplitude`, `flat`, `towards` and `phase` with the same meaning, for the whole lock: a flat wave is a ribbon in the plane of the wave, a coil is a ringlet with its strands along the line it goes around, and with no `turns` the strands lie towards `towards`. It is one part, anchored along its middle.

A coiled sweep, for a curly tail, a spring or a spiral horn. Its `.start`, `.end` and `.axis(t)` are on the tube itself, not on the line it goes around:

```barro
body = ellipsoid(at: (0, 0.5, 0), size[0.4, 0.38, 0.55])
tail = sweep(from: body.back, dir: back, len: 0.35, radius[0.045, 0.02], turns: 2.5, amplitude[0, 0.09, 0.06])
pig  = blend(body, tail, k: 0.04)
```

| `copies` | `sweep`, `lock` | Repeats the line about an axis or along a curve, as one part: how many there are, a whole number from 2 to 64. A lock has at most 384 strands in all its copies. It needs `around` or `along`, and takes one of them. |
| `around` | `sweep`, `lock` | With `copies`: a point of the axis the copies turn about. |
| `axis` | `sweep`, `lock` | With `copies`: the direction of that axis; `up` when left out. With `along`, the direction every copy keeps: the copies turn about it to follow the curve, and the plane through it and the curve parts the two sides of `both_sides`. |
| `spread` | `sweep`, `lock` | With `copies`: degrees from the first copy to the last, up to 360 and not zero. 360, or left out, is all the way round, the first copy on the line as written; less is a fan with the line as written in its middle. |
| `along[...]` | `sweep`, `lock` | With `copies`, in place of `around` and `spread`: two points or more of a curve, drawn through them as a `spline` is, on which the copies start, evenly from its first point to its last. Each copy is the line as written moved so that it starts at its place, and turned about `axis` by as much as the curve has turned, across `axis`, since the place nearest to where the line as written starts: the copy there is the line as written. A stretch of the curve that goes along `axis` turns nothing; a curve that does all the way is an error. |
| `both_sides` | `sweep`, `lock` | With `copies` and `along`: every other copy, the second, the fourth and so on, is the mirror image of its own in the plane through the curve there and `axis`, so the copies leave the curve to one side and the other in turn. What winds (`turns`, `twist`) winds the other way on that side. |
| `vary` | `sweep`, `lock` | With `copies`: how much each copy differs from the others, 0 to 1; 0 when left out. It moves a copy within its place in the fan or along the row (up to 0.4 of a step at 1, never past an end of the row), leans it (up to 0.12 of its length each way), shortens it (up to 35%), scales its radius and width (25%), the amplitude (40%) and the turns (30%), and shifts the phase (up to half a turn). `on` is applied to each copy after that. |
| `seed` | `sweep`, `lock` | With `copies`: a whole number from 0 to 65535 that picks the draw of `vary`; the same seed gives the same copies. 0 when left out. |

| `width` | `sweep` | Makes the sweep a band, one flat body with round edges: its width from edge to edge, one value or a profile, and `radius` is then half its thickness. No wider than the thickness, it is the tube. It lies with its width towards `towards`, and takes the coil, `on` and `copies` as a lock does. Its face is straight across, and in three lanes that bend around the shape when it lies on one. All the copies of a band are at most 24000 triangles. |
| `twist` | `sweep` | With `width`: degrees the band turns over about its line from start to end. |

A lock, for hair, a ribbon or a tassel:

```barro
target display
head = ellipsoid(at: (0, 0, 0), size[0.7, 0.9, 0.8])
wavy = lock(spline[head.surface(0.2, 0.8, 0.7), head.surface(0.7, 0.5, 0.8) + front * 0.05, (0.85, -0.3, 0.6), (0.8, -1, 0.55)], strands: 6, width[0.1, 0.11, 0.07, 0.02], radius[0.014, 0.014, 0.01, 0.004], turns: 3, amplitude[0, 0.05, 0.08, 0.05], flat, towards: right)
hair = blend(head, wavy, k: 0)
```

A band, for a ribbon, a strap or a leaf:

```barro
leaf = sweep(spline[(0, 0, 0), (0.1, 0.5, 0), (0.4, 0.9, 0)], radius[0.03, 0.02, 0.01], width[0.08, 0.3, 0.02], towards: front)
```

Copies of one lock for a head of hair: `towards`, `on` and the wave turn with each copy.

```barro
target display
head = ellipsoid(at: (0, 0, 0), size[0.7, 0.9, 0.8])
locks = lock(spline[head.top, (0, 0.6, -0.75), (0, -0.2, -0.9), (0, -0.9, -0.8)], width[0.14, 0.16, 0.02], turns: 3, amplitude[0, 0.06], flat, towards: right, on: head, copies: 18, around: head.center, spread: 250, vary: 0.5, seed: 3)
hair = blend(head, locks, k: 0)
```

## Junctions

```barro
body  = sphere(at: (0, 1, 0), r: 0.8)
head  = sphere(at: (0, 2.1, 0), r: 0.55)
arm   = capsule(from: (0.75, 1.3, 0), to: (1.2, 0.6, 0.1), radius[0.2, 0.16])
belly = sphere(at: (0, 0.8, 0.6), r: 0.4)
eye   = sphere(at: head.local(0.4, 0.2, 0.9), r: 0.1)

torso  = blend(body, head, k: 0.2, inward)
armed  = blend(torso, mirror_x(arm), k: 0.12, at: arm.start, r: 0.4)
full   = blend(armed, belly, k[(belly.top, 0.4), (belly.bottom, 0.05)])
figure = carve(full, mirror_x(eye), k: 0.03)
```

| Parameter | In | Means |
| --- | --- | --- |
| `k` | `blend`, `carve` | The size of the curve where the parts meet. `k: 0` is a hard edge; a larger `k` is a longer, softer passage. It is never negative. Left out, it is a quarter of the radius of the thinner part for `blend`, and half of that for `carve`. |
| `at`, `r` | `blend` | Makes the junction soft in one place only and hard everywhere else. The curve is whole up to half of `r` from `at` and gone at `r`. `r` is usually two to three times `k`, and it has to reach the place where the parts meet. |
| `k[(point, k), ...]` | `blend` | Its own `k` at each of 2 to 8 points, changing evenly in between: one side of the junction flows, the other folds. |
| `inward` | `blend` | A word, not a value. Turns the curve into the parts, which leaves a groove between them instead of a fillet. After `k` it holds for the whole junction; inside a point of the list, `(belly.bottom, 0.2, inward)`, for that point. |

What the engine says about `k`:

- A `k` over four times the radius of the thinnest part swells the parts into one mass: a warning.
- An `inward` curve too large cuts the parts apart: a warning, with the largest `k` that still holds them together. The model is built all the same, in case that was meant.
- A negative `k` is an error.

With a `mirror_x` pair, `at` and the points of `k[...]` given on one side hold for both.

## Other operations

```barro
body   = sphere(at: (0, 1, 0), r: 1)
ear    = sphere(at: (0.7, 1.9, 0), r: 0.3)
both   = blend(body, mirror_x(ear), k: 0.1)
seated = flat_base(both, y: 0.2)
shell  = hollow(seated, wall: 0.1)
```

| Parameter | In | Means |
| --- | --- | --- |
| `y` | `flat_base` | The height of the flat cut that lets the piece sit on the print bed. Left out, a thin slice comes off the bottom (4% of the height). |
| `wall` | `hollow` | The thickness of the shell that is kept; it has to be given. `hollow` goes last, over the finished model. |

`mirror_x(a)` takes no parameter: it is `a` plus its copy on the other side of X. `a |> blend(b, k: 0.1)` is another way to write `blend(a, b, k: 0.1)`.

## Warps

They change a whole shape along a line: the centre line of a `sweep` or `capsule`, from its start to its end, and from bottom to top on any other shape.

```barro
tail   = sweep(from: (0, 0.2, 0), dir: back, len: 1.5, radius[0.2, 0.1])
curled = bend(tail, angle: 40, towards: up)
leg    = capsule(from: (1, 1, 0), to: (1, 0, 0), radius[0.2, 0.2])
thin   = taper(leg, to: 0.6)
block  = ellipsoid(at: (2.5, 1, 0), size[0.5, 1, 0.25])
turned = twist(block, angle: 30)
all    = blend(curled, thin, turned, k: 0)
```

| Parameter | In | Means |
| --- | --- | --- |
| `angle` | `bend`, `twist` | In degrees: how far the tip swings round, or how far the top turns against the base. |
| `towards` | `bend` | The side the shape curls to. |
| `to` | `taper` | How wide the tip becomes: `0.6` narrows it, `1.5` widens it. |
| `from` | `taper` | How wide the start becomes. 1 when left out, which leaves it as it is. |
| `axis` | all three | A direction to work along instead of the centre line, such as `axis: right`. |

## Pulling a region

`grab` moves what is near a point along a direction and leaves the rest of the shape where it is: a snout further out, a cheek lower, a belly to one side. It works on a model that is already joined, so no junction has to be made again.

```barro
head   = ellipsoid(at: (0, 2, 0), size[0.5, 0.6, 0.5])
snout  = grab(head, at: head.front, r: 0.3, by: front * 0.1)
cheeks = grab(snout, at: head.local(0.8, -0.2, 0.4), r: 0.25, by: right * 0.06, both_sides)
```

| Parameter | Means |
| --- | --- |
| `at` | The middle of what is pulled. It must be within `r` of the shape. |
| `r` | How far from `at` the pull reaches. The pull is whole at `at` and nothing at `r`. |
| `by` | Which way and how far, as a direction times a length (`front * 0.1`) or a point (`(0, 0, 0.1)`). At most 0.4 of `r`: a longer pull widens the grab and says so. |
| `both_sides` | A word, not a value: the grab is repeated on the other side of X. |

Anchors of a limb (`.end`, `.axis(t)`) inside the region move with it. Each `grab` counts as one deformation inside the others: a part takes eight of them, `bend`, `twist`, `taper` and `mirror_x` included.

## Brushes

They move the surface of one shape in one place. `flatten` is a dab only; any other brush is a dab (`at:`), a straight stroke (`from:`, `to:`) or a curved one (`spline[...]`).

```barro
head   = ellipsoid(at: (0, 2, 0), size[0.5, 0.6, 0.5])
cheek  = inflate(head, at: head.surface(0.55, -0.25, 0.75), r: 0.22, by: 0.05, both_sides)
brow   = pinch(cheek, from: head.local(-0.5, 0.35, 0.9), to: head.local(0.5, 0.35, 0.9), r: 0.1, by: 0.03)
mouth  = crease(brow, spline[head.surface(-0.3, -0.4, 1), head.surface(0, -0.5, 1), head.surface(0.3, -0.4, 1)], r: 0.06, by: 0.02)
band   = layer(mouth, from: head.local(-0.6, 0.7, 0.7), to: head.local(0.6, 0.7, 0.7), r: 0.1, by: 0.015)
seat   = flatten(band, at: head.bottom, r: 0.3, by: 0.05)
skin   = noise(seat, scale: 0.1, amp: 0.01)
```

| Brush | Does |
| --- | --- |
| `inflate` | A soft bump: a cheek, a belly, a knuckle. |
| `pinch` | A sharp ridge: a brow, a spine, the edge of a fin. |
| `crease` | A sharp groove: a mouth, an eyelid, a joint, a gill. |
| `layer` | A band with a flat top and a soft edge: a plate of a shell, a belt, a hem, a thick brow. With a negative `by`, a panel sunk to a flat bottom. |
| `flatten` | Presses a flat spot. |

| Parameter | Means |
| --- | --- |
| `at` | Where a dab touches. |
| `from`, `to` | The two ends of a straight stroke. It is laid on the surface, so a point near it is close enough. |
| `spline[...]` | 2 to 12 points of a curved stroke, a smooth line through them laid on the surface: a smile, a gill, the line of a palm. |
| `both_sides` | A word, not a value: the brush is repeated on the other side of X. For a brush that is all on one side, on a shape that is the same on both. |
| `within` | A part the brush is kept inside, such as `within: body`: on the joined model, a groove of the body that stops where the fin begins. The brush is whole inside that part and gone half an `r` outside it. Also in `noise`, where the relief is gone one `scale` outside. |
| `r` | How far the brush reaches from the dab or the stroke. |
| `by` | How far the surface moves there. A quarter of `r` when left out, and at most 0.4 of `r`: a deeper one widens the brush and says so. For `layer`, whose edge is steep, 0.15 of `r` when left out and at most 0.2. Positive for every brush: `crease` sinks and `pinch` raises on their own. Only `inflate` and `layer` take a negative one, for a dent or a sunk panel. |

A stroke fades out at its two ends, over a length of `r` (less on a short stroke, never on a dab), like a line drawn with a lifted hand. A line of a face looks right with a narrow brush and `by` at about a third of `r`.

A brush works on one side unless `both_sides` is given. A stroke across the middle is one stroke: give it the points of both sides.

`smooth` softens one place of a shape that is already there: a junction left hard, a groove that came out too sharp, a lump. The surface within `r` of the place becomes the average of what is around each point, which rounds an edge, fills a groove and lowers a bump.

```barro
head  = sphere(at: (0, 0.5, 0), r: 0.4)
snout = sphere(at: head.local(0, -0.2, 1.05), r: 0.18)
face  = blend(head, snout, k: 0.01)
soft  = smooth(face, at: snout.center, r: 0.32, by: 0.06)
```

| Parameter | Means |
| --- | --- |
| `at` | The place, for a smooth around one point. |
| `from`, `to` | The two ends of a line, for a smooth along it. |
| `r` | How far from the place it reaches; it fades to nothing there. |
| `by` | The size of what is smoothed away. Left out, 0.3 of `r`; at most half of `r`. |
| `both_sides` | The same on the other side of X. |

What is thinner than `by` inside the reach (an ear, a finger) is eaten: keep the smooth off it. What is sculpted after a `smooth` is not smoothed. At most 4 of them one over another, `both_sides` counting as two. The shape under a smooth is measured seven times where the smooth reaches, so each one makes the model slower to draw and to mesh there.

`noise` is a relief over the whole shape:

```barro
shell = ellipsoid(at: (0, 0.5, 0), size[0.45, 0.5, 0.4])
hide  = noise(shell, pattern: cells, scale: 0.16, amp: 0.02)
```

| Parameter | Means |
| --- | --- |
| `pattern` | What the relief draws. Left out, smooth bumps and dips with no order: skin, bark, stone. `cells`: plates with a groove between them (a shell, dry mud, a giraffe). `bumps`: round bumps apart from each other (warts, studs). `stripes`: ridges one after the other. `scales`: plates that rise to one side and end in a step (scales, shingles). |
| `scale` | The width of one bump, plate or stripe. Left out, 6% of the largest side of the shape. |
| `amp` | Its height: at most half of `scale`, a third with a `pattern`. With a `pattern`, a negative one turns it inside out: ridges between the plates, pits for bumps. |
| `along` | For `stripes` and `scales`, a direction (`up`, `front`, a point): the stripes follow one another along it, and each scale rises towards it. Left out, `up`. |
| `seed` | A number that picks another pattern of the same kind. |

A pattern is a function of the point in space, not of the skin: it is even on a rounded mass, and stretched where the surface turns away from `along`. For a piece that will be printed, a relief under 0.4 mm does not show.

## Anchors

A way to say where, relative to a part, without computing coordinates.

```barro
torso = sweep(spline[(0, 0, 0), (0, 1.2, 0.1), (0, 2, 0)], radius[0.6, 0.7, 0.45])
head  = sphere(at: torso.end + up * 0.5, r: 0.5)
nose  = sphere(at: head.surface(0, -0.1, 1), r: 0.1)
knob  = sphere(at: torso.axis(0.5) + front * 0.7, r: 0.1)
all   = blend(torso, head, nose, knob, k: 0.05)
```

| Anchor | Means |
| --- | --- |
| `.top` `.bottom` `.left` `.right` `.front` `.back` | The farthest point of the part on that side. |
| `.center` | The middle of the part. |
| `.local(u, v, w)` | A point of the part's box, each number from -1 to 1 along X, Y and Z: `local(0, 1, 0)` is the top. On an ellipsoid the point is on the surface when `u*u + v*v + w*w` is 1. |
| `.surface(u, v, w)` | The place of the surface closest to `.local(u, v, w)`, on any shape, joined ones too. What is centred there shows half of itself: an eye, a nose, a spot. A fourth number moves it that far out of the surface, or into it when negative: `head.surface(0.4, 0.2, 1, 0.01)`. |
| `.start` `.end` | The two ends of the centre line. `sweep` and `capsule` only. |
| `.axis(t)` | A point along the centre line, `t` from 0 (start) to 1 (end). `sweep` and `capsule` only. |
| `up` `down` `left` `right` `front` `back` | The six directions, to add to a point: `head.top + up * 0.2`. |
| `p.x` `p.y` `p.z` | One coordinate of a point. |

## A model made elsewhere

`mesh` reads a model from a file (a body, a scan, a part something has to fit) to build on or to sculpt. Left as it is, it is a reference: parts are laid on it, cut against it and measured against it; it is drawn in grey, it is not the model and it is not exported unless that is asked for. Worked on (`figure = inflate(body, ...)`, a `blend` with it, `carve(body, ...)`, `keep(body, inside: ...)`, `mirror_x`, a deformation, a brush, `hollow`, `flat_base`), it is clay: a part of the model like any other, drawn once and exported. What `offset` makes around it, what is cut by it and what is laid on it leave it a reference. This scene is not built by the test, as it needs a file:

```
body  = mesh("body.stl", height: 1.7)
chest = ellipsoid(at: body.local(0, 0.3, 0), size[0.5, 0.25, 0.5])
shirt = carve(keep(offset(body, by: 0.04), inside: chest), offset(body, by: 0.005), k: 0)
```

| Parameter | In | Means |
| --- | --- | --- |
| the file | `mesh` | Between quotes, first and without a name: an STL, an OBJ or a GLB of at most 200 MB and 5 million triangles. A whole path, or a path from the folder of the scene (for the MCP server, its output folder). Only a file of this machine is read: a path of the network or of a device (`\\server\share\...`, `//server/share/...`, `\\?\...`, `\\.\...`), an address with a scheme (`http://...`, `file:///...`) and a name in a folder that is itself on the network are refused, and so is a name that does not end in `.stl`, `.obj` or `.glb`, all before the system is asked anything about the path. A drive letter that stands for a network share is not told apart from a disk. A scene reads 4 meshes at most. |
| `height` | `mesh` | How tall the mesh is made, in the units of the scene. Left out, its longest side is 2. |
| `up` | `mesh` | The direction of the file that is up. Left out, Z for an STL and Y for an OBJ or a GLB. |
| `turn` | `mesh` | Degrees it is turned about the way up; 0 when left out. |
| `at` | `mesh` | Where its centre goes. Left out, it stands on the ground (y = 0) with its middle on the Y axis. |
| `detail` | `mesh` | Cells along its longest side of the grid it is kept on: a whole number from 32 to 256, 128 when left out. Nothing thinner than a cell is kept. A grid has 8 million samples at most; a mesh that would need more gets larger cells, and a warning says so. |
| `only` | `mesh` | A shape of the scene: only the box around it is read, and `detail` is then the cells along the longest side of that box, so a hand read alone has cells of a millimetre where the whole body has 7 to 13. The piece stays where it is in the whole mesh, at the same size: `height`, `mm`, `up`, `turn` and `at` still mean the whole mesh, and the same file can be read whole and in part in one scene. A shape with no size, a box that misses the mesh and a box with no surface in it (in the air, or deep inside) are errors. |
| `mm` | `mesh` | How tall the thing it shows really is, in millimetres: `mesh("body.glb", height: 1.7, mm: 1700)`. It gives the scene its size, `mm` over the height of the mesh here for each unit, so `inspect` and `export` need no height and the model comes out at the size of the mesh it was made on. Left out, the height is given to them as for any scene. Two meshes that give it must agree within a thousandth, and a height given as well must be the one it makes, within half a percent: each is an error otherwise. |
| `by` | `offset` | How far the surface moves out; negative moves it in. It can also be the second value, without a name. What comes from a mesh can be moved by about a tenth of its longest side, and becomes a part of the model. |
| `inside` | `keep` | The shape that what is kept has to be in: `keep(a, inside: b)` is what of `a` is inside `b`. |

The mesh has the anchors of any part (`body.top`, `body.local(u, v, w)`, `body.surface(u, v, w)`) and can be the `on` of a `sweep` or a `lock`. The inside of a mesh with holes, or made of shells that overlap, is where most of the mesh is around a point, whichever way its triangles face: each hole is closed with a smooth cap where the inside ends, distances near it are measured to that cap, and a warning says when a mesh is not closed. A shell that faces in inside one that faces out is a hollow in it.

A mesh read with `only` is cut by its box. Inside the box nothing is lost by the cut: the distances and the inside are those of the whole mesh, measured to all of its triangles, and true up to an eighth of the longest side of the box away from the surface, so `offset` moves it by a tenth of that side at most. The grid goes that eighth past the box on every side, and where the mesh crosses the end of the grid it ends flat: there is no wall on the box itself, and one a little past it. What is not reliable: anything built or measured past the box, the flat end, and the anchors of the piece (`hand.top`, `hand.local(u, v, w)`, `hand.surface(u, v, w)`), which are those of the cut piece with its stump, not of the hand. Cut what is built with the shape given to `only`, and take anchors from the same file read whole. When the same file is also read whole with the same `height`, `up`, `turn` and `at`, the whole gives way in the shape of `only`, and a tenth of its size around it, in what is shown and measured, so its coarse surface neither hides the fine one nor is measured in its place, up to the rim of a piece cut by that shape; farther out both are there. `inspect` gives as the `precision` of `fit` the cell of the grid that decides at the place it reports: the one of the piece there.

What is kept of the file is its surface on that grid, and nothing else: no detail under a cell, and none of its triangles, UVs, materials or rig. A mesh that was sculpted here and exported again is a new mesh of that surface. In a GLB, triangles, strips and fans are read, with the place each node gives them; points and lines are left out, and Draco, meshopt and sparse accessors are refused with a message that says so. The file is read again only when it changes, and a warning says when it did.

The grid of a mesh takes up to 32 MB, and a change of `height`, `turn`, `up`, `detail` or `only` makes another. The newest revision keeps its grids, and the ones before it keep theirs while they add up to 64 MB; an older revision lets go of its shapes and keeps its scene. `history` builds such a revision again when it is compared or gone back to, which reads its file again: when the file is gone the answer says to put it back, and when it changed, comparing is refused and going back builds on the file as it is now, with a warning. The reader of the files keeps the fields used last, 8 of them or 96 MB, and always the last 4. The live viewer sends the samples of a grid to a page once: every revision names its grids, and the page asks only for one it does not have.

`inspect` measures the model against the mesh: `fit` in its answer has how deep the model goes into it (`intrusion`), the smallest gap between them (`clearance`), where, and how fine both numbers are (`precision`, what the mesh loses on its grid). Going in by more than that precision is something to fix.

## Looking, measuring and exporting

Not part of the language: these belong to the tools of the MCP server (and to `barro run`, as `--focus`, `--part`, `--height`).

| Parameter | Where | Means |
| --- | --- | --- |
| `focus` | `view` | The name of a part to look at closely. The whole model is drawn, with the four views centred on that part and about twice its size. For a brush, they go to where its strokes are. |
| `part` | `view`, `inspect` | Shows or measures that part alone, without the rest of the model. |
| `height_mm` | the `inspect` and `export` tools of the MCP server | The real height of the model, in millimetres. Everything else is scaled with it, and the thin wall check needs it. |
| `mesh` | `view` (`--no-mesh` of `barro run`) | `false` leaves the meshes read with `mesh` out of the picture; they are drawn in grey otherwise. |
| `with_mesh` | `export` (`--with-mesh` of `barro run`) | `true` writes the meshes read with `mesh` in the file too, as one object with the model and as they are kept on their grids; `height_mm` is then the height of both together. |
