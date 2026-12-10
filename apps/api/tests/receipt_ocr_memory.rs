//! What one reading of `receipts::ocr` holds in this process at its peak
//! (#1039), counted by a global allocator of this test binary's own —
//! hence a file of its own, with a single test, as `avatar_memory.rs`.
//! A picture past `MAX_PIXELS` is reduced in this process under the
//! reading's own permit (`OCR_PERMITS`), not the avatar's, and one whose
//! short side is under `UPSCALE_SHORT_SIDE` enlarged (#1083); either
//! is held to the avatar's bound, `avatar::DECODE_PEAK_BYTES`, by this
//! test, which fails past it. What the readers hold is theirs, in their
//! own processes, under `SUBPROCESS_ADDRESS_SPACE`. The figures are
//! printed (`-- --nocapture`).
//!
//! Without Tesseract the readings fail once the pictures are reduced: the
//! peaks counted are the same, so this test does not skip.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use bytes::Bytes;
use jpeg_encoder::{ImageBuffer, JpegColorType, SamplingFactor};
use manage_our_home::avatar::{DECODE_PEAK_BYTES, MAX_JPEG_SIDE};
use manage_our_home::receipts::ocr::{
    extract_text, upscale_factor, ExtractError, MAX_FILE_BYTES, MAX_PIXELS, UPSCALED_MAX_PIXELS,
};

struct Counting;

static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn grew(by: usize) {
    let now = CURRENT.fetch_add(by, Ordering::SeqCst) + by;
    PEAK.fetch_max(now, Ordering::SeqCst);
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            grew(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            grew(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        CURRENT.fetch_sub(layout.size(), Ordering::SeqCst);
    }

    /// Counted as the move it may be: the old and the new block both live
    /// for a moment.
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            grew(new_size);
            CURRENT.fetch_sub(layout.size(), Ordering::SeqCst);
        }
        p
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// A picture `jpeg-encoder` draws row by row: dark lines of text on
/// white, in grey, colour or CMYK.
struct Lines {
    width: u16,
    height: u16,
    colour: JpegColorType,
}

impl Lines {
    /// A few short lines near the top, white elsewhere: what Tesseract
    /// reads quickly, the decoders as they would any other picture.
    fn ink(x: u16, y: u16) -> bool {
        y < 400 && x < 2400 && (y / 24).is_multiple_of(3) && !(x / 6).is_multiple_of(4)
    }
}

impl ImageBuffer for Lines {
    fn get_jpeg_color_type(&self) -> JpegColorType {
        self.colour
    }

    fn width(&self) -> u16 {
        self.width
    }

    fn height(&self) -> u16 {
        self.height
    }

    fn fill_buffers(&self, y: u16, buffers: &mut [Vec<u8>; 4]) {
        for x in 0..self.width {
            let ink = Self::ink(x, y);
            let values: &[u8] = match (self.colour, ink) {
                (JpegColorType::Luma, true) => &[20],
                (JpegColorType::Luma, false) => &[250],
                (JpegColorType::Ycbcr, true) => &[20, 140, 120],
                (JpegColorType::Ycbcr, false) => &[250, 128, 128],
                (JpegColorType::Cmyk, true) => &[10, 20, 30, 230],
                (JpegColorType::Cmyk, false) => &[0, 0, 0, 5],
                (other, _) => unreachable!("{other:?}"),
            };
            for (buffer, &value) in buffers.iter_mut().zip(values) {
                buffer.push(value);
            }
        }
    }
}

fn lines_jpeg(width: u16, height: u16, colour: JpegColorType, sampling: SamplingFactor) -> Vec<u8> {
    jpeg_of(width, height, colour, sampling, false)
}

fn jpeg_of(
    width: u16,
    height: u16,
    colour: JpegColorType,
    sampling: SamplingFactor,
    progressive: bool,
) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = jpeg_encoder::Encoder::new(&mut out, 85);
    encoder.set_sampling_factor(sampling);
    encoder.set_progressive(progressive);
    encoder
        .encode_image(Lines {
            width,
            height,
            colour,
        })
        .unwrap();
    out
}

/// A PNG of the same lines, written row by row, in `colour` at `depth`.
fn lines_png(width: u32, height: u32, colour: png::ColorType, depth: png::BitDepth) -> Vec<u8> {
    let samples = match colour {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        other => unreachable!("{other:?}"),
    };
    let bytes = if depth == png::BitDepth::Sixteen {
        2
    } else {
        1
    };
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(colour);
    encoder.set_depth(depth);
    let mut writer = encoder.write_header().unwrap();
    let mut stream = writer.stream_writer().unwrap();
    let mut row = Vec::with_capacity(width as usize * samples * bytes);
    for y in 0..height {
        row.clear();
        for x in 0..width {
            let ink = Lines::ink(x as u16, y as u16);
            let value = if ink { 20 } else { 250 };
            for sample in 0..samples {
                // Alpha, when there is one, opaque.
                let value = if samples.is_multiple_of(2) && sample == samples - 1 {
                    255
                } else {
                    value
                };
                row.extend(std::iter::repeat_n(value, bytes));
            }
        }
        std::io::Write::write_all(&mut stream, &row).unwrap();
    }
    stream.finish().unwrap();
    writer.finish().unwrap();
    out
}

/// A lossless WebP of the same lines, in RGBA, opaque.
fn lines_webp(width: u32, height: u32) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        for x in 0..width {
            let value = if Lines::ink(x as u16, y as u16) {
                20
            } else {
                250
            };
            pixels.extend_from_slice(&[value, value, value, 255]);
        }
    }
    let mut webp = Vec::new();
    image::ImageEncoder::write_image(
        image::codecs::webp::WebPEncoder::new_lossless(&mut webp),
        &pixels,
        width,
        height,
        image::ExtendedColorType::Rgba8,
    )
    .unwrap();
    webp
}

/// The bytes one reading holds at its peak on top of what was allocated
/// before it — the upload's own bytes among them — and its outcome.
async fn peak_of(upload: Vec<u8>, mime: &str) -> (usize, Result<String, ExtractError>) {
    assert!(upload.len() <= MAX_FILE_BYTES, "{}", upload.len());
    let upload = Bytes::from(upload);
    let before = CURRENT.load(Ordering::SeqCst);
    PEAK.store(before, Ordering::SeqCst);
    let outcome = extract_text(upload, mime).await;
    (PEAK.load(Ordering::SeqCst) - before, outcome)
}

const MIB: f64 = 1024.0 * 1024.0;

const _: () = assert!(5000 * 5000 == MAX_PIXELS);

#[tokio::test]
async fn a_reduction_holds_at_most_the_avatar_decode_peak() {
    use JpegColorType::{Cmyk, Luma, Ycbcr};
    use SamplingFactor::{F_1_1, F_2_2};

    let mut worst = 0;
    let mut cases: Vec<(&str, Vec<u8>, &str)> = vec![
        (
            "colour JPEG 8000x6000 4:2:0",
            lines_jpeg(8000, 6000, Ycbcr, F_2_2),
            "image/jpeg",
        ),
        (
            "colour JPEG 8000x6000 4:4:4",
            lines_jpeg(8000, 6000, Ycbcr, F_1_1),
            "image/jpeg",
        ),
        (
            "grey JPEG 8000x6000",
            lines_jpeg(8000, 6000, Luma, F_1_1),
            "image/jpeg",
        ),
        (
            "CMYK JPEG 8000x6000 4:4:4",
            lines_jpeg(8000, 6000, Cmyk, F_1_1),
            "image/jpeg",
        ),
        // 50 Mpx, reduced at a quarter: the largest frame a reduced JPEG
        // has, `REDUCED_JPEG_MAX_PIXELS`.
        (
            "colour JPEG 10000x5000 4:4:4",
            lines_jpeg(10000, 5000, Ycbcr, F_1_1),
            "image/jpeg",
        ),
        (
            "CMYK JPEG 10000x5000 4:4:4",
            lines_jpeg(10000, 5000, Cmyk, F_1_1),
            "image/jpeg",
        ),
    ];
    let side = MAX_JPEG_SIDE as u16;
    cases.push((
        "colour JPEG at MAX_JPEG_SIDE square 4:4:4",
        lines_jpeg(side, side, Ycbcr, F_1_1),
        "image/jpeg",
    ));
    // Past 200 Mpx, an eighth is still over `REDUCED_JPEG_MAX_PIXELS`:
    // the largest frame read, 2048², four components.
    cases.push((
        "CMYK JPEG at MAX_JPEG_SIDE square 4:4:4",
        lines_jpeg(side, side, Cmyk, F_1_1),
        "image/jpeg",
    ));
    cases.push((
        "RGBA 16-bit PNG 8000x6000",
        lines_png(8000, 6000, png::ColorType::Rgba, png::BitDepth::Sixteen),
        "image/png",
    ));
    cases.push((
        "grey PNG 32768x800, the widest reduced",
        lines_png(32768, 800, png::ColorType::Grayscale, png::BitDepth::Eight),
        "image/png",
    ));
    // Enlarged (#1083): the largest pictures `upscale_factor` enlarges,
    // twice (short side 239) and four times (short side 119), to
    // `UPSCALED_MAX_PIXELS` at most.
    assert_eq!(upscale_factor(239, 10_400), 2);
    assert_eq!(upscale_factor(119, 5_250), 4);
    const _: () = assert!(478 * 20_800 <= UPSCALED_MAX_PIXELS);
    const _: () = assert!(476 * 21_000 <= UPSCALED_MAX_PIXELS);
    cases.push((
        "colour progressive JPEG 239x10400 4:4:4, enlarged twice",
        jpeg_of(239, 10_400, Ycbcr, F_1_1, true),
        "image/jpeg",
    ));
    // The most a progressive CMYK JPEG enlarged holds: the narrowest
    // enlarged twice, its long side under `avatar::MAX_JPEG_SIDE`, its
    // coefficients under `avatar::MAX_PROGRESSIVE_COEFFICIENT_BYTES`.
    assert_eq!(upscale_factor(153, 16_337), 2);
    const _: () = assert!(16_337 <= MAX_JPEG_SIDE);
    const _: () = assert!(306 * 32_674 <= UPSCALED_MAX_PIXELS);
    cases.push((
        "CMYK progressive JPEG 153x16337 4:4:4, enlarged twice",
        jpeg_of(153, 16_337, Cmyk, F_1_1, true),
        "image/jpeg",
    ));
    cases.push((
        "CMYK JPEG 119x5250 4:4:4, enlarged four times",
        jpeg_of(119, 5_250, Cmyk, F_1_1, false),
        "image/jpeg",
    ));
    cases.push((
        "RGBA 16-bit PNG 239x10400, enlarged twice",
        lines_png(239, 10_400, png::ColorType::Rgba, png::BitDepth::Sixteen),
        "image/png",
    ));
    cases.push((
        "RGBA WebP 239x10400, enlarged twice",
        lines_webp(239, 10_400),
        "image/webp",
    ));
    for (label, upload, mime) in cases {
        let (peak, outcome) = peak_of(upload, mime).await;
        eprintln!(
            "OCR reading peak: {label}: {:.1} MiB ({})",
            peak as f64 / MIB,
            match &outcome {
                Ok(text) => format!("{} bytes of text", text.len()),
                Err(e) => format!("{e:?}"),
            }
        );
        // Reduced, then read — or not, without Tesseract.
        assert!(
            matches!(outcome, Ok(_) | Err(ExtractError::EngineUnavailable)),
            "{label}: {outcome:?}"
        );
        worst = worst.max(peak);
    }
    eprintln!("OCR reading peak, worst: {:.1} MiB", worst as f64 / MIB);
    assert!(worst <= DECODE_PEAK_BYTES, "{:.1} MiB", worst as f64 / MIB);

    // At `MAX_PIXELS`, the picture goes to Tesseract as it is: nothing of
    // its size is decoded here.
    let (peak, _) = peak_of(
        lines_png(5000, 5000, png::ColorType::Rgba, png::BitDepth::Eight),
        "image/png",
    )
    .await;
    eprintln!(
        "OCR reading peak: RGBA PNG 5000x5000, as it is: {:.1} MiB",
        peak as f64 / MIB
    );
    assert!(peak <= 4 * 1024 * 1024, "{:.1} MiB", peak as f64 / MIB);
}
