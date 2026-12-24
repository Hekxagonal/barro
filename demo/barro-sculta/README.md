# Barro and Sculta: an elephant head on a wall plate

Two engines, one print. [Barro](../../README.md) models the organic figure, an elephant head whose trunk is a hook. [Sculta](https://github.com/wrong-nebula/sculta) models the precise part that holds it: a wall plate with a seat, a screw hole and two keyholes. They exchange files only: Barro writes a GLB, Sculta loads it.

![The head on its plate, as it hangs](renders/on-wall.png)

## What is here

| File | Made by | What it is |
| --- | --- | --- |
| `reference/elephant-sheet.png` | an image model | the turnaround sheet the head was modelled from |
| `elephant.barro` | hand | the head, upright, face to +Z, the wall at z = 0 |
| `to_print.py` | hand | turns that scene by 90 degrees about X, so that it lies on its back |
| `elephant-print.barro` | `to_print.py` | the head as it prints; do not edit |
| `mount.sculta` | hand | the plate, the pocket cut into the head, and the contracts |
| `build.sh` | hand | every command below, in order |
| `out/elephant-head.{glb,stl,3mf}` | Barro | the head as Barro left it, 74 mm tall on the bed |
| `out/wall-plate.{3mf,stl}` | Sculta | the plate |
| `out/elephant-head-seated.{3mf,stl}` | Sculta | the head with its pocket and pilot hole |
| `out/assembly.{glb,3mf}` | Sculta | both, seated |
| `out/barro-inspect.json`, `out/sculta-strict.json` | both | what each engine measured |
| `renders/` | both | the pictures |

`out/` is not in the repository: `build.sh` makes it.

## Reproduce

From this folder, with Rust, Node and Python installed:

```
bash build.sh
```

It runs, in this order:

```
# Barro: check the sheet, compare the model with it, look at it
cargo run --release -q -p barro-cli -- reference reference/elephant-sheet.png --views front,right,back
cargo run --release -q -p barro-cli -- run elephant.barro --mode match --reference reference/elephant-sheet.png=front,right,back --view renders/barro-match.png --size 400
cargo run --release -q -p barro-cli -- run elephant.barro --view renders/barro-head.png

# Barro: lay it on its back, check it for printing, export it
python to_print.py
cargo run --release -q -p barro-cli -- run elephant-print.barro --inspect --height 74 > out/barro-inspect.json
cargo run --release -q -p barro-cli -- run elephant-print.barro --height 74 --export out/elephant-head.glb
cargo run --release -q -p barro-cli -- run elephant-print.barro --height 74 --export out/elephant-head.stl
cargo run --release -q -p barro-cli -- run elephant-print.barro --height 74 --export out/elephant-head.3mf

# Sculta: read the file from Barro, then build and check the assembly in strict mode
npx -y sculta-3d@0.5.0 inspect --unit mm out/elephant-head.glb
npx -y sculta-3d@0.5.0 eval --strict --scene --critique --profile print --out out/assembly.glb,out/assembly.3mf --render renders/assembly.png --size 1024 mount.sculta
```

`build.sh` then exports each piece alone and renders the other pictures.

## What was measured

Barro built from this repository at commit `c2a4205` (the comparison with a picture is newer than the 0.1.0 release, so build it from source) and Sculta 0.5.0 (`sculta-3d` from npm, its WASM build).

**The head against its sheet.** Overlap of the outlines: front 0.96, right 0.91, back 0.96.

**The file from Barro, read by Sculta** (`sculta inspect --unit mm out/elephant-head.glb`):

```
V=50002 F=100000 WT=ok NM=0 B=0 g=0 vol=148308.625 size=[101.63,100.40,74.00]
```

Watertight, no non-manifold or open edges, one closed surface, in millimetres, flat back on z = 0. Nothing had to be repaired or remeshed.

**The assembly in strict mode** (`sculta eval --strict`, exit code 0, `boolean_approximate: false`):

```
head:  V=50240 F=100476 WT=ok NM=0 B=0 g=0 vol=141771.651 size=[101.63,100.40,74.00]
plate: V=602   F=1204   WT=ok NM=0 B=0 g=1 vol=87321.795  size=[110.00,112.00,12.00]
```

- The pocket and the pilot hole were cut into the mesh from Barro by Sculta's own boolean: 6,537 mm3 out of 148,309, which is the pocket (26.5 x 44.5 x 5.5 mm) plus the hole.
- Contact: the flat back of the head lies on the face of the plate, distance 0.000 mm. Lifted by 0.1 mm the distance reads 0.100 mm, so nothing else touches first.
- Fit: the boss has 0.25 mm of room on each side by design; measured 0.245 mm, and 0.049 mm after pushing the head 0.2 mm sideways.
- The two parts share no volume, although the lint prints `PART_INTERSECTION ... parts volumetrically interpenetrate (intended: seated)` and `clearance` answers `INTERSECTING`: Sculta reports faces that only touch in the same way. The volume in common is 0.000 mm3; with the head pushed 0.1 mm into the plate the same command gives 268.638 mm3. To measure it:

  ```
  (cat mount.sculta; echo 'both = head | intersect(plate)'; echo 'volume(both)') | npx -y sculta-3d@0.5.0 eval --no-strict --scene -
  ```

  It answers `+both (vol=0.000)` and warns that `both` is empty, which is the point; `--no-strict` is there because strict mode refuses an empty part.
- Whole assembly: 110.0 x 113.25 x 81.0 mm, 229,093 mm3.
- The plate has one through hole (the screw) and two keyholes that stay closed towards the head: 4 section loops at z = 1 and z = 4, 2 at z = 6.5.

## Axes and units

| | Up | Unit |
| --- | --- | --- |
| Barro script | +Y | free; `--height` sets the millimetres |
| Barro GLB | +Y | metres |
| Barro STL and 3MF | +Z | millimetres |
| Sculta | +Z | `units("mm")` in the script |

`load("out/elephant-head.glb", yup=true)` turns the GLB to Z-up and to the unit of the scene; `mount.sculta` asserts the size right after loading, so a wrong unit or axis stops the script. In Sculta, +Y is the top of the head and +Z points away from the wall.

## What did not work, and the ways around it

- **Barro has no rotation and its print checks take +Y as up.** A wall piece is compared with its sheet upright and printed lying down, so one scene could not serve both. `to_print.py` rewrites the points, sizes and directions of the upright scene; the wall of the upright scene is a sphere of radius 300 carved out, because `flat_base` only cuts across Y.
- **Barro's server was not reachable over MCP** in the session that made this, so the model was built with the command line (`barro run`, `barro reference`). Everything the demo needed was there.
- **The trunk prints with supports.** `inspect` still lists one place that starts in mid-air, the bend of the trunk, 35 mm above the bed; it follows the sheet, so it was left. It notes supports under the trunk (244 mm2) and under the ears (154 mm2).
- **The layers run across the trunk** when the head prints on its back. It is a hook for keys or a headset, not for a coat.
- **In Sculta, `assert` takes one comparison** (no `and`), and `connected([plate, head])` was refused with "expected mesh", so the seat is asserted with `clearance(plate, head)`, which answers `INTERSECTING (min_dist=0.0000)` for two parts that only touch.
- **Nothing here was printed.** The fit of 0.25 mm and the M4 pilot hole of 3.4 mm are untested on a printer.

## Assembling it

Print `out/wall-plate.3mf` with the wall face down and `out/elephant-head-seated.3mf` on its flat back, with supports under the trunk. Press the head onto the boss and drive an M4 x 16 screw from the wall side. Hang the plate on two screws 72 mm apart.

## Licences

Barro is Apache-2.0 and Sculta is GPL-3.0-or-later. No Sculta code is in this repository: the demo calls its published package and keeps only a script written for it and the files it produced.
