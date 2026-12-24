//! What the optimizer promises: smaller files, real WebP, no metadata, and a
//! target ratio that is actually met.

use std::path::Path;

use imgslim::encode::{self, Settings};
use imgslim::scan;

fn write_sample(path: &Path, width: u32, height: u32) {
    let mut image = image::RgbImage::new(width, height);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        *pixel = image::Rgb([
            u8::try_from(x % 256).unwrap_or(0),
            u8::try_from(y % 256).unwrap_or(0),
            u8::try_from((x + y) % 256).unwrap_or(0),
        ]);
    }
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
    image.save(path).expect("save");
}

#[test]
fn a_jpeg_becomes_a_smaller_webp_without_metadata() {
    let dir = tempfile::tempdir().expect("dir");
    let source = dir.path().join("photo.jpg");
    write_sample(&source, 640, 480);
    let destination = dir.path().join("out/photo.webp");

    let outcome = encode::optimize(&source, &destination, Settings::default()).expect("optimize");
    assert!(
        outcome.after < outcome.before,
        "{} vs {}",
        outcome.after,
        outcome.before
    );
    assert!(outcome.ratio() < 1.0);

    let bytes = std::fs::read(&destination).expect("read");
    assert_eq!(&bytes[..4], b"RIFF", "a webp starts with RIFF");
    assert_eq!(&bytes[8..12], b"WEBP");
    assert!(
        !bytes.windows(4).any(|window| window == b"Exif"),
        "no EXIF block may survive"
    );

    let decoded = image::ImageReader::open(&destination)
        .expect("open")
        .with_guessed_format()
        .expect("format")
        .decode()
        .expect("decode");
    assert_eq!(
        (decoded.width(), decoded.height()),
        (640, 480),
        "dimensions are kept"
    );
}

#[test]
fn a_reachable_target_is_met_and_quality_drops_to_get_there() {
    let dir = tempfile::tempdir().expect("dir");
    let source = dir.path().join("photo.jpg");
    write_sample(&source, 1200, 800);
    let destination = dir.path().join("out/photo.webp");
    let settings = Settings {
        quality: 95,
        target_ratio: 0.5,
        attempts: 6,
    };
    let outcome = encode::optimize(&source, &destination, settings).expect("optimize");
    assert!(outcome.target_met, "ratio was {}", outcome.ratio());
    assert!(outcome.ratio() <= 0.5);
}

#[test]
fn an_unreachable_target_is_reported_rather_than_faked() {
    // 10% of a JPEG is not reachable by quality alone at these sizes, so the
    // tool must say it missed instead of claiming success.
    let dir = tempfile::tempdir().expect("dir");
    let source = dir.path().join("photo.jpg");
    write_sample(&source, 1200, 800);
    let destination = dir.path().join("out/photo.webp");
    let settings = Settings {
        quality: 95,
        target_ratio: 0.10,
        attempts: 4,
    };
    let outcome = encode::optimize(&source, &destination, settings).expect("optimize");
    assert!(!outcome.target_met, "ratio was {}", outcome.ratio());
    assert!(outcome.ratio() > 0.10);
}

#[test]
fn only_supported_extensions_are_picked_up() {
    let dir = tempfile::tempdir().expect("dir");
    write_sample(&dir.path().join("a/b/photo.png"), 32, 32);
    std::fs::write(dir.path().join("notes.txt"), b"not an image").expect("write");
    std::fs::write(dir.path().join("a/photo.JPG"), b"uppercase extension").expect("write");
    let found = scan::images(dir.path()).expect("scan");
    let mut names: Vec<String> = found
        .iter()
        .map(|path| {
            path.file_name()
                .expect("name")
                .to_string_lossy()
                .to_string()
        })
        .collect();
    names.sort();
    assert_eq!(
        names,
        vec!["photo.JPG".to_string(), "photo.png".to_string()]
    );
}

#[test]
fn a_missing_input_is_an_error_not_an_empty_run() {
    let dir = tempfile::tempdir().expect("dir");
    let missing = dir.path().join("nothing-here");
    let error = scan::images(&missing).expect_err("a path that does not exist must be reported");
    assert!(
        format!("{error:#}").contains("nothing-here"),
        "the error names the path: {error:#}"
    );
}

#[test]
fn an_empty_directory_is_an_empty_list() {
    let dir = tempfile::tempdir().expect("dir");
    assert!(scan::images(dir.path()).expect("scan").is_empty());
}

/// Put an EXIF orientation tag into a JPEG by hand: SOI, APP1 with one IFD0
/// entry (0x0112 Orientation), then the original stream.
fn with_orientation(jpeg: &[u8], orientation: u16) -> Vec<u8> {
    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"II");
    tiff.extend_from_slice(&42u16.to_le_bytes());
    tiff.extend_from_slice(&8u32.to_le_bytes());
    tiff.extend_from_slice(&1u16.to_le_bytes());
    tiff.extend_from_slice(&0x0112u16.to_le_bytes());
    tiff.extend_from_slice(&3u16.to_le_bytes());
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&orientation.to_le_bytes());
    tiff.extend_from_slice(&0u16.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());

    let mut app1 = Vec::new();
    app1.extend_from_slice(b"Exif\0\0");
    app1.extend_from_slice(&tiff);
    let length = u16::try_from(app1.len() + 2).expect("fits");

    let mut out = Vec::new();
    out.extend_from_slice(&jpeg[..2]);
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(&app1);
    out.extend_from_slice(&jpeg[2..]);
    out
}

#[test]
fn an_exif_orientation_is_applied_before_the_tag_is_dropped() {
    let dir = tempfile::tempdir().expect("dir");
    let plain = dir.path().join("plain.jpg");
    write_sample(&plain, 400, 300);

    let oriented = dir.path().join("oriented.jpg");
    let bytes = std::fs::read(&plain).expect("read");
    std::fs::write(&oriented, with_orientation(&bytes, 6)).expect("write");

    let destination = dir.path().join("out/oriented.webp");
    encode::optimize(&oriented, &destination, Settings::default()).expect("optimize");

    let decoded = image::ImageReader::open(&destination)
        .expect("open")
        .with_guessed_format()
        .expect("format")
        .decode()
        .expect("decode");
    assert_eq!(
        (decoded.width(), decoded.height()),
        (300, 400),
        "orientation 6 means the picture is seen rotated 90 degrees"
    );
    let written = std::fs::read(&destination).expect("read");
    assert!(
        !written.windows(4).any(|window| window == b"Exif"),
        "the tag itself must not survive"
    );
}
