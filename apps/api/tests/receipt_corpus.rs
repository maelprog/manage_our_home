//! How well `receipts::parse::parse_receipt` reads till receipts, real and
//! synthetic (#1123, #1126): a bench over
//! `tests/fixtures/receipts/corpus`, with a ratchet.
//!
//! Each case of the corpus is two files: `<case>.txt`, the text the OCR
//! gave for a real ticket, anonymised — or, for a `synth-<brand>` case
//! (#1126), a text written after `docs/receipt-formats.md` —, and
//! `<case>.expected.json`, what the ticket says (store, date, total,
//! articles). Adding a case is adding two
//! files. The method, and the scores the corpus started from, are in
//! `docs/receipt-quality.md`.
//!
//! `corpus/baseline.json` holds every case's score: the test fails when a
//! score falls, and when one rises, so that the baseline is raised with the
//! change that earned it. `cargo test --test receipt_corpus -- --nocapture`
//! prints the table.

use std::collections::BTreeMap;
use std::path::Path;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use manage_our_home::receipts::parse::{parse_receipt, ParsedReceipt};

const CORPUS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/receipts/corpus"
);

/// What a ticket of the corpus says, as `<case>.expected.json` gives it.
#[derive(Debug, Clone, Deserialize)]
struct Expected {
    store: String,
    purchased_on: NaiveDate,
    total_cents: i64,
    items: Vec<ExpectedItem>,
}

/// One article of the ticket: its name as printed, its count or weight
/// (`unit`: the metric unit of a weighed article, `None` for a count) and
/// what it cost, less the discounts that name it.
#[derive(Debug, Clone, Deserialize)]
struct ExpectedItem {
    label: String,
    quantity: f64,
    unit: Option<String>,
    price_cents: i64,
}

/// How a reading of a ticket compares with what it says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Score {
    /// Articles read with their name (see `normalise`), quantity, unit and
    /// price all right.
    exact: usize,
    /// Articles the ticket has.
    expected: usize,
    /// Articles read that pair with none of the ticket's (see `score`): a
    /// sub-total, a payment line, a department title read as an article.
    #[serde(rename = "false")]
    false_items: usize,
    /// Articles of the ticket paired with an article read by name or by
    /// price, but not exact (see `score`): read, but misread.
    inexact: usize,
    total: bool,
    date: bool,
    store: bool,
}

/// A name as compared: in lower case, its French accents and ligatures
/// folded (`Crème` reads `creme`, `Œufs` `oeufs`), anything but a letter or
/// a digit taken for a space, its spaces collapsed. `MOZZA.BUFF` and
/// `Mozza buff` are the same name.
fn normalise(label: &str) -> String {
    let mut folded = String::with_capacity(label.len());
    for c in label.chars().flat_map(char::to_lowercase) {
        match c {
            'à' | 'á' | 'â' | 'ä' | 'ã' => folded.push('a'),
            'é' | 'è' | 'ê' | 'ë' => folded.push('e'),
            'î' | 'ï' | 'í' | 'ì' => folded.push('i'),
            'ô' | 'ö' | 'ó' | 'ò' | 'õ' => folded.push('o'),
            'ù' | 'û' | 'ü' | 'ú' => folded.push('u'),
            'ç' => folded.push('c'),
            'ÿ' => folded.push('y'),
            'ñ' => folded.push('n'),
            'œ' => folded.push_str("oe"),
            'æ' => folded.push_str("ae"),
            c if c.is_alphanumeric() => folded.push(c),
            _ => folded.push(' '),
        }
    }
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Scores `read` against what the ticket says.
///
/// Each article of the ticket pairs with one article read at most, in
/// three passes, each over the articles left unpaired by the ones before,
/// in ticket order: same name, quantity, unit and price (`exact`); then a
/// name that holds the other (`FIESTA COLA 1,5L 2 0,79` for `FIESTA COLA
/// 1,5L`); then the same price (`4 pavés de saunon` for `4 pavés de
/// saumon`). An article paired by the second or third pass is inexact: read,
/// but misread. An article read that pairs with none is false. The store is
/// right when the name read holds the expected one (`CARREFOUR MARKET
/// <town>` for `Carrefour Market`).
fn score(expected: &Expected, read: &ParsedReceipt) -> Score {
    let wanted: Vec<String> = expected.items.iter().map(|i| normalise(&i.label)).collect();
    let got: Vec<String> = read.items.iter().map(|i| normalise(&i.label)).collect();
    let mut wanted_free = vec![true; wanted.len()];
    let mut got_free = vec![true; got.len()];
    let mut pair = |same: &dyn Fn(usize, usize) -> bool| {
        let mut paired = 0;
        for (w, free) in wanted_free.iter_mut().enumerate() {
            if !*free {
                continue;
            }
            if let Some(g) = (0..got.len()).find(|&g| got_free[g] && same(w, g)) {
                got_free[g] = false;
                *free = false;
                paired += 1;
            }
        }
        paired
    };
    let exact = pair(&|w, g| {
        let (want, have) = (&expected.items[w], &read.items[g]);
        wanted[w] == got[g]
            && (want.quantity - have.quantity).abs() < 1e-9
            && want.unit == have.unit
            && want.price_cents == have.price_cents
    });
    let by_name = pair(&|w, g| {
        !got[g].is_empty() && (got[g].contains(&wanted[w]) || wanted[w].contains(&got[g]))
    });
    let by_price = pair(&|w, g| expected.items[w].price_cents == read.items[g].price_cents);
    let store = normalise(&expected.store);
    Score {
        exact,
        expected: expected.items.len(),
        false_items: got_free.iter().filter(|free| **free).count(),
        inexact: by_name + by_price,
        total: read.total_cents == Some(expected.total_cents),
        date: read.purchased_on == Some(expected.purchased_on),
        store: read
            .store
            .as_deref()
            .is_some_and(|read| normalise(read).contains(&store)),
    }
}

/// How a case's score compares with its baseline.
#[derive(Debug, PartialEq)]
enum Verdict {
    Same,
    /// Better on at least one count, worse on none.
    Better,
    /// Worse on at least one count, or the case's articles changed.
    Worse(Vec<String>),
}

fn verdict(baseline: &Score, now: &Score) -> Verdict {
    if now.expected != baseline.expected {
        return Verdict::Worse(vec![format!(
            "the ticket's articles went from {} to {}",
            baseline.expected, now.expected
        )]);
    }
    let mut worse = Vec::new();
    let mut better = false;
    let mut count = |name: &str, was: usize, is: usize, more_is_better: bool| {
        if was != is {
            if (is > was) == more_is_better {
                better = true;
            } else {
                worse.push(format!("{name} {was} -> {is}"));
            }
        }
    };
    count("exact", baseline.exact, now.exact, true);
    count("false", baseline.false_items, now.false_items, false);
    // Its own ratchet (#1154): an article paired but misread no longer goes
    // unseen. It must not rise, as `false` must not.
    count("inexact", baseline.inexact, now.inexact, false);
    for (name, was, is) in [
        ("total", baseline.total, now.total),
        ("date", baseline.date, now.date),
        ("store", baseline.store, now.store),
    ] {
        count(name, usize::from(was), usize::from(is), true);
    }
    match (worse.is_empty(), better) {
        (false, _) => Verdict::Worse(worse),
        (true, true) => Verdict::Better,
        (true, false) => Verdict::Same,
    }
}

/// The cases of the corpus, by name: every `<case>.txt` with its
/// `<case>.expected.json`. A file without its pair fails.
fn cases() -> BTreeMap<String, (String, Expected)> {
    let mut cases = BTreeMap::new();
    let mut names: Vec<String> = std::fs::read_dir(CORPUS)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    for name in &names {
        let case = if let Some(case) = name.strip_suffix(".expected.json") {
            assert!(
                names.contains(&format!("{case}.txt")),
                "{name} has no {case}.txt"
            );
            continue;
        } else if let Some(case) = name.strip_suffix(".txt") {
            case
        } else {
            assert!(name == "baseline.json", "{name}: not a case of the corpus");
            continue;
        };
        let dir = Path::new(CORPUS);
        let text = std::fs::read_to_string(dir.join(name)).unwrap();
        let expected = std::fs::read_to_string(dir.join(format!("{case}.expected.json")))
            .unwrap_or_else(|e| panic!("{case}.txt has no {case}.expected.json: {e}"));
        let expected: Expected =
            serde_json::from_str(&expected).unwrap_or_else(|e| panic!("{case}.expected.json: {e}"));
        cases.insert(case.to_owned(), (text, expected));
    }
    cases
}

fn mark(right: bool) -> &'static str {
    if right {
        "ok"
    } else {
        "--"
    }
}

#[test]
fn corpus_scores_hold_the_baseline() {
    let cases = cases();
    assert!(!cases.is_empty(), "no case in {CORPUS}");
    let scores: BTreeMap<String, Score> = cases
        .iter()
        .map(|(case, (text, expected))| (case.clone(), score(expected, &parse_receipt(text))))
        .collect();

    println!(
        "{:<30} {:>8} {:>7} {:>6} {:>6} {:>5} {:>6}",
        "case", "articles", "inexact", "false", "total", "date", "store"
    );
    for (case, s) in &scores {
        let whole = s.exact == s.expected && s.false_items == 0 && s.total && s.date && s.store;
        println!(
            "{case:<30} {:>8} {:>7} {:>6} {:>6} {:>5} {:>6}{}",
            format!("{}/{}", s.exact, s.expected),
            s.inexact,
            s.false_items,
            mark(s.total),
            mark(s.date),
            mark(s.store),
            if whole { "" } else { "  still misread" }
        );
    }
    let exact: usize = scores.values().map(|s| s.exact).sum();
    let expected: usize = scores.values().map(|s| s.expected).sum();
    println!(
        "{:<30} {:>8} {:>7} {:>6} {:>6} {:>5} {:>6}",
        "all",
        format!("{exact}/{expected}"),
        scores.values().map(|s| s.inexact).sum::<usize>(),
        scores.values().map(|s| s.false_items).sum::<usize>(),
        scores.values().filter(|s| s.total).count(),
        scores.values().filter(|s| s.date).count(),
        scores.values().filter(|s| s.store).count(),
    );
    println!(
        "recognised: {exact}/{expected} articles ({:.1} %)",
        100.0 * exact as f64 / expected as f64
    );

    let baseline: BTreeMap<String, Score> = serde_json::from_str(
        &std::fs::read_to_string(Path::new(CORPUS).join("baseline.json")).unwrap(),
    )
    .unwrap();
    let mut worse = Vec::new();
    let mut better = Vec::new();
    for (case, now) in &scores {
        match baseline.get(case).map(|was| verdict(was, now)) {
            None => worse.push(format!("{case}: not in baseline.json")),
            Some(Verdict::Same) => {}
            Some(Verdict::Better) => better.push(case.clone()),
            Some(Verdict::Worse(why)) => worse.push(format!("{case}: {}", why.join(", "))),
        }
    }
    for case in baseline.keys().filter(|case| !scores.contains_key(*case)) {
        worse.push(format!("{case}: in baseline.json, not in the corpus"));
    }
    let raised = serde_json::to_string_pretty(&scores).unwrap();
    assert!(
        worse.is_empty(),
        "the corpus reads worse than its baseline:\n  {}\nIf the case itself changed, \
         corpus/baseline.json becomes:\n{raised}",
        worse.join("\n  ")
    );
    assert!(
        better.is_empty(),
        "the corpus reads better than its baseline ({}): raise corpus/baseline.json to\n{raised}",
        better.join(", ")
    );
}

#[cfg(test)]
mod scoring {
    use manage_our_home::receipts::parse::ReceiptItem;

    use super::*;

    fn expected(items: &[(&str, f64, Option<&str>, i64)]) -> Expected {
        Expected {
            store: "Carrefour Market".into(),
            purchased_on: NaiveDate::from_ymd_opt(2026, 7, 14).unwrap(),
            total_cents: items.iter().map(|i| i.3).sum(),
            items: items
                .iter()
                .map(|&(label, quantity, unit, price_cents)| ExpectedItem {
                    label: label.into(),
                    quantity,
                    unit: unit.map(Into::into),
                    price_cents,
                })
                .collect(),
        }
    }

    fn read(items: &[(&str, f64, Option<&str>, i64)]) -> ParsedReceipt {
        ParsedReceipt {
            items: items
                .iter()
                .map(|&(label, quantity, unit, price_cents)| ReceiptItem {
                    label: label.into(),
                    quantity,
                    unit: unit.map(Into::into),
                    price_cents,
                })
                .collect(),
            ..ParsedReceipt::default()
        }
    }

    #[test]
    fn normalise_folds_case_accents_punctuation_and_spaces() {
        assert_eq!(normalise("Crème  fraîche"), "creme fraiche");
        assert_eq!(normalise("MOZZA.BUFF"), "mozza buff");
        assert_eq!(normalise("Spé. ail & herbes"), "spe ail herbes");
        assert_eq!(normalise(" Croûtons à l'ail "), "croutons a l ail");
        assert_eq!(normalise("ŒUFS Mâche Noël"), "oeufs mache noel");
        assert_eq!(normalise("CURE-DENTS X600"), "cure dents x600");
        assert_eq!(normalise(""), "");
    }

    #[test]
    fn an_article_is_exact_when_name_quantity_unit_and_price_agree() {
        let ticket = expected(&[
            ("Crème fraîche", 1.0, None, 172),
            ("Butternut vrac", 1.232, Some("kg"), 221),
        ]);
        let got = score(
            &ticket,
            &read(&[
                ("CREME FRAICHE", 1.0, None, 172),
                ("Butternut vrac", 1.232, Some("kg"), 221),
            ]),
        );
        assert_eq!((got.exact, got.expected, got.false_items), (2, 2, 0));
    }

    #[test]
    fn a_wrong_quantity_unit_or_price_is_not_exact_nor_false() {
        let ticket = expected(&[
            ("FIESTA COLA 1,5L", 2.0, None, 158),
            ("Butternut vrac", 1.232, Some("kg"), 221),
            ("MELON GALIA", 1.0, None, 249),
        ]);
        let got = score(
            &ticket,
            &read(&[
                ("FIESTA COLA 1,5L", 1.0, None, 158),
                ("Butternut vrac", 1.232, None, 221),
                ("MELON GALIA", 1.0, None, 250),
            ]),
        );
        assert_eq!((got.exact, got.expected, got.false_items), (0, 3, 0));
        assert_eq!(got.inexact, 3);
    }

    #[test]
    fn a_name_read_with_more_or_less_pairs_with_its_article() {
        let ticket = expected(&[("FIESTA COLA 1,5L", 2.0, None, 158)]);
        let got = score(
            &ticket,
            &read(&[("FIESTA COLA 1,5L 2 0,79", 1.0, None, 158)]),
        );
        assert_eq!((got.exact, got.expected, got.false_items), (0, 1, 0));
        assert_eq!(got.inexact, 1);
    }

    #[test]
    fn a_misread_name_at_the_right_price_pairs_with_its_article() {
        let ticket = expected(&[("4 pavés de saumon", 1.0, None, 1149)]);
        let got = score(&ticket, &read(&[("4 pavés de saunon", 1.0, None, 1149)]));
        assert_eq!((got.exact, got.expected, got.false_items), (0, 1, 0));
        assert_eq!(got.inexact, 1);
    }

    #[test]
    fn a_line_that_pairs_with_no_article_is_false() {
        let ticket = expected(&[("ORANGE A JUS", 1.0, None, 329)]);
        let got = score(
            &ticket,
            &read(&[
                ("ORANGE A JUS", 1.0, None, 329),
                ("MONTANT", 1.0, None, 1037),
                ("*** S/Total ALIMENTAIRE ***", 1.0, None, 1430),
            ]),
        );
        assert_eq!((got.exact, got.expected, got.false_items), (1, 1, 2));
    }

    #[test]
    fn an_article_pairs_with_one_reading_only() {
        // Printed twice, read three times: the third reading is false.
        let ticket = expected(&[
            ("PAIN MIE COMPLET C", 1.0, None, 155),
            ("PAIN MIE COMPLET C", 1.0, None, 155),
        ]);
        let got = score(
            &ticket,
            &read(&[
                ("PAIN MIE COMPLET C", 1.0, None, 155),
                ("PAIN MIE COMPLET C", 1.0, None, 155),
                ("PAIN MIE COMPLET C", 1.0, None, 155),
            ]),
        );
        assert_eq!((got.exact, got.expected, got.false_items), (2, 2, 1));
    }

    #[test]
    fn an_exact_reading_is_not_spent_on_an_inexact_pairing() {
        // The first reading is inexact; the second is exact for the second
        // article, the first article keeps the first reading.
        let ticket = expected(&[
            ("PAIN MIE COMPLET C", 1.0, None, 108),
            ("PAIN MIE COMPLET C", 1.0, None, 155),
        ]);
        let got = score(
            &ticket,
            &read(&[
                ("PAIN MIE COMPLET C", 1.0, None, 155),
                ("PAIN MIE COMPLET C", 1.0, None, 155),
            ]),
        );
        assert_eq!((got.exact, got.false_items, got.inexact), (1, 0, 1));
    }

    #[test]
    fn exact_false_and_unread_articles_are_not_inexact() {
        let ticket = expected(&[("ORANGE A JUS", 1.0, None, 329), ("LAIT", 1.0, None, 95)]);
        let got = score(
            &ticket,
            &read(&[
                ("ORANGE A JUS", 1.0, None, 329),
                ("MONTANT", 1.0, None, 1037),
            ]),
        );
        assert_eq!(
            (got.exact, got.false_items, got.inexact),
            (1, 1, 0),
            "LAIT, read nowhere, is missing, not inexact"
        );
    }

    #[test]
    fn an_article_paired_but_misread_lowers_the_score() {
        // Read right, then the same ticket with one article misread: the
        // pairing still finds it, so it is not false; `exact` falls, as it
        // did before #1154, and `inexact` rises.
        let ticket = expected(&[
            ("FIESTA COLA 1,5L", 2.0, None, 158),
            ("MELON GALIA", 1.0, None, 249),
        ]);
        let right = score(
            &ticket,
            &read(&[
                ("FIESTA COLA 1,5L", 2.0, None, 158),
                ("MELON GALIA", 1.0, None, 249),
            ]),
        );
        let misread = score(
            &ticket,
            &read(&[
                ("FIESTA COLA 1,5L", 1.0, None, 158),
                ("MELON GALIA", 1.0, None, 249),
            ]),
        );
        assert_eq!((right.exact, right.inexact), (2, 0));
        assert_eq!((misread.exact, misread.inexact), (1, 1));
        assert!(matches!(verdict(&right, &misread), Verdict::Worse(_)));

        // An article read nowhere that comes back misread: `exact` and
        // `false` do not move, a rise of `inexact` alone fails the ratchet.
        let baseline = Score {
            exact: 1,
            inexact: 0,
            ..misread
        };
        match verdict(&baseline, &misread) {
            Verdict::Worse(why) => assert_eq!(why, ["inexact 0 -> 1"]),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn total_date_and_store_are_checked() {
        let ticket = expected(&[("LAIT", 1.0, None, 95)]);
        let mut reading = read(&[("LAIT", 1.0, None, 95)]);
        let got = score(&ticket, &reading);
        assert_eq!((got.total, got.date, got.store), (false, false, false));

        reading.total_cents = Some(95);
        reading.purchased_on = NaiveDate::from_ymd_opt(2026, 7, 14);
        reading.store = Some("CARREFOUR MARKET Ville Exemple".into());
        let got = score(&ticket, &reading);
        assert_eq!((got.total, got.date, got.store), (true, true, true));

        reading.total_cents = Some(96);
        reading.purchased_on = NaiveDate::from_ymd_opt(2026, 7, 15);
        reading.store = Some("Place Keym".into());
        let got = score(&ticket, &reading);
        assert_eq!((got.total, got.date, got.store), (false, false, false));
    }

    fn base() -> Score {
        Score {
            exact: 3,
            expected: 6,
            false_items: 1,
            inexact: 2,
            total: true,
            date: false,
            store: true,
        }
    }

    #[test]
    fn the_same_score_holds() {
        assert_eq!(verdict(&base(), &base()), Verdict::Same);
    }

    #[test]
    fn a_score_that_rises_asks_for_the_baseline_to_be_raised() {
        for now in [
            Score { exact: 4, ..base() },
            Score {
                false_items: 0,
                ..base()
            },
            Score {
                date: true,
                ..base()
            },
            Score {
                exact: 4,
                inexact: 1,
                ..base()
            },
        ] {
            assert_eq!(verdict(&base(), &now), Verdict::Better, "{now:?}");
        }
    }

    #[test]
    fn a_score_that_falls_anywhere_fails_even_if_another_rises() {
        for now in [
            Score { exact: 2, ..base() },
            Score {
                false_items: 2,
                ..base()
            },
            Score {
                inexact: 3,
                ..base()
            },
            Score {
                total: false,
                ..base()
            },
            Score {
                store: false,
                ..base()
            },
            Score {
                exact: 4,
                total: false,
                ..base()
            },
        ] {
            assert!(
                matches!(verdict(&base(), &now), Verdict::Worse(_)),
                "{now:?}"
            );
        }
    }

    #[test]
    fn a_case_whose_articles_changed_needs_a_new_baseline() {
        let now = Score {
            expected: 7,
            ..base()
        };
        assert!(matches!(verdict(&base(), &now), Verdict::Worse(_)));
    }
}
