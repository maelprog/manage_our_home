# Embedded data

## `off-categories-fr.tsv.gz`

Open Food Facts' category taxonomy, reduced to what the recipe suggestions
need (#406, `apps/api/src/recipes/taxonomy.rs`): every category with a
French name or synonym, and its ancestors. One line per category:

    <tag id> TAB <parent ids, comma-separated> TAB <French names, |-separated>

Built by `build_off_categories.py` (Python 3, standard library only) from
https://static.openfoodfacts.org/data/taxonomies/categories.full.json, and
embedded in the `manage_our_home` binary with `include_bytes!`. Rebuild it
with the script, never by hand; the same taxonomy gives the same bytes.

**Licence.** This file is a database derived from Open Food Facts and is
distributed under the [Open Database License (ODbL)
1.0](https://opendatacommons.org/licenses/odbl/1-0/), not under the
repository's licence (PolyForm Noncommercial 1.0.0). Data: © Open Food Facts contributors,
https://world.openfoodfacts.org.

## `ingredient-aliases-fr.tsv`

French ingredient names that Open Food Facts' taxonomy lacks (#901), each
mapped to one of its category ids. One line per alias:

    <name as a recipe writes it> TAB <Open Food Facts category id>

Read by `Taxonomy::parse_with_aliases` (`apps/api/src/recipes/taxonomy.rs`)
when the embedded taxonomy loads, and embedded with `include_str!`; the
build script and `off-categories-fr.tsv.gz` are unchanged. An alias is one
more French name of its category, under the same rules as Open Food Facts'
names: a name two unrelated categories share is still no tag. A test fails
when a line names a category the taxonomy lacks, repeats a name the taxonomy
already gives that category, or does not end up naming its category, with
its accents or without them (a name that loses its tag to an alias is caught
that way).

**Origin.** These aliases are written for manage_our_home, not taken from
Open Food Facts; only the category ids they point to are Open Food Facts'.

## `receipt-abbreviations-fr.tsv`

What the abbreviations of French till receipts stand for (#1038), so that a
label such as `LAIT DEMI ECR 1L` finds its category. One line per
abbreviation:

    <abbreviation as a ticket prints it> TAB <what it stands for>

Read by `Abbreviations::parse` (`apps/api/src/receipts/recognise.rs`) and
embedded with `include_str!`. An abbreviation replaces a word of the label
it matches whole, read as a name is (case, plurals, accents), or a word
printed with dots or a slash (`V.EXTRA`, `1/2`) as it is printed. A test
fails when an abbreviation is listed twice, is itself a word of the
taxonomy's names (spelling it out would change a label that reads as
printed), stands for itself, or stands for a word the taxonomy's names do
not use.

**Origin.** Written for manage_our_home, not taken from Open Food Facts.

## `measure_off_search.py`

Not embedded: a measurement script for `docs/receipt-taxonomy-evaluation.md`
(#1129). Run by hand, it asks Open Food Facts' text search for each label of
`tests/fixtures/receipts/taxonomy-labels.tsv` (10 requests a minute, the
label alone) and writes `tests/fixtures/receipts/taxonomy-off-search.tsv`,
which `tests/receipt_taxonomy.rs` scores offline: no test calls Open Food
Facts.
