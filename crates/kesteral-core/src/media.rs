//! Photos: size, thumbnail and camera details (EXIF).

use std::io::Cursor;
use std::path::Path;

use exif::{Exif, In, Tag, Value};
use image::codecs::webp::WebPEncoder;
use image::{DynamicImage, ImageReader};

use crate::Result;

/// Longest side of a thumbnail, in pixels.
pub const THUMB_SIZE: u32 = 360;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Analysis {
    /// Size as displayed, after applying the camera's rotation.
    pub dimensions: Option<(u32, u32)>,
    pub exif: Vec<(String, String)>,
}

/// Reads the photo's details and writes a WebP thumbnail to `thumb`.
/// Anything that can't be decoded just gets no thumbnail.
pub fn analyze_image(bytes: &[u8], thumb: &Path) -> Analysis {
    let parsed = exif::Reader::new().read_from_container(&mut Cursor::new(bytes)).ok();
    let exif = parsed.as_ref().map(describe).unwrap_or_default();
    let orientation = parsed
        .as_ref()
        .and_then(|e| e.get_field(Tag::Orientation, In::PRIMARY))
        .and_then(|f| f.value.get_uint(0))
        .unwrap_or(1);

    let dimensions = decode(bytes).and_then(|img| {
        let full = orient_dims((img.width(), img.height()), orientation);
        let small = orient(img.thumbnail(THUMB_SIZE, THUMB_SIZE), orientation);
        write_thumb(&small, thumb).ok()?;
        Some(full)
    });
    Analysis { dimensions, exif }
}

fn decode(bytes: &[u8]) -> Option<DynamicImage> {
    ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()
}

fn orient_dims((w, h): (u32, u32), orientation: u32) -> (u32, u32) {
    if (5..=8).contains(&orientation) {
        (h, w)
    } else {
        (w, h)
    }
}

/// Applies an EXIF orientation (1-8) so the thumbnail is upright.
pub fn orient(img: DynamicImage, orientation: u32) -> DynamicImage {
    match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}

fn write_thumb(img: &DynamicImage, path: &Path) -> Result<()> {
    let mut buf = Vec::new();
    if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        WebPEncoder::new_lossless(&mut buf).encode(&rgba, rgba.width(), rgba.height(), image::ExtendedColorType::Rgba8)
    } else {
        let rgb = img.to_rgb8();
        WebPEncoder::new_lossless(&mut buf).encode(&rgb, rgb.width(), rgb.height(), image::ExtendedColorType::Rgb8)
    }
    .map_err(|e| crate::Error::Invalid(e.to_string()))?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, &buf)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn text(exif: &Exif, tag: Tag) -> Option<String> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    let s = match &field.value {
        Value::Ascii(parts) => parts
            .iter()
            .map(|p| String::from_utf8_lossy(p).trim_matches(char::from(0)).trim().to_string())
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        _ => field.display_value().with_unit(exif).to_string(),
    };
    let s = s.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// `2023:05:01 14:03:22` becomes `2023-05-01 14:03`.
pub fn friendly_date(raw: &str) -> String {
    let raw = raw.trim();
    if raw.len() >= 16 && raw.as_bytes()[4] == b':' && raw.as_bytes()[7] == b':' {
        format!("{}-{}-{} {}", &raw[..4], &raw[5..7], &raw[8..10], &raw[11..16])
    } else {
        raw.to_string()
    }
}

/// Degrees/minutes/seconds to signed decimal degrees.
pub fn dms_to_decimal(dms: [f64; 3], negative: bool) -> f64 {
    let v = dms[0] + dms[1] / 60.0 + dms[2] / 3600.0;
    if negative {
        -v
    } else {
        v
    }
}

fn coordinate(exif: &Exif, tag: Tag, ref_tag: Tag, negative_ref: &str) -> Option<f64> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    let Value::Rational(parts) = &field.value else { return None };
    if parts.len() < 3 || parts.iter().any(|r| r.denom == 0) {
        return None;
    }
    let negative = text(exif, ref_tag).is_some_and(|r| r.eq_ignore_ascii_case(negative_ref));
    Some(dms_to_decimal([parts[0].to_f64(), parts[1].to_f64(), parts[2].to_f64()], negative))
}

fn describe(exif: &Exif) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut push = |label: &str, value: Option<String>| {
        if let Some(v) = value {
            out.push((label.to_string(), v));
        }
    };

    let make = text(exif, Tag::Make);
    let model = text(exif, Tag::Model);
    let camera = match (make, model) {
        (Some(make), Some(model)) if model.to_lowercase().starts_with(&make.to_lowercase()) => Some(model),
        (Some(make), Some(model)) => Some(format!("{make} {model}")),
        (a, b) => a.or(b),
    };
    push("Camera", camera);
    push("Lens", text(exif, Tag::LensModel));
    push(
        "Taken",
        text(exif, Tag::DateTimeOriginal)
            .or_else(|| text(exif, Tag::DateTime))
            .map(|d| friendly_date(&d)),
    );
    let lat = coordinate(exif, Tag::GPSLatitude, Tag::GPSLatitudeRef, "S");
    let lon = coordinate(exif, Tag::GPSLongitude, Tag::GPSLongitudeRef, "W");
    push("Location", lat.zip(lon).map(|(a, b)| format!("{a:.6}, {b:.6}")));
    push("Altitude", text(exif, Tag::GPSAltitude));
    push("Exposure", text(exif, Tag::ExposureTime));
    push("Aperture", text(exif, Tag::FNumber));
    push("ISO", text(exif, Tag::PhotographicSensitivity));
    push("Focal length", text(exif, Tag::FocalLength));
    push("Software", text(exif, Tag::Software));
    push("Artist", text(exif, Tag::Artist));
    push("Copyright", text(exif, Tag::Copyright));
    push("Description", text(exif, Tag::ImageDescription));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, RgbImage};

    pub(crate) fn png(w: u32, h: u32) -> Vec<u8> {
        let img = DynamicImage::ImageRgb8(RgbImage::from_fn(w, h, |x, y| image::Rgb([x as u8, y as u8, 90])));
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, ImageFormat::Png).unwrap();
        buf.into_inner()
    }

    #[test]
    fn makes_a_small_upright_thumbnail() {
        let tmp = tempfile::tempdir().unwrap();
        let thumb = tmp.path().join("t.webp");
        let a = analyze_image(&png(1000, 500), &thumb);
        assert_eq!(a.dimensions, Some((1000, 500)));
        let t = image::open(&thumb).unwrap();
        assert_eq!((t.width(), t.height()), (THUMB_SIZE, THUMB_SIZE / 2));
    }

    #[test]
    fn non_images_get_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let thumb = tmp.path().join("t.webp");
        assert_eq!(analyze_image(b"plain text", &thumb), Analysis::default());
        assert!(!thumb.exists());
    }

    #[test]
    fn orientation_swaps_sides() {
        assert_eq!(orient_dims((4, 3), 6), (3, 4));
        assert_eq!(orient_dims((4, 3), 3), (4, 3));
        let img = DynamicImage::ImageRgb8(RgbImage::new(4, 2));
        let r = orient(img, 8);
        assert_eq!((r.width(), r.height()), (2, 4));
    }

    #[test]
    fn date_and_gps_helpers() {
        assert_eq!(friendly_date("2023:05:01 14:03:22"), "2023-05-01 14:03");
        assert_eq!(friendly_date("sometime"), "sometime");
        let v = dms_to_decimal([59.0, 54.0, 36.0], false);
        assert!((v - 59.91).abs() < 1e-9);
        assert!(dms_to_decimal([10.0, 30.0, 0.0], true) + 10.5 < 1e-9);
    }
}
