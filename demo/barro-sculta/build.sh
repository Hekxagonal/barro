#!/usr/bin/env bash
# Rebuilds everything in out/ and renders/ from the two scripts.
# Run from this folder: bash build.sh
set -euo pipefail
cd "$(dirname "$0")"

BARRO="${BARRO:-cargo run --release -q -p barro-cli --}"
SCULTA="${SCULTA:-npx -y sculta-3d@0.5.0}"
SHEET=reference/elephant-sheet.png
mkdir -p out renders

# 1. Barro: the head, upright, against its reference sheet
$BARRO reference $SHEET --views front,right,back
$BARRO run elephant.barro --mode match --reference $SHEET=front,right,back --view renders/barro-match.png --size 400
$BARRO run elephant.barro --view renders/barro-head.png

# 2. Barro: the same head lying on its back, checked for printing and exported
python to_print.py
$BARRO run elephant-print.barro --inspect --height 74 > out/barro-inspect.json
for ext in glb stl 3mf; do
  $BARRO run elephant-print.barro --height 74 --export out/elephant-head.$ext
done

# 3. Sculta: what it makes of the file from Barro, before anything is done to it
$SCULTA inspect --unit mm out/elephant-head.glb

# 4. Sculta: the plate, the pocket cut into the head, the contracts, all in strict mode
$SCULTA eval --strict --scene --critique --profile print \
  --out out/assembly.glb,out/assembly.3mf \
  --render renders/assembly.png --size 1024 mount.sculta
$SCULTA eval --strict --scene --critique --profile print --json mount.sculta > out/sculta-strict.json
$SCULTA render --strict --scene --view iso --size 1024 --out renders/assembly-iso.png mount.sculta
$SCULTA render --strict --scene --view right --size 1024 --out renders/assembly-side.png mount.sculta

# 5. Sculta: each piece alone, on the bed, for the slicer
(cat mount.sculta; echo 'del("head")') \
  | $SCULTA eval --strict --out out/wall-plate.3mf,out/wall-plate.stl --draw renders/wall-plate.svg -
(cat mount.sculta; echo 'del("plate")'; echo 'head = head | align_z0(0)') \
  | $SCULTA eval --strict --out out/elephant-head-seated.3mf,out/elephant-head-seated.stl -

# 6. Sculta: pictures of it as it hangs
(cat mount.sculta; echo 'plate = plate | rot(90, 0, 0)'; echo 'head = head | rot(90, 0, 0)') > out/.on-wall.sculta
$SCULTA render --strict --scene --view iso --size 1024 --out renders/on-wall.png out/.on-wall.sculta
$SCULTA render --strict --scene --view quad --size 1024 --out renders/on-wall-views.png out/.on-wall.sculta
rm out/.on-wall.sculta
