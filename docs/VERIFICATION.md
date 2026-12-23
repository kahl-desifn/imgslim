# Verification log

Every claim here comes from a command run in this environment. Raw output is in `docs/evidence/`.

## What was verified

| Claim | How | Evidence |
| --- | --- | --- |
| Images are converted, keeping the folder tree | two generated JPEGs, one nested, `optimize` | `docs/evidence/e2e.txt` check 01 |
| Non-image files are ignored | a `notes.txt` in the input tree | `docs/evidence/e2e.txt` check 02 |
| The output is smaller | source and output sizes compared | `docs/evidence/e2e.txt` check 03 |
| The output really is WebP | `RIFF` and `WEBP` magic bytes checked | `docs/evidence/e2e.txt` check 04 |
| No EXIF survives | the output bytes contain no `Exif` marker | `docs/evidence/e2e.txt` check 05 |
| Dimensions are kept | the output is decoded and its size compared with the input | `tests/optimize.rs` |
| A reachable target is met | `--target-ratio 0.5`, output at most half the input | `docs/evidence/e2e.txt` check 08 |
| An unreachable target is reported, not faked | `--target-ratio 0.05` on a file that bottoms out around 16%, run prints `TARGET MISSED` | `docs/evidence/e2e.txt` check 09, `tests/optimize.rs` |
| `--strict` fails on a missed target | exit code 2 | `docs/evidence/e2e.txt` check 10 |
| A dry run writes nothing | `--dry-run` into an empty directory | `docs/evidence/e2e.txt` check 07 |
| A nonsense target ratio is refused | `--target-ratio 5` exits 2 | `docs/evidence/e2e.txt` check 11 |

## Not verified

- **AVIF.** Not implemented. The backlog names WebP and AVIF; only WebP ships, and the README says so
  instead of implying otherwise.
- **Perceptual quality.** No SSIM or PSNR was computed. The only quality evidence is the quality
  number and the file size.
- **Real photographs.** Every fixture is a synthetic gradient written by `imgslim sample`. A real
  camera JPEG, a PNG with transparency and an animated GIF have not been through the tool.
- **EXIF orientation.** Stripping metadata drops the orientation tag without rotating the pixels;
  a phone photo that relies on that tag would come out rotated. Not tested, and listed as a limit.
- **Windows and macOS.** No machine to run them on.

## Research Protocol notes

- **The `image` crate only writes lossless WebP.** The first version used it and produced files larger
  than the JPEGs. `webp` (libwebp through FFI) is what gives a real quality knob; the build needs a C
  compiler, which the README states.
- **The target loop used to lie.** With an unreachable `--target-ratio` the tool wrote the smallest
  file it could and exited 0, so a pipeline that asked for 10% silently got 16%. It now reports
  `TARGET MISSED` per file and `--strict` turns that into a failure.
- **A single-file input had no output name.** `--input photo.jpg` wrote to the output directory itself
  because the relative path was empty; a file input now keeps its own file name.

## Known limits at 0.1.0

- WebP only, lossy only, one frame per file.
- No resize, no SSIM/PSNR, no watcher.
- EXIF orientation is dropped, not applied.
