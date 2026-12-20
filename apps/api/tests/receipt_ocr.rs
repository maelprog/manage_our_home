//! A till receipt read by `receipts::ocr::extract_text` (#1039), with the
//! readers of the API's image: Tesseract and poppler, at `/usr/bin`. A
//! checkout without them skips these tests after printing `skipping <its
//! name>`, which fails ci.yml's `test` job: there, they always run.
//!
//! The tests that start readers run one at a time (`serial`).
//!
//! The fixtures are in `tests/fixtures/receipts` (see its README).

use std::time::{Duration, Instant};

use bytes::Bytes;
use image::GrayImage;
use jpeg_encoder::{ImageBuffer, JpegColorType, SamplingFactor};
use serial_test::serial;

use manage_our_home::receipts::ocr::{
    extract_text, ExtractError, MAX_FILE_BYTES, MAX_PAGES, MAX_PIXELS,
};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/receipts");

/// What every reading of the ticket must find: its articles and its
/// total, as printed.
const PRINTED: &[&str] = &[
    "LAIT DEMI ECREME",
    "PAIN DE MIE COMPLET",
    "YAOURT NATURE",
    "CAFE MOULU",
    "POMMES GOLDEN",
    "TOTAL",
];

fn fixture(name: &str) -> Bytes {
    Bytes::from(std::fs::read(format!("{FIXTURES}/{name}")).unwrap())
}

/// Whether the readers are installed; prints the skip line when not.
fn readers_present(test: &str) -> bool {
    let missing: Vec<_> = [
        "/usr/bin/tesseract",
        "/usr/bin/pdfinfo",
        "/usr/bin/pdftotext",
        "/usr/bin/pdftoppm",
    ]
    .into_iter()
    .filter(|path| !std::path::Path::new(path).exists())
    .collect();
    if missing.is_empty() {
        return true;
    }
    eprintln!("skipping {test}: missing {}", missing.join(", "));
    false
}

fn assert_printed(text: &str) {
    for article in PRINTED {
        assert!(text.contains(article), "{article:?} not in {text:?}");
    }
}

#[tokio::test]
#[serial]
async fn a_png_ticket_is_read() {
    if !readers_present("a_png_ticket_is_read") {
        return;
    }
    let text = extract_text(fixture("receipt.png"), "image/png")
        .await
        .unwrap();
    assert_printed(&text);
    // Each price on its article's line.
    assert!(text.contains("CAFE MOULU 250G 3,49"), "{text}");
}

#[tokio::test]
#[serial]
async fn a_jpeg_photo_of_a_ticket_is_read() {
    if !readers_present("a_jpeg_photo_of_a_ticket_is_read") {
        return;
    }
    let text = extract_text(fixture("receipt.jpg"), "image/jpeg")
        .await
        .unwrap();
    assert_printed(&text);
}

#[tokio::test]
#[serial]
async fn a_pdf_ticket_gives_its_own_text() {
    if !readers_present("a_pdf_ticket_gives_its_own_text") {
        return;
    }
    let text = extract_text(fixture("receipt-text.pdf"), "application/pdf")
        .await
        .unwrap();
    assert_printed(&text);
    // `pdftotext -layout` keeps the columns as printed: no OCR went
    // through it.
    assert!(text.contains("CAFE MOULU 250G            3,49"), "{text}");
}

#[tokio::test]
#[serial]
async fn a_scanned_pdf_ticket_is_read_by_ocr() {
    if !readers_present("a_scanned_pdf_ticket_is_read_by_ocr") {
        return;
    }
    let text = extract_text(fixture("receipt-scan.pdf"), "application/pdf")
        .await
        .unwrap();
    assert_printed(&text);
}

/// What Tesseract reads of `picture` handed to it as it is, with the
/// arguments of `receipts::ocr`: the reading before #1083, which never
/// enlarged a picture.
fn read_as_it_is(picture: &[u8]) -> String {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut tesseract = Command::new("/usr/bin/tesseract")
        .args(["stdin", "stdout", "-l", "fra+eng", "--psm", "6"])
        .env_clear()
        .env("OMP_THREAD_LIMIT", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    tesseract.stdin.take().unwrap().write_all(picture).unwrap();
    let out = tesseract.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// How many of the ticket's printed lines — articles and total, with
/// their prices as printed — a text holds.
fn lines_found(text: &str) -> usize {
    PRICED.iter().filter(|line| text.contains(*line)).count()
}

/// The ticket's priced lines, as `receipt.png` prints them.
const PRICED: &[&str] = &[
    "SUPERMARCHE DU CENTRE",
    "LAIT DEMI ECREME 1L 1,15",
    "PAIN DE MIE COMPLET 1,89",
    "YAOURT NATURE X4 2,30",
    "CAFE MOULU 250G 3,49",
    "POMMES GOLDEN",
    "0,812 kg x 2,50 EUR/kg 2,03",
    "TOTAL 10,86",
];

/// `receipt.png` (26 px text) at a quarter of each side: text about 6 px
/// high, as on the screenshot of a ticket that prompted #1083 (242 px
/// wide). Enlarged before Tesseract, it reads better than as it is.
#[tokio::test]
#[serial]
async fn a_low_resolution_ticket_is_enlarged_and_read_better() {
    if !readers_present("a_low_resolution_ticket_is_enlarged_and_read_better") {
        return;
    }
    let ticket = image::load_from_memory(&fixture("receipt.png"))
        .unwrap()
        .into_luma8();
    let small = image::imageops::resize(
        &ticket,
        ticket.width() / 4,
        ticket.height() / 4,
        image::imageops::FilterType::Triangle,
    );
    let mut png = std::io::Cursor::new(Vec::new());
    small.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let png = png.into_inner();

    let before = read_as_it_is(&png);
    let after = extract_text(Bytes::from(png), "image/png").await.unwrap();
    eprintln!(
        "{}x{}: {} of {} priced lines as it is, {} enlarged",
        small.width(),
        small.height(),
        lines_found(&before),
        PRICED.len(),
        lines_found(&after),
    );
    assert!(
        lines_found(&after) > lines_found(&before),
        "as it is:\n{before}\nenlarged:\n{after}"
    );
    // Every article and the total, which the picture as it is loses.
    assert!(PRINTED.iter().any(|article| !before.contains(article)));
    assert_printed(&after);
}

/// The time left of `TIME_BUDGET` on the longest enlargements: tickets
/// 119 and 80 px wide enlarged four, three or twice and one 239 px wide
/// enlarged twice, each as long as `UPSCALED_MAX_SIDE` lets it be, dense
/// with text from top to bottom — `receipt.png` brought to their width,
/// its text 3 to 10 px high, stacked (#1102, #1158). A measure, not a
/// check: its time is the machine's. Run it with
/// `--release -- --ignored --nocapture`.
#[tokio::test]
#[serial]
#[ignore = "a measure: run with --release -- --ignored --nocapture"]
async fn the_densest_enlargements_leave_this_much_of_their_budget() {
    use manage_our_home::receipts::ocr::{upscale_factor, TIME_BUDGET, UPSCALED_MAX_SIDE};

    if !readers_present("the_densest_enlargements_leave_this_much_of_their_budget") {
        return;
    }
    let lines = |text: &str| text.lines().filter(|line| !line.trim().is_empty()).count();
    for (width, factor) in [(119, 4), (119, 3), (119, 2), (80, 3), (239, 2)] {
        let height = UPSCALED_MAX_SIDE / factor;
        assert_eq!(upscale_factor(width, height), factor);
        let png = dense_png(width, height);
        let dense = image::load_from_memory(&png).unwrap().into_luma8();

        // Tesseract alone on about the same enlargement, for its share.
        let big = image::imageops::resize(
            &dense,
            width * factor,
            height * factor,
            image::imageops::FilterType::CatmullRom,
        );
        let mut big_png = std::io::Cursor::new(Vec::new());
        big.write_to(&mut big_png, image::ImageFormat::Png).unwrap();
        let start = Instant::now();
        let alone = read_as_it_is(&big_png.into_inner());
        let alone_took = start.elapsed();

        let start = Instant::now();
        let outcome = extract_text(Bytes::from(png), "image/png").await;
        let took = start.elapsed();
        eprintln!(
            "{width}x{height} enlarged x{factor}: {:?} in {:.2} s, \
             {:.2} s of {} s left, {} lines of text; Tesseract alone {:.2} s, {} lines",
            outcome.as_ref().map(|_| "read").map_err(|e| e.code()),
            took.as_secs_f64(),
            TIME_BUDGET.saturating_sub(took).as_secs_f64(),
            TIME_BUDGET.as_secs(),
            lines(outcome.as_deref().unwrap_or_default()),
            alone_took.as_secs_f64(),
            lines(&alone),
        );
        assert!(outcome.is_ok(), "{width}x{height}: {outcome:?}");
    }
}

/// `receipt.png` brought to `width`, stacked down to `height` — a ticket
/// dense with text from top to bottom — as a grey PNG.
fn dense_png(width: u32, height: u32) -> Vec<u8> {
    let ticket = image::load_from_memory(&fixture("receipt.png"))
        .unwrap()
        .into_luma8();
    let copy = ticket.height() * width / ticket.width();
    let narrow =
        image::imageops::resize(&ticket, width, copy, image::imageops::FilterType::Triangle);
    let dense = GrayImage::from_fn(width, height, |x, y| *narrow.get_pixel(x, y % copy));
    let mut png = std::io::Cursor::new(Vec::new());
    dense.write_to(&mut png, image::ImageFormat::Png).unwrap();
    png.into_inner()
}

/// A long narrow ticket is enlarged less, or not at all, rather than
/// failed (#1158): dense with text, 119 × 9337 enlarged three times and
/// 80 × 7812 four times ran past `TIME_BUDGET`; 119 × 21 008 enlarged twice
/// was past what Tesseract reads, which it read as it is before #1083.
#[tokio::test]
#[serial]
async fn a_long_narrow_ticket_is_read_rather_than_failed() {
    if !readers_present("a_long_narrow_ticket_is_read_rather_than_failed") {
        return;
    }
    let mut failed = Vec::new();
    for (width, height) in [(119, 9_337), (80, 7_812), (119, 21_008)] {
        let start = Instant::now();
        let outcome = extract_text(Bytes::from(dense_png(width, height)), "image/png").await;
        eprintln!(
            "{width}x{height}: {:?} in {:.2} s",
            outcome.as_ref().map(|_| "read").map_err(|e| e.code()),
            start.elapsed().as_secs_f64()
        );
        if let Err(e) = outcome {
            failed.push(format!("{width}x{height}: {e:?}"));
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

/// A white JPEG `jpeg-encoder` draws row by row, in grey or CMYK.
struct White {
    width: u16,
    height: u16,
    colour: JpegColorType,
}

impl ImageBuffer for White {
    fn get_jpeg_color_type(&self) -> JpegColorType {
        self.colour
    }

    fn width(&self) -> u16 {
        self.width
    }

    fn height(&self) -> u16 {
        self.height
    }

    fn fill_buffers(&self, _y: u16, buffers: &mut [Vec<u8>; 4]) {
        let white: &[u8] = match self.colour {
            JpegColorType::Luma => &[255],
            _ => &[0, 0, 0, 0],
        };
        for _ in 0..self.width {
            for (buffer, &value) in buffers.iter_mut().zip(white) {
                buffer.push(value);
            }
        }
    }
}

/// A narrow picture past the bounds of the readers made here — a side
/// past `avatar::MAX_JPEG_SIDE`, progressive coefficients past
/// `avatar::MAX_PROGRESSIVE_COEFFICIENT_BYTES` — is not enlarged but
/// read as it is, as it was before #1083: not refused. Since #1158, both
/// are past `UPSCALED_MAX_SIDE` enlarged (the second past
/// `UPSCALED_MAX_PIXELS` too, since #1102), and neither is even tried.
#[tokio::test]
#[serial]
async fn a_narrow_picture_past_the_enlargement_bounds_is_read_as_it_is() {
    if !readers_present("a_narrow_picture_past_the_enlargement_bounds_is_read_as_it_is") {
        return;
    }
    for (label, picture, progressive) in [
        (
            "grey JPEG 100x20000",
            White {
                width: 100,
                height: 20_000,
                colour: JpegColorType::Luma,
            },
            false,
        ),
        (
            "CMYK progressive JPEG 245x12200",
            White {
                width: 245,
                height: 12_200,
                colour: JpegColorType::Cmyk,
            },
            true,
        ),
    ] {
        let mut jpeg = Vec::new();
        let mut encoder = jpeg_encoder::Encoder::new(&mut jpeg, 85);
        encoder.set_sampling_factor(SamplingFactor::F_1_1);
        encoder.set_progressive(progressive);
        encoder.encode_image(picture).unwrap();
        let outcome = extract_text(Bytes::from(jpeg), "image/jpeg").await;
        assert!(outcome.is_ok(), "{label}: {outcome:?}");
    }
}

/// The ticket of `receipt.png`, each pixel made a `scale` × `scale` block,
/// on a white `width` × `height` page: a picture of any size, drawn row by
/// row.
struct Enlarged {
    ticket: GrayImage,
    scale: u32,
    width: u32,
    height: u32,
}

impl Enlarged {
    fn new(width: u32, height: u32, scale: u32) -> Self {
        let ticket = image::load_from_memory(&fixture("receipt.png"))
            .unwrap()
            .into_luma8();
        assert!(ticket.width() * scale <= width && ticket.height() * scale <= height);
        Enlarged {
            ticket,
            scale,
            width,
            height,
        }
    }

    fn grey(&self, x: u32, y: u32) -> u8 {
        let (x, y) = (x / self.scale, y / self.scale);
        if x < self.ticket.width() && y < self.ticket.height() {
            self.ticket.get_pixel(x, y).0[0]
        } else {
            255
        }
    }

    fn png(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.width, self.height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        let mut stream = writer.stream_writer().unwrap();
        let mut row = Vec::with_capacity(self.width as usize * 3);
        for y in 0..self.height {
            row.clear();
            for x in 0..self.width {
                let g = self.grey(x, y);
                row.extend_from_slice(&[g, g, g]);
            }
            std::io::Write::write_all(&mut stream, &row).unwrap();
        }
        stream.finish().unwrap();
        writer.finish().unwrap();
        out
    }

    fn jpeg(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = jpeg_encoder::Encoder::new(&mut out, 85);
        encoder.set_sampling_factor(SamplingFactor::F_2_2);
        encoder.encode_image(self).unwrap();
        out
    }
}

impl ImageBuffer for &Enlarged {
    fn get_jpeg_color_type(&self) -> JpegColorType {
        JpegColorType::Ycbcr
    }

    fn width(&self) -> u16 {
        self.width as u16
    }

    fn height(&self) -> u16 {
        self.height as u16
    }

    fn fill_buffers(&self, y: u16, buffers: &mut [Vec<u8>; 4]) {
        for x in 0..self.width {
            buffers[0].push(self.grey(x, u32::from(y)));
            buffers[1].push(128);
            buffers[2].push(128);
        }
    }
}

/// 48 Mpx is past `MAX_PIXELS`: such a picture is reduced in this
/// process, then read.
const _: () = assert!(8000 * 6000 > MAX_PIXELS);

/// A 48 Mpx PNG, reduced row by row.
#[tokio::test]
#[serial]
async fn a_48_mpx_png_is_reduced_then_read() {
    if !readers_present("a_48_mpx_png_is_reduced_then_read") {
        return;
    }
    let page = Enlarged::new(8000, 6000, 9);
    let png = page.png();
    assert!(png.len() <= MAX_FILE_BYTES, "{}", png.len());
    let started = Instant::now();
    let text = extract_text(Bytes::from(png), "image/png").await.unwrap();
    assert_printed(&text);
    eprintln!("48 Mpx PNG: read in {:?}", started.elapsed());
}

/// A 48 Mpx JPEG, reduced in the inverse DCT.
#[tokio::test]
#[serial]
async fn a_48_mpx_jpeg_is_reduced_then_read() {
    if !readers_present("a_48_mpx_jpeg_is_reduced_then_read") {
        return;
    }
    let page = Enlarged::new(8000, 6000, 9);
    let jpeg = page.jpeg();
    assert!(jpeg.len() <= MAX_FILE_BYTES, "{}", jpeg.len());
    let started = Instant::now();
    let text = extract_text(Bytes::from(jpeg), "image/jpeg").await.unwrap();
    assert_printed(&text);
    eprintln!("48 Mpx JPEG: read in {:?}", started.elapsed());
}

/// A WebP is decoded whole or not at all: past `MAX_PIXELS`, refused on
/// its header. Serial with the readings: it waits for the process's
/// permit before its header is read, and its time is counted.
#[tokio::test]
#[serial]
async fn a_webp_past_the_pixel_bound_is_refused() {
    let (width, height) = (6000, 5000);
    let blank = vec![255u8; width * height * 3];
    let mut webp = Vec::new();
    image::ImageEncoder::write_image(
        image::codecs::webp::WebPEncoder::new_lossless(&mut webp),
        &blank,
        width as u32,
        height as u32,
        image::ExtendedColorType::Rgb8,
    )
    .unwrap();
    drop(blank);
    let started = Instant::now();
    let outcome = extract_text(Bytes::from(webp), "image/webp").await;
    assert_eq!(outcome, Err(ExtractError::ImageTooLarge));
    assert!(started.elapsed() < Duration::from_secs(1));
}

/// A PDF of `pages` blank pages.
fn blank_pdf(pages: u32) -> Vec<u8> {
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {pages} >>",
            (0..pages)
                .map(|i| format!("{} 0 R", i + 3))
                .collect::<Vec<_>>()
                .join(" ")
        ),
    ];
    for _ in 0..pages {
        objects.push("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>".to_owned());
    }
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    pdf
}

#[tokio::test]
#[serial]
async fn a_pdf_of_500_pages_is_refused_on_its_count() {
    if !readers_present("a_pdf_of_500_pages_is_refused_on_its_count") {
        return;
    }
    let started = Instant::now();
    let outcome = extract_text(Bytes::from(blank_pdf(500)), "application/pdf").await;
    assert_eq!(outcome, Err(ExtractError::TooManyPages));
    assert!(started.elapsed() < Duration::from_secs(2));
    // At the bound, the pages are read: blank, they give no text.
    let outcome = extract_text(Bytes::from(blank_pdf(MAX_PAGES)), "application/pdf").await;
    assert_eq!(outcome, Ok(String::new()));
}

#[tokio::test]
#[serial]
async fn an_encrypted_pdf_is_refused() {
    if !readers_present("an_encrypted_pdf_is_refused") {
        return;
    }
    // A password to open it.
    let outcome = extract_text(fixture("receipt-encrypted.pdf"), "application/pdf").await;
    assert_eq!(outcome, Err(ExtractError::Encrypted));
    // None to open it, a password to copy its text: refused all the same.
    let outcome = extract_text(fixture("receipt-owner-locked.pdf"), "application/pdf").await;
    assert_eq!(outcome, Err(ExtractError::Encrypted));
}

#[tokio::test]
#[serial]
async fn a_damaged_file_is_unreadable() {
    if !readers_present("a_damaged_file_is_unreadable") {
        return;
    }
    let mut png = fixture("receipt.png").to_vec();
    png.truncate(200);
    let outcome = extract_text(Bytes::from(png), "image/png").await;
    assert_eq!(outcome, Err(ExtractError::Unreadable));
    let outcome = extract_text(Bytes::from_static(b"%PDF-1.4\nnothing"), "application/pdf").await;
    assert_eq!(outcome, Err(ExtractError::Unreadable));
    // Damaged all the same, whatever key it names.
    let outcome = extract_text(
        Bytes::from_static(b"%PDF-1.4\ntrailer << /Encrypt 7 0 R >>\n%%EOF\n"),
        "application/pdf",
    )
    .await;
    assert_eq!(outcome, Err(ExtractError::Unreadable));
}

#[tokio::test]
async fn a_file_that_is_no_picture_is_refused() {
    let html = Bytes::from_static(b"<!doctype html><html><body>TOTAL 10,86</body></html>");
    assert_eq!(
        extract_text(html.clone(), "text/html").await,
        Err(ExtractError::UnsupportedType)
    );
    // Announced as a picture: the bytes decide.
    assert_eq!(
        extract_text(html, "image/png").await,
        Err(ExtractError::UnsupportedType)
    );
    let gif = Bytes::from_static(b"GIF89a\x01\x00\x01\x00\x00\x00\x00;");
    assert_eq!(
        extract_text(gif, "image/gif").await,
        Err(ExtractError::UnsupportedType)
    );
}

#[tokio::test]
async fn a_file_past_the_size_bound_is_refused() {
    let mut png = fixture("receipt.png").to_vec();
    png.resize(MAX_FILE_BYTES + 1, 0);
    assert_eq!(
        extract_text(Bytes::from(png), "image/png").await,
        Err(ExtractError::TooLarge)
    );
}
