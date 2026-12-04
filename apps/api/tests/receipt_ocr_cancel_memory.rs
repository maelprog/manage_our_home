//! What a burst of readings cancelled during their reduction holds in this
//! process (#1064), counted by a global allocator of this test binary's
//! own — hence a file of its own, with a single test, as
//! `receipt_ocr_memory.rs`.
//!
//! A reduction runs off the async workers (`spawn_blocking`), which a
//! cancelled request cannot stop. A member who sends pictures past
//! `MAX_PIXELS` and cuts each request once its reduction has started must
//! not get more than `OCR_PERMITS` reductions running at once: the
//! reading's permit stays with the reduction to its end, and the readings
//! asked meanwhile are refused (`Busy`). The figures are printed
//! (`-- --nocapture`).
//!
//! The readings are cancelled before Tesseract is reached: this test does
//! not need it, and does not skip.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bytes::Bytes;
use jpeg_encoder::{ImageBuffer, JpegColorType, SamplingFactor};
use manage_our_home::avatar::{DECODE_PEAK_BYTES, MAX_JPEG_SIDE};
use manage_our_home::receipts::ocr::{is_busy, ExtractError, Reading, MAX_FILE_BYTES, OCR_PERMITS};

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

/// A CMYK picture of `side`², a few dark lines on white: the reduction
/// `receipt_ocr_memory.rs` counts as the largest, 2048² at four
/// components.
struct Lines {
    side: u16,
}

impl ImageBuffer for Lines {
    fn get_jpeg_color_type(&self) -> JpegColorType {
        JpegColorType::Cmyk
    }

    fn width(&self) -> u16 {
        self.side
    }

    fn height(&self) -> u16 {
        self.side
    }

    fn fill_buffers(&self, y: u16, buffers: &mut [Vec<u8>; 4]) {
        for x in 0..self.side {
            let ink = y < 400 && x < 2400 && (y / 24).is_multiple_of(3);
            let values = if ink { [10, 20, 30, 230] } else { [0, 0, 0, 5] };
            for (buffer, value) in buffers.iter_mut().zip(values) {
                buffer.push(value);
            }
        }
    }
}

const MIB: f64 = 1024.0 * 1024.0;

/// Requests sent, each cut once its reduction has started.
const BURST: usize = 6;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_burst_of_cancelled_readings_holds_one_reduction_at_most() {
    let mut upload = Vec::new();
    let mut encoder = jpeg_encoder::Encoder::new(&mut upload, 85);
    encoder.set_sampling_factor(SamplingFactor::F_1_1);
    encoder
        .encode_image(Lines {
            side: MAX_JPEG_SIDE as u16,
        })
        .unwrap();
    assert!(upload.len() <= MAX_FILE_BYTES, "{}", upload.len());
    let upload = Bytes::from(upload);

    let before = CURRENT.load(Ordering::SeqCst);
    PEAK.store(before, Ordering::SeqCst);
    let mut refused = 0;
    for _ in 0..BURST {
        match Reading::try_start() {
            Ok(reading) => {
                let at_start = CURRENT.load(Ordering::SeqCst);
                let request = tokio::spawn(reading.extract_text(upload.clone(), "image/jpeg"));
                // Cut once the reduction has started — once it holds a
                // few MiB of its decoder — long before it ends.
                let started = tokio::time::timeout(Duration::from_secs(60), async {
                    while CURRENT.load(Ordering::SeqCst) < at_start + 4 * 1024 * 1024 {
                        tokio::time::sleep(Duration::from_millis(1)).await;
                    }
                })
                .await;
                assert!(started.is_ok(), "the reduction did not start");
                request.abort();
                assert!(request.await.unwrap_err().is_cancelled());
            }
            Err(ExtractError::Busy) => refused += 1,
            Err(other) => panic!("{other:?}"),
        }
    }

    // Every reduction ends, cancelled or not: what they held is given back.
    let settled = tokio::time::timeout(Duration::from_secs(120), async {
        while is_busy() || CURRENT.load(Ordering::SeqCst) > before + 1024 * 1024 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    assert!(settled.is_ok(), "the reductions did not end");

    let peak = PEAK.load(Ordering::SeqCst) - before;
    eprintln!(
        "OCR burst of {BURST} cancelled readings: {refused} refused, peak {:.1} MiB",
        peak as f64 / MIB
    );
    assert_eq!(refused, BURST - OCR_PERMITS);
    assert!(peak <= DECODE_PEAK_BYTES, "{:.1} MiB", peak as f64 / MIB);
}
