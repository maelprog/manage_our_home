//! A till receipt read by `receipts::ocr::extract_text` (#1039), with the
//! readers of the API's image: Tesseract and poppler, at `/usr/bin`. A
//! checkout without them skips these tests after printing `skipping <its
//! name>`, which fails ci.yml's `test` job: there, they always run.
//!
//! The tests that start readers run one at a time (`serial`): the last
//! counts this process's children, which another test's would add to.
//!
//! The fixtures are in `tests/fixtures/receipts` (see its README).

use std::time::{Duration, Instant};

use bytes::Bytes;
use image::GrayImage;
use jpeg_encoder::{ImageBuffer, JpegColorType, SamplingFactor};
use serial_test::serial;

use manage_our_home::receipts::ocr::{
    extract_text, extract_text_within, ExtractError, MAX_FILE_BYTES, MAX_PAGES, MAX_PIXELS,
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
/// its header.
#[tokio::test]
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

/// The children of this process named `name`, zombies included.
fn children_named(name: &str) -> usize {
    let me = std::process::id().to_string();
    std::fs::read_dir("/proc")
        .unwrap()
        .filter_map(|entry| std::fs::read_to_string(entry.ok()?.path().join("stat")).ok())
        .filter(|stat| {
            let (Some(open), Some(close)) = (stat.find('('), stat.rfind(')')) else {
                return false;
            };
            let ppid = stat[close + 1..].split_whitespace().nth(1);
            &stat[open + 1..close] == name && ppid == Some(me.as_str())
        })
        .count()
}

/// Past the budget, the reading stops with its error, and the reader it
/// was waiting for is killed and reaped.
#[tokio::test]
#[serial]
async fn a_reading_past_its_budget_times_out_and_leaves_no_process() {
    if !readers_present("a_reading_past_its_budget_times_out_and_leaves_no_process") {
        return;
    }
    let budget = Duration::from_millis(150);
    let started = Instant::now();
    let outcome = extract_text_within(fixture("receipt-scan.pdf"), "application/pdf", budget).await;
    assert_eq!(outcome, Err(ExtractError::TimedOut));
    assert!(started.elapsed() < budget + Duration::from_secs(1));
    for reader in ["pdfinfo", "pdftotext", "pdftoppm", "tesseract"] {
        assert_eq!(children_named(reader), 0, "{reader}");
    }
}
