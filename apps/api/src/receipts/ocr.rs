//! A till receipt read off a picture or a PDF (#1039): the text the import
//! hands to `parse::parse_receipt`. Local, nothing leaves the server:
//! Tesseract for the pictures, poppler for the PDFs, both run as
//! subprocesses of the API, in its image (`apps/api/Dockerfile`).
//!
//! The file is the member's upload, so every byte of it is untrusted, and
//! the readers that take it are C programs. What bounds them:
//!
//! - before anything runs: the file's size (`MAX_FILE_BYTES`), its type by
//!   its bytes and agreeing with the one announced (`Kind`), a picture's
//!   dimensions on its header, a PDF's page count and encryption on
//!   `pdfinfo`'s report (`MAX_PAGES`, encrypted ones refused);
//! - at most `OCR_PERMITS` readings at once in the process (`OCRS`), each
//!   within `TIME_BUDGET` from the call, permit wait included — the import
//!   takes the permit without waiting (`Reading`); a reduction keeps it to
//!   its end, even past a cancelled request (`blocking_under`);
//! - each subprocess (`run_confined`): no shell, a fixed program by its
//!   absolute path, arguments that are `'static` — none is ever built from
//!   the file, which only ever reaches a program through its standard
//!   input; an empty environment; `SUBPROCESS_ADDRESS_SPACE` of address
//!   space, no file written (`RLIMIT_FSIZE` 0), no core dump; a seccomp
//!   filter that refuses `socket` and `io_uring_setup`, so no network —
//!   Debian's Tesseract is linked to libcurl and reads an `http://` image
//!   name; its output read up to a bound; killed and reaped at the
//!   deadline.
//!
//! A picture of up to `MAX_PIXELS` goes to Tesseract as it is, unless its
//! short side is under `UPSCALE_SHORT_SIDE`: its text is then a few
//! pixels high, which Tesseract misreads, and it is made grey and enlarged
//! first (`upscale_factor`, `enlarge`; #1083) — a screenshot of a ticket
//! 242 px wide, text about 6 px high, gave 7 of its 25 article lines with
//! their total as it was, 18 twice as large (2026-12-05). A larger one is
//! reduced first, in this process, to grey (arbitrage of 2026-11-28:
//! reduce, do not refuse). Either runs under the reading's own permit —
//! not the avatar's `avatar::DECODES` (arbitrage of 2026-11-28, #1040) —
//! and within the avatar's bound
//! (`avatar::DECODE_PEAK_BYTES`; `tests/receipt_ocr_memory.rs` counted
//! 32.0 MiB at most for a reduction on 2026-11-28, on 28 cores as on one,
//! a CMYK JPEG of 16 384²; 38.2 MiB for an enlargement on 2026-12-18, on
//! 7 cores, a progressive CMYK JPEG of 479 × 5219 enlarged twice to
//! `UPSCALED_MAX_PIXELS`): a JPEG in
//! the inverse DCT to `REDUCED_JPEG_MAX_PIXELS` up to 200 Mpx, to 4.2 Mpx
//! at most past it (`avatar::decode_jpeg_reduced`), a PNG row by row to
//! `REDUCED_PNG_MAX_PIXELS` (`reduce_png`), so neither ever exists at full
//! size here. A WebP cannot
//! be read but whole: past `MAX_PIXELS` it is refused (`ImageTooLarge`),
//! as a progressive JPEG whose coefficients pass the avatar's bound is.
//!
//! A PDF gives its own text when it has some (`pdftotext`); a scan gives
//! none, and its pages are rendered (`pdftoppm`, long side `PAGE_SIDE`)
//! and read by Tesseract one after the other.

use std::io::Cursor;
use std::sync::LazyLock;
use std::time::Duration;

use bytes::Bytes;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::Semaphore;
use tokio::time::Instant;

use crate::avatar::{self, AvatarError};

/// The largest file read, in bytes: the attachments' cap (arbitrage of
/// 2026-11-28, #1040), 10 MiB before it.
pub const MAX_FILE_BYTES: usize = crate::storage::MAX_ATTACHMENT_SIZE_BYTES;

/// The largest picture handed to Tesseract as it is, in pixels (arbitrage
/// of 2026-11-28). Tesseract 5.3.0 (bookworm) read a 25 Mpx RGBA PNG of a
/// ticket at 355 MiB resident (2026-11-28), under
/// `SUBPROCESS_ADDRESS_SPACE`.
pub const MAX_PIXELS: u64 = 25_000_000;

/// What a PNG past `MAX_PIXELS` is reduced to, in pixels of grey. Read row
/// by row, it holds little besides the output and its encoding.
pub const REDUCED_PNG_MAX_PIXELS: u64 = 12_000_000;

/// What a JPEG past `MAX_PIXELS` is reduced to, in pixels: an eighth of
/// `MAX_PIXELS`, so that any JPEG to reduce is read at a quarter of each
/// side (48 Mpx at 3 Mpx), an eighth past 50 Mpx. Past 200 Mpx an eighth
/// is still more, and is read all the same: `avatar::MAX_JPEG_SIDE`² / 64,
/// 4.2 Mpx, at most (`jpeg_reduction_request`). `jpeg_decoder` holds
/// each component and the colour frame at once: at a half, a 48 Mpx
/// colour frame held 68.7 MiB, past `avatar::DECODE_PEAK_BYTES`; at a
/// quarter of `MAX_PIXELS`, a 100 Mpx CMYK one 47.7 MiB, too close to it
/// (`tests/receipt_ocr_memory.rs`, 2026-11-28).
pub const REDUCED_JPEG_MAX_PIXELS: u64 = MAX_PIXELS / 8;

/// The short side under which a picture is enlarged before Tesseract
/// (#1083), in pixels: a ticket that narrow prints its text a few pixels
/// high. Measured on the screenshot of a ticket 242 px wide (2026-12-05),
/// article lines read with their total, of 25: 7 as it was, 18 enlarged
/// twice or three times (484 or 726 px), 15 four times: the smallest
/// factor that brings it to 480 px is two. The fixtures of
/// `tests/receipt_ocr.rs`, 640 and 800 px wide, are not enlarged.
pub const UPSCALE_SHORT_SIDE: u32 = 480;

/// The most a picture's side is enlarged by: a tinier one is not a
/// ticket that more pixels would make legible.
pub const MAX_UPSCALE: u32 = 4;

/// The largest an enlarged picture may be, in pixels of grey: what
/// `enlarge` holds within `avatar::DECODE_PEAK_BYTES`
/// (`tests/receipt_ocr_memory.rs`), and lowered from 12 Mpx for the time
/// Tesseract takes (#1102). A ticket 119 px wide dense with text, enlarged
/// four times to this bound, was read with 1.8 to 2.4 s of `TIME_BUDGET`
/// to spare at 12 Mpx (119 × 6300), 2.7 to 5.5 s at 10 Mpx (119 × 5252):
/// release builds on development machines, 2026-12-09 and 10, not the
/// staging node (`tests/receipt_ocr.rs`). This bound alone does not keep a
/// reading within `TIME_BUDGET`; `UPSCALED_MAX_SIDE` bounds it further.
pub const UPSCALED_MAX_PIXELS: u64 = 10_000_000;
const _: () = assert!(UPSCALED_MAX_PIXELS <= MAX_PIXELS);

/// The longest an enlarged picture's side may be, in pixels (#1158).
/// Tesseract's time follows the lines of text it finds rather than the
/// enlarged pixels, and these are bounded by the enlarged long side: a
/// ticket 119 px wide dense with text, enlarged three times to 357 ×
/// 28 011 (under `UPSCALED_MAX_PIXELS`), took 20.2 s of Tesseract alone,
/// one 80 px wide enlarged four times to 320 × 31 248, 23.6 s. At this
/// bound, a measured margin, not a guarantee: the slowest of
/// `receipt.png` stacked, 119 × 6000 enlarged twice, took 8.2 s (16 384 px
/// gave up to 11.9 s); random text in DejaVu Mono, 150 × 6000 and
/// 110 × 6000 enlarged twice, 12.5 and 12.4 s (Tesseract alone, two
/// development machines, 2026-12-18). A machine 1.6 times
/// slower, as some of #1102's were, would reach `TIME_BUDGET`. It keeps
/// the enlarged picture under `TESSERACT_MAX_SIDE` too.
pub const UPSCALED_MAX_SIDE: u32 = 12_000;

/// The longest side Tesseract reads, in pixels: past it, it refuses the
/// picture (« Image too large », 5.3.0, 238 × 32 768 refused and 238 ×
/// 32 767 read on 2026-12-18), which the reading reports `Unreadable`.
pub const TESSERACT_MAX_SIDE: u32 = 32_767;
const _: () = assert!(UPSCALED_MAX_SIDE <= TESSERACT_MAX_SIDE);

/// The most pages a PDF may have (arbitrage of 2026-11-28). A longer one is
/// refused on its page count, before anything is rendered.
pub const MAX_PAGES: u32 = 3;

/// Everything one reading may take, from the call: the wait for a permit,
/// every subprocess, the reduction (arbitrage of 2026-11-28).
pub const TIME_BUDGET: Duration = Duration::from_secs(20);

/// Readings at once in the process (arbitrages of 2026-11-28): one, its
/// reduction included. The import refuses another while it goes
/// (`Reading::try_start`).
pub const OCR_PERMITS: usize = 1;

/// The address space of each subprocess (`RLIMIT_AS`), in bytes (arbitrage
/// of 2026-11-28). A reader that needs more fails its allocation and the
/// reading fails with it (`Unreadable`).
pub const SUBPROCESS_ADDRESS_SPACE: u64 = 512 * 1024 * 1024;

/// The long side a PDF page is rendered to, in pixels: 300 dpi on an A4
/// page, about as much on an 80 mm ticket 30 cm long; 12.25 Mpx at most,
/// under `MAX_PIXELS`, whatever size the page declares.
pub const PAGE_SIDE: u32 = 3500;

/// Bound on the text read from a subprocess, in bytes.
const MAX_TEXT_BYTES: usize = 1024 * 1024;

/// Bound on what is kept of a subprocess's standard error, in bytes; the
/// rest is read and dropped.
const MAX_ERROR_BYTES: usize = 4096;

/// Bound on one rendered page, in bytes: a grey PNG of `PAGE_SIDE`² is at
/// most 12.25 MB and its framing.
const MAX_PAGE_IMAGE_BYTES: usize = 13 * 1024 * 1024;

/// Bound on the side of a PNG reduced row by row: its row buffers follow
/// its width.
const MAX_REDUCED_PNG_SIDE: u32 = 32_768;

/// What `png` may allocate for a header or a reduction: its row buffers
/// and the chunks it inflates.
const PNG_DECODER_BYTES: usize = 8 * 1024 * 1024;

const TESSERACT: &str = "/usr/bin/tesseract";
const PDFINFO: &str = "/usr/bin/pdfinfo";
const PDFTOTEXT: &str = "/usr/bin/pdftotext";
const PDFTOPPM: &str = "/usr/bin/pdftoppm";

/// French and English, one uniform block of text (`--psm 6`): the default
/// page segmentation reads a ticket's prices as a column of their own,
/// away from their articles.
///
/// A standard input that is no picture, Tesseract takes for a list of
/// pictures to read, by path or URL, one a line. It is only ever given a
/// picture: an upload sniffed as one (`sniff`), a reduction (a PNG) or an
/// enlargement (a PGM) made here, a page `pdftoppm` rendered.
const TESSERACT_ARGS: &[&str] = &["stdin", "stdout", "-l", "fra+eng", "--psm", "6"];
const PDFINFO_ARGS: &[&str] = &["-"];
const PDFTOTEXT_ARGS: &[&str] = &["-f", "1", "-l", "3", "-layout", "-enc", "UTF-8", "-", "-"];
/// One page rendered in grey at `PAGE_SIDE`, written as a PNG to the
/// standard output. One entry per page up to `MAX_PAGES`.
const PDFTOPPM_ARGS: [&[&str]; MAX_PAGES as usize] = [
    &[
        "-f",
        "1",
        "-l",
        "1",
        "-gray",
        "-png",
        "-scale-to",
        "3500",
        "-",
    ],
    &[
        "-f",
        "2",
        "-l",
        "2",
        "-gray",
        "-png",
        "-scale-to",
        "3500",
        "-",
    ],
    &[
        "-f",
        "3",
        "-l",
        "3",
        "-gray",
        "-png",
        "-scale-to",
        "3500",
        "-",
    ],
];
const _: () = assert!(PAGE_SIDE == 3500 && MAX_PAGES == 3);

/// The process-wide pool of reading permits.
static OCRS: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(OCR_PERMITS));

/// Why a file gave no text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtractError {
    /// Over `MAX_FILE_BYTES`.
    TooLarge,
    /// Not a PNG, JPEG, WebP or PDF by its bytes, or not of the type
    /// announced.
    UnsupportedType,
    /// Of an accepted type, but its reader failed on it — damaged, or past
    /// what a reader may hold.
    Unreadable,
    /// A picture past the bounds of its reduction.
    ImageTooLarge,
    /// A PDF over `MAX_PAGES`.
    TooManyPages,
    /// An encrypted PDF, with or without a password to open it.
    Encrypted,
    /// Past `TIME_BUDGET`.
    TimedOut,
    /// A reader is missing, or could not be started confined.
    EngineUnavailable,
    /// Another reading holds the process's permit (`Reading::try_start`).
    Busy,
}

impl ExtractError {
    /// A stable code for the import's answer.
    pub fn code(self) -> &'static str {
        match self {
            ExtractError::TooLarge => "file_too_large",
            ExtractError::UnsupportedType => "unsupported_file_type",
            ExtractError::Unreadable => "unreadable_file",
            ExtractError::ImageTooLarge => "image_too_large",
            ExtractError::TooManyPages => "too_many_pages",
            ExtractError::Encrypted => "encrypted_pdf",
            ExtractError::TimedOut => "ocr_timed_out",
            ExtractError::EngineUnavailable => "ocr_unavailable",
            ExtractError::Busy => "ocr_busy",
        }
    }
}

/// The types read, by their bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Png,
    Jpeg,
    Webp,
    Pdf,
}

/// The process's reading permit, held: the import takes it before it
/// stores anything, and reads under it (`Reading::extract_text`).
pub struct Reading {
    permit: Permit,
}

impl Reading {
    /// The permit at once, or `Busy` when another reading holds it: the
    /// import answers 503 rather than queue a member behind a reading of
    /// up to `TIME_BUDGET` (arbitrage of 2026-11-28).
    pub fn try_start() -> Result<Reading, ExtractError> {
        OCRS.try_acquire()
            .map(|permit| Reading { permit })
            .map_err(|_| ExtractError::Busy)
    }

    /// `extract_text` under this permit: within `TIME_BUDGET` from this
    /// call, with nothing to wait for.
    pub async fn extract_text(self, bytes: Bytes, mime: &str) -> Result<String, ExtractError> {
        let deadline = Instant::now() + TIME_BUDGET;
        let kind = admit(&bytes, mime)?;
        read(bytes, kind, deadline, self.permit).await
    }
}

/// Whether a reading holds the permit now. Only a hint: the permit may be
/// taken or given back the moment after.
pub fn is_busy() -> bool {
    OCRS.available_permits() == 0
}

/// The type of an upload, sniffed from its bytes alone, when it is one
/// read here: what the import stores it as and hands `extract_text`.
pub fn receipt_type(bytes: &[u8]) -> Option<&'static str> {
    match infer::get(bytes).map(|kind| kind.mime_type()) {
        Some(mime @ ("image/png" | "image/jpeg" | "image/webp" | "application/pdf")) => Some(mime),
        _ => None,
    }
}

/// The text of a till receipt, a PNG, JPEG or WebP picture or a PDF of
/// type `mime` — the type the upload was sniffed as, checked again here
/// on the bytes. See the module comment for the bounds.
pub async fn extract_text(bytes: Bytes, mime: &str) -> Result<String, ExtractError> {
    extract_text_within(bytes, mime, TIME_BUDGET).await
}

/// `extract_text` within `budget` rather than `TIME_BUDGET`: for the test
/// of the deadline.
async fn extract_text_within(
    bytes: Bytes,
    mime: &str,
    budget: Duration,
) -> Result<String, ExtractError> {
    let deadline = Instant::now() + budget;
    let kind = admit(&bytes, mime)?;
    let permit = tokio::time::timeout_at(deadline, OCRS.acquire())
        .await
        .map_err(|_| ExtractError::TimedOut)?
        .map_err(|_| ExtractError::EngineUnavailable)?;
    read(bytes, kind, deadline, permit).await
}

/// What is checked before a reading: the size, then the type.
fn admit(bytes: &[u8], mime: &str) -> Result<Kind, ExtractError> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(ExtractError::TooLarge);
    }
    sniff(bytes, mime)
}

/// A file of `kind` read, under `permit`, by `deadline`.
async fn read(
    bytes: Bytes,
    kind: Kind,
    deadline: Instant,
    permit: Permit,
) -> Result<String, ExtractError> {
    match kind {
        Kind::Pdf => {
            // Its subprocesses are killed with the future (`run_confined`).
            let _permit = permit;
            read_pdf(bytes, deadline).await
        }
        Kind::Png | Kind::Jpeg | Kind::Webp => read_picture(bytes, kind, deadline, permit).await,
    }
}

/// A picture: enlarged when its short side is under `UPSCALE_SHORT_SIDE`,
/// as it is up to `MAX_PIXELS`, reduced past it.
async fn read_picture(
    bytes: Bytes,
    kind: Kind,
    deadline: Instant,
    permit: Permit,
) -> Result<String, ExtractError> {
    let (width, height) = picture_dimensions(&bytes, kind)?;
    let factor = upscale_factor(width, height);
    let (picture, _permit) = if factor > 1 && enlargeable(&bytes, kind) {
        // Under the reading's permit too, for the same reason; the
        // picture is small enough to be read whole (`UPSCALED_MAX_PIXELS`).
        // Past the bounds of the readers made here (a JPEG side past
        // `avatar::MAX_JPEG_SIDE`, its progressive coefficients past
        // theirs, a PNG side past `MAX_REDUCED_PNG_SIDE`), it goes to
        // Tesseract as it is, as it did before #1083: under `MAX_PIXELS`.
        let until = deadline.into_std();
        let ((enlarged, bytes), permit) = blocking_under(permit, move || {
            (enlarge(&bytes, kind, factor, until), bytes)
        })
        .await?;
        (enlarged_or_as_it_is(enlarged, bytes)?, permit)
    } else if u64::from(width) * u64::from(height) <= MAX_PIXELS {
        (bytes, permit)
    } else {
        // Under the reading's own permit, one in the process (`OCRS`), not
        // the avatar's `DECODES` (arbitrage of 2026-11-28): a reduction may
        // run up to `TIME_BUDGET`, and the photos and thumbnails waiting on
        // `DECODES` would wait that long. The permit goes with the
        // reduction, to its end even when the request is cancelled
        // (`blocking_under`).
        let until = deadline.into_std();
        let (reduced, permit) = blocking_under(permit, move || reduce(&bytes, kind, until)).await?;
        (Bytes::from(reduced?), permit)
    };
    tesseract(picture, deadline).await
}

/// What goes to Tesseract once `picture`'s enlargement is tried: the
/// enlargement, or the picture as it is when the readers made here refuse
/// it (`ImageTooLarge`), as before #1083. Any other failure is the
/// reading's: a damaged picture (`Unreadable`) is not read, and none is
/// read past the deadline (`TimedOut`; #1102).
fn enlarged_or_as_it_is(
    enlarged: Result<Vec<u8>, ExtractError>,
    picture: Bytes,
) -> Result<Bytes, ExtractError> {
    match enlarged {
        Ok(enlarged) => Ok(Bytes::from(enlarged)),
        Err(ExtractError::ImageTooLarge) => Ok(picture),
        Err(e) => Err(e),
    }
}

/// A reading permit of `OCRS`, held.
type Permit = tokio::sync::SemaphorePermit<'static>;

/// `work` run off the async workers under `permit`, handed back with its
/// outcome. The permit goes into the blocking task: a request cancelled
/// while it runs drops the future awaiting it, not the task, which
/// `spawn_blocking` cannot stop — the permit is given back when the work
/// ends, never before (#1064).
async fn blocking_under<T: Send + 'static>(
    permit: Permit,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<(T, Permit), ExtractError> {
    tokio::task::spawn_blocking(move || (work(), permit))
        .await
        .map_err(|_| ExtractError::Unreadable)
}

/// A picture's dimensions, from its header alone.
fn picture_dimensions(bytes: &[u8], kind: Kind) -> Result<(u32, u32), ExtractError> {
    match kind {
        Kind::Png => {
            let reader = png_decoder(bytes).read_info().map_err(png_refusal)?;
            Ok((reader.info().width, reader.info().height))
        }
        Kind::Jpeg => {
            let frame = avatar::scan_jpeg_header(bytes)
                .map_err(avatar_refusal)?
                .frame;
            Ok((u32::from(frame.width), u32::from(frame.height)))
        }
        Kind::Webp => image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::WebP)
            .into_dimensions()
            .map_err(|_| ExtractError::Unreadable),
        Kind::Pdf => Err(ExtractError::UnsupportedType),
    }
}

/// A picture past `MAX_PIXELS`, reduced and made grey, encoded as a PNG.
/// CPU-bound: run off the async workers.
fn reduce(bytes: &[u8], kind: Kind, until: std::time::Instant) -> Result<Vec<u8>, ExtractError> {
    let (width, height, grey) = match kind {
        Kind::Jpeg => reduce_jpeg(bytes, until)?,
        Kind::Png => reduce_png(bytes, until)?,
        Kind::Webp | Kind::Pdf => return Err(ExtractError::ImageTooLarge),
    };
    let mut png = Vec::new();
    image::ImageEncoder::write_image(
        image::codecs::png::PngEncoder::new(&mut png),
        &grey,
        width,
        height,
        image::ExtendedColorType::L8,
    )
    .map_err(|_| ExtractError::Unreadable)?;
    Ok(png)
}

/// Whether a picture to enlarge can be read here: an interlaced PNG cannot
/// be read row by row (`reduce_png`), and goes to Tesseract as it is.
fn enlargeable(bytes: &[u8], kind: Kind) -> bool {
    match kind {
        Kind::Png => png_decoder(bytes)
            .read_info()
            .is_ok_and(|reader| !reader.info().interlaced),
        Kind::Jpeg | Kind::Webp => true,
        Kind::Pdf => false,
    }
}

/// A picture whose short side is under `UPSCALE_SHORT_SIDE`, made grey and
/// enlarged by `factor` (`upscale_factor`), as a binary PGM, which
/// Tesseract reads as it reads a PNG: its text, a few pixels high, is
/// smaller than Tesseract reads well (#1083). It is at most `UPSCALED_MAX_PIXELS` / 4 before, and read
/// whole: a JPEG or a PNG by the readers of a reduction, which take it at
/// its size (`dct_factor` and `reduction_factor` are 1 at
/// `UPSCALED_MAX_PIXELS` / 4 and under). CPU-bound: run off the async
/// workers.
fn enlarge(
    bytes: &[u8],
    kind: Kind,
    factor: u32,
    until: std::time::Instant,
) -> Result<Vec<u8>, ExtractError> {
    let (width, height, grey) = match kind {
        Kind::Jpeg => reduce_jpeg(bytes, until)?,
        Kind::Png => reduce_png(bytes, until)?,
        Kind::Webp => grey_webp(bytes)?,
        Kind::Pdf => return Err(ExtractError::UnsupportedType),
    };
    // A binary PGM, the enlarged pixels after its header: written in place,
    // nothing of the enlarged picture's size held but itself.
    let header = format!("P5\n{} {}\n255\n", width * factor, height * factor);
    let pixels = u64::from(width) * u64::from(height) * u64::from(factor) * u64::from(factor);
    let mut pgm = Vec::with_capacity(header.len() + pixels as usize);
    pgm.extend_from_slice(header.as_bytes());
    upscale_grey(&grey, width, height, factor, until, &mut pgm)?;
    Ok(pgm)
}

/// A WebP read whole, in grey, transparency laid on white.
fn grey_webp(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), ExtractError> {
    let picture = image::load_from_memory_with_format(bytes, image::ImageFormat::WebP)
        .map_err(|_| ExtractError::Unreadable)?
        .into_rgba8();
    let (width, height) = picture.dimensions();
    let mut grey = Vec::with_capacity(width as usize * height as usize);
    grey_row(picture.as_raw(), 4, &mut grey);
    Ok((width, height, grey))
}

/// A JPEG reduced in the inverse DCT by `dct_factor`, under the avatar's
/// bounds (`avatar::check_jpeg_bounds`), then made grey in place. Decoded
/// in one call, it is checked against `until` once decoded.
fn reduce_jpeg(
    bytes: &[u8],
    until: std::time::Instant,
) -> Result<(u32, u32, Vec<u8>), ExtractError> {
    let (picture, _orientation) =
        avatar::decode_jpeg_reduced(bytes, jpeg_reduction_request).map_err(avatar_refusal)?;
    if std::time::Instant::now() > until {
        return Err(ExtractError::TimedOut);
    }
    let (width, height) = (picture.width(), picture.height());
    // Past `REDUCED_JPEG_MAX_PIXELS` only at an eighth, which holds
    // `avatar::MAX_JPEG_SIDE`² / 64 = 4.2 Mpx at most: a second guard.
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(ExtractError::ImageTooLarge);
    }
    let grey = match picture {
        image::DynamicImage::ImageLuma8(grey) => grey.into_raw(),
        image::DynamicImage::ImageRgb8(rgb) => {
            // Each grey byte written over the colour it comes from, or
            // before it: no second buffer.
            let mut pixels = rgb.into_raw();
            let count = pixels.len() / 3;
            for i in 0..count {
                let value = luma(pixels[3 * i], pixels[3 * i + 1], pixels[3 * i + 2]);
                pixels[i] = value;
            }
            pixels.truncate(count);
            pixels
        }
        other => other.into_luma8().into_raw(),
    };
    Ok((width, height, grey))
}

/// The size asked of `jpeg_decoder::Decoder::scale`: the frame at
/// `dct_factor`, which it picks as the smallest reduction reaching the
/// request on either side. When an eighth is still larger, an eighth.
fn jpeg_reduction_request(width: u16, height: u16) -> (u16, u16) {
    let (width, height) = (u32::from(width), u32::from(height));
    let factor = dct_factor(width, height, REDUCED_JPEG_MAX_PIXELS).unwrap_or(8);
    (
        width.div_ceil(factor) as u16,
        height.div_ceil(factor) as u16,
    )
}

/// A PNG read row by row and reduced as it is read, by
/// `reduction_factor`: what it holds is `png`'s row buffers, one row of
/// grey, one sum a column and the output. An interlaced PNG cannot be read
/// so: refused.
fn reduce_png(
    bytes: &[u8],
    until: std::time::Instant,
) -> Result<(u32, u32, Vec<u8>), ExtractError> {
    let mut decoder = png_decoder(bytes);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(png_refusal)?;
    let info = reader.info();
    let (width, height) = (info.width, info.height);
    if info.interlaced || width > MAX_REDUCED_PNG_SIDE || height > MAX_REDUCED_PNG_SIDE {
        return Err(ExtractError::ImageTooLarge);
    }
    let channels = match reader.output_color_type() {
        (png::ColorType::Grayscale, png::BitDepth::Eight) => 1,
        (png::ColorType::GrayscaleAlpha, png::BitDepth::Eight) => 2,
        (png::ColorType::Rgb, png::BitDepth::Eight) => 3,
        (png::ColorType::Rgba, png::BitDepth::Eight) => 4,
        _ => return Err(ExtractError::Unreadable),
    };
    let mut reducer = BoxReducer::new(
        width,
        reduction_factor(width, height, REDUCED_PNG_MAX_PIXELS),
    );
    let mut grey = Vec::with_capacity(width as usize);
    while let Some(row) = reader.next_row().map_err(png_refusal)? {
        if std::time::Instant::now() > until {
            return Err(ExtractError::TimedOut);
        }
        grey.clear();
        grey_row(row.data(), channels, &mut grey);
        if grey.len() != width as usize {
            return Err(ExtractError::Unreadable);
        }
        reducer.push_row(&grey);
    }
    Ok(reducer.finish())
}

/// `png`'s decoder on `bytes`, its allocations bounded.
fn png_decoder(bytes: &[u8]) -> png::Decoder<Cursor<&[u8]>> {
    png::Decoder::new_with_limits(
        Cursor::new(bytes),
        png::Limits {
            bytes: PNG_DECODER_BYTES,
        },
    )
}

fn png_refusal(error: png::DecodingError) -> ExtractError {
    match error {
        png::DecodingError::LimitsExceeded => ExtractError::ImageTooLarge,
        _ => ExtractError::Unreadable,
    }
}

fn avatar_refusal(error: AvatarError) -> ExtractError {
    match error {
        AvatarError::ImageTooLarge => ExtractError::ImageTooLarge,
        _ => ExtractError::Unreadable,
    }
}

/// A PDF: its own text, or its pages read by Tesseract.
async fn read_pdf(bytes: Bytes, deadline: Instant) -> Result<String, ExtractError> {
    let report = match run_confined(
        PDFINFO,
        PDFINFO_ARGS,
        bytes.clone(),
        MAX_TEXT_BYTES,
        deadline,
    )
    .await
    {
        Ok(report) => report,
        // A password to open it: poppler reports a wrong one and stops.
        Err(RunError::Failed { stderr }) if refused_password(&stderr) => {
            return Err(ExtractError::Encrypted)
        }
        Err(e) => return Err(e.into()),
    };
    let info = parse_pdfinfo(&String::from_utf8_lossy(&report));
    if info.encrypted {
        return Err(ExtractError::Encrypted);
    }
    let pages = info
        .pages
        .filter(|&pages| pages > 0)
        .ok_or(ExtractError::Unreadable)?;
    if pages > MAX_PAGES {
        return Err(ExtractError::TooManyPages);
    }

    let text = run_confined(
        PDFTOTEXT,
        PDFTOTEXT_ARGS,
        bytes.clone(),
        MAX_TEXT_BYTES,
        deadline,
    )
    .await?;
    let text = String::from_utf8_lossy(&text);
    if has_native_text(&text) {
        return Ok(tidy(&text));
    }

    let mut text = String::new();
    for args in &PDFTOPPM_ARGS[..pages as usize] {
        let page = run_confined(
            PDFTOPPM,
            args,
            bytes.clone(),
            MAX_PAGE_IMAGE_BYTES,
            deadline,
        )
        .await?;
        let page = tesseract(Bytes::from(page), deadline).await?;
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&page);
    }
    Ok(text)
}

/// Tesseract on a picture.
async fn tesseract(picture: Bytes, deadline: Instant) -> Result<String, ExtractError> {
    let text = run_confined(TESSERACT, TESSERACT_ARGS, picture, MAX_TEXT_BYTES, deadline).await?;
    Ok(tidy(&String::from_utf8_lossy(&text)))
}

/// The text without the form feeds that end each page, nor the blank
/// lines after the last.
fn tidy(text: &str) -> String {
    text.replace('\u{c}', "").trim_end().to_owned()
}

/// Whether poppler stopped on a PDF for want of its password, by its
/// standard error: a line of its own, which no message echoing the
/// file's words is. The file's bytes are not looked at — a damaged one
/// may name `/Encrypt` and stay damaged (`Unreadable`).
fn refused_password(stderr: &[u8]) -> bool {
    String::from_utf8_lossy(stderr)
        .lines()
        .any(|line| line.trim_end() == "Command Line Error: Incorrect password")
}

/// Why a subprocess gave no output.
#[derive(Debug)]
enum RunError {
    /// Missing, or its confinement could not be set up.
    Spawn,
    /// Still running at the deadline: killed and reaped.
    TimedOut,
    /// Failed, killed by a limit, or past the output bound; with the
    /// start of its standard error.
    Failed { stderr: Vec<u8> },
}

impl From<RunError> for ExtractError {
    fn from(error: RunError) -> Self {
        match error {
            RunError::Spawn => ExtractError::EngineUnavailable,
            RunError::TimedOut => ExtractError::TimedOut,
            RunError::Failed { .. } => ExtractError::Unreadable,
        }
    }
}

/// `program` with `args`, `input` on its standard input, confined
/// (`confine`): its standard output, up to `output_cap` bytes, when it
/// succeeds before `deadline`. Past either, it is killed and waited for,
/// so that no zombie is left behind. Its standard error, up to
/// `MAX_ERROR_BYTES`, comes with a failure.
async fn run_confined(
    program: &'static str,
    args: &'static [&'static str],
    input: Bytes,
    output_cap: usize,
    deadline: Instant,
) -> Result<Vec<u8>, RunError> {
    use std::process::Stdio;

    let mut command = tokio::process::Command::new(program);
    command
        .args(args)
        .env_clear()
        // One thread: OpenMP otherwise starts one per core, each with
        // its own stack and arena, within the same address space.
        .env("OMP_THREAD_LIMIT", "1")
        .current_dir("/")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // Should this future be dropped (the request cancelled), the
        // child is killed; tokio reaps it.
        .kill_on_drop(true);
    // SAFETY: `confine` runs in the child between fork and exec; it makes
    // system calls only, allocates nothing and takes no lock.
    unsafe {
        command.pre_exec(confine);
    }
    let mut child = command.spawn().map_err(|_| RunError::Spawn)?;
    let (Some(mut stdin), Some(stdout), Some(mut stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        kill_and_reap(&mut child).await;
        return Err(RunError::Spawn);
    };

    let exchange = async move {
        // A program that stops reading early closes its end: the rest of
        // the input is of no use to it, and the error is not one.
        let feed = async move {
            let _ = stdin.write_all(&input).await;
        };
        let read = async move {
            let mut out = Vec::new();
            stdout
                .take(output_cap as u64 + 1)
                .read_to_end(&mut out)
                .await
                .map(|_| out)
        };
        // Read to its end, so that the program never waits on it.
        let errors = async move {
            let mut kept = Vec::new();
            let _ = (&mut stderr)
                .take(MAX_ERROR_BYTES as u64)
                .read_to_end(&mut kept)
                .await;
            let _ = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await;
            kept
        };
        let (_, out, errors) = tokio::join!(feed, read, errors);
        (out, errors)
    };
    let (out, stderr) = match tokio::time::timeout_at(deadline, exchange).await {
        Ok((Ok(out), stderr)) if out.len() <= output_cap => (out, stderr),
        Ok((_, stderr)) => {
            kill_and_reap(&mut child).await;
            return Err(RunError::Failed { stderr });
        }
        Err(_) => {
            kill_and_reap(&mut child).await;
            return Err(RunError::TimedOut);
        }
    };
    match tokio::time::timeout_at(deadline, child.wait()).await {
        Ok(Ok(status)) if status.success() => Ok(out),
        Ok(Ok(_)) => Err(RunError::Failed { stderr }),
        Ok(Err(_)) => {
            kill_and_reap(&mut child).await;
            Err(RunError::Failed { stderr })
        }
        Err(_) => {
            kill_and_reap(&mut child).await;
            Err(RunError::TimedOut)
        }
    }
}

async fn kill_and_reap(child: &mut tokio::process::Child) {
    let _ = child.start_kill();
    let _ = child.wait().await;
}

/// The confinement of a subprocess, set in the child between fork and
/// exec: its limits, then a seccomp filter (`FILTER`) it cannot lift —
/// `no_new_privs` first, as the kernel requires of an unprivileged
/// process, which also keeps a setuid program from gaining anything.
fn confine() -> std::io::Result<()> {
    fn limit(resource: libc::__rlimit_resource_t, value: u64) -> std::io::Result<()> {
        let limit = libc::rlimit {
            rlim_cur: value,
            rlim_max: value,
        };
        // SAFETY: a plain system call on a struct of this frame.
        if unsafe { libc::setrlimit(resource, &limit) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
    limit(libc::RLIMIT_AS, SUBPROCESS_ADDRESS_SPACE)?;
    // CPU time: a second guard behind the deadline, which counts the
    // wall clock.
    limit(libc::RLIMIT_CPU, TIME_BUDGET.as_secs())?;
    // No file written (a pipe is not a file), no core dumped.
    limit(libc::RLIMIT_FSIZE, 0)?;
    limit(libc::RLIMIT_CORE, 0)?;
    let program = libc::sock_fprog {
        len: FILTER.len() as u16,
        filter: FILTER.as_ptr().cast_mut(),
    };
    // SAFETY: plain system calls; `program` points at a static filter
    // that outlives them.
    unsafe {
        if libc::prctl(
            libc::PR_SET_NO_NEW_PRIVS,
            1 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
        ) != 0
        {
            return Err(std::io::Error::last_os_error());
        }
        if libc::prctl(
            libc::PR_SET_SECCOMP,
            libc::SECCOMP_MODE_FILTER as libc::c_ulong,
            &program as *const libc::sock_fprog,
        ) != 0
        {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

/// The architecture the filter is written for, as the kernel reports it to
/// seccomp (`AUDIT_ARCH_*` of `linux/audit.h`). A system call made under
/// another (a 32-bit one on x86_64) kills the process.
#[cfg(target_arch = "x86_64")]
const AUDIT_ARCH: u32 = 0xC000_003E;
#[cfg(target_arch = "aarch64")]
const AUDIT_ARCH: u32 = 0xC000_00B7;
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
compile_error!("receipts::ocr's seccomp filter knows x86_64 and aarch64 only");

/// The bit of the x32 ABI's system call numbers, under `AUDIT_ARCH` of
/// x86_64: those calls kill the process too. No aarch64 call has it.
const X32_SYSCALL_BIT: u32 = 0x4000_0000;

const fn statement(code: u32, k: u32) -> libc::sock_filter {
    libc::sock_filter {
        code: code as u16,
        jt: 0,
        jf: 0,
        k,
    }
}

const fn jump(code: u32, k: u32, jt: u8, jf: u8) -> libc::sock_filter {
    libc::sock_filter {
        code: code as u16,
        jt,
        jf,
        k,
    }
}

/// The seccomp filter: `socket` and `io_uring_setup` (whose operations
/// open sockets too) fail with `EACCES`; every other call of the native
/// ABI is allowed. Offsets in `struct seccomp_data`: the call's number at
/// 0, the architecture at 4. Jumps count the instructions skipped.
static FILTER: [libc::sock_filter; 9] = {
    use libc::{BPF_ABS, BPF_JEQ, BPF_JGE, BPF_JMP, BPF_K, BPF_LD, BPF_RET, BPF_W};
    const DENY: u32 = libc::SECCOMP_RET_ERRNO | (libc::EACCES as u32 & libc::SECCOMP_RET_DATA);
    [
        /* 0 */ statement(BPF_LD | BPF_W | BPF_ABS, 4),
        /* 1 */ jump(BPF_JMP | BPF_JEQ | BPF_K, AUDIT_ARCH, 0, 6),
        /* 2 */ statement(BPF_LD | BPF_W | BPF_ABS, 0),
        /* 3 */ jump(BPF_JMP | BPF_JGE | BPF_K, X32_SYSCALL_BIT, 4, 0),
        /* 4 */ jump(BPF_JMP | BPF_JEQ | BPF_K, libc::SYS_socket as u32, 2, 0),
        /* 5 */
        jump(
            BPF_JMP | BPF_JEQ | BPF_K,
            libc::SYS_io_uring_setup as u32,
            1,
            0,
        ),
        /* 6 */ statement(BPF_RET | BPF_K, libc::SECCOMP_RET_ALLOW),
        /* 7 */ statement(BPF_RET | BPF_K, DENY),
        /* 8 */ statement(BPF_RET | BPF_K, libc::SECCOMP_RET_KILL_PROCESS),
    ]
};

/// The type of `bytes`, sniffed, when it is one read here and the one
/// `mime` announces.
fn sniff(bytes: &[u8], mime: &str) -> Result<Kind, ExtractError> {
    let sniffed = infer::get(bytes).map(|kind| kind.mime_type());
    let kind = match sniffed {
        Some("image/png") => Kind::Png,
        Some("image/jpeg") => Kind::Jpeg,
        Some("image/webp") => Kind::Webp,
        Some("application/pdf") => Kind::Pdf,
        _ => return Err(ExtractError::UnsupportedType),
    };
    if sniffed != Some(mime) {
        return Err(ExtractError::UnsupportedType);
    }
    Ok(kind)
}

/// The smallest whole factor that brings a `width` × `height` picture to
/// `max_pixels` or fewer, each side divided by it and rounded up.
pub fn reduction_factor(width: u32, height: u32, max_pixels: u64) -> u32 {
    let fits = |factor: u32| {
        u64::from(width.div_ceil(factor)) * u64::from(height.div_ceil(factor)) <= max_pixels
    };
    // From the square root of the ratio, which never overshoots: each side
    // divided by it is at least the exact quotient.
    let ratio = (u64::from(width) * u64::from(height)) as f64 / max_pixels.max(1) as f64;
    let mut factor = (ratio.sqrt().floor() as u32).max(1);
    while !fits(factor) && factor < u32::MAX {
        factor += 1;
    }
    factor
}

/// The whole factor a `width` × `height` picture is enlarged by before
/// Tesseract: 1 when its short side is `UPSCALE_SHORT_SIDE` or more, else
/// the smallest that brings it there, `MAX_UPSCALE` at most, and no more
/// than keeps the enlarged picture within `UPSCALED_MAX_PIXELS` and its
/// long side within `UPSCALED_MAX_SIDE` — 1 when even twice is past
/// either.
pub fn upscale_factor(width: u32, height: u32) -> u32 {
    let short = width.min(height);
    if short == 0 || short >= UPSCALE_SHORT_SIDE {
        return 1;
    }
    let long = u64::from(width.max(height));
    let fits = |factor: u32| {
        u64::from(width) * u64::from(height) * u64::from(factor) * u64::from(factor)
            <= UPSCALED_MAX_PIXELS
            && long * u64::from(factor) <= u64::from(UPSCALED_MAX_SIDE)
    };
    let mut factor = UPSCALE_SHORT_SIDE.div_ceil(short).min(MAX_UPSCALE);
    while factor > 1 && !fits(factor) {
        factor -= 1;
    }
    factor
}

/// The Catmull-Rom weights of the four samples around a point `t` past
/// the second of them (0 ≤ `t` < 1): they add up to one, and the curve
/// goes through the samples.
fn catmull_rom(t: f32) -> [f32; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [
        (-t3 + 2.0 * t2 - t) / 2.0,
        (3.0 * t3 - 5.0 * t2 + 2.0) / 2.0,
        (-3.0 * t3 + 4.0 * t2 + t) / 2.0,
        (t3 - t2) / 2.0,
    ]
}

/// The four input samples an output pixel `at` of a side enlarged by
/// `factor` is drawn from: the first one's index (which may fall outside
/// the side, and is clamped where it is read) and their weights. Pixel
/// centres stay aligned: the output centre `at + ½` is the input
/// point `(at + ½) / factor`.
fn taps(at: u32, factor: u32) -> (i64, [f32; 4]) {
    let x = (at as f32 + 0.5) / factor as f32 - 0.5;
    let left = x.floor();
    (left as i64 - 1, catmull_rom(x - left))
}

/// A `width` × `height` grey picture enlarged by `factor` on each side,
/// bicubic (Catmull-Rom), the side's end pixels repeated past it; its
/// rows appended to `out`. Holds, besides `out`, four input rows widened:
/// no picture of the output's size but `out` itself. CPU-bound: run off
/// the async workers.
fn upscale_grey(
    grey: &[u8],
    width: u32,
    height: u32,
    factor: u32,
    until: std::time::Instant,
    out: &mut Vec<u8>,
) -> Result<(), ExtractError> {
    if factor <= 1 {
        out.extend_from_slice(grey);
        return Ok(());
    }
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || grey.len() != w * h {
        return Err(ExtractError::Unreadable);
    }
    let out_width = w * factor as usize;
    let clamp = |i: i64, side: usize| i.clamp(0, side as i64 - 1) as usize;
    let columns: Vec<(i64, [f32; 4])> = (0..out_width as u32).map(|x| taps(x, factor)).collect();
    // The widened input rows at hand, each with its index: four in a row,
    // so that row `y` always sits at `y % 4`.
    let mut widened: [(usize, Vec<f32>); 4] = std::array::from_fn(|_| (usize::MAX, Vec::new()));
    for out_y in 0..height * factor {
        if std::time::Instant::now() > until {
            return Err(ExtractError::TimedOut);
        }
        let (top, weights) = taps(out_y, factor);
        let rows: [usize; 4] = std::array::from_fn(|k| clamp(top + k as i64, h));
        for &y in &rows {
            let (at, row) = &mut widened[y % 4];
            if *at != y {
                let input = &grey[y * w..(y + 1) * w];
                row.clear();
                row.extend(columns.iter().map(|&(left, column_weights)| {
                    (0..4)
                        .map(|k| column_weights[k] * f32::from(input[clamp(left + k as i64, w)]))
                        .sum::<f32>()
                }));
                *at = y;
            }
        }
        out.extend((0..out_width).map(|x| {
            let value: f32 = (0..4).map(|k| weights[k] * widened[rows[k] % 4].1[x]).sum();
            value.round().clamp(0.0, 255.0) as u8
        }));
    }
    Ok(())
}

/// The reduction the inverse DCT can make (1, 2, 4 or 8) that brings a
/// JPEG to `max_pixels`, or `None` when even an eighth is larger.
fn dct_factor(width: u32, height: u32, max_pixels: u64) -> Option<u32> {
    [1, 2, 4, 8].into_iter().find(|&factor| {
        u64::from(width.div_ceil(factor)) * u64::from(height.div_ceil(factor)) <= max_pixels
    })
}

/// The grey of a colour, by ITU-R BT.601 weights, rounded.
fn luma(r: u8, g: u8, b: u8) -> u8 {
    ((299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b) + 500) / 1000) as u8
}

/// `value` laid on white with opacity `alpha`.
fn on_white(value: u8, alpha: u8) -> u8 {
    let alpha = u32::from(alpha);
    ((u32::from(value) * alpha + 255 * (255 - alpha)) / 255) as u8
}

/// `row`, of `channels` 8-bit samples a pixel (grey, grey and alpha, RGB,
/// RGBA), in grey, transparency laid on white.
fn grey_row(row: &[u8], channels: usize, out: &mut Vec<u8>) {
    match channels {
        1 => out.extend_from_slice(row),
        2 => out.extend(row.as_chunks::<2>().0.iter().map(|&[v, a]| on_white(v, a))),
        3 => out.extend(
            row.as_chunks::<3>()
                .0
                .iter()
                .map(|&[r, g, b]| luma(r, g, b)),
        ),
        4 => out.extend(
            row.as_chunks::<4>()
                .0
                .iter()
                .map(|&[r, g, b, a]| on_white(luma(r, g, b), a)),
        ),
        _ => {}
    }
}

/// A grey picture reduced by a whole factor as its rows come, each output
/// pixel the rounded average of its block — the blocks of the last row and
/// column may be cut short. Holds one sum a column and the output.
struct BoxReducer {
    width: u32,
    factor: u32,
    sums: Vec<u32>,
    rows_in_block: u32,
    out: Vec<u8>,
}

impl BoxReducer {
    fn new(width: u32, factor: u32) -> Self {
        let factor = factor.max(1);
        BoxReducer {
            width,
            factor,
            sums: vec![0; width.div_ceil(factor) as usize],
            rows_in_block: 0,
            out: Vec::new(),
        }
    }

    /// One row of `width` grey pixels.
    fn push_row(&mut self, row: &[u8]) {
        let factor = self.factor as usize;
        for (x, &value) in row.iter().enumerate() {
            self.sums[x / factor] += u32::from(value);
        }
        self.rows_in_block += 1;
        if self.rows_in_block == self.factor {
            self.flush();
        }
    }

    /// The row of blocks summed so far, averaged into the output.
    fn flush(&mut self) {
        for (block, sum) in self.sums.iter_mut().enumerate() {
            let start = block as u32 * self.factor;
            let columns = (start + self.factor).min(self.width) - start;
            let count = columns * self.rows_in_block;
            self.out.push(((*sum + count / 2) / count) as u8);
            *sum = 0;
        }
        self.rows_in_block = 0;
    }

    /// The reduced picture: its width, its height, its pixels.
    fn finish(mut self) -> (u32, u32, Vec<u8>) {
        if self.rows_in_block > 0 {
            self.flush();
        }
        let width = self.sums.len() as u32;
        let height = if width == 0 {
            0
        } else {
            (self.out.len() / width as usize) as u32
        };
        (width, height, self.out)
    }
}

/// What `pdfinfo` says of a PDF.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PdfInfo {
    pages: Option<u32>,
    encrypted: bool,
}

/// `pdfinfo`'s report, read. The document's own strings (its title, its
/// author…) come first and may hold line breaks: of a field given twice,
/// the last is `pdfinfo`'s.
fn parse_pdfinfo(report: &str) -> PdfInfo {
    let mut info = PdfInfo {
        pages: None,
        encrypted: false,
    };
    for line in report.lines() {
        if let Some(pages) = line.strip_prefix("Pages:") {
            info.pages = pages.trim().parse().ok();
        } else if let Some(encrypted) = line.strip_prefix("Encrypted:") {
            info.encrypted = encrypted.trim_start().starts_with("yes");
        }
    }
    info
}

/// Whether `pdftotext` found text worth returning: a scan gives none, or
/// only blank lines and form feeds.
fn has_native_text(text: &str) -> bool {
    text.chars().any(char::is_alphanumeric)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    const JPEG_MAGIC: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0];
    const WEBP_MAGIC: &[u8] = b"RIFF\x10\0\0\0WEBPVP8 ";
    const PDF_MAGIC: &[u8] = b"%PDF-1.4\n";

    #[test]
    fn each_type_read_is_sniffed_by_its_bytes() {
        assert_eq!(sniff(PNG_MAGIC, "image/png"), Ok(Kind::Png));
        assert_eq!(sniff(JPEG_MAGIC, "image/jpeg"), Ok(Kind::Jpeg));
        assert_eq!(sniff(WEBP_MAGIC, "image/webp"), Ok(Kind::Webp));
        assert_eq!(sniff(PDF_MAGIC, "application/pdf"), Ok(Kind::Pdf));
    }

    #[test]
    fn an_upload_is_typed_by_its_bytes_alone() {
        assert_eq!(receipt_type(PNG_MAGIC), Some("image/png"));
        assert_eq!(receipt_type(JPEG_MAGIC), Some("image/jpeg"));
        assert_eq!(receipt_type(WEBP_MAGIC), Some("image/webp"));
        assert_eq!(receipt_type(PDF_MAGIC), Some("application/pdf"));
        assert_eq!(receipt_type(b"GIF89a\x01\0\x01\0"), None);
        assert_eq!(receipt_type(b"plain text"), None);
        assert_eq!(receipt_type(b""), None);
    }

    /// One reading at a time in the process (arbitrage of 2026-11-28): a
    /// second one asked while the first goes is refused at once, and the
    /// permit comes back when the first ends.
    #[test]
    #[serial_test::serial(readers)]
    fn a_second_reading_is_refused_while_one_goes() {
        assert_eq!(OCR_PERMITS, 1);
        let first = Reading::try_start().unwrap();
        assert!(is_busy());
        assert!(matches!(Reading::try_start(), Err(ExtractError::Busy)));
        drop(first);
        assert!(!is_busy());
        assert!(Reading::try_start().is_ok());
    }

    /// A reduction is not stopped when the request that asked it is
    /// cancelled (`spawn_blocking` cannot be): its permit goes with it to
    /// its end, so the readings asked after are refused meanwhile — at
    /// most `OCR_PERMITS` reductions run at once, cancelled ones included
    /// (#1064).
    #[tokio::test]
    async fn a_cancelled_reduction_holds_its_permit_until_it_ends() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        static PERMITS: Semaphore = Semaphore::const_new(OCR_PERMITS);
        static RUNNING: AtomicUsize = AtomicUsize::new(0);
        static MOST: AtomicUsize = AtomicUsize::new(0);

        let mut releases = Vec::new();
        let mut refused = 0;
        for _ in 0..3 {
            let Ok(permit) = PERMITS.try_acquire() else {
                refused += 1;
                continue;
            };
            let (started, has_started) = tokio::sync::oneshot::channel();
            let (release, released) = std::sync::mpsc::channel::<()>();
            releases.push(release);
            let request = tokio::spawn(blocking_under(permit, move || {
                let now = RUNNING.fetch_add(1, Ordering::SeqCst) + 1;
                MOST.fetch_max(now, Ordering::SeqCst);
                started.send(()).unwrap();
                let _ = released.recv();
                RUNNING.fetch_sub(1, Ordering::SeqCst);
            }));
            has_started.await.unwrap();
            request.abort();
            assert!(request.await.unwrap_err().is_cancelled());
        }
        assert_eq!(MOST.load(Ordering::SeqCst), OCR_PERMITS);
        assert_eq!(refused, 3 - OCR_PERMITS);
        assert_eq!(PERMITS.available_permits(), 0);

        // The reduction ends: its permit comes back.
        drop(releases);
        let back = tokio::time::timeout(Duration::from_secs(10), PERMITS.acquire()).await;
        assert!(matches!(back, Ok(Ok(_))));
        assert_eq!(RUNNING.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_type_not_read_or_not_the_one_announced_is_refused() {
        let unsupported = Err(ExtractError::UnsupportedType);
        assert_eq!(
            sniff(b"<html><body>hi</body></html>", "text/html"),
            unsupported
        );
        assert_eq!(sniff(b"GIF89a\x01\0\x01\0", "image/gif"), unsupported);
        assert_eq!(sniff(b"plain text", "image/png"), unsupported);
        // Announced as a picture, a PDF by its bytes: the bytes decide,
        // and they disagree.
        assert_eq!(sniff(PDF_MAGIC, "image/png"), unsupported);
        assert_eq!(sniff(PNG_MAGIC, "application/pdf"), unsupported);
        assert_eq!(sniff(b"", "image/png"), unsupported);
    }

    #[test]
    fn the_reduction_factor_is_the_smallest_that_fits() {
        assert_eq!(reduction_factor(4000, 3000, 25_000_000), 1);
        assert_eq!(reduction_factor(5000, 5000, 25_000_000), 1);
        assert_eq!(reduction_factor(5001, 5000, 25_000_000), 2);
        // 48 Mpx to 12: halved, 4000 × 3000 exactly.
        assert_eq!(reduction_factor(8000, 6000, 12_000_000), 2);
        assert_eq!(reduction_factor(8001, 6000, 12_000_000), 3);
        // Rounded up on each side: 3 × 3 = 9 > 8 at 1, 2 × 2 = 4 at 2.
        assert_eq!(reduction_factor(3, 3, 8), 2);
        assert_eq!(reduction_factor(1, 1, 1), 1);
        // A thin strip: the long side decides.
        assert_eq!(reduction_factor(100_000, 1, 1000), 100);
        assert_eq!(reduction_factor(u32::MAX, u32::MAX, 1), u32::MAX);
    }

    #[test]
    fn the_dct_factor_is_a_power_of_two_up_to_eight() {
        assert_eq!(dct_factor(4000, 3000, 12_000_000), Some(1));
        assert_eq!(dct_factor(8000, 6000, 12_000_000), Some(2));
        assert_eq!(dct_factor(8001, 6000, 12_000_000), Some(4));
        assert_eq!(dct_factor(8192, 8192, 12_000_000), Some(4));
        assert_eq!(dct_factor(16384, 16384, 12_000_000), Some(8));
        assert_eq!(dct_factor(16384, 16384, 4_194_304), Some(8));
        assert_eq!(dct_factor(16384, 16384, 4_194_303), None);
        // Rounded up as `jpeg_decoder` rounds: 9 × 9 at an eighth is 2 × 2.
        assert_eq!(dct_factor(9, 9, 4), Some(8));
    }

    #[test]
    fn a_picture_large_enough_is_not_enlarged() {
        assert_eq!(upscale_factor(640, 580), 1);
        assert_eq!(upscale_factor(800, 740), 1);
        assert_eq!(upscale_factor(4000, 3000), 1);
        assert_eq!(
            upscale_factor(UPSCALE_SHORT_SIDE, UPSCALE_SHORT_SIDE * 10),
            1
        );
        assert_eq!(upscale_factor(5000, 5000), 1);
        assert_eq!(upscale_factor(8000, 6000), 1);
        // No side, nothing to enlarge.
        assert_eq!(upscale_factor(0, 0), 1);
        assert_eq!(upscale_factor(0, 300), 1);
    }

    #[test]
    fn a_narrow_ticket_is_enlarged_to_the_short_side_aimed_at() {
        // The screenshot of #1083: 242 × 1600, twice as large.
        assert_eq!(upscale_factor(242, 1600), 2);
        // Either way round: the short side decides.
        assert_eq!(upscale_factor(1600, 242), 2);
        assert_eq!(upscale_factor(UPSCALE_SHORT_SIDE - 1, 1000), 2);
        assert_eq!(upscale_factor(UPSCALE_SHORT_SIDE / 2, 1000), 2);
        assert_eq!(upscale_factor(UPSCALE_SHORT_SIDE / 2 - 1, 1000), 3);
        assert_eq!(upscale_factor(UPSCALE_SHORT_SIDE / 3 - 1, 1000), 4);
    }

    #[test]
    fn a_tiny_picture_is_enlarged_by_at_most_max_upscale() {
        assert_eq!(upscale_factor(1, 1), MAX_UPSCALE);
        assert_eq!(upscale_factor(40, 300), MAX_UPSCALE);
    }

    #[test]
    fn an_enlarged_picture_stays_under_its_pixel_bound() {
        // 242 × 16 000 twice as large is 15.5 Mpx: not enlarged.
        assert_eq!(upscale_factor(242, 16_000), 1);
        // 479 × 5219 twice as large is 958 × 10 438, 9.99 Mpx; one row
        // more is past `UPSCALED_MAX_PIXELS`.
        assert_eq!(upscale_factor(479, 5_219), 2);
        assert_eq!(upscale_factor(479, 5_220), 1);
        for width in [1, 7, 80, 100, 119, 159, 160, 239, 240, 241, 479] {
            for height in [
                1,
                300,
                1600,
                3000,
                4000,
                5252,
                6000,
                7812,
                9337,
                12_000,
                21_008,
                25_000,
                32_767,
                65_535,
                u32::MAX,
            ] {
                for (width, height) in [(width, height), (height, width)] {
                    let factor = upscale_factor(width, height);
                    assert!((1..=MAX_UPSCALE).contains(&factor), "{width}x{height}");
                    if factor > 1 {
                        let pixels =
                            u64::from(width * factor) * u64::from(height) * u64::from(factor);
                        assert!(pixels <= UPSCALED_MAX_PIXELS, "{width}x{height}");
                        assert!(pixels <= MAX_PIXELS, "{width}x{height}");
                        let long = width.max(height) * factor;
                        assert!(long <= UPSCALED_MAX_SIDE, "{width}x{height}");
                        assert!(long <= TESSERACT_MAX_SIDE, "{width}x{height}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_long_narrow_ticket_is_enlarged_less_or_not_at_all() {
        // Dense with text, enlarged three or four times within
        // `UPSCALED_MAX_PIXELS`, they ran past `TIME_BUDGET` (#1158).
        assert_eq!(upscale_factor(119, 9_337), 1);
        assert_eq!(upscale_factor(80, 7_812), 1);
        // Twice as large, past what Tesseract reads (42 016 px): read as
        // it is, as before #1083.
        assert_eq!(upscale_factor(119, 21_008), 1);
        assert_eq!(upscale_factor(21_008, 119), 1);
        // Enlarged as much as `UPSCALED_MAX_SIDE` lets it be.
        assert_eq!(upscale_factor(119, 3_000), 4);
        assert_eq!(upscale_factor(119, 3_001), 3);
        assert_eq!(upscale_factor(119, 4_000), 3);
        assert_eq!(upscale_factor(119, 5_252), 2);
        assert_eq!(upscale_factor(119, 6_000), 2);
        assert_eq!(upscale_factor(119, 6_001), 1);
        // The screenshot of #1083 is enlarged as it was.
        assert_eq!(upscale_factor(242, 1600), 2);
    }

    fn far() -> std::time::Instant {
        std::time::Instant::now() + Duration::from_secs(60)
    }

    fn enlarged(
        grey: &[u8],
        width: u32,
        height: u32,
        factor: u32,
        until: std::time::Instant,
    ) -> Result<Vec<u8>, ExtractError> {
        let mut out = Vec::new();
        upscale_grey(grey, width, height, factor, until, &mut out).map(|()| out)
    }

    #[test]
    fn an_enlargement_by_one_keeps_the_picture() {
        let grey = [0, 50, 100, 150, 200, 250];
        assert_eq!(enlarged(&grey, 3, 2, 1, far()).unwrap(), grey);
    }

    #[test]
    fn an_enlarged_picture_has_each_side_times_the_factor() {
        let grey = vec![128; 5 * 3];
        for factor in 2..=MAX_UPSCALE {
            let big = enlarged(&grey, 5, 3, factor, far()).unwrap();
            assert_eq!(big.len(), (5 * factor * 3 * factor) as usize, "{factor}");
            // An even grey stays even: the weights add up to one.
            assert!(big.iter().all(|&v| v == 128), "{factor}: {big:?}");
        }
    }

    #[test]
    fn an_enlarged_edge_stays_in_place_and_within_the_greys() {
        // Black on the left, white on the right, four rows.
        let row = [0, 0, 0, 255, 255, 255];
        let grey: Vec<u8> = row.iter().copied().cycle().take(6 * 4).collect();
        let big = enlarged(&grey, 6, 4, 3, far()).unwrap();
        let (width, height) = (18, 12);
        assert_eq!(big.len(), width * height);
        for y in 0..height {
            let line = &big[y * width..(y + 1) * width];
            // Each row the same: nothing changes from top to bottom.
            assert_eq!(line, &big[..width], "row {y}");
        }
        let line = &big[..width];
        // Far from the edge, the input's own greys.
        assert_eq!(&line[..6], &[0; 6]);
        assert_eq!(&line[12..], &[255; 6]);
        // Across it, from dark to light, the middle at mid-grey: the
        // overshoot of the cubic is clipped to the greys, not wrapped.
        assert!(line[7] < 128 && line[10] > 128, "{line:?}");
        assert_eq!(u16::from(line[8]) + u16::from(line[9]), 255, "{line:?}");
        assert!(line[6..12].windows(2).all(|w| w[0] <= w[1]), "{line:?}");
        // The cubic's own values a third and two thirds of the way across:
        // 255 × 8/27 and 255 × 19/27 (a straight line would give 85, 170).
        assert_eq!(&line[6..12], &[0, 0, 76, 179, 255, 255]);
    }

    #[test]
    fn an_enlarged_edge_across_the_rows_is_the_same_turned() {
        // Black above, white below, four columns: the edge above turned,
        // so that each output row draws on input rows of its own.
        let column = [0, 0, 0, 255, 255, 255];
        let grey: Vec<u8> = column.iter().flat_map(|&value| [value; 4]).collect();
        let big = enlarged(&grey, 4, 6, 3, far()).unwrap();
        let (width, height) = (12, 18);
        assert_eq!(big.len(), width * height);
        let rows: Vec<u8> = (0..height).map(|y| big[y * width]).collect();
        for y in 0..height {
            assert!(
                big[y * width..(y + 1) * width]
                    .iter()
                    .all(|&v| v == rows[y]),
                "row {y}"
            );
        }
        assert_eq!(&rows[..6], &[0; 6]);
        assert_eq!(&rows[6..12], &[0, 0, 76, 179, 255, 255]);
        assert_eq!(&rows[12..], &[255; 6]);
    }

    #[test]
    fn an_enlargement_past_its_deadline_is_abandoned() {
        let past = std::time::Instant::now()
            .checked_sub(Duration::from_secs(1))
            .unwrap();
        let grey = vec![255; 64 * 48];
        assert_eq!(
            enlarged(&grey, 64, 48, 2, past),
            Err(ExtractError::TimedOut)
        );
    }

    #[test]
    fn an_enlargement_made_goes_to_tesseract() {
        let picture = Bytes::from_static(b"as it was");
        assert_eq!(
            enlarged_or_as_it_is(Ok(b"enlarged".to_vec()), picture),
            Ok(Bytes::from_static(b"enlarged"))
        );
    }

    /// A picture the readers made here refuse (`ImageTooLarge`) goes to
    /// Tesseract as it is, as it did before #1083.
    #[test]
    fn a_picture_past_the_enlargement_bounds_goes_as_it_is() {
        let picture = Bytes::from_static(b"as it was");
        assert_eq!(
            enlarged_or_as_it_is(Err(ExtractError::ImageTooLarge), picture.clone()),
            Ok(picture)
        );
    }

    /// A damaged picture is refused, not handed to Tesseract (#1102).
    #[test]
    fn an_unreadable_enlargement_is_the_reading_s_failure() {
        let damaged = b"RIFF\x10\0\0\0WEBPVP8 damaged";
        let outcome = enlarge(damaged, Kind::Webp, 2, far());
        assert_eq!(outcome, Err(ExtractError::Unreadable));
        assert_eq!(
            enlarged_or_as_it_is(outcome, Bytes::from_static(damaged)),
            Err(ExtractError::Unreadable)
        );
    }

    /// An enlargement past the deadline ends the reading: Tesseract is
    /// not started on the picture as it is past `TIME_BUDGET` (#1102).
    #[test]
    fn an_enlargement_timed_out_is_the_reading_s_failure() {
        let past = std::time::Instant::now()
            .checked_sub(Duration::from_secs(1))
            .unwrap();
        for (kind, format) in [
            (Kind::Jpeg, image::ImageFormat::Jpeg),
            (Kind::Png, image::ImageFormat::Png),
        ] {
            let picture = blank(64, 48, format);
            let outcome = enlarge(&picture, kind, 2, past);
            assert_eq!(outcome, Err(ExtractError::TimedOut), "{kind:?}");
            assert_eq!(
                enlarged_or_as_it_is(outcome, Bytes::from(picture)),
                Err(ExtractError::TimedOut),
                "{kind:?}"
            );
        }
    }

    /// A blank grey picture of `width` × `height`, as a JPEG or a PNG.
    fn blank(width: u32, height: u32, format: image::ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image::GrayImage::from_pixel(width, height, image::Luma([255]))
            .write_to(&mut out, format)
            .unwrap();
        out.into_inner()
    }

    #[test]
    fn a_reduction_past_its_deadline_is_abandoned() {
        let now = std::time::Instant::now();
        let past = now.checked_sub(Duration::from_secs(1)).unwrap();
        let later = now + Duration::from_secs(60);
        for (kind, format) in [
            (Kind::Jpeg, image::ImageFormat::Jpeg),
            (Kind::Png, image::ImageFormat::Png),
        ] {
            let picture = blank(64, 48, format);
            assert!(reduce(&picture, kind, later).is_ok(), "{kind:?}");
            assert_eq!(
                reduce(&picture, kind, past),
                Err(ExtractError::TimedOut),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn rows_turn_grey_with_transparency_on_white() {
        let mut out = Vec::new();
        grey_row(&[0, 128, 255], 1, &mut out);
        assert_eq!(out, [0, 128, 255]);
        out.clear();
        // Black opaque, black transparent, black half covered.
        grey_row(&[0, 255, 0, 0, 0, 128], 2, &mut out);
        assert_eq!(out, [0, 255, 127]);
        out.clear();
        // White, black, pure red, green, blue (BT.601 weights).
        grey_row(
            &[255, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255],
            3,
            &mut out,
        );
        assert_eq!(out, [255, 0, 76, 150, 29]);
        out.clear();
        grey_row(&[255, 0, 0, 255, 255, 0, 0, 0], 4, &mut out);
        assert_eq!(out, [76, 255]);
    }

    #[test]
    fn a_box_reduction_averages_each_block() {
        // 5 × 3 by 2: blocks of 2 × 2, cut short on the right and below.
        let rows: [[u8; 5]; 3] = [
            [0, 100, 10, 20, 7],
            [200, 100, 30, 40, 9],
            [50, 50, 60, 60, 255],
        ];
        let mut reducer = BoxReducer::new(5, 2);
        for row in &rows {
            reducer.push_row(row);
        }
        let (width, height, pixels) = reducer.finish();
        assert_eq!((width, height), (3, 2));
        // (0+100+200+100)/4 = 100; (10+20+30+40)/4 = 25; (7+9)/2 = 8;
        // (50+50)/2 = 50; (60+60)/2 = 60; 255 alone.
        assert_eq!(pixels, [100, 25, 8, 50, 60, 255]);
    }

    #[test]
    fn a_box_reduction_by_one_keeps_the_picture() {
        let mut reducer = BoxReducer::new(3, 1);
        reducer.push_row(&[1, 2, 3]);
        reducer.push_row(&[4, 5, 6]);
        assert_eq!(reducer.finish(), (3, 2, vec![1, 2, 3, 4, 5, 6]));
    }

    #[test]
    fn pdfinfo_gives_the_pages_and_the_encryption() {
        let plain = "Producer:       qpdf\nTagged:         no\nPages:          1\n\
                     Encrypted:      no\nPage size:      227 x 242 pts\n";
        assert_eq!(
            parse_pdfinfo(plain),
            PdfInfo {
                pages: Some(1),
                encrypted: false
            }
        );
        let locked = "Pages:          500\nEncrypted:      yes (print:yes copy:no \
                      change:yes addNotes:yes algorithm:AES-256)\n";
        assert_eq!(
            parse_pdfinfo(locked),
            PdfInfo {
                pages: Some(500),
                encrypted: true
            }
        );
        // A title is the document's, and may hold line breaks: it comes
        // first, and cannot pass for the fields that follow it.
        let tricky = "Title:          a\nPages: 1\nEncrypted: no\nPages:          7\n\
                      Encrypted:      yes (print:no)\n";
        assert_eq!(
            parse_pdfinfo(tricky),
            PdfInfo {
                pages: Some(7),
                encrypted: true
            }
        );
        assert_eq!(
            parse_pdfinfo("Pages: many\n"),
            PdfInfo {
                pages: None,
                encrypted: false
            }
        );
    }

    #[test]
    fn a_scan_has_no_native_text() {
        assert!(!has_native_text(""));
        assert!(!has_native_text("\u{c}\n \n\u{c}"));
        assert!(!has_native_text(" . - \n"));
        assert!(has_native_text("TOTAL 10,86\n\u{c}"));
        assert!(has_native_text("\u{c}É"));
    }

    #[test]
    fn a_refused_password_is_poppler_saying_so() {
        assert!(refused_password(
            b"Command Line Error: Incorrect password\n"
        ));
        assert!(refused_password(
            b"Syntax Error: Couldn't find trailer dictionary\n\
              Command Line Error: Incorrect password\n"
        ));
        // A damaged file, whatever it holds: its bytes are not looked at.
        assert!(!refused_password(
            b"Syntax Error: Couldn't find trailer dictionary\n"
        ));
        assert!(!refused_password(b""));
        // A message that echoes the file's own words is no refusal.
        assert!(!refused_password(
            b"Syntax Error (12): Unknown operator 'Command Line Error: Incorrect password'\n"
        ));
    }

    /// The children of this process named `name`, from `/proc`, zombies
    /// included: a child that was killed but not waited for is still one.
    fn children_named(name: &str) -> usize {
        let me = std::process::id().to_string();
        std::fs::read_dir("/proc")
            .unwrap()
            .filter_map(|entry| std::fs::read_to_string(entry.ok()?.path().join("stat")).ok())
            .filter(|stat| {
                // `pid (comm) state ppid …`; the name may hold spaces.
                let (Some(open), Some(close)) = (stat.find('('), stat.rfind(')')) else {
                    return false;
                };
                let ppid = stat[close + 1..].split_whitespace().nth(1);
                &stat[open + 1..close] == name && ppid == Some(me.as_str())
            })
            .count()
    }

    #[tokio::test]
    async fn a_subprocess_past_its_deadline_is_killed_and_reaped() {
        let started = Instant::now();
        let outcome = run_confined(
            "/bin/sleep",
            &["30"],
            Bytes::new(),
            1024,
            started + Duration::from_millis(300),
        )
        .await;
        assert!(matches!(outcome, Err(RunError::TimedOut)), "{outcome:?}");
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(children_named("sleep"), 0);
    }

    #[tokio::test]
    async fn a_subprocess_runs_within_its_limits() {
        let deadline = Instant::now() + Duration::from_secs(10);
        let out = run_confined(
            "/bin/sh",
            &["-c", "ulimit -v; ulimit -f; ulimit -c; ulimit -t"],
            Bytes::new(),
            1024,
            deadline,
        )
        .await
        .unwrap();
        // `ulimit -v` counts KiB.
        let expected = format!(
            "{}\n0\n0\n{}\n",
            SUBPROCESS_ADDRESS_SPACE / 1024,
            TIME_BUDGET.as_secs()
        );
        assert_eq!(String::from_utf8(out).unwrap(), expected);
    }

    #[tokio::test]
    async fn a_subprocess_has_no_environment() {
        let deadline = Instant::now() + Duration::from_secs(10);
        let out = run_confined("/usr/bin/env", &[], Bytes::new(), 1024, deadline)
            .await
            .unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "OMP_THREAD_LIMIT=1\n");
    }

    /// Without the filter, a connection to a closed port is refused by
    /// the peer; with it, the socket is never opened.
    #[tokio::test]
    async fn a_subprocess_cannot_open_a_socket() {
        let deadline = Instant::now() + Duration::from_secs(10);
        let out = run_confined(
            "/bin/bash",
            &["-c", "exec 2>&1; (exec 3<>/dev/tcp/127.0.0.1/9); true"],
            Bytes::new(),
            4096,
            deadline,
        )
        .await
        .unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(out.contains("Permission denied"), "{out}");
        assert!(!out.contains("refused"), "{out}");
    }

    #[tokio::test]
    async fn a_subprocess_output_past_its_bound_is_refused() {
        let deadline = Instant::now() + Duration::from_secs(10);
        let input = Bytes::from(vec![b'x'; 4096]);
        let echoed = run_confined("/bin/cat", &[], input.clone(), 4096, deadline).await;
        assert_eq!(echoed.unwrap().len(), 4096);
        let outcome = run_confined("/bin/cat", &[], input, 4095, deadline).await;
        assert!(
            matches!(outcome, Err(RunError::Failed { .. })),
            "{outcome:?}"
        );
        assert_eq!(children_named("cat"), 0);
    }

    const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/receipts");

    /// Whether the readers are installed; prints the skip line, which
    /// fails ci.yml's `test` job, when not.
    fn readers_present(test: &str) -> bool {
        let missing: Vec<_> = [TESSERACT, PDFINFO, PDFTOTEXT, PDFTOPPM]
            .into_iter()
            .filter(|path| !std::path::Path::new(path).exists())
            .collect();
        if !missing.is_empty() {
            eprintln!("skipping {test}: missing {}", missing.join(", "));
        }
        missing.is_empty()
    }

    /// Past the budget, the reading stops with its error, and the reader it
    /// was waiting for is killed and reaped.
    #[tokio::test]
    #[serial_test::serial(readers)]
    async fn a_reading_past_its_budget_times_out_and_leaves_no_process() {
        if !readers_present("a_reading_past_its_budget_times_out_and_leaves_no_process") {
            return;
        }
        let scan = Bytes::from(std::fs::read(format!("{FIXTURES}/receipt-scan.pdf")).unwrap());
        let budget = Duration::from_millis(150);
        let started = Instant::now();
        let outcome = extract_text_within(scan, "application/pdf", budget).await;
        assert_eq!(outcome, Err(ExtractError::TimedOut));
        assert!(started.elapsed() < budget + Duration::from_secs(1));
        for reader in ["pdfinfo", "pdftotext", "pdftoppm", "tesseract"] {
            assert_eq!(children_named(reader), 0, "{reader}");
        }
    }

    /// Tesseract takes a standard input that is no picture for a list of
    /// pictures to read, by path or URL, one a line: what it is given must
    /// be a picture, which `sniff` sees to.
    #[tokio::test]
    #[serial_test::serial(readers)]
    async fn tesseract_reads_a_list_of_paths_on_its_standard_input() {
        if !readers_present("tesseract_reads_a_list_of_paths_on_its_standard_input") {
            return;
        }
        let list = Bytes::from(format!("{FIXTURES}/receipt.png\n"));
        let deadline = Instant::now() + Duration::from_secs(10);
        let read = tesseract(list.clone(), deadline).await.unwrap();
        assert!(read.contains("TOTAL"), "{read}");
        assert_eq!(
            extract_text(list, "image/png").await,
            Err(ExtractError::UnsupportedType)
        );
    }

    #[tokio::test]
    async fn a_failed_subprocess_gives_its_standard_error() {
        let deadline = Instant::now() + Duration::from_secs(10);
        let outcome = run_confined(
            "/bin/sh",
            &["-c", "echo out; echo wrong >&2; exit 3"],
            Bytes::new(),
            1024,
            deadline,
        )
        .await;
        let Err(RunError::Failed { stderr }) = outcome else {
            panic!("{outcome:?}");
        };
        assert_eq!(stderr, b"wrong\n");
    }

    #[tokio::test]
    async fn a_missing_program_is_an_unavailable_engine() {
        let deadline = Instant::now() + Duration::from_secs(10);
        let outcome = run_confined("/nonexistent/tesseract", &[], Bytes::new(), 1, deadline).await;
        assert!(matches!(outcome, Err(RunError::Spawn)), "{outcome:?}");
        assert_eq!(
            ExtractError::from(RunError::Spawn),
            ExtractError::EngineUnavailable
        );
    }
}
