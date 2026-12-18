//! What an article of a till receipt is (#1038): its label as printed
//! (`LAIT DEMI ECR 1L`), read as a name the member recognises, a category of
//! the ingredient taxonomy (`recipes::taxonomy`, Open Food Facts'), and the
//! quantity the label prints, for the import's recap.
//!
//! A ticket abbreviates its labels. `apps/api/data/receipt-abbreviations-fr.tsv`
//! says what the common abbreviations stand for (`ECR` is `écrémé`); it is
//! embedded in the binary and validated like the taxonomy's aliases: a test
//! fails when a line is listed twice, abbreviates a word the taxonomy's names
//! already use, stands for itself, or stands for a word those names do not
//! use ([`AbbreviationError`]).
//!
//! The category is never a guess: the label, or its leading words, must be
//! a whole name of the taxonomy ([`Taxonomy::canonical_ingredient`]), so
//! `CHOCOLAT` is `en:chocolates` and `CHOCOLAT CHAUD`, which the taxonomy
//! does not name, is no category at all — not chocolate. Short of that,
//! the label's words may hold, in any order, every word of a name of two
//! words or more (`CAR OLIVES VERTES`): its category is then only a
//! suggestion ([`Confidence::Suggestion`], #1138), which the member
//! confirms or changes.

use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::sync::LazyLock;

use manage_our_home_shared::validation::stocks::{parse_pack_size, MAX_QUANTITY};

use crate::recipes::taxonomy::{normalize, taxonomy, TagId, Taxonomy};

const EMBEDDED_ABBREVIATIONS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/data/receipt-abbreviations-fr.tsv"
));

/// The fewest words a name of the taxonomy must have for the label's words,
/// in any order, to suggest its category ([`Confidence::Suggestion`],
/// #1138). Measured by #1129 (`docs/receipt-taxonomy-evaluation.md`): a
/// suggestion of one word alone among unknown ones (« pomme » in
/// `PYROS B.NRJ POMME CA`, « dessert » in `NESTLE DESSERT NOIR`) was wrong;
/// `tests/receipt_taxonomy.rs` freezes what this minimum gives on the
/// gold set.
pub const SUGGESTION_MIN_WORDS: usize = 2;

/// How [`recognise`] came to a category.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confidence {
    /// The label, without its quantity, is a name of the taxonomy as printed.
    Exact,
    /// It is one once its abbreviations are spelled out.
    Alias,
    /// Its leading words are one, once the trailing words the taxonomy's
    /// names never use (a brand, `GRAPPE`) are left out.
    Approximate,
    /// No name is the label, but its words hold, in any order, every word
    /// of one of at least [`SUGGESTION_MIN_WORDS`] words (`CAR OLIVES
    /// VERTES` holds « olives vertes »): a suggestion, to be confirmed,
    /// wrong more often than the levels above (#1138).
    Suggestion,
    /// No category.
    None,
}

/// What [`recognise`] reads in a receipt's label.
#[derive(Clone, Debug, PartialEq)]
pub struct Recognition {
    /// The label as the member would write it: in lower case save its first
    /// letter, abbreviations spelled out, without its quantity
    /// (`LAIT DEMI ECR 1L` reads « Lait demi écrémé »).
    pub name: String,
    /// The taxonomy's category; `None` exactly when `confidence` is
    /// [`Confidence::None`].
    pub category: Option<TagId>,
    pub confidence: Confidence,
    /// The quantity the label prints: a size (`1L`, `500 G`, `4X125G` is
    /// 500 g, `(800G)` between parentheses, #1151), a count (`X6`, `6X`),
    /// or both multiplied (`1,5L X6` is 9 L).
    pub quantity: Option<f64>,
    /// The size's metric unit, written as `parse_pack_size` writes it (`L`,
    /// `g`, `kg`…); `None` for a count alone, which the stock form takes as
    /// `stocks::DEFAULT_UNIT`, or when the label prints no quantity.
    pub unit: Option<String>,
}

/// A line of the abbreviations table that cannot be used as it is;
/// `line` counts from 1.
#[derive(Debug, PartialEq, Eq)]
pub enum AbbreviationError {
    /// No tab, or an empty abbreviation or meaning.
    Malformed { line: usize },
    /// The abbreviation already has a meaning on an earlier line: the
    /// first one is kept.
    Duplicate { line: usize },
    /// The abbreviation is a word of the taxonomy's names: spelling it out
    /// would change a label that reads as printed. The line is dropped.
    KnownWord { line: usize },
    /// The abbreviation stands for itself.
    Redundant { line: usize },
    /// A word of the meaning is not one of the taxonomy's names: it cannot
    /// lead a label to its category. The line is kept.
    UnknownWord { line: usize, word: String },
}

/// The abbreviations of a till receipt: an abbreviation, read as a name
/// is ([`normalize`], accents folded), and what it stands for, as written.
pub struct Abbreviations {
    meanings: HashMap<String, String>,
}

impl Abbreviations {
    /// Reads `tsv`: one `<abbreviation> TAB <meaning>` per line, `#` for
    /// comments, and reports every line that cannot be used as it is (see
    /// [`AbbreviationError`]).
    pub fn parse(taxonomy: &Taxonomy, tsv: &str) -> (Abbreviations, Vec<AbbreviationError>) {
        let mut meanings = HashMap::new();
        let mut errors = Vec::new();
        for (i, line) in tsv.lines().enumerate() {
            let line_no = i + 1;
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((abbreviation, meaning)) = line.split_once('\t') else {
                errors.push(AbbreviationError::Malformed { line: line_no });
                continue;
            };
            let (key, meaning) = (normalize(abbreviation, true), meaning.trim());
            let meaning_key = normalize(meaning, true);
            if key.is_empty() || meaning_key.is_empty() {
                errors.push(AbbreviationError::Malformed { line: line_no });
            } else if meaning_key == key {
                errors.push(AbbreviationError::Redundant { line: line_no });
            } else if !key.contains(' ') && taxonomy.knows_word(&key) {
                // A key of several words (`v extra`) only ever matches a
                // word printed with dots or a slash, never a word of a name.
                errors.push(AbbreviationError::KnownWord { line: line_no });
            } else if let Entry::Vacant(entry) = meanings.entry(key) {
                if let Some(word) = meaning_key.split(' ').find(|w| !taxonomy.knows_word(w)) {
                    errors.push(AbbreviationError::UnknownWord {
                        line: line_no,
                        word: word.to_string(),
                    });
                }
                entry.insert(meaning.to_lowercase());
            } else {
                errors.push(AbbreviationError::Duplicate { line: line_no });
            }
        }
        (Abbreviations { meanings }, errors)
    }

    /// What `word`, read as a name is, stands for, if it is an abbreviation.
    fn meaning(&self, word: &str) -> Option<&str> {
        self.meanings
            .get(&normalize(word, true))
            .map(String::as_str)
    }
}

/// The embedded table. A line in error is not fatal here: a test checks
/// the embedded file has none.
static EMBEDDED: LazyLock<Abbreviations> =
    LazyLock::new(|| Abbreviations::parse(taxonomy(), EMBEDDED_ABBREVIATIONS).0);

/// The abbreviations embedded in the binary, read on first use.
pub fn abbreviations() -> &'static Abbreviations {
    &EMBEDDED
}

/// Reads a receipt's label with the embedded taxonomy and abbreviations:
/// see [`recognise_with`].
pub fn recognise(label: &str) -> Recognition {
    recognise_with(taxonomy(), abbreviations(), label)
}

/// Reads `label`, an article's name as a ticket prints it:
///
/// - the quantity goes: a size, a count, or both (see [`Recognition`]);
/// - a word with a `%` (`5%`, a fat content) stays in the name but plays no
///   part in the category;
/// - the category is the one the rest names, as printed
///   ([`Confidence::Exact`]), else once its abbreviations are spelled out
///   ([`Confidence::Alias`]), else once the trailing words the taxonomy's
///   names never use are left out, one of them at least and never all
///   ([`Confidence::Approximate`]). A word in the middle is never left
///   out, nor a word the names use: `LAIT COCO` is coconut milk or nothing,
///   never milk;
/// - short of those, the category of the longest name of at least
///   [`SUGGESTION_MIN_WORDS`] words whose every word the label holds, in
///   any order ([`Confidence::Suggestion`]); else none.
pub fn recognise_with(
    taxonomy: &Taxonomy,
    abbreviations: &Abbreviations,
    label: &str,
) -> Recognition {
    let tokens: Vec<&str> = label.split_whitespace().collect();
    let mut size = None;
    let mut count = None;
    // Each word left once the quantity is gone: as printed (lower case),
    // spelled out, and whether it plays a part in the category.
    let mut words: Vec<(String, String, bool)> = Vec::new();
    let mut at = 0;
    while at < tokens.len() {
        if size.is_none() {
            // `4 X 125G`, `500 G`, `1L`: the widest reading first.
            let read = (1..=3.min(tokens.len() - at))
                .rev()
                .find_map(|n| parse_pack_size(&tokens[at..at + n].join(" ")).map(|p| (n, p)));
            if let Some((n, pack)) = read {
                size = Some(pack);
                at += n;
                continue;
            }
        }
        let token = tokens[at];
        at += 1;
        if count.is_none() {
            if let Some(n) = parse_count(token) {
                count = Some(n);
                continue;
            }
        }
        words.push((
            token.to_lowercase(),
            spell_out(abbreviations, token),
            !token.contains('%'),
        ));
    }

    let (quantity, unit) = match (size, count) {
        (Some(pack), count) => (Some(pack.quantity * count.unwrap_or(1.0)), Some(pack.unit)),
        (None, count) => (count, None),
    };
    let (quantity, unit) = match quantity {
        // Positive already: `parse_pack_size` reads no size of zero and
        // `parse_count` no count of zero. Only the size is at most
        // `MAX_QUANTITY`: neither the count nor the product is.
        Some(q) if q <= MAX_QUANTITY => (Some(q), unit),
        _ => (None, None),
    };

    let printed: Vec<&str> = words
        .iter()
        .filter(|(_, _, matched)| *matched)
        .map(|(printed, _, _)| printed.as_str())
        .collect();
    let mut spelled: Vec<&str> = words
        .iter()
        .filter(|(_, _, matched)| *matched)
        .map(|(_, spelled, _)| spelled.as_str())
        .collect();
    let lookup = |words: &[&str]| taxonomy.canonical_ingredient(&words.join(" "));
    let (category, confidence) = if let Some(tag) = lookup(&printed) {
        (Some(tag), Confidence::Exact)
    } else if let Some(tag) = lookup(&spelled) {
        (Some(tag), Confidence::Alias)
    } else {
        let unknown = |word: &str| {
            normalize(word, true)
                .split(' ')
                .all(|w| w.is_empty() || !taxonomy.knows_word(w))
        };
        // Unless a word goes, the lookup fails again: the one above did.
        while spelled.len() > 1 && spelled.last().is_some_and(|w| unknown(w)) {
            spelled.pop();
        }
        match lookup(&spelled) {
            Some(tag) => (Some(tag), Confidence::Approximate),
            None => match suggest(taxonomy, &words) {
                Some(tag) => (Some(tag), Confidence::Suggestion),
                None => (None, Confidence::None),
            },
        }
    };

    let name = words
        .iter()
        .map(|(_, spelled, _)| spelled.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let mut chars = name.chars();
    let name = match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    };
    Recognition {
        name,
        category,
        confidence,
        quantity,
        unit,
    }
}

/// The category the words of a label suggest ([`Confidence::Suggestion`]):
/// every word that plays a part in the category, spelled out, read as a
/// name is, those that hold a digit left aside (`T55`, `5/6`), matched in
/// any order against the taxonomy's names ([`Taxonomy::names_covered`]).
fn suggest(taxonomy: &Taxonomy, words: &[(String, String, bool)]) -> Option<TagId> {
    let spelled: Vec<&str> = words
        .iter()
        .filter(|(_, _, matched)| *matched)
        .map(|(_, spelled, _)| spelled.as_str())
        .collect();
    let read = normalize(&spelled.join(" "), true);
    let words: Vec<&str> = read
        .split(' ')
        .filter(|w| !w.is_empty() && !w.chars().any(|c| c.is_ascii_digit()))
        .collect();
    taxonomy.names_covered(&words, SUGGESTION_MIN_WORDS)
}

/// A count printed with an `x` before or after it (`X6`, `6X`, `×6`), at
/// least 1.
fn parse_count(token: &str) -> Option<f64> {
    let digits = token
        .strip_prefix(['x', 'X', '×'])
        .or_else(|| token.strip_suffix(['x', 'X', '×']))?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: u32 = digits.parse().ok()?;
    (n >= 1).then_some(f64::from(n))
}

/// `token` in lower case, its abbreviations spelled out: the whole token
/// (`V.EXTRA`, `1/2`), else each run of letters and digits in it
/// (`DEMI-ECR` reads `demi-écrémé`), its separators kept.
fn spell_out(abbreviations: &Abbreviations, token: &str) -> String {
    if let Some(meaning) = abbreviations.meaning(token) {
        return meaning.to_string();
    }
    let mut out = String::with_capacity(token.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        if !run.is_empty() {
            match abbreviations.meaning(run) {
                Some(meaning) => out.push_str(meaning),
                None => out.push_str(&run.to_lowercase()),
            }
            run.clear();
        }
    };
    for c in token.chars() {
        if c.is_alphanumeric() {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.extend(c.to_lowercase());
        }
    }
    flush(&mut run, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(label: &str) -> (Option<&'static str>, Confidence) {
        let r = recognise(label);
        (r.category.map(|tag| taxonomy().id(tag)), r.confidence)
    }

    /// Labels as French tickets print them, and the category each one is.
    #[test]
    fn real_abbreviated_labels_find_their_category() {
        use Confidence::{Alias, Approximate, Exact};
        let cases: &[(&str, &str, Confidence)] = &[
            ("LAIT DEMI ECR 1L", "en:semi-skimmed-milks", Alias),
            ("LAIT 1/2 ECR 1L", "en:semi-skimmed-milks", Alias),
            ("LAIT DEMI-ECR 1L", "en:semi-skimmed-milks", Alias),
            (
                "LAIT DEMI ECR LACTEL 1L",
                "en:semi-skimmed-milks",
                Approximate,
            ),
            ("TOM GRAPPE 500G", "en:tomatoes", Approximate),
            ("BEURRE DOUX 250G", "en:unsalted-butters", Exact),
            ("BEURRE CACAHUETE 350G", "en:peanut-butters", Exact),
            ("OEUFS PLEIN AIR X6", "en:free-range-chicken-eggs", Exact),
            ("OEUFS PA X12", "en:free-range-chicken-eggs", Alias),
            ("EMMENTAL RAPE 200G", "en:grated-emmentaler", Exact),
            ("EMMENT RAP 200G", "en:grated-emmentaler", Alias),
            ("JAMB BL X4", "en:white-hams", Alias),
            ("PAIN DE MIE", "en:sliced-breads", Exact),
            ("BAG TRAD", "en:traditional-french-baguettes", Alias),
            ("YT NAT 4X125G", "en:plain-yogurts", Alias),
            ("CREME FRAICHE EP 20CL", "en:fermented-creams", Alias),
            (
                "FARINE BLE T55 1KG",
                "en:wheat-flour-type-55-for-bread",
                Exact,
            ),
            ("SUC PDR 1KG", "en:caster-sugars", Alias),
            ("PDT 2,5KG", "en:potatoes", Alias),
            ("CAROTTES 1KG", "en:carrots", Exact),
            ("POM GOLDEN 1KG", "en:golden-delicious-apples", Alias),
            ("BANANES", "en:bananas", Exact),
            ("CHOC NOIR 200G", "en:dark-chocolates", Alias),
            ("CHOCOLAT", "en:chocolates", Exact),
            ("CAF MOUL 250G", "en:ground-coffees", Alias),
            ("JUS D'ORANGE 1L", "en:orange-juices", Exact),
            (
                "HUILE OLIVE V.EXTRA 1L",
                "en:extra-virgin-olive-oils",
                Alias,
            ),
            ("SPAGHETTI PANZANI 500G", "en:spaghetti", Approximate),
            ("RIZ BASMATI 1KG", "en:basmati-rices", Exact),
            ("FILET POULET", "en:chicken-breasts", Exact),
            ("STEAK HACHE 5% X2", "en:ground-steaks", Exact),
            ("SAUM FUM 4TR", "en:smoked-salmons", Approximate),
            ("COMTE 200G", "en:comte", Exact),
            ("MOZZA 125G", "en:mozzarella", Alias),
            ("CONC", "en:cucumbers", Alias),
            ("EAU MINERALE 6X1,5L", "en:mineral-waters", Exact),
            ("LAIT COCO 40CL", "en:coconut-milks", Exact),
            ("LARDONS FUMES 2X100G", "en:smoked-lardons", Exact),
            ("CORNICH 370G", "en:pickled-gherkins", Alias),
        ];
        assert!(cases.len() >= 30);
        for &(label, category, confidence) in cases {
            assert_eq!(read(label), (Some(category), confidence), "{label}");
        }
    }

    #[test]
    fn a_word_is_never_added_to_the_label_nor_left_out_in_its_middle() {
        // The taxonomy names chocolate, not hot chocolate: no category, not
        // the one the first word names.
        assert_eq!(read("CHOCOLAT"), (Some("en:chocolates"), Confidence::Exact));
        assert_eq!(read("CHOCOLAT CHAUD"), (None, Confidence::None));
        // Coconut milk is not milk; peanut butter is not butter.
        assert_ne!(read("LAIT COCO").0, Some("en:milks"));
        assert_ne!(read("BEURRE CACAHUETE").0, Some("en:butters"));
        // `LIQ` is `liquide`, a word of the names: kept, so no category.
        assert_eq!(read("LESSIVE LIQ 2L"), (None, Confidence::None));
    }

    #[test]
    fn a_label_without_a_match_is_no_category() {
        for label in [
            "",
            "   ",
            "PAPIER TOILETTE X12",
            "SACS POUBELLE 30L",
            "ART 0012345",
            "GRAPPE",
            "1L",
            // Pasta and pâté without their accents: two categories, none.
            "PATES",
        ] {
            let r = recognise(label);
            assert_eq!(
                (r.category, r.confidence),
                (None, Confidence::None),
                "{label:?}"
            );
        }
    }

    #[test]
    fn the_name_spells_out_abbreviations_without_the_quantity() {
        let name = |label| recognise(label).name;
        assert_eq!(name("LAIT DEMI ECR 1L"), "Lait demi écrémé");
        assert_eq!(name("LAIT 1/2 ECR 1L"), "Lait demi écrémé");
        assert_eq!(name("LAIT DEMI-ECR 1L"), "Lait demi-écrémé");
        assert_eq!(name("HUILE OLIVE V.EXTRA 1L"), "Huile olive vierge extra");
        assert_eq!(name("JUS D'ORANGE 1L"), "Jus d'orange");
        assert_eq!(name("STEAK HACHE 5% X2"), "Steak hache 5%");
        assert_eq!(name("  TOM   GRAPPE 500 G "), "Tomate grappe");
        assert_eq!(name("PDT 2,5KG"), "Pomme de terre");
        // A label without a category still reads as a name.
        assert_eq!(name("PAPIER TOILETTE X12"), "Papier toilette");
        assert_eq!(name(""), "");
    }

    #[test]
    fn the_quantity_is_a_size_a_count_or_both() {
        let quantity = |label| {
            let r = recognise(label);
            (r.quantity, r.unit)
        };
        let size = |q: f64, u: &str| (Some(q), Some(u.to_string()));
        assert_eq!(quantity("LAIT DEMI ECR 1L"), size(1.0, "L"));
        assert_eq!(quantity("TOM GRAPPE 500G"), size(500.0, "g"));
        assert_eq!(quantity("TOM GRAPPE 500 G"), size(500.0, "g"));
        assert_eq!(quantity("PDT 2,5KG"), size(2.5, "kg"));
        assert_eq!(quantity("CREME FRAICHE EP 20CL"), size(20.0, "cl"));
        assert_eq!(quantity("YT NAT 4X125G"), size(500.0, "g"));
        assert_eq!(quantity("YT NAT 4 X 125G"), size(500.0, "g"));
        assert_eq!(quantity("EAU MINERALE 6X1,5L"), size(9.0, "L"));
        assert_eq!(quantity("EAU MINERALE 1,5L X6"), size(9.0, "L"));
        assert_eq!(quantity("OEUFS PLEIN AIR X6"), (Some(6.0), None));
        assert_eq!(quantity("OEUFS PLEIN AIR 6X"), (Some(6.0), None));
        assert_eq!(quantity("BANANES"), (None, None));
        // A fat content, a flour type, a slice count are no quantity.
        assert_eq!(quantity("STEAK HACHE 5%"), (None, None));
        assert_eq!(quantity("FARINE BLE T55"), (None, None));
        assert_eq!(quantity("SAUM FUM 4TR"), (None, None));
        // A count of zero is none.
        assert_eq!(quantity("OEUFS X0"), (None, None));
        // A size of zero is none, and so is a count, or a size times a
        // count, beyond `MAX_QUANTITY`.
        assert_eq!(quantity("LAIT 0L"), (None, None));
        assert_eq!(quantity("EAU 1000000000L"), size(MAX_QUANTITY, "L"));
        assert_eq!(quantity("EAU 1000000000L X2"), (None, None));
        assert_eq!(quantity("OEUFS X1000000000"), (Some(MAX_QUANTITY), None));
        assert_eq!(quantity("OEUFS X2000000000"), (None, None));
    }

    #[test]
    fn a_size_between_parentheses_is_read_and_left_out_of_the_name() {
        // `MELON GALIA (800G)`, the Carrefour ticket of the corpus (#1124,
        // #1151): the size, glued or spaced, is no word of the name.
        for label in ["MELON GALIA (800G)", "MELON GALIA (800 G)"] {
            let r = recognise(label);
            assert_eq!(
                (r.quantity, r.unit.as_deref()),
                (Some(800.0), Some("g")),
                "{label}"
            );
            assert_eq!(r.name, "Melon galia", "{label}");
        }
        // Words between parentheses that are no size stay in the name.
        assert_eq!(recognise("PAIN (BIO)").name, "Pain (bio)");
    }

    // -- the suggestion (#1138) -------------------------------------------

    const OLIVES: &str = "\
en:olives\t\tOlives
en:green-olives\ten:olives\tOlives vertes
en:milks\t\tLaits|lait
en:semi-skimmed-milks\ten:milks\tLaits demi-écrémés
en:t55-flours\t\tFarine T55
";

    #[test]
    fn words_in_any_order_suggest_the_category_of_a_name_of_two_words_or_more() {
        let t = Taxonomy::parse(OLIVES);
        let none = Abbreviations::parse(&t, "").0;
        let read = |label: &str| {
            let r = recognise_with(&t, &none, label);
            (r.category.map(|tag| t.id(tag).to_string()), r.confidence)
        };
        let suggested = |id: &str| (Some(id.to_string()), Confidence::Suggestion);
        // A brand first, the words out of order, a brand among them.
        assert_eq!(read("CAR OLIVES VERTES"), suggested("en:green-olives"));
        assert_eq!(read("VERTES OLIVES"), suggested("en:green-olives"));
        assert_eq!(
            read("ECREME LACTEL LAIT DEMI 1L"),
            suggested("en:semi-skimmed-milks")
        );
        // A word with a `%` plays no part.
        assert_eq!(read("VERTES 5% OLIVES"), suggested("en:green-olives"));
        // Nor does a word with a digit, though a name holds it: a grade or
        // a size (`T55`, `5/6`) says nothing of the category on its own.
        assert_eq!(read("T55 MOULIN FARINE"), (None, Confidence::None));
        // One word covered is no suggestion.
        assert_eq!(read("CAR OLIVES"), (None, Confidence::None));
        assert_eq!(read("CAR LAIT MARQUE"), (None, Confidence::None));
        // A whole name stays what it was.
        assert_eq!(
            read("OLIVES VERTES"),
            (Some("en:green-olives".into()), Confidence::Exact)
        );
        assert_eq!(
            read("OLIVES VERTES MARQUE"),
            (Some("en:green-olives".into()), Confidence::Approximate)
        );
        // The name and the quantity read as before.
        let r = recognise_with(&t, &none, "CAR OLIVES VERTES 200G");
        assert_eq!(r.name, "Car olives vertes");
        assert_eq!((r.quantity, r.unit.as_deref()), (Some(200.0), Some("g")));
    }

    #[test]
    fn a_label_of_which_one_word_alone_is_a_name_gets_no_suggestion() {
        // Two of the false suggestions #1129 measured without a minimum:
        // « pomme », « dessert », alone among unknown words.
        assert_eq!(read("PYROS B.NRJ POMME CA"), (None, Confidence::None));
        assert_eq!(read("NESTLE DESSERT NOIR"), (None, Confidence::None));
        assert_eq!(
            read("CAR OLIVES VERTES"),
            (Some("en:green-olives"), Confidence::Suggestion)
        );
        assert_eq!(SUGGESTION_MIN_WORDS, 2);
    }

    // -- the abbreviations table ------------------------------------------

    const FIXTURE: &str = "\
en:milks\t\tLaits|lait
en:semi-skimmed-milks\ten:milks\tLaits demi-écrémés
en:potatoes\t\tPommes de terre
";

    fn fixture() -> Taxonomy {
        Taxonomy::parse(FIXTURE)
    }

    fn table(tsv: &str) -> (Abbreviations, Vec<AbbreviationError>) {
        Abbreviations::parse(&fixture(), tsv)
    }

    #[test]
    fn an_abbreviation_spells_out_a_word_of_the_label() {
        let (abbreviations, errors) = table(
            "# comment line\n\
             ecr\técrémé\n\
             \n\
             pdt\tpomme de terre\n\
             1/2\tdemi\n",
        );
        assert_eq!(errors, vec![]);
        let t = fixture();
        let r = recognise_with(&t, &abbreviations, "LAIT 1/2 ECR");
        assert_eq!(r.category, t.tag("en:semi-skimmed-milks"));
        assert_eq!(r.confidence, Confidence::Alias);
        assert_eq!(r.name, "Lait demi écrémé");
        // Read as a name is: case, accents, plural.
        let r = recognise_with(&t, &abbreviations, "Pdts");
        assert_eq!(r.category, t.tag("en:potatoes"));
        // Only a whole word: `ECRAN` is not `écrémé` + `an`; an unknown
        // trailing word, it is left out.
        let r = recognise_with(&t, &abbreviations, "LAIT ECRAN");
        assert_eq!(r.category, t.tag("en:milks"));
        assert_eq!(r.confidence, Confidence::Approximate);
        assert_eq!(r.name, "Lait ecran");
        // Without the table, the abbreviation is just an unknown word: left
        // out at the end, kept in the middle.
        let empty = Abbreviations::parse(&t, "").0;
        let r = recognise_with(&t, &empty, "LAIT ECR");
        assert_eq!(r.category, t.tag("en:milks"));
        assert_eq!(r.confidence, Confidence::Approximate);
        let r = recognise_with(&t, &empty, "LAIT DEMI ECR");
        assert_eq!((r.category, r.confidence), (None, Confidence::None));
        let r = recognise_with(&t, &empty, "LAIT ECR DEMI");
        assert_eq!((r.category, r.confidence), (None, Confidence::None));
    }

    #[test]
    fn a_malformed_line_is_an_error() {
        let (_, errors) = table("sans tabulation\n\técrémé\nde\tdemi\necr\t\n");
        assert_eq!(
            errors,
            vec![
                AbbreviationError::Malformed { line: 1 },
                AbbreviationError::Malformed { line: 2 },
                AbbreviationError::Malformed { line: 3 },
                AbbreviationError::Malformed { line: 4 },
            ]
        );
    }

    #[test]
    fn an_abbreviation_listed_twice_keeps_its_first_meaning() {
        let (abbreviations, errors) = table("ecr\técrémé\nECRS\tdemi\n");
        assert_eq!(errors, vec![AbbreviationError::Duplicate { line: 2 }]);
        let t = fixture();
        assert_eq!(recognise_with(&t, &abbreviations, "ECR").name, "Écrémé");
    }

    #[test]
    fn an_abbreviation_that_is_a_word_of_the_names_is_an_error_and_dropped() {
        let (abbreviations, errors) = table("terre\tpomme de terre\n");
        assert_eq!(errors, vec![AbbreviationError::KnownWord { line: 1 }]);
        let t = fixture();
        assert_eq!(recognise_with(&t, &abbreviations, "TERRE").name, "Terre");
    }

    #[test]
    fn an_abbreviation_that_stands_for_itself_is_redundant() {
        let (_, errors) = table("ecr\tECR\nPdt\tpdts\n");
        assert_eq!(
            errors,
            vec![
                AbbreviationError::Redundant { line: 1 },
                AbbreviationError::Redundant { line: 2 },
            ]
        );
    }

    #[test]
    fn a_meaning_with_a_word_the_names_do_not_use_is_an_error() {
        let (_, errors) = table("lic\tlicorne bleue\n");
        assert_eq!(
            errors,
            vec![AbbreviationError::UnknownWord {
                line: 1,
                word: "licorne".into()
            }]
        );
    }

    #[test]
    fn every_embedded_abbreviation_is_usable() {
        let (_, errors) = Abbreviations::parse(taxonomy(), EMBEDDED_ABBREVIATIONS);
        assert_eq!(errors, vec![]);
        let lines = EMBEDDED_ABBREVIATIONS
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .count();
        assert!(lines >= 40, "{lines} abbreviations");
    }
}
