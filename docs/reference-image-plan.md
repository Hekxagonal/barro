# Plan: modelling from a picture

Status: the four steps of "Order of work" are built and on `main` (2026-12-23). What was built and what differs from this text is in [status.md](status.md#modelling-from-a-picture); what the trial and the first round showed is in [evaluation-log.md](evaluation-log.md#modelling-from-a-picture). Written on 2026-12-18 against commit `da77a6e`; the scope of the first version was decided by the owner the same day (see "The first version"). Code references are by name, not by line. No prototype was made: every number below is a starting point to be tried in "Trying it without paid sessions".

## What it is for

Today the agent models from words. When the user has a picture of what they want, the agent may see it in the conversation, but Barro does not know it exists: no tool takes an image, and nothing compares the model with it. The agent estimates proportions by eye, which is where models are weakest, and has no reason to keep refining once the model "looks about right".

The case this plan is built for: the user takes their own picture of a character to an image model and asks for a 3D render of it from the front, the sides and the back. They give that sheet to the agent and ask for it in Barro. The engine then gives the agent three things:

1. the sheet itself, in the answer of the tool, so that an agent that was only given a path sees it;
2. the proportions of each view as numbers, before the first `eval`;
3. the outline of the model laid over the outline of each view, with what is missing and what is in excess, as a picture and as text that names heights, widths and parts.

The third one matters most. `docs/status.md` says that what holds the shape back is the agent, not the engine, that asking for a review of the shape changed little, and that in 50 sessions nobody asked for a silhouette. An error measured against a target is something an agent can act on.

## The first version

Decided by the owner on 2026-12-18:

- **The agent checks that the pictures are compatible** before anything is compared. It reads images well; the engine does not know a render from a drawing.
- **Four views at most and three at least,** out of front, left, right and back. The agent names each view with one of those four words. It never gives an angle.
- **The engine cuts the picture apart** when several views are in the same file.
- **One object.** A picture shows one object, or several views of the same one. Every picture of a set is of that same object.

Three of those four views always hold a front or a back together with a side, so a set that is accepted always says how deep the figure is. That is what the minimum buys.

### What it does not do

- **It is for 3D renders, not for drawings or photographs.** A render has one solid shape behind it, so its outline can be compared with the outline of a model seen from the same side. The agent decides which one a picture is. A picture that does not pass is still shown to the agent, to be modelled by eye.
- **It is not for geometric objects.** A table, a chair, a machine part: flat faces, sharp edges and exact sizes are not what Barro models, with or without a picture. That is the work of [Sculta](https://github.com/wrong-nebula/sculta), a separate engine for polyhedral parts and assemblies. The agent says so and does not write a request for such a subject (see "Objects").
- **No other angle.** A three-quarter view, a view from above or a figure turned a little are left out of the set by the agent.
- **It compares outlines only.** Eyes, mouths, creases and anything else inside the outline are still judged by the agent, looking at the sheet and at `view`.
- **It does not cut a figure out of a busy background.** The background has to be transparent or plain.
- **It does not model anything.** No part is created or moved from the picture: the agent writes the script, as today.

## How the picture gets in

A tool call carries text. An agent cannot pass on an image it was shown in the conversation, so the picture has to be **a file on the machine where the server runs**, and the agent gives its path. When the user only pasted the picture into the chat, the agent asks them to save it and say where; the description of the tool says this.

The server already reads files outside its folder: `read_scene`, for `grade`, takes a relative path from the output folder first and any other path as it is. The reference follows the same rule (but see the last item of "Open risks"), and the same care:

- only `.png`, `.jpg`/`.jpeg` (the `image` crate gains the `jpeg` feature), at most 20 MB and 8192 pixels on a side;
- an error names the path that was tried and what was wrong with it;
- the server still **writes** only inside its output folder: it saves what it understood there, under names it chooses.

## The check

The agent looks first and sets afterwards, in two calls, so that the check cannot be skipped.

`reference(file)` alone only **shows**. It answers with the picture, with a number drawn over each figure the engine found, and:

```
sheet.png, 1536 x 1024: 3 figures on a plain background, numbered from left to right. Nothing is set yet.
Look at them. They can be compared with the model only if all of this holds:
1. they are 3D renders, not drawings or photographs;
2. every figure is the same object, in the same pose;
3. each one is seen straight from the front, the left, the right or the back, with the camera level.
Name the view of each figure, in order, and "skip" for one that is from another angle:
  reference(file: "sheet.png", checked: true, views: ["front", "right", "back"])
"right" is the right-side view of `view`: the figure faces the left of the picture. In "left" it faces the right.
A set needs three or four different views; they can come from several files.
If 1 or 2 fails, do not set it: tell the user why, and model from what you see.
```

The plain background and the number of figures are the engine's own findings, because they are cheap and exact. The rest is the agent's word.

Left and right are named by **where the figure faces in the picture**, so the agent does not have to work out whose left it is.

## Tools

### `reference`, a new tool

```
reference(file: "sheet.png")                                                    # look
reference(file: "sheet.png", checked: true, views: ["front", "right", "back"])  # set
reference(file: "left.png", checked: true, views: ["left"])                     # add from another file
reference(clear: true)
reference()                                                                     # what is set
```

| Parameter | Meaning |
| --- | --- |
| `file` | The picture. A relative path is looked for in the output folder first. |
| `checked` | The agent's word that the figures pass the check. Needed to set. |
| `views` | One word for each figure found, from left to right: `"front"`, `"left"`, `"right"`, `"back"` or `"skip"`. |
| `clear` | Forget the whole set. |

A view that is set again replaces the one before. The set is whole with three or four views; until then `match` does not compare.

A call that sets answers with:

- **an image**: each figure as cut out, next to the outline read from it, black on white, under its name;
- **the proportions** of each view, with the height of the figure as 1:

  ```
  set: front, right, back (from sheet.png). The set is whole: compare with `view`, `mode: "match"`.
  front: 0.78 as wide as it is tall
  width at each tenth of the height, from the top:
    1.0-0.9: 0.52 in 2 pieces (0.20 and 0.21, 0.11 apart)
    0.9-0.8: 0.61
    ...
    0.1-0.0: 0.44 in 2 pieces
  widest at 0.55 of the height (0.78); narrowest between top and bottom at 0.38 (0.30)
  right: 0.64 as deep as it is tall
    ...
  ```

  "In 2 pieces" is what tells ears and legs from a body: count the runs of figure in the middle row of the band. The back is not listed when the front is set: its outline is the same one, mirrored.

- **how well the views agree with each other** (see "One object"), when they do not.

With one or two views it ends with `2 of at least 3 views set: front, right. Add a left or a back view.` instead.

The set belongs to the session, not to the scene: it is kept in `State` of the server, not in `barro-core`, and is not part of a revision. `history` does not touch it.

The server saves each outline as read in the output folder, as `reference-front.png` and so on, so that a person can look at them later and `eval/` can use them.

### `view` with `mode: "match"`

One image with one tile for each view of the set, in the order front, right, back, left, the model drawn from that side. In each tile:

- **grey**: reference and model agree;
- **red**: the reference has figure here and the model does not (clay is missing);
- **blue**: the model has figure here and the reference does not (clay in excess).

And in text:

```
overlap: front 0.71, right 0.64, back 0.70 (1.00 is the same outline). The reference is laid over the model 1.84 tall.
where they differ most, by height in the model (y):
front
  y 1.55 to 1.84: the reference is 0.62 wide in 2 pieces, the model has nothing: missing, above `head`
  y 0.00 to 0.25: the reference is 0.80 wide in 2 pieces, the model 0.78 in 1 piece: the legs are not apart
right
  y 0.60 to 0.90: the reference is 0.70 deep, the model 1.02: 0.32 in excess, mostly `belly`, towards the back
back: as the front
```

- **Heights and sizes are in model units,** the ones the agent writes in the script. Sizes are widths (X) in the front and back views and depths (Z) in the side views, and the text uses those words.
- At most five lines for a view, the largest differences first, and only bands that differ by more than 0.04 of the height. Under that: `the outlines agree at every height`.
- In a side view a difference also says **towards the front or the back** of the model, from where the red or blue pixels lie.
- **Which part:** for a band in excess, the part that covers most of the blue pixels; for a band with clay missing, the part nearest to the red pixels. `Program::mix` gives blended values; a query for the leading part at a point is added next to it (see "Code").
- A view whose differences repeat those of its opposite (back and front, left and right) is answered with `as the front`, so that the agent does not read the same defect twice.
- `mode: "match"` with `part` or `focus` is an error: it compares the whole model.

### Errors

| Case | Message | Fix |
| --- | --- | --- |
| no file at the path | ``error: no picture at <path>`` | ``give the path of a PNG or JPEG file on this machine; if the user pasted the picture into the chat, ask them to save it and say where`` |
| not a picture, or too large | ``error: <path> is not a PNG or JPEG picture`` / ``is too large (N MB; the limit is 20)`` | ``export it as PNG, at most 8192 pixels on a side`` |
| background not plain | ``error: the background of <file> is not plain, so the figures cannot be cut out`` | ``ask for the renders on a plain white background, without a floor or shadows`` |
| nothing is figure | ``error: no figure found in <file>: it is all background`` | the same |
| a figure is cut by the border | ``error: figure 3 of <file> touches the border on the right, so part of it is missing`` | ``use a picture that shows every figure whole, with background around it`` |
| more than four figures | ``error: <file> has 6 figures; a set has four views at most`` | ``crop the picture to the front, side and back views of one object`` |
| `views` without `checked`, or the other way round | ``error: setting a reference needs `checked: true` and `views` `` | ``look first with reference(file: "sheet.png"), then name the view of each figure`` |
| wrong number of words | ``error: <file> has 3 figures and `views` names 2`` | ``give one word for each figure, from left to right; "skip" leaves one out`` |
| unknown word | ``error: unknown view `three-quarter` `` | ``use "front", "left", "right" or "back", or "skip" for a figure seen from another angle`` |
| the same view twice in one call | ``error: `views` names "front" twice`` | ``each figure is a different view; if two show the same side, skip one`` |
| `mode: "match"` with no set | ``error: no reference is set`` | ``look at a picture first: reference(file: "sheet.png")`` |
| `mode: "match"` with one or two views | ``error: the reference has 2 views (front, right) and needs 3`` | ``add a left or a back view with `reference`, or go on without comparing`` |

## Cutting the picture apart

In a new module of `barro-render`, `outline.rs`. A `Mask` is a grid of booleans with a width and a height.

1. Scale the picture down so that its longer side is 1024.
2. **Figure or background.** If the picture has an alpha channel and at least 2% of the pixels are below half alpha: figure is alpha at or above half. Otherwise the background is the median colour of the pixels on the border; if more than 15% of the border pixels are farther than the threshold from it, the background is not plain: error. Figure is every pixel farther than the threshold (32 of 255, as the largest difference among the three channels).
3. **Connected shapes** (4 neighbours). Drop specks under 0.5% of the largest.
4. **Group shapes into figures.** A floating part (a detached eyebrow, a prop) must stay with its figure, and two views must not merge. Shapes whose columns overlap, or lie closer than 2% of the width of the picture, are one figure. What remains are the figures, ordered from left to right.
5. A sheet in two rows is not handled: when figures overlap in columns but are clearly one above the other (their rows do not overlap), the answer of the look says `the figures are in 2 rows; give one row in each file`.
6. Holes stay holes: the gap between two legs is part of the outline.
7. Refuse a figure that touches the border; refuse more than four figures.
8. Each figure is cropped to its own mask.

**From the model** (`Mask::from_program`): the existing silhouette render, at 512 pixels and one sample a pixel, read back as booleans. `View` gains `Back` and `Left`, the mirror images of `Front` and `Side`; they are not part of `View::GRID`. No other rendering code.

## One object

The agent says that every figure is the same object. The engine can check part of that for nothing, because of what the four views are:

- **the back is the front mirrored, and the left is the right mirrored.** When both of a pair are set, their overlap after mirroring says how much the picture agrees with itself;
- **every view is as tall as the others,** and a part that sticks out at some height in one view exists at that height in the others.

The answer of a set reports it when it is poor: `the front and the back of the picture do not agree well (0.86 after mirroring): expect differences of that size that are not errors of the model`. Image models draw each view on its own, so this will happen; the number tells the agent how closely the outline is worth chasing. What counts as poor is found in the trial.

It also catches a side named the wrong way round: when a side view agrees with the model clearly more after mirroring (more than 0.05 of overlap) in `match`, one line says `the right view agrees more as "left" (0.78 against 0.64): if the figure in it faces the right of the picture, set it again as "left"`. The engine never renames a view by itself.

## Laying one over the other

The model is relative and the picture has no units, so the comparison has to choose a scale and a place. A model that still lacks its ears is shorter than the reference; matching the boxes would stretch the reference and put every band at the wrong height. So the engine looks for **the placement where the outlines agree most**, and it is **one placement for all views in height**: the model has one height, so every view shares the scale and the vertical shift, and only the sideways shift is free in each.

1. Bring every figure of the set to the same height (the median of their heights in the picture corrects for a sheet drawn unevenly; a figure more than 10% off is named in the answer of the set).
2. Start with the heights matched to the model, bottoms together, centres of area on the same column.
3. On copies of the masks scaled to 128 pixels tall, try scales from 0.7 to 1.4 of that start (15 steps) and vertical shifts of up to 0.15 of the height (steps of 2 pixels). For each, every view takes its best sideways shift. Keep the pair with the largest sum of overlaps, where an overlap is the area both cover divided by the area either covers.
4. Refine once around the best one with steps of half the size.

It is a fixed search over 128-pixel masks: some milliseconds, and the same answer every time. Ties go to the placement closest to the start.

The scale found is reported (`laid over the model 1.84 tall`), so the agent knows how tall the finished figure should be in its own units.

**The overlap is a number from 0 to 1** for each view. A model compared with its own outlines gives 1.00 (a test). What a good value is has to be found by trying; the text does not call any value good or bad until then.

## How agents learn it

The language does not change, so `spec.md` stays as it is.

- **The description of `reference`**, which has its own 4096 characters: what it is for, that the picture is a file on the server's machine and what to do when it only exists in the chat, the check and what to do when it fails, the four words and how left and right are told apart, three views at least, and that the outline says nothing about what is inside it.
- **The description of `view`**: add `"match"` to the modes, in one clause.
- **`INTRO`**, in step 2 of "How to work", one sentence: with a reference set, `mode: "match"` shows where the outline is off. It is at about 1600 of the 2048 characters its test allows; the tests on length decide.
- **`skills/barro/SKILL.md`**, a short section "From a picture":
  0. Before anything: is the subject an organic shape? For a geometric object (a table, a chair, a machine part) say that Barro is not the tool and name Sculta; go on only if the user wants a soft version of it.
  1. Look with `reference(file)` and make the check. When it fails, or there are fewer than three views, tell the user what is needed and offer the request below; meanwhile model by eye if they want.
  2. What to ask an image model for: a request written for this case from the example of "The request for an image model", below. Find out first what the model is for (a piece to print keeps the pose of the picture; a model for a game gets an A-pose), keep every point of the first list, adapt those of the second. For an object that the picture shows folded or closed, suggest once that it be asked for opened, say why, and follow what the user decides.
  3. Say to yourself what the subject is and what the outline cannot tell: every feature inside it.
  4. Take the proportions of the first masses from the numbers of `reference`, not from the look of the picture: widths from the front, depths from the side.
  5. `view` with `mode: "match"` after the masses and after each round. Fix the largest difference first.
  6. Stop chasing the outline when the lines of difference are gone, or when what is left is of the size the views disagree with each other. Then do the inside, by eye, as always.

  Do not write this section before the trial below has shown what the numbers look like on real sheets.

## The request for an image model

Written with the owner on 2026-12-18. **It is an example for the agent, not a text to hand over as it is.** It is used when a picture does not pass the check and the user wants to know what to ask an image model for: the agent writes the request for that case, from this example, and gives it to the user to paste next to their own picture. The skill carries the example and, more important, the two lists after it: what the agent must keep and what it adapts. It has not been tried on any image model yet: step 2 of the trial does that, and changes the words that do not work.

The example is the request for a character meant for a game or for further work in another program, hence the A-pose.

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

### What the agent keeps in every request

These are what the engine needs to cut the sheet apart and compare it. A request without one of them gives a sheet that is refused or that misleads.

| Part of the request | What it serves in the engine |
| --- | --- |
| a 3D render of one object, the same in every view | the check; outlines of different shapes cannot all be matched |
| views only from the front, a side and the back, each turned by exactly 90 degrees | only these four sides are compared |
| a side view named by where it faces | facing the left edge is the view the plan calls `right`, the side view of `view` |
| orthographic and level camera | the views of Barro have no perspective |
| one row, space between the views, a margin | figures that touch are cut out as one, and one that reaches the border is refused |
| same baseline and same height | the placement shares one scale and one height among the views |
| the same pose in every view | whatever the pose is; a pose that changes from view to view is a different outline |
| one mid-tone colour on pure white | figure and background are told apart by colour; a white or very light part would be read as background |
| no floor, no shadows, no text | a contact shadow or a label is read as part of a figure, or makes the background fail |

### What the agent adapts

The agent finds out what the model is for, from the conversation or by asking, before it writes the request.

| Point | How it changes |
| --- | --- |
| **Pose** | **A piece to print: the pose of the user's picture, kept as it is.** The pose is the piece. The request then says "exactly the pose of the reference" in place of the whole POSE block. **A model for a game, or one to be posed later: an A-pose,** as in the example. |
| Number of views | Three as in the example, or four with the left side. Opposite views have the same outline mirrored, so the fourth adds nothing to the comparison; ask for it when the two sides of the subject look different, for the agent's own eyes. |
| Style | The example asks for a simplified cartoon, the style Barro aims at (`docs/status.md`). When the user asked for a realistic figure, the STYLE block says so instead. |
| How much is simplified | Hair, fur, clothes and props: merged into the body by default. Keep one as a solid piece when it is what the user cares about (a hat, a sword held against the body). |
| What to keep recognisable | The last line of STYLE names the features of this subject: a trunk, horns, a shell. |
| The subject | "Character" becomes whatever it is: a creature, a vehicle, an object. For something that is not a figure the request changes more than a word: see "Objects", below. |
| Shape of the image | 3:2 for three upright figures; wider for four views or for a long animal. |

For a kept pose the request adds two things, because the outline alone is harder to read:

- limbs held against the body or crossing it are not in the outline at all, so the agent expects less from `match` there and says so to the user; when the pose allows it, the request asks for "a small visible gap wherever a limb comes close to the body";
- for printing: "thick enough to print, nothing thinner than a finger of the character, standing firmly on its own feet or on a flat base". Thin and hanging parts are what `inspect` lists later.

### Objects

Decided by the owner on 2026-12-18: **Barro is for organic shapes, also among objects.** A jacket, a shoe, a plush toy, a fruit, a cushion, a rock: soft or rounded things. An object made of flat faces and straight edges (a table, a chair, a shelf, a bracket, a gear) is not recommended in Barro, and the agent does not adapt the request for it. It tells the user, in a line, that Barro would give a soft, rounded version of it, and that Sculta (<https://github.com/wrong-nebula/sculta>) is the engine for that kind of shape. If the user wants the soft version all the same, a cartoon chair for a toy scene, the agent goes on.

Sculta is a separate project with its own tools; its README does not speak of reference pictures, so the agent points to it and promises nothing about how a picture is used there. Nothing in Barro calls it or depends on it: this is one sentence in the skill.

A mixed subject is judged by what dominates: a character holding a box is a character; a lamp with a round shade on a straight stand is the user's call.

The example is written for characters. For an organic object the agent rewrites these parts and keeps the first list whole:

- **The words.** "Character turnaround sheet" becomes "three orthographic views of this object"; heads and feet become "top" and "bottom"; the last line of STYLE names what makes this object recognisable.
- **Which side is the front.** An object may have none. The agent picks the side that shows most of it, says so in the request ("FRONT view: the side with the zip") and tells the user which one it took.
- **How it stands.** "Resting on the same invisible baseline, the way it stands when in use", or hanging, for what does not stand.
- **POSE becomes ARRANGEMENT: how the object is laid out.** This is the pose of an object, and it decides what can be modelled at all. A jacket photographed folded would be modelled as a folded bundle; what the user most likely wants is the jacket.

  So, when the picture shows the object folded, closed, rolled, crumpled or packed, **the agent suggests asking for it opened**: a jacket as if worn on an invisible body, sleeves held a little away from the sides, the way an A-pose opens a character; a rolled scarf laid out; a closed bag standing filled. It says in one line why: the outline of the opened object shows its parts, and the model comes out in the arrangement of the sheet.

  **It is a suggestion, and the user decides.** Someone may want the folded jacket, as a prop or as a piece to print. The agent asks once, and writes the request for the answer it gets: "opened as if worn" or "exactly as arranged in the reference". When the purpose already answers it (a model of the folded pile for a shop scene), it does not ask.

  An ARRANGEMENT block for the jacket, opened:

  ```text
  ARRANGEMENT
  - The jacket as if worn by an invisible body standing upright: shoulders level, front closed, hanging straight and symmetrical.
  - Sleeves straight, held about 40 degrees away from the sides, with a clear gap between each sleeve and the body of the jacket.
  - Not folded, not crumpled, not lying flat, no hanger, no mannequin, no person.
  - Filled out as if there were a body inside: a solid, thick form, with no view into the inside through the neck, the cuffs or the hem.
  ```

- **Solid, always.** Barro makes one solid shape. Cloth, shells, cups and anything thin or hollow are asked for as a thick, filled form, as in the last line above, and the agent tells the user that the model will be solid.

### Why an A-pose, when it is one

- The gap between each arm and the torso, and between the legs, is what shows in the front outline where a limb starts, how thick it is and how long.
- In the side view a lowered arm stays mostly behind the torso and the profile shows the body; in a T-pose it points at the camera and becomes a lump on the shoulder.
- Image models deform a cartoon figure, with short arms and a big head, more in a T-pose.
- It is the pose other programs expect of a character that will be posed.

An arm at an angle, in an A-pose or in any pose, needs no rotation of parts: a limb is a `sweep` along points.

### When the sheet comes back wrong

Image models often add labels and a shadow all the same. The skill gives the follow-up to send: *remove all text and all shadows, keep everything else identical.* And it says to make two or three sheets and keep the one whose views agree most.

## Code, by crate

**`barro-sdf/src/program.rs`**

- `Program::leading_part(p) -> Option<PartId>`: the part with the largest share at `p`, computed the way `mix` computes shares. Not a new instruction and not a change to the field, so the shader and `Program::bytecode` are not touched. A test: away from any fillet it is the part of the nearest shape; on the plane of a `mirror_x` pair either side is accepted.

**`barro-render`**, with `image` gaining `jpeg`

- In `lib.rs`: `View::Back` and `View::Left`.
- `outline.rs` (new):
  - `Mask`, `figures(&DynamicImage) -> Result<Vec<Figure>, OutlineError>` (each with its mask and its box in the picture), `Mask::from_program(&Program, View)`;
  - `fit(set: &[(View, &Mask)], program) -> Placement` (scale, vertical shift, a sideways shift and an overlap for each view);
  - `profile(&Mask) -> Vec<Band>`, for the answer of a set;
  - `agreement(set) -> Vec<(View, View, f32)>`, for "One object";
  - `differences(...) -> Vec<Difference>`: bands in model units with the part to name;
  - `draw_figures`, `draw_set` and `draw_match`, the three images.
- `OutlineError` is a plain enum; the texts of the table above come from one function in this module, so that the server and the CLI say the same.

The renderer keeps reading the SDF program only. It learns nothing about the language or about MCP.

**`barro-mcp/src/main.rs`**

- `State` gains `references: Vec<Reference>`, four at most (the view, the mask, the file name).
- The tool `reference`; it goes through `run`, so `session.jsonl` records it.
- `view`: `"match"` is handled before `Mode::from_name`, which stays the list of ways to draw the surface; the error for an unknown mode names five.
- `crates/barro-mcp/tests/stdio.rs`: look at a sheet of three figures written by the test and get the check with nothing set; set it; read the proportions; ask for a match; clear it. The errors for a missing file, for `views` without `checked`, for a wrong count of words and for `match` with two views. Nothing is printed to standard output outside the protocol.
- The test on `CLIENT_LIMIT` already covers every tool description.

**`barro-cli`**

- `barro run scene.barro --reference sheet.png=front,right,back --view out.png --mode match` draws the same image and prints the same text. On the command line it is the person who has made the check.
- `barro run scene.barro --turnaround sheet.png` draws the model from the front, the right, the back and the left in one row, in clay on a plain background: a sheet with a known answer, for the tests and the trial.
- `--help` names both.

**`barro-core`, `barro-viewer`, `barro-lang`, `barro-mesh`, `barro-inspect`**: no change.

## Tests

`barro-render`:

1. A drawn disc on a transparent background and the same disc on a plain colour give the same mask.
2. A gradient or a noisy background is refused; a figure that touches the border is refused; an empty picture is refused; five figures are refused.
3. A sheet of three figures is cut into three, from left to right; a figure with a small floating part next to it stays one figure; two rows are reported as such.
4. A ring keeps its hole.
5. `Back` and `Left` are the mirror images of `Front` and `Side`.
6. The turnaround of a model against the same model: every overlap at least 0.99, no difference listed, and the views agree with each other.
7. The same model with one part removed (`remove(ears)`): the placement still lines up the rest, and the first difference listed is in the band of the ears, as clay missing.
8. A model scaled by 1.3 and moved against the sheet of the original: overlaps at least 0.98; the search undoes both.
9. A belly made deeper: listed in the right view only, as excess towards the front, and names the belly.
10. A sheet named with left and right swapped gets the line that says so; one named correctly does not.
11. `fit` gives the same placement on two runs.

`barro-mcp`: the stdio test above.

Then the three checks of `AGENTS.md`. The viewer page is not changed, so no browser check is needed for this plan.

## Trying it without paid sessions

Build apart if an evaluation may be using `target/release`, as for the fillet. Work in `eval-runs/reference/`, on copies of saved scenes.

1. **Known answer.** Draw the turnaround of a saved scene, such as the mouse of `spot-opus`, and use it as the reference for: the same scene (expect 1.00), the mouse of `spot-sonnet`, and the same scene with one part removed, one part fattened, one part made deeper and the head moved up. This shows what the overlap is worth: how far a clearly different mouse is from 1, and how far a small defect is.
2. **Real sheets.** The case of this plan, end to end: take five pictures of cartoon characters that the project may keep, ask an image model for the turnaround, three with the request of the example (A-pose) and two with the pose kept, and look at what comes back. Add one object, a jacket, asked for opened and asked for folded. How many sheets have a plain background, how many are cut apart well, how well front and back agree, how even the heights are. This step decides most of the thresholds and whether the request needs other words. Then model one by hand with the CLI, following only the text of `match`, and count the rounds until the lines are gone.
3. **Sheets that should not pass.** A sheet with a shadow under each figure, one with a three-quarter view among the others, one where the views are of visibly different characters, a flat drawing, a photograph. The first is the engine's to refuse; the others are the agent's.
4. **The check, by an agent, at no cost of a round:** in a normal session with the server connected, give the agent the sheets of steps 2 and 3, one at a time, and write down what it answers and how it names the views. For the ones it rejects, ask it for a request for an image model, once for a piece to print and once for a game model, and check each against the list of what to keep.
5. Time `--mode match` against `--mode silhouette` on the same scene.

**The owner looks at the sheets and at the texts** and decides whether the differences listed are the ones a person would name. Only then is the section of the skill written, with the values seen here.

## Evaluation

For a paid round, which is run only when asked and after saying what it costs:

- `eval/requests-reference.txt`, one request a line with its sheet and the true views: `a mouse | references/mouse.png=front,right,back`. `eval/run.py` copies the picture into the folder of the session and adds to the prompt `Pictures of it are in <name>`, without the views: naming them is part of what is measured. The sessions stay isolated; they have no tool to read a file, which is why `reference` returns the picture.
- The list also has sheets that should not pass, to count how often the check is right.
- `TOOLS` in `run.py` gains `reference`.
- `barro eval-report` counts, for each session, whether a set was made, whether the views were named as in the list, how many times `match` was asked and the overlap of the exported model in each view. It is a count, not a grade: shape is still graded by a person with `eval/rubric.md`, and the sheet of `eval/grade.py` shows the reference in the first column.
- **The pair to compare:** the same requests, model and skill, with the sheets and the tool against the same requests in words only. The words-only round can also be measured against the sheets afterwards, at no cost, which gives the overlap an agent reaches without the feedback.
- A first list made with `--turnaround` from hand-made scenes has a target the engine is known to reach; a second one, from sheets of an image model, is the real case.

This is a new series: do not compare its grades with the cartoon rounds.

## Order of work

1. `outline.rs`, the two views, `leading_part`, the CLI flags, the tests. Then the trial, and the owner's decision on the pictures.
2. The tool, the mode of `view`, the stdio test, the descriptions and `INTRO`.
3. The section of the skill.
4. `eval/run.py`, the report and the request list. A round only when the owner asks.

Done when the checks pass, the trial was looked at by the owner, and `docs/status.md` says where it stands.

## Left out

- **Any other angle:** three-quarter, from above, or an angle in degrees given by the agent. It was planned and dropped for the first version: an agent reads an angle to within tens of degrees, and everything `match` says would rest on it.
- **One or two views.** A single front picture gives no depth. If it is wanted later, the question is what to say about depth, not how to compare.
- **Drawings and photographs as references.**
- **A sheet in several rows,** and a picture with more than one object.
- **A perspective camera.** The request asks for none; a sheet drawn with a close wide lens will not match well and nothing detects it.
- **The reference in the live viewer.** The viewer only listens to the core's events, and the set lives in the server. Showing it there means either an event of the core that carries a picture or a second channel into the viewer: decide when someone misses it.
- **Cutting the figure out of any background.** It needs a segmentation model; the engine stays without one.
- **Comparing the inside**: edges, eyes, shading.
- **Building parts from the outline** (a body of revolution from the profile, limbs from the pieces). It may come later, as a suggestion in text; it is a different plan.
- **A picture from a URL or as base64 in the call.**

## Open risks

- **The views of a generated sheet are not one object.** An image model draws each view on its own: an ear changes size, the head sits higher in the side view, the pose shifts. The front and the side then cannot both be matched, and the agent may fix one and spoil the other. The agreement number and the advice to stop at that size are the guard; step 2 of the trial shows how bad real sheets are. This may be the main limit in real use.
- **The check rests on the agent's word.** A model may call a clean drawing a render, pass a slightly turned figure as a front view, or answer yes to get on with the task. The cost is a comparison that misleads, not a failure anyone sees. The evaluation list has sheets that should not pass for this reason.
- **A kept pose is the hard case, and it is the one for printing.** Limbs follow any line as a `sweep`, but there is no rotation of parts (see `docs/status.md`): a tilted head, a twisted torso or a leaning body has to be built in place, and nothing shows that agents can. A pose that is not symmetrical also loses `mirror_x`, so every limb is written twice and the two sides can drift apart. And where limbs cross the body the outline says nothing. The trial models one sheet in a kept pose by hand, to see how far `match` carries; the first evaluation list should have both kinds.
- **Even organic objects are further from what Barro does well than characters.** The engine joins rounded masses smoothly; a jacket is cloth with folds, a collar and thin edges, and the cartoon recipes of the skill say nothing about it. The request can make the sheet readable; it does not make the object easy to model. No round has asked for an object, so the trial tries one (the jacket, opened and folded) before the skill promises anything about objects.
- **Where organic ends is a judgement of the agent.** A teapot, a helmet, a car in cartoon style: rounded, but with edges that matter. The agent may send away a subject Barro would do well, or accept one it does badly. The skill gives the two lists of examples above and leaves the rest to the user's answer.
- **The agent writes the request, so it can write a bad one.** It may drop a point the engine needs or keep the A-pose for a piece to print. The list of what to keep is the guard; step 4 of the trial also asks the agent for a request for each purpose and reads them.
- **The agent may chase the number.** An outline can match while the face is wrong, or the agent may spend its rounds on the last hundredths. Hence no value is called good in the text, the differences are cut at 0.04, and the skill says when to stop. A round shows whether that is enough.
- **Cutting apart can go wrong.** Figures that touch each other on the sheet become one; a prop far from its figure becomes a figure. The numbered picture in the answer of the look is there so that the agent and the person see it at once; the fix is another picture, not a parameter.
- **The best fit can settle on the wrong place** when the model is still far from the reference (one ball against a whole figure). The first match is then of little use; the proportions of `reference` are what guides the first masses. Try it in the trial with a model of two parts.
- **Thresholds on real pictures.** JPEG noise, soft shadows, anti-aliased edges and a floor line will break the plain-background rule in ways the tests do not show.
- **Naming the part can mislead.** The part nearest to missing clay is not always the one to change: missing ears are "above `head`", and the fix is a new part. The text says where, not what to do.
- **Reading files anywhere on the machine** is what `grade` already does, but pictures are a wider door than scenes: a path taken from an untrusted request could make the server open any image the user can read and show it to the agent. If that is not acceptable, limit `reference` to the output folder and to folders given with a new `--reference-dir` when the server starts. A decision for the owner before step 2 of the work.
