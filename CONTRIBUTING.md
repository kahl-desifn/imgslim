# Contributing

Small, focused changes are welcome. This crate is one binary and needs a C compiler for libwebp.

## Before you open a pull request

Run what CI runs, from the repository root:

```
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all
cargo build --release
./scripts/e2e.sh
```

`scripts/e2e.sh` generates its own JPEGs with `imgslim sample`, converts them, and checks the bytes:
WebP magic, size, no `Exif`, folder tree, collisions, and a second run over an output directory inside
the input.

## Rules this project will not bend

- **The size target is a loop, not a promise.** If the quality floor is reached without meeting
  `--target-ratio`, the run says `TARGET MISSED` and why. Never report success for a file that missed.
- **Metadata goes, except the one that changes the picture.** Orientation is read before the pixels lose
  it; everything else is dropped by construction.
- **Nothing is silently overwritten.** Two sources that map to one name keep their source extension.
- **A second run over the same tree does nothing new.** The output directory is excluded from the scan.

## Claims need evidence

Every claim in `README.md` or `docs/VERIFICATION.md` should name the command or test that produced it,
and the output belongs in `docs/evidence/`. Size numbers need the fixture and the quality next to them.
If something could not be verified, say so in `docs/VERIFICATION.md` instead of leaving the claim
implied.
