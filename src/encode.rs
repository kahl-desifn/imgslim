//! Re-encoding one image: decode, drop metadata, encode WebP at a quality that
//! meets a target.

// File sizes are far below 2^52 bytes, so the f64 conversions for ratios are
// exact in practice.
#![allow(clippy::cast_precision_loss)]

use std::io::BufReader;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use image::DynamicImage;

/// What to do with one file.
#[derive(Debug, Clone, Copy)]
pub struct Settings {
    /// Starting WebP quality, 0-100.
    pub quality: u8,
    /// Keep shrinking until the file is at most this fraction of the original.
    pub target_ratio: f64,
    /// How many times to lower the quality before giving up on the target.
    pub attempts: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            quality: 80,
            target_ratio: 1.0,
            attempts: 4,
        }
    }
}

/// What happened to one file.
#[derive(Debug, Clone)]
pub struct Outcome {
    /// Source file.
    pub source: PathBuf,
    /// Written file, when one was written.
    pub output: Option<PathBuf>,
    /// Bytes before and after.
    pub before: u64,
    /// Bytes after.
    pub after: u64,
    /// Quality actually used.
    pub quality: u8,
    /// Whether the requested size target was reached.
    pub target_met: bool,
    /// Why nothing was written, when nothing was.
    pub skipped: Option<String>,
}

impl Outcome {
    /// Fraction of the original size, after the run.
    #[must_use]
    pub fn ratio(&self) -> f64 {
        if self.before == 0 {
            0.0
        } else {
            self.after as f64 / self.before as f64
        }
    }
}

/// Decode, strip metadata and re-encode `source` into `destination`.
///
/// Metadata is dropped by construction: the decoder hands back pixels, and the
/// encoder writes only pixels, so EXIF, XMP and comments do not survive.
///
/// # Errors
///
/// Returns an error when the file cannot be decoded or the output written.
///
/// # Panics
///
/// Panics only if the encoder produced no bytes at all, which the loop below
/// makes impossible because it always runs at least once.
pub fn optimize(source: &Path, destination: &Path, settings: Settings) -> Result<Outcome> {
    let before = std::fs::metadata(source)
        .with_context(|| format!("reading {}", source.display()))?
        .len();
    let orientation = read_orientation(source);
    let decoded = image::ImageReader::open(source)
        .with_context(|| format!("opening {}", source.display()))?
        .with_guessed_format()
        .with_context(|| format!("guessing the format of {}", source.display()))?
        .decode()
        .with_context(|| format!("decoding {}", source.display()))?;
    // Orientation is metadata that changes what the picture *is*: a phone photo
    // tagged 6 is meant to be seen rotated. Read it before the pixels lose it.
    let decoded = apply_orientation(decoded, orientation);

    let mut quality = settings.quality.clamp(1, 100);
    let mut best: Option<Vec<u8>> = None;
    let mut used_quality = quality;
    let mut target_met = false;
    for attempt in 0..settings.attempts.max(1) {
        let bytes = encode_webp(&decoded, quality);
        let meets = before == 0 || (bytes.len() as f64) <= (before as f64) * settings.target_ratio;
        if best
            .as_ref()
            .is_none_or(|previous| bytes.len() < previous.len())
        {
            best = Some(bytes);
            used_quality = quality;
        }
        if meets {
            target_met = true;
            break;
        }
        if attempt + 1 < settings.attempts {
            quality = quality.saturating_sub(10).max(1);
        }
    }
    let bytes = best.expect("at least one encode");
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    std::fs::write(destination, &bytes)
        .with_context(|| format!("writing {}", destination.display()))?;
    Ok(Outcome {
        source: source.to_path_buf(),
        output: Some(destination.to_path_buf()),
        before,
        after: bytes.len() as u64,
        quality: used_quality,
        target_met,
        skipped: None,
    })
}

/// EXIF orientation of the file, 1 when it says nothing.
fn read_orientation(source: &Path) -> u32 {
    let Ok(file) = std::fs::File::open(source) else {
        return 1;
    };
    let mut reader = BufReader::new(file);
    let Ok(exif) = exif::Reader::new().read_from_container(&mut reader) else {
        return 1;
    };
    exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY)
        .and_then(|field| field.value.get_uint(0))
        .unwrap_or(1)
}

/// Apply an EXIF orientation to the pixels.
fn apply_orientation(image: DynamicImage, orientation: u32) -> DynamicImage {
    match orientation {
        2 => image.fliph(),
        3 => image.rotate180(),
        4 => image.flipv(),
        5 => image.rotate90().fliph(),
        6 => image.rotate90(),
        7 => image.rotate270().fliph(),
        8 => image.rotate270(),
        _ => image,
    }
}

fn encode_webp(image: &DynamicImage, quality: u8) -> Vec<u8> {
    // The `image` crate only writes lossless WebP, which grows a JPEG; libwebp
    // through the `webp` crate is what gives a real quality knob.
    let rgba = image.to_rgba8();
    let encoder = webp::Encoder::from_rgba(rgba.as_raw(), rgba.width(), rgba.height());
    let memory = encoder.encode(f32::from(quality.clamp(1, 100)));
    memory.to_vec()
}
