#!/usr/bin/env bash
# End-to-end: real images through the real binary, checked byte by byte.
set -uo pipefail

BIN="${BIN:-target/release/imgslim}"
WORK="$(mktemp -d)"
CHECKS=0
FAILS=0
STATUS=0
OUT=""

check() {
  CHECKS=$(( CHECKS + 1 ))
  if eval "$2"; then
    printf 'ok %02d  %s\n' "$CHECKS" "$1"
  else
    printf 'FAIL %02d  %s\n' "$CHECKS" "$1"
    FAILS=$(( FAILS + 1 ))
  fi
}

trap 'rm -rf "$WORK"' EXIT
set -e
echo "binary: $("$BIN" --version)"

"$BIN" sample --out "$WORK/src/a.jpg" --width 1200 --height 800 > /dev/null
"$BIN" sample --out "$WORK/src/nested/b.jpg" --width 800 --height 600 > /dev/null
printf 'not an image\n' > "$WORK/src/notes.txt"

OUT=$("$BIN" optimize --input "$WORK/src" --output "$WORK/out" --quality 75)
check "both images are converted" '[ -f "$WORK/out/a.webp" ] && [ -f "$WORK/out/nested/b.webp" ]'
check "the text file is ignored" '[ ! -e "$WORK/out/notes.webp" ]'
check "the output is smaller" 'python3 -c "
import pathlib,sys
src=pathlib.Path(\"$WORK/src/a.jpg\").stat().st_size
out=pathlib.Path(\"$WORK/out/a.webp\").stat().st_size
sys.exit(0 if out < src else 1)"'
check "the output really is WebP" 'python3 -c "
import pathlib,sys
d=pathlib.Path(\"$WORK/out/a.webp\").read_bytes()
sys.exit(0 if d[:4]==b\"RIFF\" and d[8:12]==b\"WEBP\" else 1)"'
check "no EXIF survives" 'python3 -c "
import pathlib,sys
d=pathlib.Path(\"$WORK/out/a.webp\").read_bytes()
sys.exit(0 if b\"Exif\" not in d else 1)"'
check "the run prints the total saving" 'printf "%s" "$OUT" | grep -q "total:"'

BEFORE=$(du -sb "$WORK/out" | awk "{print \$1}")
"$BIN" optimize --input "$WORK/src" --output "$WORK/dry" --dry-run > /dev/null
check "a dry run writes nothing" '[ ! -d "$WORK/dry" ] || [ -z "$(ls -A "$WORK/dry" 2>/dev/null)" ]'

"$BIN" optimize --input "$WORK/src/a.jpg" --output "$WORK/target" --quality 95 --target-ratio 0.5 --attempts 6 > /dev/null
check "a reachable target is met on a single file" 'python3 -c "
import pathlib,sys
src=pathlib.Path(\"$WORK/src/a.jpg\").stat().st_size
out=pathlib.Path(\"$WORK/target/a.webp\").stat().st_size
sys.exit(0 if out <= src*0.5 else 1)"'

set +e
OUT=$("$BIN" optimize --input "$WORK/src/a.jpg" --output "$WORK/impossible" --quality 95 --target-ratio 0.05 --attempts 3 2>&1)
STATUS=$?
"$BIN" optimize --input "$WORK/src/a.jpg" --output "$WORK/strict" --quality 95 --target-ratio 0.05 --attempts 2 --strict > /dev/null 2>&1
STRICT_STATUS=$?
set -e
check "an unreachable target is reported, not silently accepted" 'printf "%s" "$OUT" | grep -q "TARGET MISSED"'
check "--strict fails when the target is missed" '[ "$STRICT_STATUS" -eq 2 ]'

# An output directory inside the input tree must not be re-encoded on a second run.
mkdir -p "$WORK/nested-out"
"$BIN" optimize --input "$WORK/src" --output "$WORK/src/slim" --quality 70 > /dev/null
"$BIN" optimize --input "$WORK/src" --output "$WORK/src/slim" --quality 70 > /dev/null
check "a second run does not re-encode its own output" '[ ! -d "$WORK/src/slim/slim" ]'

# Two sources with the same stem must not overwrite each other.
"$BIN" sample --out "$WORK/collide/pic.jpg" --width 120 --height 90 > /dev/null
"$BIN" sample --out "$WORK/collide/pic.png" --width 90 --height 120 > /dev/null
"$BIN" optimize --input "$WORK/collide" --output "$WORK/collide-out" --quality 70 > /dev/null
check "a name collision keeps both files" '[ "$(ls "$WORK/collide-out" | wc -l)" -eq 2 ]'

echo "----"
echo "e2e: $CHECKS checks, $FAILS failures"
[ "$FAILS" -eq 0 ]
