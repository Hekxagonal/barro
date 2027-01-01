# Barro language

A script is a list of `name = expression`. Each name is a part. Shapes are joined smoothly; you never place vertices.

Axes: X right, Y up, Z front (towards the viewer). Units are relative: choose them freely, the real size is given at export.

## Shapes

```
sphere(at: (0, 1, 0), r: 0.5)
ellipsoid(at: (0, 1, 0), size[0.4, 0.5, 0.45])        # radii along X, Y, Z
box(at: (0, 1, 0), size[0.4, 0.5, 0.45], round: 0.05) # half-sizes; `round`, the radius of the edges, is soft when left out and 0 is sharp
capsule(from: (0, 0, 0), to: (0, 1, 0), radius[0.3, 0.2])
sweep(spline[(0, 0, 0), (0, 1.2, 0.1), (0, 2, 0)], radius[0.6, 0.7, 0.45])
sweep(from: torso.top, dir: up, len: 0.4, radius[0.25, 0.2])
```

`sweep` is a tube on a smooth curve through the points; `radius[...]` is its profile, spread evenly from start to end (any number of values, or one); a small last one makes a point. For limbs, tails, bodies, stems. `at` defaults to the origin.

## Operations

```
blend(a, b, c, k: 0.15)     # smooth union; k is the fillet radius, k: 0 is a hard junction
carve(a, b, k: 0.03)        # a without b (eye sockets, mouths, holes)
mirror_x(a)                 # a plus its copy on the other side of X
flat_base(a, y: 0.05)       # cut flat at height y, for the print bed
hollow(a, wall: 0.08)       # keep only a shell that thick
a |> blend(b, k: 0.1)       # blend(a, b, k: 0.1)
```

Without `k`, `blend` and `carve` pick a small fillet. Without `y`, `flat_base` cuts a thin slice off the bottom. `hollow` goes last, over the finished model; a carved detail deeper than the wall opens a hole into the hollow.

## Junctions

A `blend` whose fillet changes from place to place: soft near one point only (`at`, `r`), its own `k` at each point (`k[...]`), or a groove between two rounded parts (`inward`).

```
blend(body, arm, k: 0.07, at: arm.start, r: 0.2)     # smooth only near a point
blend(wall, drop, k[(drop.top, 0.5), (drop.bottom, 0.05)])     # its own k at each point
blend(head, body, k: 0.2, inward)     # the curve goes into the parts: a groove
```

Use `at` and `r` for a limb that lies along the body: soft at the shoulder only. `r` is two to three times `k`.

Use `k[...]` when one side flows and the other folds: a snout, a cheek, a hanging belly. Give 2 to 8 points. For a long curve, `k` is one to two times the radius of the smaller part. With a `mirror_x` pair, both sides get these points.

`inward` sets rounded parts off from each other, as in a caterpillar. Also for one point: `(drop.bottom, 0.2, inward)`. Too large a `k` cuts them apart.

## Deformations

`bend`, `twist`, `taper`: curve, turn or narrow a whole part along its line. `grab`: pull a region of the joined model, a snout out or a cheek down.

Each takes one shape that exists and gives a new one: give the result a new name.

```
bend(tail, angle: 40, towards: up)  # curve it into an arc: the base stays, the tip moves
twist(body, angle: 30)  # turn the top against the base, in degrees (a round limb looks the same)
taper(leg, to: 0.6)  # narrow towards the tip (to: 1.5 widens)
grab(head, at: head.front, r: 0.3, by: front * 0.1)  # pull a region: snout out, cheek down
```

The first three work along the centre line of a `sweep` or `capsule`, start to end, and bottom to top on any other shape; `axis: right` picks another direction. The anchors of a limb (`.end`, `.axis(t)`) follow it. Deform a part before joining it: bending the joined body moves everything in it.

`grab` works on the joined model: what is within `r` of `at` moves along `by`, all of it at `at` and nothing at `r`, and the rest stays. `by` is a direction times a length, at most 0.4 of `r` (a longer pull widens the grab and says so). It works on one side: add `both_sides` to repeat it on the other.

A part takes eight of these, one inside the other, `mirror_x` included.

When a view shows a mass that should stick out or hang, `grab` moves it without placing any part again:

```
body   = ellipsoid(at: (0, 0.5, 0), size[0.4, 0.42, 0.6])
neck   = sweep(from: body.local(0, 0.5, 0.7), dir: up, len: 0.6, radius[0.17, 0.13])
head   = sphere(at: neck.end + up * 0.12, r: 0.28)
joined = blend(body, neck, head, k: 0.1)
snout  = grab(joined, at: head.front, r: 0.24, by: front * 0.09)    # the face out into a muzzle
figure = grab(snout, at: body.bottom + front * 0.3, r: 0.4, by: down * 0.12)    # a belly that hangs
```

## Brushes

`inflate`, `pinch`, `crease`, `layer`, `flatten`: move the surface in one place, for a cheek, a brow, a mouth line, a plate, a flat spot. A dab or a stroke; `both_sides` repeats it, `within:` keeps it inside a part. `smooth`: softens one place of the joined model, a hard junction or the mark of a brush.

Each takes one shape that exists and gives a new one: give the result a new name.

```
inflate(head, at: head.local(0.5, -0.2, 0.8), r: 0.2, by: 0.05)  # soft bump: cheek, belly, knuckle (by: -0.05 dents)
pinch(head, at: head.top, r: 0.08, by: 0.03)  # sharp ridge: brow, spine, fin edge
crease(head, from: head.local(-0.3, -0.4, 1), to: head.local(0.3, -0.4, 1), r: 0.05, by: 0.015)  # sharp groove: mouth, eyelid, joint, gill
layer(shell, at: shell.top, r: 0.3, by: 0.03)  # flat-topped band: plate, belt (by: -0.03 sinks a panel)
flatten(foot, at: foot.bottom, r: 0.3, by: 0.05)  # press a flat spot
```

A brush is a dab (`at:`), a straight stroke (`from:`, `to:`) or a curved one (`spline[p1, p2, p3]`, 2 to 12 points); `flatten` is a dab only. A stroke is laid on the surface, so a point of the part's box (`local`) is close enough, and it fades out at its two ends. `r` is how far the brush reaches and `by` how far the surface moves there: a quarter of `r` when left out, and at most 0.4 of `r`, 0.2 for `layer` (a deeper one widens the brush and says so); a line of a face wants a third. `crease` sinks and `pinch` raises on their own: their `by` is positive.

A brush works on one side: add `both_sides` to repeat it on the other. On a joined model a stroke runs over every part it meets: `within: body` keeps it inside that part, so a gill stops where the fin begins.

Brushes chain, each over the result of the one before. Prefer them to small shapes for what belongs to the surface, like a face:

```
head   = ellipsoid(at: (0, 2, 0), size[0.5, 0.6, 0.5])
cheeks = inflate(head, at: head.local(0.55, -0.25, 0.75), r: 0.22, by: 0.05, both_sides)
brow   = pinch(cheeks, from: head.local(-0.5, 0.35, 0.9), to: head.local(0.5, 0.35, 0.9), r: 0.1, by: 0.03)
face   = crease(brow, spline[head.local(-0.3, -0.4, 0.95), head.local(0, -0.5, 0.95), head.local(0.3, -0.4, 0.95)], r: 0.06, by: 0.02)
```

What is raised with a flat top is a `layer`, one for each plate, not grooves drawn around it. A shell, with `within` so that no plate runs onto the head:

```
shell  = ellipsoid(at: (0, 0.45, 0), size[0.6, 0.4, 0.7])
head   = sphere(at: shell.local(0, -0.1, 1.2), r: 0.22)
turtle = blend(shell, head, k: 0.08)
crown  = layer(turtle, at: shell.top, r: 0.26, by: 0.035, within: shell)
plate  = layer(crown, at: shell.surface(0, 0.6, 0.75), r: 0.21, by: 0.03, within: shell)
sides  = layer(plate, at: shell.surface(0.75, 0.6, 0.25), r: 0.21, by: 0.03, both_sides, within: shell)
plated = layer(sides, at: shell.surface(0.65, 0.6, -0.55), r: 0.21, by: 0.03, both_sides, within: shell)
```

`smooth` softens what is already there: a junction left hard, a groove that came out too sharp, a lump. It works on the joined model, near one place (`at:`) or along a line (`from:`, `to:`):

```
soft = smooth(face, at: snout.center, r: 0.3)  # round where the snout meets the head
calm = smooth(soft, from: head.surface(-0.5, 0.4, 0.8), to: head.surface(0, 0.4, 0.8), r: 0.12, by: 0.04)  # fade half of a line
```

`r` is how far it reaches and `by` the size of what it smooths away: 0.3 of `r` when left out, at most half of `r`. It eats what is thinner than `by` inside its reach (an ear, a finger): keep it off them. What comes after a `smooth` is not smoothed, so a line drawn after it stays sharp. At most 4 one over another, `both_sides` counting as two; each makes the model slower to draw where it reaches, so use it for the few places that need it, not all over.

## Relief

`noise`: fine relief all over a shape, for skin, bark or stone; with `pattern:`, plates, bumps, stripes or scales. `within:` keeps it to one part.

It takes one shape that exists and gives a new one: give the result a new name.

```
noise(rock, scale: 0.1, amp: 0.01)  # fine relief all over: skin, bark, stone
noise(shell, pattern: cells, scale: 0.15, amp: 0.015)  # plates with a groove between them: a shell, dry mud, a giraffe
noise(body, pattern: bumps, scale: 0.12, amp: 0.015)  # round bumps apart: warts, studs (amp: -0.01 sinks pores)
noise(head, pattern: stripes, scale: 0.08, amp: 0.008, along: right)  # ridges one after the other along a direction
noise(tail, pattern: scales, scale: 0.1, amp: 0.012, along: down)  # plates that rise towards `along` and end in a step: scales, shingles
```

`scale` is the size of one bump, plate or stripe and `amp` its height: at most half of `scale`, a third with a `pattern`. A negative `amp` turns a pattern inside out: ridges between the plates, pits for bumps. `along` is a direction (`up`, `front`, a point): the stripes follow one another along it, and each scale rises towards it. A pattern lives in space, not on the skin: it is even on a rounded mass and stretched where the surface turns away from `along`. Relief comes last, small, and only where the subject calls for it. `within: body` keeps it off the other parts of a joined model: it is gone one `scale` outside that part. For printing, a relief under 0.4 mm does not show.

## Coils

`turns`, `amplitude`: wind a `sweep` around its own line, for a curly tail, a spring, a spiral horn, a tendril; with `flat`, a wave in one plane, for a wavy lock or a ribbon.

```
sweep(from: body.back, dir: back, len: 0.35, radius[0.045, 0.02], turns: 2.5, amplitude[0, 0.09, 0.06])  # a curly tail
sweep(spline[(1, 0, 0), (1, 0.5, 0.1), (1, 1, 0)], radius: 0.04, turns: 5, amplitude: 0.2)  # a spring
sweep(from: (2, 1, 0), dir: down, len: 1, radius[0.03, 0.01], turns: 3, amplitude: 0.08, flat, towards: right)  # a wavy lock
```

The points, or `from`, `dir` and `len`, give the line the tube goes around. `turns` is how many times it goes around from start to end, 10 at most and it need not be whole; a negative number winds the other way. `amplitude` is how far from the line it goes: one value all along, or a profile like `radius[...]`. A profile that starts at 0 begins on the line, for a coil that grows out of a body; one that ends small tightens towards the tip.

The coil starts above the line, or in front of a line that starts upright; `towards: right` starts it on that side instead, any direction that is not along the line. `phase: 120` starts it that many degrees further around: three coils on one line with `phase` 0, 120 and 240 are a rope.

`flat` makes it a wave in one plane: the tube swings to the side of `towards` and to the other, `turns` whole waves from start to end, and begins on the line (`phase: 90` begins at a crest). Strands of a lock are the same wave from starts a little apart, joined by a `blend` with a small `k`.

Turns stay apart while the length of the line divided by `turns` is more than twice the radius; closer ones join into one ribbed body, and a warning says so.

`.start`, `.end` and `.axis(t)` are on the tube itself, not on the line it goes around. A thin coil in the air prints badly: keep the tube thick and close to the body, or let it rest on the bed.

## Locks

`lock`: strands side by side on one line, as one part, for a lock of hair, a tassel, a braid; it waves or coils like a `sweep`. A `sweep` with `width` is a band: one flat body, for a ribbon, a strap, a leaf, a fin, a lock of cartoon hair.

```
lock(spline[(0.3, 1, 0.4), (0.45, 0.6, 0.45), (0.4, 0.1, 0.4)], strands: 6, width[0.11, 0.02], turns: 3, amplitude: 0.06, flat, towards: right)  # a wavy lock
lock(from: (1, 1, 0), dir: down, len: 1.2, strands: 5, width[0.1, 0.03], turns: 5, amplitude[0.03, 0.09, 0.06])  # a ringlet
lock(from: (2, 1, 0), dir: down, len: 1, strands: 3, width: 0.12, radius[0.04, 0.02], towards: right, twist: 180)  # a thick ribbon that turns over
```

The line is given as for a `sweep`: `spline[...]`, or `from`, `dir` and `len`. `strands` is how many, 2 to 24, 5 when left out. `width` is from the first strand to the last: one value, or a profile like `radius[...]`, where a small last one gathers the strands into a tip. `radius` is of each strand; left out, strands are as thick as it takes to touch their neighbours, with a groove between them.

`turns`, `amplitude`, `flat`, `towards` and `phase` are those of a coiled `sweep` (the guide of "coils"), for the whole lock: with `flat` it waves as a ribbon in the plane of the wave and keeps its width round every bend; without, it winds as a ringlet, its strands along the line it goes around. With no `turns` the strands lie towards `towards`, or up, or front for a line that starts upright. `twist: 180` turns the ribbon over about its line from start to end.

`on: head` lays it on a shape: wherever a strand would be in `head`, it goes out to its surface, so a few points near the head are enough and the lock wraps it. On the head its width lies along the surface, across the line, whichever way the line turns: a lock that leaves a parting sideways and then falls stays flat all the way, and where it leaves the head it hangs with the lie it had there. `towards` then counts only for a lock that never comes near the head; `twist` still turns it. `lift` is how far the centre of a strand stays out, half its radius when left out (half sunk, so it joins the head); `lift: 0.03` clears it. A `sweep` takes `on` and `lift` too: a strap, a vein, a seam. The shape is as it is on that line of the script, joined and sculpted or not; give points near its surface, not deep in it, where the way out is not clear.

```
head = ellipsoid(at: (0, 0, 0), size[0.7, 0.9, 0.8])
lock(spline[head.top, (0.7, 0.3, 0.6), (0.75, -0.9, 0.5)], strands: 6, width[0.1, 0.02], turns: 3, amplitude[0, 0.06], flat, towards: front, on: head)
```

A band is a `sweep` that is given a `width`, from edge to edge, one value or a profile; `radius` is then half its thickness, and its edges are round. It takes `towards`, `twist`, the coil, `on` and `copies` as a lock does, and has no grooves:

```
sweep(spline[(0, 1, 0), (0.3, 0.5, 0.1), (0.2, 0, 0)], radius: 0.02, width[0.2, 0.22, 0.03], turns: 2, amplitude: 0.05, flat, towards: right)  # a wavy band that ends in a tip
sweep(from: (1, 1, 0), dir: down, len: 1, radius: 0.02, width: 0.2, towards: right, twist: 180)  # a ribbon that turns over
```

A band lies with its width towards `towards`; one that waves `flat` waves in the plane of its width, so for a band flat on a head give `towards` along the surface.

A lock is one part: its strands are joined hard, and it is cheap to have many. `.start`, `.end` and `.axis(t)` are on its middle. For a print, few thick strands (`strands: 3`, a radius of a tail) that lie on the body; fine strands are for `target display`.

## Copies

`copies`: a `sweep` or a `lock` repeated about an axis or along a line, each copy a little different, as one part: a head of hair, a parting, a fringe, a mane, tentacles, petals.

```
head = ellipsoid(at: (0, 0, 0), size[0.7, 0.9, 0.8])
lock(spline[head.top, (0, 0.6, -0.75), (0, -0.2, -0.9), (0, -0.9, -0.8)], width[0.14, 0.16, 0.02], turns: 3, amplitude[0, 0.06], flat, towards: right, on: head, copies: 18, around: head.center, spread: 250, vary: 0.5)  # hair down the back and the sides
sweep(from: (0.3, 0, 0), dir: (1, -0.3, 0), len: 1.2, radius[0.12, 0.03], copies: 8, around: (0, 0, 0))  # eight arms all the way round
lock(spline[head.top, (0.5, 0.75, 0), (0.8, 0.1, 0), (0.78, -0.7, 0)], width[0.16, 0.18, 0.05], turns: 2, amplitude[0, 0.04], flat, on: head, copies: 22, along[head.local(0, 0.93, 0.5), head.top, head.local(0, 0.8, -0.65)], both_sides, vary: 0.4)  # a parting: hair that leaves it to both sides
lock(spline[(0, 0.78, 0.5), (0, 0.5, 0.82), (0, 0.25, 0.86)], width[0.12, 0.1, 0.03], on: head, copies: 9, along[(-0.5, 0.62, 0.35), (0, 0.78, 0.55), (0.5, 0.62, 0.35)], vary: 0.3)  # a fringe along the hairline
```

`copies` is how many, 2 to 64, the line as written included. They turn about the axis through the point `around`; `axis` is its direction, `up` when left out (`axis: front` for a mane around a face). With no `spread` they go all the way round, the first on the line as written; `spread: 250` is a fan of that many degrees with the line as written in its middle.

`along[...]`, in place of `around` and `spread`, sets the copies in a row: they start on the curve through its points, evenly from its first point to its last. Each copy is the line as written, moved to its place; write the line where it starts on the curve, as the copy there. Where the curve bends the copies turn with it about `axis`, and about nothing else: a fringe written at the middle of a hairline points out of the forehead all along it, and hair over the top of a head still falls down. `both_sides` sends every other copy to the other side of the curve, as its mirror image in the plane through the curve and `axis`: a parting, the mane of a horse. A curve that runs up and down needs an `axis` across it, the way out of the shape: `axis: back` for a mane down a neck.

`vary`, 0 to 1, makes each copy its own: where it is in the fan or the row, which way it leans, how long it is (up to a third shorter) and how thick, how far it waves and where its waves fall. Left out, the copies are the same; 0.3 is tidy, 1 is wild. `seed`, a whole number, draws the same variation again in another way.

`on`, `towards` and the coil turn with each copy: a lock that lies on the head and waves along it does so all the way round. For a lock that lies flat on a shape, `towards` is a side along the surface: `right` for a line that goes down the back. The copies are one part, anchored on the line as written, and a lock has at most 384 strands in all its copies. What differs from one side to another by more than chance is another line with its own copies: a fringe is a second, shorter line, from the same crown with a few copies in the gap the fan of the back leaves over the face, or `along` the hairline. Hair that all leaves the crown needs no seam, and hair with a parting is one line `along` it with `both_sides`, whose copies leave it in turn to one side and the other; a lock drawn down one side and joined to its `mirror_x` meets its mirror head-on at the middle of the head, and a row of such pairs is a stack of arches.

## Meshes

`mesh`: a model made elsewhere (a body, a scan, a part to fit), read from a file to build on, to measure against or to sculpt further; `offset` moves a surface out or in and `keep` cuts a shape by another, which together make a piece that fits it: a shirt, a helmet, a tooth.

```
body = mesh("body.stl", height: 1.7)                 # STL, OBJ or GLB; stands on the ground, 1.7 tall
hat = sphere(at: body.top, r: 0.15)                  # its anchors work as on any part
strap = sweep(spline[body.local(-1, 0.4, 0), body.local(0, 0.4, 1), body.local(1, 0.4, 0)], radius: 0.02, width[0.08, 0.08], on: body)
chest = ellipsoid(at: body.local(0, 0.3, 0), size[0.5, 0.25, 0.5])
shirt = carve(keep(offset(body, by: 0.04), inside: chest), offset(body, by: 0.005), k: 0)
```

Left as it is, a mesh is a reference: it is drawn in grey, it is not the model and `export` leaves it out unless asked (`with_mesh: true`). It has no parts of its own: point at places of it with `body.local(u, v, w)`, `body.surface(u, v, w)` and `body.top`, and lay a `sweep` or a `lock` on it with `on: body`. `inspect` says how deep the model goes into it, or the smallest gap between them.

Worked on, a mesh is clay. An operation on the mesh itself (`figure = inflate(body, at: body.local(0, 0.3, 1), r: 0.15, by: 0.05)`, a `blend` with it, `carve(body, ...)`, `keep(body, inside: ...)`, `mirror_x`, a deformation, a brush, `hollow`, `flat_base`) makes it a part of the model like any other: drawn once, in clay, measured and exported without asking. That is how a model made elsewhere is loaded, sculpted and exported again. What `offset` makes around it, what is cut by it and what is laid on it leave it a reference. What is exported is the mesh as it is kept here: nothing of it thinner than a cell, and none of the triangles, UVs, materials or rig of the file. To dress a figure that was sculpted, build on the sculpted part and join the two at the end: `blend(figure, shirt, k: 0)`; left out of every `blend`, the sculpted figure is in nothing that is shown or exported, and a warning says so.

A mesh with a hole (a scan without a base, a body cut at the neck) still has an inside: each hole is closed with a smooth cap, and the inside ends there. A warning says when a mesh is not closed: look at it there.

The file is named between quotes, by its whole path; a short name is looked for in the folder of the scene, which for the server is its output folder. It is a file of this machine whose name ends in `.stl`, `.obj` or `.glb`: a path of the network (`\\server\share`, `//server/share`), of a device or an address (`http://...`) is refused before it is looked for. A scene reads 4 at most. `height` is how tall it is made (left out, its longest side is 2). `up` is the direction of the file that is up: Z for an STL and Y for the others when left out, so say `up: front` or `up: (0, 0, 1)` when it comes in lying down. `turn` turns it about the way up, in degrees: `turn: 180` when it shows its back. Without `at` it stands on the ground (y = 0) in the middle; `at` is where its centre goes. What `eval` answers says its size here, how many units of the file one unit is and which way was taken as up: check them with a `view` before building on it.

`mm` is how tall the thing the mesh shows really is, in millimetres: `mesh("body.glb", height: 1.7, mm: 1700)` is a person of 1.7 m, made 1.7 tall here. The scene then has a real size: `inspect` and `export` take their millimetres from it and need no height, so a shirt made on that body comes out the size of the body, whatever its own height, and a gap of 0.3 mm is 0.0003 units there. Two meshes that give `mm` have to agree on the size of a unit, and a height given to `inspect` or `export` as well has to be the one this makes: both are errors that say the numbers.

A mesh is kept on a grid of `detail` cells along its longest side: 128 when left out, 32 to 256. Nothing thinner than a cell is kept, so fingers and thin edges of a whole body round off. Each mesh takes a few seconds the first time.

`only` reads just the box around a shape of the scene, and spends the cells there: fingers come out apart where the whole body gave a mitten.

```
body = mesh("body.glb", height: 1.7)                           # the whole of it, to point at
zone = sphere(at: body.local(0.95, 0.02, 0), r: 0.12)          # around the hand
hand = mesh("body.glb", height: 1.7, only: zone, detail: 256)  # the same file, the hand alone, in fine cells
glove = carve(keep(offset(hand, by: 0.004), inside: zone), offset(hand, by: 0.001), k: 0)
```

The piece is where it is in the whole mesh and at the same size: give it the same `height`, `mm`, `up`, `turn` and `at` as the whole, which still mean the whole mesh. Read the same way, the piece stands for the whole in and just around the shape of `only`: there the views show the fine surface and `inspect` measures against it. Inside the box everything is as on the whole mesh, only finer: distances, the inside, `offset`, `keep`, `carve`, `on:`, `inspect`. Past the box the piece is not the mesh: it goes on a little, an eighth of the box, and ends flat, so an arm is a stump with a lid. Build only inside the box, cutting with the same shape (`keep(..., inside: zone)`), keep `offset` under a tenth of the box, and take anchors from the whole mesh: `hand.top`, `hand.local` and `hand.surface` are those of the stump. A box with nothing of the surface in it is an error.

Hair, fur or a mane on a head that was read is not laid on the mesh. A line laid on a real head follows everything on it: it climbs over the ears as lumps and goes into the eye sockets. Fit a smooth shape to the head, a little larger than it, lay the locks on that shape and cut the whole by the mesh:

```
body  = mesh("body.glb", height: 1.7)
skull = ellipsoid(at: body.local(0, 0.87, -0.15), size[0.125, 0.13, 0.135])   # fitted to the head in the views, a little larger
face  = ellipsoid(at: body.local(0, 0.77, 0.75), size[0.1, 0.135, 0.125])     # what the hair leaves open
locks = lock(spline[skull.top, skull.local(0, 0.5, -1.1), skull.local(0, -0.6, -1.2), skull.local(0, -1.5, -1)], width[0.02, 0.06, 0.06, 0.02], on: skull, copies: 16, around: skull.center, spread: 300, vary: 0.3)
hair  = carve(blend(carve(skull, face, k: 0.02), locks, k: 0.015), offset(body, by: -0.004), k: 0)
```

The smooth shape is also the cap under the locks, so no scalp shows between them, and the mesh moved in a little (`by: -0.004`) is carved from the hair, so the hair sinks that much into the head and the two fuse in a print. `on:` with the mesh itself is for what hugs a surface where it is smooth: a strap, a seam, a band around an arm.

`offset(shape, by: 0.04)` moves the surface out by that much; a negative number moves it in. It works on any shape, and what comes from a mesh becomes a part of the model, in clay. A mesh can be moved by about a tenth of its longest side at most. `keep(shape, inside: zone)` leaves only what of `shape` is inside `zone`. A piece that fits is the three together, as `shirt` above: the mesh moved out by the thickness of the piece plus the gap, kept where the piece is, and with the mesh moved out by the gap carved from it (`k: 0` keeps the cut clean). The gap is what the piece needs to go on: 0.2 to 0.4 mm for a printed part, so give it in units from the scale `inspect` reports.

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
- There is no rotation: an ellipsoid and a box follow the axes; for a slanted limb use `capsule` or `sweep`.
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
