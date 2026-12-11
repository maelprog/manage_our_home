# Till receipt fixtures (#1039)

One made-up ticket — a store that does not exist, five articles, a total —
for `tests/receipt_ocr.rs`, which reads it with `receipts::ocr`:

- `receipt.png`: the ticket, 640 px wide, black DejaVu Sans Mono 26 px on
  white, in grey.
- `receipt.jpg`: the same on a grey border, in colour, JPEG quality 85: a
  photo of it, without the camera.
- `receipt-text.pdf`: the same lines as text in Courier 9 pt on an 80 mm
  page, written by hand (no producer): the PDF that gives its own text.
- `receipt-scan.pdf`: `receipt.png` as a grey JPEG image (`DCTDecode`) at
  200 dpi, nothing else on the page: the scan, which gives none.
- `receipt-encrypted.pdf`: `receipt-text.pdf` encrypted with a password to
  open it (`qpdf --encrypt secret owner 256`).
- `receipt-owner-locked.pdf`: `receipt-text.pdf` encrypted without one, its
  text extraction forbidden (`qpdf --encrypt "" owner 256 --extract=n`).

`receipt-unreadable.pdf` (#1121) is another made-up ticket of the same
store, written the same way, for `tests/receipts_flow.rs`: two articles
read whole, a price misread (`SALADE BATAVIA             1,1O`,
a letter O) and a name never priced (`FROMAGE RAPE`), which the reading
reports unread.

The pictures were drawn with Pillow (Debian bookworm's `python3-pil`), the
PDFs written byte by byte, then encrypted with bookworm's qpdf.

## `corpus/` (#1123)

Real tickets, unlike the ones above: the text the OCR gave for each,
anonymised, with what the ticket says, for `tests/receipt_corpus.rs`, which
scores `receipts::parse` on them against `corpus/baseline.json`. The method,
the anonymisation and the scores are in `docs/receipt-quality.md`. The
original PDFs and photos are not in the repository.
