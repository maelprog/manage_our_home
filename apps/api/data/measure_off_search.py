#!/usr/bin/env python3
"""Ask Open Food Facts' text search for each receipt label of the #1129 gold set.

Reads tests/fixtures/receipts/taxonomy-labels.tsv and writes
tests/fixtures/receipts/taxonomy-off-search.tsv, which
tests/receipt_taxonomy.rs scores offline: the test suite and the CI never
call Open Food Facts. Run by hand, from apps/api:

    python3 data/measure_off_search.py

What is sent: the label alone, as the ticket prints it, then the same label
without its words that hold a digit (a size, a count). Never a store, a
date, a price, an account or anything else of the household. Requests go to
search.openfoodfacts.org (the classic /cgi/search.pl answered 503 to
anonymous clients on 2026-12-12), at most 10 a minute — under the 15 a
minute the application keeps for product reads, and Open Food Facts' own
search limit — with an identifying User-Agent, the one the application
sends (src/stocks/openfoodfacts.rs).

What is kept, per query: the number of hits and the categories_tags of the
first of the top five hits that has any. No product name, no code. Open
Food Facts' data is under the Open Database Licence 1.0.
"""

import json
import re
import sys
import time
import urllib.parse
import urllib.request
from datetime import date
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
GOLD = HERE / "tests/fixtures/receipts/taxonomy-labels.tsv"
OUT = HERE / "tests/fixtures/receipts/taxonomy-off-search.tsv"
ENDPOINT = "https://search.openfoodfacts.org/search"
USER_AGENT = "manage_our_home/0.1.0 (+https://github.com/maelprog/manage_our_home)"
SPACING_S = 6.0  # 10 requests a minute
TOP = 5


def labels():
    for line in GOLD.read_text(encoding="utf-8").splitlines():
        if line.strip() and not line.startswith("#"):
            yield line.split("\t")[0]


def without_quantities(label):
    words = [w for w in label.split() if not re.search(r"\d", w)]
    return " ".join(words)


def search(query):
    url = ENDPOINT + "?" + urllib.parse.urlencode(
        {"q": query, "page_size": TOP, "fields": "categories", "langs": "fr"}
    )
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(req, timeout=30) as res:
        body = json.load(res)
    # search-a-licious names the product's categories_tags `categories`.
    tags = next((h["categories"] for h in body.get("hits", []) if h.get("categories")), [])
    return body.get("count", 0), tags


def main():
    rows = []
    last = 0.0
    for label in labels():
        for variant, query in (("printed", label), ("no-quantity", without_quantities(label))):
            if not query:
                rows.append((label, variant, "0", "-"))
                continue
            wait = SPACING_S - (time.monotonic() - last)
            if wait > 0:
                time.sleep(wait)
            last = time.monotonic()
            try:
                count, tags = search(query)
            except Exception as e:  # noqa: BLE001 — a failed query is a row, not a crash
                print(f"{label!r} ({variant}): {e}", file=sys.stderr)
                rows.append((label, variant, "error", "-"))
                continue
            rows.append((label, variant, str(count), ",".join(tags) or "-"))
            print(f"{label!r} ({variant}): {count} hits", file=sys.stderr)
    with OUT.open("w", encoding="utf-8") as out:
        out.write(
            f"# Open Food Facts text search for the labels of taxonomy-labels.tsv (#1129),\n"
            f"# asked on {date.today().isoformat()} by data/measure_off_search.py: per label and\n"
            f"# query (printed, or no-quantity: without the words holding a digit), the hit\n"
            f"# count and the categories_tags of the first of the top {TOP} hits that has any.\n"
            f"# Open Food Facts data, Open Database Licence 1.0.\n"
            f"#\n# label\tquery\thits\tcategories_tags\n"
        )
        for row in rows:
            out.write("\t".join(row) + "\n")


if __name__ == "__main__":
    main()
