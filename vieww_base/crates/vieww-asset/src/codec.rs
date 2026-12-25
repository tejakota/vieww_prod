//! Bytes to pixels.
//!
//! Pure, synchronous, and with no idea where the bytes came from — which is what
//! makes it testable with no platform attached and safe to hand to a worker
//! thread.

use vieww_foundation::Image;

use crate::AssetError;

/// What an encoded image turned out to be.
///
/// Reported rather than asked for: the format is read from the bytes, because a
/// file extension is a claim by whoever named the file and the bytes are the
/// truth. A `.png` that is really a JPEG is common enough to be worth not
/// caring about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    WebP,
    Gif,
    Bmp,
    /// Decoded, but not one of the formats this enum names.
    Other,
}

impl ImageFormat {
    fn of(format: image::ImageFormat) -> Self {
        match format {
            image::ImageFormat::Png => Self::Png,
            image::ImageFormat::Jpeg => Self::Jpeg,
            image::ImageFormat::WebP => Self::WebP,
            image::ImageFormat::Gif => Self::Gif,
            image::ImageFormat::Bmp => Self::Bmp,
            _ => Self::Other,
        }
    }
}

/// Decode an encoded image into straight-alpha RGBA8 pixels.
///
/// # Straight alpha, not premultiplied
///
/// [`Image::from_rgba8`] documents its input as straight alpha, and the GPU
/// path reads it that way too (its render-to-texture readback converts back
/// to straight before handing pixels over). `image`'s `to_rgba8` is also
/// straight, so
/// no conversion happens here — but the agreement is worth stating, because
/// premultiplying by mistake darkens every semi-transparent pixel and looks like
/// a colour-space bug rather than a decode one.
///
/// # Errors
///
/// [`AssetError::Decode`] if the bytes are not an image this build can read.
/// Note "this build": WebP and GIF are behind features, so the same bytes can
/// decode in one configuration and not another, and the message says so.
pub fn decode(bytes: &[u8]) -> Result<(Image, ImageFormat), AssetError> {
    let format = image::guess_format(bytes)
        .map_err(|error| AssetError::Decode(format!("unrecognised image: {error}")))?;

    let decoded = load_upright(bytes, None).map_err(|error| {
        AssetError::Decode(format!(
            "decoding {format:?}: {error} — if this format is behind a \
             `vieww-asset` feature, it may simply not be enabled in this build"
        ))
    })?;

    let rgba = decoded.to_rgba8();
    let (width, height) = (rgba.width(), rgba.height());
    Ok((
        Image::from_rgba8(rgba.into_raw(), width, height),
        ImageFormat::of(format),
    ))
}

/// Decode, optionally shrink to fit a box, and turn the picture the way it
/// was taken.
///
/// A phone camera does not rotate pixels: it writes the sensor's rows as they
/// came and records "this is on its side" in the EXIF orientation tag. A
/// decoder that ignores the tag shows every portrait photograph lying down —
/// which is most of a camera roll. The tag is applied here, once, so nothing
/// above this crate ever sees a sideways image.
///
/// The box is applied **before** turning (with its sides swapped when the
/// turn is a quarter one), so a 48-megapixel original is rotated at thumbnail
/// size rather than at full size.
fn load_upright(bytes: &[u8], fit: Option<(u32, u32)>) -> image::ImageResult<image::DynamicImage> {
    use image::metadata::Orientation;
    use image::ImageDecoder as _;

    let mut decoder = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()?
        .into_decoder()?;
    // A missing or malformed tag means "as stored", not "undecodable".
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut decoded = image::DynamicImage::from_decoder(decoder)?;

    if let Some((max_width, max_height)) = fit {
        let quarter_turn = matches!(
            orientation,
            Orientation::Rotate90
                | Orientation::Rotate270
                | Orientation::Rotate90FlipH
                | Orientation::Rotate270FlipH
        );
        let (w, h) = if quarter_turn {
            (max_height, max_width)
        } else {
            (max_width, max_height)
        };
        if decoded.width() > w || decoded.height() > h {
            // `thumbnail` rather than `resize`: it is a box filter with a
            // nearest-neighbour prepass, which is several times faster and visually
            // indistinguishable at the sizes a thumbnail is displayed at. A
            // full-quality Lanczos here would be paying for detail the destination
            // rectangle cannot show.
            decoded = decoded.thumbnail(w, h);
        }
    }
    decoded.apply_orientation(orientation);
    Ok(decoded)
}

/// Decode, and scale down to fit within `max_width` x `max_height`.
///
/// # Why this exists rather than letting layout scale it
///
/// A camera photograph is 4000 pixels wide and a thumbnail is 80. Decoding the
/// full image costs 64MB of RGBA and then hands the GPU a texture 50 times
/// larger than the space it occupies, every frame it is on screen. Scaling at
/// decode time is the only place the cost can be avoided rather than moved.
///
/// Only ever scales **down** — an image smaller than the box is left alone,
/// because upscaling at decode time bakes in blur that a GPU would have done
/// better and cheaper.
///
/// # Errors
///
/// As [`decode`].
pub fn decode_sized(
    bytes: &[u8],
    max_width: u32,
    max_height: u32,
) -> Result<(Image, ImageFormat), AssetError> {
    let format = image::guess_format(bytes)
        .map_err(|error| AssetError::Decode(format!("unrecognised image: {error}")))?;
    let scaled = load_upright(bytes, Some((max_width.max(1), max_height.max(1))))
        .map_err(|error| AssetError::Decode(format!("decoding {format:?}: {error}")))?;

    let rgba = scaled.to_rgba8();
    let (width, height) = (rgba.width(), rgba.height());
    Ok((
        Image::from_rgba8(rgba.into_raw(), width, height),
        ImageFormat::of(format),
    ))
}

/// The pixel size an encoded image claims, from its header alone.
///
/// For a caller that shows a *scaled* copy —
/// [`decode_sized`](fn@decode_sized) hands back the pixels it produced, which
/// is not the size the file is — and still wants to say "1920×1080" about it.
/// Reading the header is a few bytes per format, so this is the cheap half of
/// a preview and `decode_sized` is the expensive one, and the two agree only
/// when the image was small enough not to scale.
///
/// # Errors
///
/// [`AssetError::Decode`] if the bytes are not an image this build can read.
pub fn dimensions(bytes: &[u8]) -> Result<(u32, u32), AssetError> {
    let format = image::guess_format(bytes)
        .map_err(|error| AssetError::Decode(format!("unrecognised image: {error}")))?;
    let reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let (width, height) = reader
        .into_dimensions()
        .map_err(|error| AssetError::Decode(format!("reading {format:?} header: {error}")))?;
    Ok((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A JPEG the way a phone held upright writes it: pixels stored on their
    /// side, and an EXIF tag (orientation 6) saying "turn me a quarter
    /// clockwise".
    fn sideways_jpeg(width: u32, height: u32) -> Vec<u8> {
        // Left half white, right half black — as stored.
        let mut pixels = Vec::new();
        for _ in 0..height {
            for x in 0..width {
                let v = if x < width / 2 { 255 } else { 0 };
                pixels.extend_from_slice(&[v, v, v]);
            }
        }
        let mut jpeg = std::io::Cursor::new(Vec::new());
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 95)
            .encode(&pixels, width, height, image::ExtendedColorType::Rgb8)
            .expect("encoding the fixture");
        let jpeg = jpeg.into_inner();
        // APP1: "Exif\0\0", a little-endian TIFF header, one IFD entry —
        // tag 0x0112 (orientation), SHORT, count 1, value 6.
        let mut exif: Vec<u8> = b"Exif\0\0II*\0".to_vec();
        exif.extend_from_slice(&8u32.to_le_bytes());
        exif.extend_from_slice(&1u16.to_le_bytes());
        exif.extend_from_slice(&[0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0]);
        exif.extend_from_slice(&0u32.to_le_bytes());
        let mut out = jpeg[..2].to_vec();
        out.extend_from_slice(&[0xff, 0xe1]);
        out.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(&exif);
        out.extend_from_slice(&jpeg[2..]);
        out
    }

    #[test]
    fn a_photo_taken_in_portrait_is_decoded_standing_up() {
        // Stored 64 wide by 32 tall; taken 32 wide by 64 tall.
        let (image, _) = decode(&sideways_jpeg(64, 32)).expect("decodes");
        assert_eq!((image.width(), image.height()), (32, 64));
        // The stored left edge (white) is the top once turned clockwise.
        let at = |x: u32, y: u32| image.pixels()[((y * 32 + x) * 4) as usize];
        assert!(at(16, 4) > 200, "top is the stored left half");
        assert!(at(16, 60) < 50, "bottom is the stored right half");
    }

    #[test]
    fn a_portrait_thumbnail_fits_its_box_after_turning() {
        let (image, _) = decode_sized(&sideways_jpeg(640, 320), 100, 100).expect("decodes");
        assert_eq!((image.width(), image.height()), (50, 100));
        let at = |x: u32, y: u32| image.pixels()[((y * 50 + x) * 4) as usize];
        assert!(at(25, 5) > 200 && at(25, 95) < 50);
    }

    /// A 2x2 PNG: red, green / blue, transparent.
    ///
    /// Encoded here rather than checked in as a file, so the test has no
    /// fixture to lose and the encoder and decoder are exercised against each
    /// other.
    fn png_2x2() -> Vec<u8> {
        let mut buffer = std::io::Cursor::new(Vec::new());
        let pixels: Vec<u8> = vec![
            255, 0, 0, 255, // red
            0, 255, 0, 255, // green
            0, 0, 255, 255, // blue
            0, 0, 0, 0, // transparent
        ];
        let image = image::RgbaImage::from_raw(2, 2, pixels).expect("a 2x2 image");
        image
            .write_to(&mut buffer, image::ImageFormat::Png)
            .expect("encode");
        buffer.into_inner()
    }

    #[test]
    fn a_png_decodes_to_the_pixels_it_was_made_from() {
        let (decoded, format) = decode(&png_2x2()).expect("decode");
        assert_eq!(format, ImageFormat::Png);
        assert_eq!(decoded.width(), 2);
        assert_eq!(decoded.height(), 2);
        assert_eq!(
            &decoded.pixels()[0..4],
            &[255, 0, 0, 255],
            "top left is red"
        );
    }

    #[test]
    fn transparency_survives_as_straight_alpha() {
        // Premultiplying here would make this pixel `0,0,0,0` too — which it
        // already is — so the test uses a *half*-transparent colour, where the
        // two conventions genuinely differ.
        let mut buffer = std::io::Cursor::new(Vec::new());
        let image = image::RgbaImage::from_raw(1, 1, vec![255, 0, 0, 128]).expect("a 1x1 image");
        image
            .write_to(&mut buffer, image::ImageFormat::Png)
            .expect("encode");

        let (decoded, _) = decode(&buffer.into_inner()).expect("decode");
        assert_eq!(
            decoded.pixels(),
            &[255, 0, 0, 128],
            "premultiplied would be 128,0,0,128 and every fade would look wrong"
        );
    }

    #[test]
    fn bytes_that_are_not_an_image_fail_rather_than_producing_noise() {
        let error = decode(b"this is not a picture").unwrap_err();
        assert!(matches!(error, AssetError::Decode(_)), "{error}");
    }

    #[test]
    fn the_format_is_read_from_the_bytes_rather_than_trusted() {
        // No filename is involved anywhere in this API, which is the point.
        let (_, format) = decode(&png_2x2()).expect("decode");
        assert_eq!(format, ImageFormat::Png);
    }

    #[test]
    fn decoding_to_a_size_scales_a_large_image_down() {
        let mut buffer = std::io::Cursor::new(Vec::new());
        let image = image::RgbaImage::from_raw(64, 64, vec![255; 64 * 64 * 4]).expect("image");
        image
            .write_to(&mut buffer, image::ImageFormat::Png)
            .expect("encode");

        let (decoded, _) = decode_sized(&buffer.into_inner(), 8, 8).expect("decode");
        assert!(
            decoded.width() <= 8 && decoded.height() <= 8,
            "got {}x{}",
            decoded.width(),
            decoded.height()
        );
    }

    #[test]
    fn decoding_to_a_size_never_scales_a_small_image_up() {
        // Upscaling at decode time bakes in blur the GPU would have done better.
        let (decoded, _) = decode_sized(&png_2x2(), 512, 512).expect("decode");
        assert_eq!((decoded.width(), decoded.height()), (2, 2));
    }

    #[test]
    fn a_zero_target_size_does_not_divide_by_zero() {
        let (decoded, _) = decode_sized(&png_2x2(), 0, 0).expect("decode");
        assert!(decoded.width() >= 1 && decoded.height() >= 1);
    }

    #[test]
    fn the_header_names_the_size_the_file_actually_is() {
        // `decode_sized` scales down, so a preview built from it cannot say
        // how big the file is; `dimensions` reads the header and can.
        let (scaled, _) = decode_sized(&png_2x2(), 1, 1).expect("decode");
        assert_eq!((scaled.width(), scaled.height()), (1, 1));
        assert_eq!(dimensions(&png_2x2()).expect("the header"), (2, 2));
    }
}
