//! The text Tesseract reads off a till receipt (#1037), turned into the
//! store, the date, the total and the articles bought — for the import's
//! recap, which the member reviews before anything reaches the stocks or
//! the budget.
//!
//! A ticket mixes a header (store, address, phone, date), the articles,
//! the discounts, the sub-total and the total, then the payment, the VAT
//! table and the loyalty points. Only the articles and the total are read;
//! everything after the total is left out, save the date. A line that looks
//! like part of an article but cannot be read whole is reported in
//! `unreadable`, never completed by guess: the OCR misreads a `0` as an `O`
//! often enough that a price is better missing than invented.

use chrono::{Datelike, NaiveDate};
use manage_our_home_shared::validation::stocks::parse_pack_size;

/// What `parse_receipt` read off a ticket.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParsedReceipt {
    /// The store (#1127): a known brand named in a sentence (`dans votre
    /// supermarché Match de`) unless the header's name holds it; else the
    /// first line of the header that reads as a name, neither a greeting,
    /// nor an address, nor a payment mention; else the name of the
    /// ticket's site (`www.intermarche-…`); else none. See `parse_receipt`.
    pub store: Option<String>,
    /// The first valid date anywhere on the ticket (`28/11/2026`,
    /// `21/11/26`, `05-10-2026`, `05.10.2026`, `2026-10-05`), its year from
    /// 2000 to next year.
    pub purchased_on: Option<NaiveDate>,
    /// The amount on the first total line (`TOTAL`, `NET A PAYER`…), in
    /// cents.
    pub total_cents: Option<i64>,
    /// The articles, in ticket order; empty when none could be read.
    pub items: Vec<ReceiptItem>,
    /// The lines that belong to the articles but could not be read whole,
    /// as printed (cut to `SHOWN` characters).
    pub unreadable: Vec<String>,
    /// The total less the sum of the articles' prices and of
    /// `ticket_discount_cents`, in cents, when they differ — `None` when
    /// they agree or when no total was read. A positive gap is money paid
    /// for something `items` misses.
    pub total_mismatch: Option<i64>,
    /// The discounts that come off the whole ticket, not off an article
    /// (`REMISE CARTE`), in cents, negative or 0: counted with the
    /// articles against the total.
    pub ticket_discount_cents: i64,
}

/// One article of the ticket.
#[derive(Debug, Clone, PartialEq)]
pub struct ReceiptItem {
    /// The name as printed, its spaces collapsed, without the count that
    /// may open it (`3 X CITRON` names `CITRON`).
    pub label: String,
    /// The count (`2 x 1,25`, `3 X CITRON`) or the weight (`0,432 kg x
    /// 3,90 €/kg`); 1 when the ticket gives neither.
    pub quantity: f64,
    /// The metric unit of a weighed or measured article, written the way
    /// `parse_pack_size` writes it (`kg`, `g`, `L`, `cl`…); `None` for a
    /// count, which the stock form takes as `stocks::DEFAULT_UNIT`.
    pub unit: Option<String>,
    /// What the line costs, in cents, less the discounts printed under it
    /// or naming it.
    pub price_cents: i64,
}

/// How many characters of an unreadable line are kept.
const SHOWN: usize = 200;

/// Reads `text`, a ticket as the OCR returns it, line by line:
///
/// - an article ends with its price (`LAIT 1L  0,95 A`: a VAT code and a
///   currency may follow), or stands alone with its price on the next line;
///   a supermarket prints its unit price and count before it (`<name>
///   1,79 2  3,58 A T`), which must give the price or the line is reported;
/// - a count or a weight (`2 x 1,25`, `0,432 kg x 3,90 €/kg  1,68`) goes
///   with the article on the same line, with a name alone on the line above
///   it, with the article above it whose price it gives, or else with the
///   article below it whose price it gives;
/// - a discount (`REMISE`, `Prix en baisse`…, or a negative amount) comes
///   off the article it names (`Rem <name>`), else off the article above
///   it — reported instead when a line was reported in between or when it
///   exceeds the article's price; a card discount (`REMISE CARTE`) comes
///   off the ticket, no article;
/// - the amount before an article's price is a unit price followed by a
///   count when the ticket's column header says so (`P.U.`, `Qté`), a
///   capacity, part of the name, when its header names one; without a
///   header, see `column` (#1103); a header naming the count before the
///   unit price (`Qté. P.pc/kg`) reads them in that order (#1124);
/// - an `L` spaced after an amount ending a line (`VIN 0,75 L`) is a litre
///   if the ticket's total then agrees with the articles, else a VAT code;
/// - an amount the OCR misread is read back only from the ticket itself:
///   a unit price and a total that disagree only on digits the OCR makes
///   of a 0, under a `P.U.`/`Qté` column header only (`6,89 1 9,89` reads
///   0,89); with or without a header, a total unreadable after a unit
///   price and a count, a discount larger than its article whose euro
///   digits made 0 fit it; what was read back stands only if the articles
///   then give the ticket's total, else its lines are reported;
/// - the sub-total, the VAT, the payment, the loyalty points, the phone and
///   the courtesy lines without an article's price (`MERCI FARINE DE BLE
///   0,96` is an article, #1127, and so is `MERCI FARINE DE BLE` above an
///   amount alone, #1151) and the loyalty stamp lines (`10E=1Vignette`)
///   no count follows are left out, and so is a department title between
///   stars (`*** ALIMENTAIRE ***`, #1124); the total ends the articles
///   (`TOTAL APRES PROMOTIONS` included);
/// - a loyalty stamp line above a count that gives the price of the
///   article above it, or above a count before any name of the header, is
///   reported, never an article nor the store (#1151);
/// - the store is the first name of the header that is no greeting
///   (`BIENVENUE`, `BONJOUR`…), no address (see `is_address`) and no
///   payment mention (`FACTURETTE PAIEMENT`); a known brand named in a
///   sentence (`dans votre supermarché Match de`, see `supermarket`)
///   replaces it unless it holds that name's words; without one, the
///   ticket's site (`www.intermarche-villeest.com`, after `https://` or
///   not) names it, else none (#1127, #1151);
/// - a name in capitals without a digit left without its price is read as
///   a department title, and so is a name without a digit alone above an
///   article priced on its line, in any case (#1125); either is reported
///   unless the ticket's total agrees with the articles; a name with a
///   digit among the articles may hold a misread price and is reported;
/// - `<name> <count> TVA <rate> % <unit price> € <total> €` reads the
///   count, the unit price and the total, the rate being neither (#1125);
///   words before `TVA` without a count (`Base HT TVA 20 % …`) make the
///   line reported (#1151);
/// - `Total hors avantages` is not the total: the lines between it and
///   the total are benefits, each coming off the article it names (#1125);
/// - a page printed in two columns (a card slip beside the ticket, see
///   `right_column`) is read without its right column when the ticket
///   read cut agrees with its total — or, neither reading agreeing, when
///   the cut one keeps the total and as many articles (#1125).
///
/// Never fails: an empty or meaningless text gives an empty receipt.
pub fn parse_receipt(text: &str) -> ParsedReceipt {
    let page: Vec<&str> = text.lines().collect();
    let whole = read_page(&page);
    let Some(edge) = right_column(&page) else {
        return whole;
    };
    let left: Vec<&str> = page.iter().map(|line| left_of(line, edge)).collect();
    let cut = read_page(&left);
    let agrees = |r: &ParsedReceipt| r.total_cents.is_some() && r.total_mismatch.is_none();
    // Neither agreeing, the cut reading must lose neither the total nor an
    // article: a page in one column whose prices stand past an address
    // block would lose them all.
    let keeps_all = (cut.total_cents.is_some() || whole.total_cents.is_none())
        && cut.items.len() >= whole.items.len();
    if agrees(&cut) || (!agrees(&whole) && keeps_all) {
        cut
    } else {
        whole
    }
}

/// The least indentation, in characters, of a right column: a ticket's
/// own text, centred on its narrow width, never starts that far right.
const RIGHT_COLUMN_FROM: usize = 40;

/// How many lines of text a right column holds at least, alone on their
/// line at its edge.
const RIGHT_COLUMN_LINES: usize = 3;

/// The column, in characters, where the right column of a page printed in
/// two columns begins (`pdftotext -layout` keeps them side by side, #1125):
/// the indentation, at least `RIGHT_COLUMN_FROM`, at which most lines of
/// text (two letters or more) stand alone, `RIGHT_COLUMN_LINES` at least;
/// the leftmost of equals. `None` for a page in one column.
fn right_column(page: &[&str]) -> Option<usize> {
    let mut lines_at = std::collections::BTreeMap::<usize, usize>::new();
    for line in page {
        let indent = line.chars().take_while(|c| *c == ' ').count();
        let text = line[indent..].chars().filter(|c| c.is_alphabetic()).count();
        if indent >= RIGHT_COLUMN_FROM && text >= 2 {
            *lines_at.entry(indent).or_default() += 1;
        }
    }
    lines_at
        .into_iter()
        .filter(|(_, lines)| *lines >= RIGHT_COLUMN_LINES)
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
        .map(|(edge, _)| edge)
}

/// `line` without the right column beginning at `edge`: cut before the
/// first word at or past `edge` that two spaces or more part from the text
/// before it. A word past `edge` that one space parts from the one before
/// continues the left text (the left column's widest lines cross the edge
/// of the right one, whose text then starts further right).
fn left_of(line: &str, edge: usize) -> &str {
    let mut spaces = 0;
    for (n, (at, c)) in line.char_indices().enumerate() {
        if c == ' ' {
            spaces += 1;
            continue;
        }
        if n >= edge && (spaces >= 2 || spaces == n) {
            return &line[..at];
        }
        spaces = 0;
    }
    line
}

/// Reads `page`, the lines of a ticket as printed.
fn read_page(page: &[&str]) -> ParsedReceipt {
    let lines: Vec<&str> = page
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    let reading = Reading {
        columns: lines
            .iter()
            .find_map(|line| column_header(line))
            .unwrap_or_default(),
        litre: false,
        latest_year: chrono::Utc::now().year() + 1,
    };
    let receipt = read_lines(&lines, reading);
    let ambiguous = lines
        .iter()
        .any(|line| ends_with_litre(&line.split_whitespace().collect::<Vec<_>>()));
    if ambiguous {
        let litre = read_lines(
            &lines,
            Reading {
                litre: true,
                ..reading
            },
        );
        if litre.total_cents.is_some() && litre.total_mismatch.is_none() {
            return litre;
        }
    }
    receipt
}

fn read_lines(lines: &[&str], reading: Reading) -> ParsedReceipt {
    let mut state = State {
        reading,
        ..State::default()
    };
    for (at, line) in lines.iter().enumerate() {
        if state.receipt.purchased_on.is_none() {
            state.receipt.purchased_on = find_date(line, reading.latest_year);
        }
        if state.after_total {
            continue;
        }
        state.read(line, classify(line, reading), lines.get(at + 1).copied());
    }
    let mut receipt = state.finish();
    receipt.store = store(receipt.store, lines);
    receipt
}

/// The store, from `header`, the name the header gave, and the ticket's
/// `lines` (#1127): a known brand named in a sentence (see `supermarket`)
/// unless `header` holds its name already, more precisely; else `header`;
/// else the name of the ticket's site (see `site`). The site comes last:
/// it may be the group's (`www.magasins-u.com`) rather than the store's.
fn store(header: Option<String>, lines: &[&str]) -> Option<String> {
    let named = lines.iter().find_map(|line| supermarket(line));
    match (header, named) {
        (Some(header), Some(named)) if !holds(&header, &named) => Some(named),
        (Some(header), _) => Some(header),
        (None, Some(named)) => Some(named),
        (None, None) => lines.iter().find_map(|line| site(line)),
    }
}

/// Whether `header` holds the words of `named`, whole and in order
/// (#1151): `MATCHING` holds the letters of `MATCH`, not the word.
fn holds(header: &str, named: &str) -> bool {
    let words = |s: &str| -> Vec<String> {
        s.split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(fold)
            .collect()
    };
    let (header, named) = (words(header), words(named));
    !named.is_empty()
        && header
            .windows(named.len())
            .any(|window| window == named.as_slice())
}

/// The words that name a supermarket, in capitals without accents.
const SUPERMARKETS: &[&str] = &["SUPERMARCHE", "SUPERMARCHES", "HYPERMARCHE", "HYPERMARCHES"];

/// The brands, French and Belgian, a supermarket sentence may name, in
/// capitals without accents, of one word or several (#1151): any other
/// word after `SUPERMARKETS` is part of a sentence (`VOTRE SUPERMARCHE
/// VOUS REMERCIE`, `SUPERMARCHE OUVERT LE DIMANCHE`), never the store.
const BRANDS: &[&[&str]] = &[
    &["MATCH"],
    &["SMATCH"],
    &["INTERMARCHE"],
    &["INTERMARCHE", "SUPER"],
    &["INTERMARCHE", "HYPER"],
    &["INTERMARCHE", "CONTACT"],
    &["INTERMARCHE", "EXPRESS"],
    &["CARREFOUR"],
    &["CARREFOUR", "MARKET"],
    &["CARREFOUR", "CITY"],
    &["CARREFOUR", "CONTACT"],
    &["CARREFOUR", "EXPRESS"],
    &["CASINO"],
    &["GEANT", "CASINO"],
    &["SUPER", "CASINO"],
    &["PETIT", "CASINO"],
    &["CASINO", "SHOP"],
    &["LECLERC"],
    &["E.LECLERC"],
    &["AUCHAN"],
    &["MY", "AUCHAN"],
    &["SUPER", "U"],
    &["HYPER", "U"],
    &["MARCHE", "U"],
    &["U", "EXPRESS"],
    &["LIDL"],
    &["ALDI"],
    &["MONOPRIX"],
    &["FRANPRIX"],
    &["LEADER", "PRICE"],
    &["CORA"],
    &["SPAR"],
    &["NETTO"],
    &["SIMPLY"],
    &["SIMPLY", "MARKET"],
    &["ATAC"],
    &["GEANT"],
    &["PROXI"],
    &["VIVAL"],
    &["GRAND", "FRAIS"],
    &["BIOCOOP"],
    &["LA", "VIE", "CLAIRE"],
    &["NATURALIA"],
    &["COLRUYT"],
    &["DELHAIZE"],
    &["AD", "DELHAIZE"],
    &["PROXY", "DELHAIZE"],
    &["SHOP'N", "GO"],
    &["OKAY"],
];

/// The punctuation that may close a word of a sentence.
const CLOSING: &[char] = &[',', '.', ';', ':', '!', '?'];

/// The name `line` gives a supermarket (`dans votre supermarché Match de`,
/// `SUPERMARCHE MATCH.`, `votre supermarché Carrefour Market`): the
/// longest of `BRANDS` that the words after `SUPERMARKETS` make, as
/// printed, without the punctuation that closes it (#1151) — only its last
/// word may carry any; else none (`HYPERMARCHE DES TILLEULS`: that name is
/// the header's). A sentence cut after the word (`de nos supermarchés,
/// vous`) names none.
fn supermarket(line: &str) -> Option<String> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let bare = |t: &str| t.trim_end_matches(CLOSING).to_string();
    (0..tokens.len()).find_map(|at| {
        if !SUPERMARKETS.contains(&fold(&bare(tokens[at])).as_str()) {
            return None;
        }
        let after = &tokens[at + 1..];
        let length = BRANDS
            .iter()
            .filter(|brand| {
                brand.len() <= after.len()
                    && brand.iter().zip(after).enumerate().all(|(n, (word, t))| {
                        (n + 1 == brand.len() || bare(t) == *t) && fold(&bare(t)) == *word
                    })
            })
            .map(|brand| brand.len())
            .max()?;
        let mut name = after[..length].join(" ");
        name.truncate(name.trim_end_matches(CLOSING).len());
        Some(name)
    })
}

/// The name of the site `line` gives (`www.intermarche-villeest.com`,
/// `https://www.intermarche-villeest.com` names `Intermarche`): the first
/// word of its domain, before a dash or a dot, its first letter in
/// capitals.
fn site(line: &str) -> Option<String> {
    line.split_whitespace().find_map(|token| {
        let token = ["https://", "http://"]
            .iter()
            .find_map(|scheme| {
                token
                    .get(..scheme.len())
                    .filter(|s| s.eq_ignore_ascii_case(scheme))
                    .map(|_| &token[scheme.len()..])
            })
            .unwrap_or(token);
        let domain = token
            .get(..4)?
            .eq_ignore_ascii_case("www.")
            .then(|| &token[4..])?;
        let name = domain.split(['.', '-', '/']).next()?;
        if name.chars().filter(|c| c.is_alphabetic()).count() < 2 {
            return None;
        }
        let mut chars = name.chars();
        let first = chars.next()?;
        Some(
            first
                .to_uppercase()
                .chain(chars.flat_map(char::to_lowercase))
                .collect(),
        )
    })
}

/// How the ticket is read: what its column header says, and what an `L`
/// after an amount is.
#[derive(Debug, Clone, Copy, Default)]
struct Reading {
    columns: Columns,
    /// Whether an `L` spaced after an amount ending a line is a litre
    /// rather than a VAT code.
    litre: bool,
    /// The latest year a date may have.
    latest_year: i32,
}

/// What the ticket's column header says the amount before an article's
/// price is (#1103).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Columns {
    /// No header: see `column`.
    #[default]
    Unknown,
    /// `P.U.`, `Qté`: a unit price and a count.
    UnitPriceCount,
    /// `Cont.`, `Contenance`, `Vol.`: a capacity, part of the name.
    Capacity,
    /// `Qté. P.pc/kg`: a count, then a unit price (#1124).
    CountUnitPrice,
}

/// The words of a column header, in capitals without accents; a word that
/// opens with `P.U` (`P.U.EUR`) counts too.
const HEADS: &[&str] = &[
    "ARTICLE",
    "DESIGNATION",
    "LIBELLE",
    "PRIX",
    "MONTANT",
    "EUR",
    "TOTAL",
    "PU",
    "QTE",
    "QTY",
    "QUANTITE",
    "CONT",
    "CONTENANCE",
    "VOL",
    "VOLUME",
];

/// The heads that name a capacity column.
const CAPACITY_HEADS: &[&str] = &["CONT", "CONTENANCE", "VOL", "VOLUME"];

/// The heads that name a unit price or a count column, beside `P.U…`.
const COUNT_HEADS: &[&str] = &["PU", "QTE", "QTY", "QUANTITE"];

/// The heads that name a count column.
const QUANTITY_HEADS: &[&str] = &["QTE", "QTY", "QUANTITE"];

/// `line` as a column header (`Article P.U.EUR Qté EUR`, `Désignation
/// Cont. Prix`, `Description Qté. P.pc/kg Montant`): no amount, at least
/// two heads, one of them naming a capacity — or else a unit price or a
/// count, a count head before a unit price head (`P.U…`, `P.pc…`) putting
/// the count first (#1124).
fn column_header(line: &str) -> Option<Columns> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.iter().any(|t| money(t).is_some()) {
        return None;
    }
    let words: Vec<String> = tokens.iter().map(|t| fold(t)).collect();
    let is_pu = |w: &str| w.starts_with("P.U") || w.starts_with("P.PC");
    let heads = words
        .iter()
        .filter(|w| HEADS.contains(&w.as_str()) || is_pu(w))
        .count();
    if heads < 2 {
        return None;
    }
    let count_at = words
        .iter()
        .position(|w| QUANTITY_HEADS.contains(&w.as_str()));
    let unit_price_at = words.iter().position(|w| w == "PU" || is_pu(w));
    if words.iter().any(|w| CAPACITY_HEADS.contains(&w.as_str())) {
        Some(Columns::Capacity)
    } else if matches!((count_at, unit_price_at), (Some(c), Some(u)) if c < u) {
        Some(Columns::CountUnitPrice)
    } else if words
        .iter()
        .any(|w| COUNT_HEADS.contains(&w.as_str()) || is_pu(w))
    {
        Some(Columns::UnitPriceCount)
    } else {
        None
    }
}

/// Whether `tokens` end with an amount and an `L` spaced after it (`VIN
/// 0,75 L`): a litre or a VAT code, which the ticket's total tells.
fn ends_with_litre(tokens: &[&str]) -> bool {
    matches!(tokens, [.., amount, l] if (*l == "L" || *l == "l") && price_token(amount).is_some())
}

/// The words a greeting banner opens with: never the store (#1103).
/// `MERCI` opens a courtesy line, left out already (see `COURTESY`).
const BANNERS: &[&str] = &["BIENVENUE", "BONJOUR", "BONSOIR", "DUPLICATA"];

fn is_banner(line: &str) -> bool {
    line.split_whitespace()
        .next()
        .is_some_and(|word| BANNERS.contains(&fold(word).as_str()))
}

/// The words that open an address, in capitals without accents, after a
/// street number or not (#1127). `CENTRE` only with `COMMERCIAL`: it opens
/// store names too; and so do `AMBIGUOUS_ADDRESSES`.
const ADDRESSES: &[&[&str]] = &[
    &["RUE"],
    &["AVENUE"],
    &["AV"],
    &["BD"],
    &["BOULEVARD"],
    &["CHEMIN"],
    &["ROUTE"],
    &["RTE"],
    &["ALLEE"],
    &["IMPASSE"],
    &["QUAI"],
    &["ZA"],
    &["ZI"],
    &["ZAC"],
    &["LIEU-DIT"],
    &["LOTISSEMENT"],
    &["CENTRE", "COMMERCIAL"],
];

/// The words that open an address or a name (`PLACE DE LA GARE`, `PLACE
/// VERTE`, #1151): an address after a street number, or followed by one of
/// `ADDRESS_COMPLEMENTS`.
const AMBIGUOUS_ADDRESSES: &[&str] = &["PARC", "PLACE", "ZONE"];

/// The words that make one of `AMBIGUOUS_ADDRESSES` an address (`Parc
/// d'Activite`, `ZONE ACTIVITES`, `ZONE COMMERCIALE`, `PLACE DU MARCHE`), `D'` cut at its
/// apostrophe.
const ADDRESS_COMPLEMENTS: &[&str] = &[
    "D",
    "DE",
    "DU",
    "DES",
    "ACTIVITE",
    "ACTIVITES",
    "COMMERCIAL",
    "COMMERCIALE",
    "INDUSTRIEL",
    "INDUSTRIELLE",
    "ARTISANAL",
    "ARTISANALE",
];

/// What may follow a street number, glued (`12BIS`) or spaced (`12 BIS`).
const NUMBER_SUFFIXES: &[&str] = &["BIS", "TER", "QUATER"];

/// Whether `line`, a name of the header, is an address (#1127, #1151): it
/// opens with one of `ADDRESSES`, after a street number (`12`, `12 BIS`,
/// `12bis`) or not (`12 RUE DES LILAS`), with one of `AMBIGUOUS_ADDRESSES`
/// after a street number or before one of `ADDRESS_COMPLEMENTS` (`Parc
/// d'Activite Centre`), or with a postal code, its town after it (`00000
/// VILLE-EST`, `FR00000 VILLEBOURG`, `fr00000 Villebourg`). A name followed
/// by a postal code (`SUPER U 35000 RENNES`) stays a name.
fn is_address(line: &str) -> bool {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let postal = |t: &&str| {
        let code = match t.get(..2) {
            Some(fr) if fr.eq_ignore_ascii_case("FR") => &t[2..],
            _ => t,
        };
        code.len() == 5 && code.bytes().all(|b| b.is_ascii_digit())
    };
    if tokens.first().is_some_and(postal) {
        return true;
    }
    let suffix = |t: &str| NUMBER_SUFFIXES.contains(&fold(t).as_str());
    let street_number = |t: &str| {
        let t = t.trim_end_matches(',');
        let digits = t.bytes().take_while(u8::is_ascii_digit).count();
        digits > 0 && (digits == t.len() || suffix(&t[digits..]))
    };
    let skip = match tokens.as_slice() {
        [number, then, ..] if street_number(number) && suffix(then.trim_end_matches(',')) => 2,
        [number, ..] if street_number(number) => 1,
        _ => 0,
    };
    let words: Vec<String> = tokens.iter().skip(skip).take(2).map(|t| fold(t)).collect();
    // `Parc d'Activite`: the word ends at its apostrophe.
    let word = |at: usize| {
        words
            .get(at)
            .map(|w| w.split(['\'', '’']).next().unwrap_or(w))
    };
    let opens_ambiguous = word(0).is_some_and(|w| AMBIGUOUS_ADDRESSES.contains(&w));
    if opens_ambiguous && (skip > 0 || word(1).is_some_and(|w| ADDRESS_COMPLEMENTS.contains(&w))) {
        return true;
    }
    ADDRESSES.iter().any(|phrase| {
        phrase
            .iter()
            .enumerate()
            .all(|(at, p)| word(at) == Some(*p))
    })
}

/// The words of a payment mention, never the store (`FACTURETTE
/// PAIEMENT`, the card slip's title, #1127).
const PAYMENTS: &[&str] = &["FACTURETTE", "PAIEMENT"];

fn is_payment(line: &str) -> bool {
    line.split_whitespace()
        .any(|word| PAYMENTS.contains(&fold(word).as_str()))
}

#[derive(Default)]
struct State<'a> {
    reading: Reading,
    receipt: ParsedReceipt,
    /// Whether the last article already took a count or a weight.
    last_detailed: bool,
    /// A name alone on its line, waiting for its price.
    pending_label: Option<&'a str>,
    /// A count or a weight that went with no article yet, and its line.
    pending_detail: Option<(Detail, &'a str)>,
    after_total: bool,
    /// How many lines were reported when the last article was read.
    reported_at_last_item: usize,
    /// What was read back of misread amounts, in ticket order: kept only
    /// if the articles then give the ticket's total.
    recovered: Vec<Recovery<'a>>,
    /// The names read as department titles: reported unless the ticket's
    /// total agrees with the articles.
    departments: Vec<&'a str>,
    /// Whether `Total hors avantages` was read: the lines priced below it
    /// are benefits, not articles (#1125).
    benefits: bool,
}

/// A misread amount read back, and its line.
enum Recovery<'a> {
    /// The article at this index.
    Article(usize, &'a str),
    /// A discount of this amount taken off the article at this index,
    /// recovered itself or taken off a recovered article.
    Discount(usize, i64, &'a str),
}

impl<'a> State<'a> {
    /// Whether the articles have begun: before, a name alone on its line is
    /// part of the header and is dropped silently.
    fn in_articles(&self) -> bool {
        !self.receipt.items.is_empty()
    }

    fn report(&mut self, line: &str) {
        self.receipt.unreadable.push(shown(line));
    }

    /// A name left without its price: reported among the articles; before
    /// them, part of the header and dropped — unless it reads as a
    /// department title, which only the ticket's total tells from an
    /// article that lost its price (#1103).
    fn flush_label(&mut self) {
        if let Some(label) = self.pending_label.take() {
            if self.in_articles() {
                self.report(label);
            } else if is_department(label) {
                self.departments.push(label);
            }
        }
    }

    /// A name without a digit left above an article priced on its line:
    /// the department heading it (#1125) — or an article that lost its
    /// price, which only the ticket's total tells. A name with a digit may
    /// hold a misread price (`SALADE 1,1O`): among the articles, it is
    /// reported (see `flush_label`), and so it is before them, where a name
    /// in mixed case is part of the header and dropped.
    fn flush_heading(&mut self) {
        match self.pending_label {
            Some(label) if self.in_articles() && !label.contains(|c: char| c.is_ascii_digit()) => {
                self.pending_label = None;
                self.departments.push(label);
            }
            _ => self.flush_label(),
        }
    }

    fn flush_detail(&mut self) {
        if let Some((_, line)) = self.pending_detail.take() {
            self.report(line);
        }
    }

    fn push(&mut self, item: ReceiptItem, detailed: bool) {
        self.receipt.items.push(item);
        self.last_detailed = detailed;
        self.reported_at_last_item = self.receipt.unreadable.len();
    }

    /// Takes a discount off the article it names, or else, when `above`,
    /// off the article above it — unless a line was reported since that
    /// article, whose discount it may be. A discount larger than its
    /// article's price is misread — unless its euro digits the OCR makes of
    /// a 0, made 0, fit (see `zeroed`), which the ticket's total must then
    /// confirm.
    fn discount(&mut self, line: &'a str, amount: i64, name: Option<&str>, above: bool) {
        self.flush_label();
        self.flush_detail();
        let items = &self.receipt.items;
        let named = name.and_then(|name| items.iter().rposition(|item| names(&item.label, name)));
        let above = (above && self.receipt.unreadable.len() == self.reported_at_last_item)
            .then(|| items.len().checked_sub(1))
            .flatten();
        let Some(at) = named.or(above) else {
            return self.report(line);
        };
        let price = items[at].price_cents;
        let fits = |amount: i64| amount.unsigned_abs() <= price.unsigned_abs();
        let recovered_article = self
            .recovered
            .iter()
            .any(|r| matches!(r, Recovery::Article(article, _) if *article == at));
        let amount = if fits(amount) {
            if recovered_article {
                self.recovered.push(Recovery::Discount(at, amount, line));
            }
            amount
        } else {
            let abs = amount.unsigned_abs();
            let printed = format!("{},{:02}", abs / 100, abs % 100);
            match zeroed(&printed)
                .map(|cents| -cents)
                .filter(|a| *a != 0 && fits(*a))
            {
                Some(amount) => {
                    self.recovered.push(Recovery::Discount(at, amount, line));
                    amount
                }
                None => return self.report(line),
            }
        };
        let item = &mut self.receipt.items[at];
        item.price_cents = item.price_cents.saturating_add(amount);
    }

    /// An article without a count of its own takes the pending one when
    /// that one gives its price; a pending count that does not is reported.
    fn push_article(&mut self, mut item: ReceiptItem, detailed: bool) {
        let mut detailed = detailed;
        if let Some((detail, line)) = self.pending_detail.take() {
            if !detailed && detail.gives(item.price_cents) {
                item.quantity = detail.quantity;
                item.unit = detail.unit;
                detailed = true;
            } else {
                self.report(line);
            }
        }
        self.push(item, detailed);
    }

    fn read(&mut self, line: &'a str, kind: Kind, next: Option<&str>) {
        match kind {
            Kind::Skip | Kind::Total(None) => {}
            // A stamp line above a count names the article it counts —
            // unless the count is the article's above it, or no name of the
            // header was read yet: never the store, it is reported then
            // (#1151).
            Kind::Stamps => {
                let Some(Kind::Detail(detail)) = next.map(|next| classify(next, self.reading))
                else {
                    return;
                };
                let heading = self.receipt.store.is_none() && !self.in_articles();
                let counts_above = self.pending_label.is_none()
                    && !self.last_detailed
                    && self
                        .receipt
                        .items
                        .last()
                        .is_some_and(|last| detail.gives(last.price_cents));
                if heading || counts_above {
                    self.report(line);
                } else {
                    self.read(line, Kind::Label, next);
                }
            }
            // A courtesy word and a name above an amount alone: the name of
            // that article (`MERCI FARINE DE BLE` above `0,96`, #1151).
            Kind::Courtesy => {
                let priced = next
                    .is_some_and(|next| matches!(classify(next, self.reading), Kind::PriceOnly(_)));
                if priced {
                    self.hold(line);
                }
            }
            // A discount whose amount the OCR misread: its article's price
            // is no longer sure.
            Kind::Discount(None, _) => {
                if self.in_articles() {
                    self.report(line);
                }
            }
            Kind::Total(Some(total)) => {
                self.flush_label();
                self.flush_detail();
                self.receipt.total_cents = Some(total);
                self.after_total = true;
            }
            Kind::Discount(Some(amount), name) => {
                self.discount(line, amount, name.as_deref(), true);
            }
            Kind::Benefits => {
                self.flush_label();
                self.flush_detail();
                self.benefits = true;
            }
            // Below `Total hors avantages`, a name and an amount are a
            // benefit: it comes off the article it names, or is reported.
            Kind::Article(item, _) if self.benefits => {
                self.discount(line, -item.price_cents.abs(), Some(&item.label), false);
            }
            Kind::TicketDiscount(amount) => {
                self.flush_label();
                self.flush_detail();
                self.receipt.ticket_discount_cents =
                    self.receipt.ticket_discount_cents.saturating_add(amount);
            }
            Kind::Detail(detail) => self.read_detail(line, detail, next),
            Kind::Article(item, detailed) => {
                self.flush_heading();
                self.push_article(item, detailed);
            }
            Kind::Recovered(item) => {
                self.flush_heading();
                self.push_article(item, true);
                let at = self.receipt.items.len() - 1;
                self.recovered.push(Recovery::Article(at, line));
            }
            Kind::PriceOnly(price) => match self.pending_label.take() {
                Some(label) => self.push_article(
                    ReceiptItem {
                        label: collapse(label),
                        quantity: 1.0,
                        unit: None,
                        price_cents: price,
                    },
                    false,
                ),
                None => self.report(line),
            },
            Kind::Label => {
                if self.receipt.store.is_none() && !self.in_articles() {
                    if !is_banner(line) && !is_address(line) && !is_payment(line) {
                        self.receipt.store = Some(collapse(line));
                    }
                    return;
                }
                self.hold(line);
            }
            Kind::Unreadable => {
                self.flush_label();
                self.report(line);
            }
            Kind::Other => {
                if self.in_articles() {
                    self.report(line);
                }
            }
        }
    }

    /// Holds `line`, a name alone on its line, until its price.
    fn hold(&mut self, line: &'a str) {
        // A name in capitals without a digit followed by another name
        // alone is the department heading the articles (#1088) — or an
        // article that lost its price, which only the ticket's total rules
        // out (#1103).
        if let Some(department) = self.pending_label.filter(|l| is_department(l)) {
            // Before the first article too: only the total tells a heading
            // from an article that lost its price.
            self.pending_label = None;
            self.departments.push(department);
        }
        self.flush_label();
        self.flush_detail();
        self.pending_label = Some(line);
    }

    fn read_detail(&mut self, line: &'a str, detail: Detail, next: Option<&str>) {
        if let Some(label) = self.pending_label {
            // A count without its own amount, above an article it prices,
            // is that article's — the name above it then stays unpriced.
            let counts_next = detail.line_price.is_none()
                && next.is_some_and(|next| match classify(next, self.reading) {
                    Kind::Article(item, false) => detail.gives(item.price_cents),
                    _ => false,
                });
            if !counts_next {
                self.pending_label = None;
                self.flush_detail();
                let price_cents = detail.price();
                self.push(
                    ReceiptItem {
                        label: collapse(label),
                        quantity: detail.quantity,
                        unit: detail.unit,
                        price_cents,
                    },
                    true,
                );
                return;
            }
            self.flush_label();
        }
        self.flush_detail();
        let last_detailed = self.last_detailed;
        if let Some(last) = self.receipt.items.last_mut() {
            if !last_detailed && detail.gives(last.price_cents) {
                last.quantity = detail.quantity;
                last.unit = detail.unit;
                self.last_detailed = true;
                return;
            }
        }
        self.pending_detail = Some((detail, line));
    }

    fn finish(mut self) -> ParsedReceipt {
        self.flush_label();
        self.flush_detail();
        let sum = |items: &[ReceiptItem]| {
            items
                .iter()
                .fold(0i64, |sum, item| sum.saturating_add(item.price_cents))
        };
        // What was read back of misread amounts stands only if the ticket's
        // total confirms it; else its lines are reported, in ticket order
        // among themselves, after the lines reported while reading.
        let ticket_discount = self.receipt.ticket_discount_cents;
        let confirmed = self.receipt.total_cents
            == Some(sum(&self.receipt.items).saturating_add(ticket_discount));
        if !confirmed && !self.recovered.is_empty() {
            let dropped: Vec<usize> = self
                .recovered
                .iter()
                .filter_map(|r| match r {
                    Recovery::Article(at, _) => Some(*at),
                    Recovery::Discount(..) => None,
                })
                .collect();
            for recovery in std::mem::take(&mut self.recovered) {
                match recovery {
                    Recovery::Article(_, line) => self.report(line),
                    Recovery::Discount(at, amount, line) => {
                        if !dropped.contains(&at) {
                            let item = &mut self.receipt.items[at];
                            item.price_cents = item.price_cents.saturating_sub(amount);
                        }
                        self.report(line);
                    }
                }
            }
            let mut at = 0;
            self.receipt.items.retain(|_| {
                at += 1;
                !dropped.contains(&(at - 1))
            });
        }
        let mut receipt = self.receipt;
        let sum = sum(&receipt.items).saturating_add(ticket_discount);
        receipt.total_mismatch = receipt
            .total_cents
            .map(|total| total.saturating_sub(sum))
            .filter(|gap| *gap != 0);
        // A department title stands only if the total says nothing is
        // missing; else it may be an article that lost its price.
        if receipt.total_cents.is_none() || receipt.total_mismatch.is_some() {
            receipt
                .unreadable
                .extend(self.departments.into_iter().map(shown));
        }
        receipt
    }
}

/// A count or a weight: `2 x 1,25`, `0,432 kg x 3,90 €/kg  1,68`.
#[derive(Debug, Clone, PartialEq)]
struct Detail {
    quantity: f64,
    unit: Option<String>,
    /// The amount printed at the end of the line, if any.
    line_price: Option<i64>,
    /// The quantity times the unit price, rounded to the cent.
    computed: i64,
}

impl Detail {
    fn price(&self) -> i64 {
        self.line_price.unwrap_or(self.computed)
    }

    /// Whether this count gives `price`: the amount printed with it, or
    /// else its product within a cent of rounding.
    fn gives(&self, price: i64) -> bool {
        match self.line_price {
            Some(line_price) => line_price == price,
            None => self.computed.abs_diff(price) <= 1,
        }
    }
}

/// What one line of the ticket is.
enum Kind {
    /// Not part of the articles: sub-total, VAT, payment, loyalty, phone,
    /// courtesy, a date.
    Skip,
    Total(Option<i64>),
    /// `Total hors avantages`: the total before the benefits printed below
    /// it, not the total (#1125).
    Benefits,
    /// A discount, its amount negative, and the article it names
    /// (`Rem <name> -0,36`).
    Discount(Option<i64>, Option<String>),
    /// A discount off the whole ticket (`REMISE CARTE`), its amount
    /// negative.
    TicketDiscount(i64),
    Detail(Detail),
    /// An article, and whether it carries its count or weight.
    Article(ReceiptItem, bool),
    /// An article whose misread amounts were read back (see `Column::
    /// Recovered`, `unreadable_total`), with its count.
    Recovered(ReceiptItem),
    /// An amount alone, or after the article's reference (`H
    /// 3276007340983  32.90`, see `is_reference`): the price of the name
    /// above it.
    PriceOnly(i64),
    /// A name alone, without a price.
    Label,
    /// A line about loyalty stamps without a price (`10E=1Vignette`,
    /// #1127): left out, unless a count or a weight follows it, which
    /// makes it the name of an article (`VIGNETTE AUTOROUTE` above `1 x
    /// 40,00  40,00`) — or reported, when that count is the article's
    /// above it or no name of the header was read yet (#1151).
    Stamps,
    /// `MERCI` and words, without a price (#1151): left out, unless an
    /// amount alone follows it, whose article it names (`MERCI FARINE DE
    /// BLE` above `0,96`).
    Courtesy,
    /// An amount after something that cannot be a name.
    Unreadable,
    /// No name, no amount.
    Other,
}

/// The phrases that open a total line, in capitals without accents.
const TOTALS: &[&[&str]] = &[
    &["TOTAL"],
    &["TOT"],
    &["NET", "A", "PAYER"],
    &["A", "PAYER"],
    &["MONTANT", "A", "PAYER"],
    &["MONTANT", "DU"],
    &["MONTANT", "TTC"],
];

/// Words that make a total line some other total.
const NOT_THE_TOTAL: &[&str] = &[
    "HT",
    "TVA",
    "REMISE",
    "REMISES",
    "ECONOMIE",
    "ECONOMIES",
    "POINTS",
    "ARTICLE",
    "ARTICLES",
    // `Total éligible TR`: the part payable by meal voucher.
    "ELIGIBLE",
    "PROMOTION",
    "PROMOTIONS",
];

/// The phrases that open a discount line, whatever the sign of its amount.
/// A word that may also open a name (`PROMO LESSIVE`, `RED BULL`, a
/// `COUPON` or an `AVANTAGE` range) makes a discount only with a negative
/// amount, like any other line; `RED` counts written `RED.` (see
/// `classify`). The words between the phrase and the amount may name the
/// article the discount comes off (`Rem <name>`); the phrase alone on its
/// line, without any digit, heads the amount on the line below it.
const DISCOUNTS: &[&[&str]] = &[
    &["REMISE"],
    &["REMISES"],
    &["REM"],
    &["PRIX", "EN", "BAISSE"],
    &["REDUCTION"],
    &["RABAIS"],
    &["BON", "DE", "REDUCTION"],
    &["BON", "REDUCTION"],
];

/// The phrases that open a line the articles leave out. A word that may
/// open a name (`CARTE D'OR`, `BON MAMAN`) only counts with the word after.
const SKIPPED: &[&[&str]] = &[
    &["SOUS-TOTAL"],
    &["SOUS", "TOTAL"],
    &["S/TOTAL"],
    &["STOTAL"],
    &["S/T"],
    &["HT"],
    &["TTC"],
    &["TAUX"],
    &["BASE"],
    &["CB"],
    &["CARTE", "BANCAIRE"],
    &["CARTE", "BLEUE"],
    &["CARTE", "CREDIT"],
    &["CARTE", "DE", "CREDIT"],
    &["CARTE", "FIDELITE"],
    &["VISA"],
    &["MASTERCARD"],
    &["SANS", "CONTACT"],
    &["PAIEMENT"],
    &["ESPECES"],
    &["CHEQUE"],
    &["RENDU"],
    &["MONNAIE"],
    &["FIDELITE"],
    &["POINTS"],
    &["VOS", "POINTS"],
    &["CAGNOTTE"],
    &["SOLDE"],
    &["NB"],
    &["NOMBRE"],
    &["ARTICLES"],
    &["ECONOMIE"],
    &["ECONOMIES"],
    &["TEL"],
    &["SIRET"],
    &["TICKET"],
    &["CAISSE"],
    // The serial number a sports store prints under an article (#1088).
    &["NUMERO", "DE", "SERIE"],
    &["N°", "DE", "SERIE"],
    &["N°", "SERIE"],
    &["VOTRE"],
];

/// The phrases that open a courtesy line: left out unless the line ends
/// with an article's price, `MERCI` opening a brand's name too (`MERCI
/// FARINE DE BLE 0,96`, #1127) — or, followed by words, unless an amount
/// alone follows it (see `Kind::Courtesy`, #1151).
const COURTESY: &[&[&str]] = &[&["MERCI"], &["A", "BIENTOT"], &["BONNE", "JOURNEE"]];

/// Whether `tokens` mention loyalty stamps (`10E=1Vignette`, `Total Vign.
/// GALIMARD`, #1127): a word that holds `VIGNETTE`, or `VIGN.`.
fn mentions_stamps(tokens: &[&str]) -> bool {
    tokens.iter().any(|t| {
        let word = fold(t);
        word.contains("VIGNETTE") || word == "VIGN"
    })
}

fn classify(line: &str, reading: Reading) -> Kind {
    // A date is left out whatever its year, only one in range being the
    // purchase's; so is the column header.
    if has_date(line) || column_header(line).is_some() {
        return Kind::Skip;
    }
    // Between stars, a department title is left out; a line with an
    // amount reads without its stars, a department's sub-total being left
    // out as any (#1124).
    if let Some(inner) = starred(line) {
        let tokens: Vec<&str> = inner.split_whitespace().collect();
        return match trailing_price(&tokens) {
            Some(_) => classify(&inner, reading),
            None => Kind::Skip,
        };
    }
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let words: Vec<String> = tokens.iter().take(3).map(|w| fold(w)).collect();
    // How many words the longest of `phrases` that opens the line takes.
    let opening = |phrases: &[&[&str]]| {
        phrases
            .iter()
            .filter(|phrase| {
                phrase.len() <= words.len() && phrase.iter().zip(&words).all(|(p, w)| p == w)
            })
            .map(|phrase| phrase.len())
            .max()
    };
    let opens = |phrases: &[&[&str]]| opening(phrases).is_some();
    if opens(TOTALS) {
        if matches!(words.as_slice(), [_, hors, benefits]
            if hors == "HORS" && benefits.starts_with("AVANTAGE"))
        {
            return Kind::Benefits;
        }
        // `TOTAL APRES PROMOTIONS` is the total, the promotions taken off.
        let after = tokens.iter().take(4).any(|t| fold(t) == "APRES");
        let other = tokens
            .iter()
            .take(4)
            .any(|t| NOT_THE_TOTAL.contains(&fold(t).as_str()));
        if other && !after {
            return Kind::Skip;
        }
        return Kind::Total(trailing_price(&tokens).map(|(price, _)| price));
    }
    let abbreviated = tokens
        .first()
        .is_some_and(|t| t.eq_ignore_ascii_case("red."));
    // A card discount names no article, `CARTE D'OR` included: it comes
    // off the ticket (#1103).
    let card = matches!(words.as_slice(), [first, second, ..]
        if (first == "REMISE" || first == "REMISES") && second == "CARTE");
    if let Some(phrase) = opening(DISCOUNTS).or(abbreviated.then_some(1)) {
        return match trailing_price(&tokens) {
            Some((price, _)) if card => Kind::TicketDiscount(-price.abs()),
            Some((price, at)) => {
                let name = tokens.get(phrase..at).unwrap_or_default();
                let name = (letters(name) >= 2).then(|| name.join(" "));
                Kind::Discount(Some(-price.abs()), name)
            }
            None if !line.contains(|c: char| c.is_ascii_digit()) => Kind::Skip,
            None => Kind::Discount(None, None),
        };
    }
    if let Some(kind) = vat_rate_line(&tokens) {
        return kind;
    }
    let tva = tokens.iter().any(|t| {
        t.trim_matches(|c: char| !c.is_alphanumeric())
            .eq_ignore_ascii_case("tva")
    });
    // A row of the VAT table: a code, a rate, amounts — no name. A `%` in
    // a name (`YAOURT 0% MG`) leaves the line to be read.
    let rate_row = line.contains('%') && letters(&tokens) < 2;
    if opens(SKIPPED) || tva || rate_row {
        return Kind::Skip;
    }
    // A courtesy or loyalty stamp line carries no article's price; one that
    // does is an article.
    if trailing_price(&tokens).is_none() {
        if opens(COURTESY) {
            let named = words.first().is_some_and(|w| w == "MERCI") && letters(&tokens[1..]) >= 2;
            return if named { Kind::Courtesy } else { Kind::Skip };
        }
        if mentions_stamps(&tokens) {
            return Kind::Stamps;
        }
    }

    if let Some(detail) = parse_detail(&tokens) {
        return Kind::Detail(detail);
    }
    for at in tokens.len().saturating_sub(MAX_DETAIL_TOKENS).max(1)..tokens.len() {
        if !tokens[at].starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        if let Some(detail) = parse_detail(&tokens[at..]) {
            let label = &tokens[..at];
            if letters(label) < 2 {
                return Kind::Unreadable;
            }
            let price_cents = detail.price();
            return Kind::Article(
                ReceiptItem {
                    label: label.join(" "),
                    quantity: detail.quantity,
                    unit: detail.unit,
                    price_cents,
                },
                true,
            );
        }
    }
    // Read as a litre, the line is a name whose price is below it.
    if reading.litre && ends_with_litre(&tokens) {
        return if letters(&tokens) >= 2 {
            Kind::Label
        } else {
            Kind::Other
        };
    }
    match trailing_price(&tokens) {
        Some((price, _)) if price < 0 => Kind::Discount(Some(price), None),
        Some((price, 0)) => Kind::PriceOnly(price),
        Some((price, end)) if is_reference(&tokens[..end]) => Kind::PriceOnly(price),
        Some((price, end)) => {
            let columns = reading.columns;
            let (quantity, label, recovered) =
                match column(&tokens[..end], tokens[end], price, columns) {
                    Column::None => {
                        let (quantity, label) = counted(&tokens[..end]);
                        (quantity, label, None)
                    }
                    Column::Count(quantity, name) => (quantity, &tokens[..name], None),
                    Column::Recovered(read, name) => (1.0, &tokens[..name], Some(read)),
                    Column::Mismatch => return Kind::Unreadable,
                };
            if letters(label) < 2 {
                return Kind::Unreadable;
            }
            let item = ReceiptItem {
                label: label.join(" "),
                quantity,
                unit: None,
                price_cents: recovered.unwrap_or(price),
            };
            match recovered {
                Some(_) => Kind::Recovered(item),
                None => Kind::Article(item, quantity != 1.0),
            }
        }
        // The reference printed under an article that has its price.
        None if is_reference(&tokens) => Kind::Skip,
        None => match unreadable_total(&tokens, reading.columns) {
            Some(item) => Kind::Recovered(item),
            None if letters(&tokens) >= 2 => Kind::Label,
            None if line.chars().any(char::is_alphanumeric) => Kind::Other,
            None => Kind::Skip,
        },
    }
}

/// `tokens` as an article printed with its VAT rate (#1125): `<name>
/// <count> TVA <rate> % <unit price> € <total> €`, the `%` spaced or glued,
/// the currencies optional. The count stands when it is a whole number that
/// gives the total from the unit price; else the line is reported. `None`
/// for any other line — a row of the VAT table has no name.
fn vat_rate_line(tokens: &[&str]) -> Option<Kind> {
    let at = tokens.iter().position(|t| fold(t) == "TVA")?;
    let prices = match &tokens[at + 1..] {
        [r, percent, rest @ ..]
            if *percent == "%" && number(r).is_some_and(|(_, u)| u.is_empty()) =>
        {
            rest
        }
        [r, rest @ ..] if number(r).is_some_and(|(_, u)| u == "%") => rest,
        _ => return None,
    };
    let (total, end) = trailing_price(prices)?;
    let unit_price = match &prices[..end] {
        [unit_price] => price_token(unit_price)?,
        [unit_price, currency] if is_currency(currency) => price_token(unit_price)?,
        _ => return None,
    };
    let [name @ .., count] = &tokens[..at] else {
        return None;
    };
    if letters(name) < 2 {
        return None;
    }
    let count = Some(*count)
        .filter(|c| (1..=3).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|c| c.parse::<i64>().ok())
        .filter(|&n| n > 0 && unit_price.checked_mul(n) == Some(total));
    Some(match count {
        Some(n) => Kind::Article(
            ReceiptItem {
                label: name.join(" "),
                quantity: n as f64,
                unit: None,
                price_cents: total,
            },
            n != 1,
        ),
        None => Kind::Unreadable,
    })
}

/// `line` opened by stars and with stars further on (`*** ALIMENTAIRE
/// ***`, `*** S/Total ALIMENTAIRE ***  14,30`): what it holds without its
/// stars, its spaces collapsed. Without a letter, it is not: a run of
/// stars alone, a card number masked by stars (`**** **** **** 1234`).
fn starred(line: &str) -> Option<String> {
    let rest = line.trim_start_matches('*');
    if line.len() - rest.len() < 2 {
        return None;
    }
    let close = rest.find("**")?;
    let after = rest[close..].trim_start_matches('*');
    let inner = collapse(&format!("{} {after}", &rest[..close]));
    inner.chars().any(char::is_alphabetic).then_some(inner)
}

/// A column line whose price the OCR could not read (`<name> 1,18 2 VIB
/// A T`): the article at its unit price times its count, kept only if the
/// ticket's total agrees.
fn unreadable_total(tokens: &[&str], columns: Columns) -> Option<ReceiptItem> {
    // Under a capacity column, no count; under a count column first, the
    // order is not this one.
    if matches!(columns, Columns::Capacity | Columns::CountUnitPrice) {
        return None;
    }
    let mut end = tokens.len();
    for _ in 0..2 {
        if end > 0 && is_vat_code(tokens[end - 1]) {
            end -= 1;
        }
    }
    let [name @ .., unit_price, count, misread] = &tokens[..end] else {
        return None;
    };
    let garbled = (1..=6).contains(&misread.chars().count())
        && misread
            .chars()
            .any(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
        && money(misread).is_none()
        // A unit ends a name with its size and count (`0,33 6 CL`).
        && !is_metric(misread)
        && !["LT", "GR"].iter().any(|u| misread.eq_ignore_ascii_case(u));
    let unit_price = price_token(unit_price).filter(|p| *p > 0)?;
    let count: i64 = count.parse().ok().filter(|n| (1..=99).contains(n))?;
    if !garbled || letters(name) < 2 {
        return None;
    }
    Some(ReceiptItem {
        label: name.join(" "),
        quantity: count as f64,
        unit: None,
        price_cents: unit_price.checked_mul(count)?,
    })
}

/// How many digits a reference holds: a store's code (`5848361`) up to an
/// EAN-13 and a little more. Fewer may be an amount whose comma the OCR
/// lost, which must be reported.
const REFERENCE_DIGITS: std::ops::RangeInclusive<usize> = 6..=14;

/// `tokens`, all of them, as the reference a store prints with an article
/// (#1088): its code or its EAN, alone or after the one-letter VAT code
/// (`5848361`, `H 3276007340983`).
fn is_reference(tokens: &[&str]) -> bool {
    let code = match tokens {
        [code] => code,
        [vat, code] if vat.len() == 1 && vat.bytes().all(|b| b.is_ascii_uppercase()) => code,
        _ => return false,
    };
    REFERENCE_DIGITS.contains(&code.len()) && code.bytes().all(|b| b.is_ascii_digit())
}

/// Whether `line`, a name alone on its line, reads as a department title
/// (`SOL ET CARRELAGE MURAL`): capitals, and no digit.
fn is_department(line: &str) -> bool {
    !line.chars().any(|c| c.is_ascii_digit() || c.is_lowercase())
}

/// A count or a weight takes at most this many words: `0,432 kg x 3,90
/// EUR / kg 1,68 € A`.
const MAX_DETAIL_TOKENS: usize = 10;

/// `tokens`, all of them, as a count or a weight (see `Detail`).
fn parse_detail(tokens: &[&str]) -> Option<Detail> {
    if tokens.is_empty() || tokens.len() > MAX_DETAIL_TOKENS {
        return None;
    }
    let t = split_times(tokens);
    let (count, rest) = number(t[0])?;
    let mut k = 1;
    let (quantity, unit) = if rest.is_empty() {
        match t.get(1).filter(|u| is_metric(u)) {
            Some(unit) => {
                k = 2;
                let size = parse_pack_size(&format!("{} {unit}", t[0]))?;
                (size.quantity, Some(size.unit))
            }
            None if count > 0.0 && count <= MAX_COUNT => (count, None),
            None => return None,
        }
    } else if is_metric(rest) {
        let size = parse_pack_size(t[0])?;
        (size.quantity, Some(size.unit))
    } else {
        return None;
    };
    if !t.get(k).is_some_and(|x| is_times(x)) {
        return None;
    }
    k += 1;
    let (unit_price, rest) = money(t.get(k)?)?;
    if unit_price <= 0 || !is_per_unit(rest) {
        return None;
    }
    k += 1;
    while t.get(k).is_some_and(|s| is_per_unit(s)) {
        k += 1;
    }
    let line_price = t.get(k).and_then(|s| price_token(s));
    if line_price.is_some() {
        k += 1;
    }
    while t.get(k).is_some_and(|s| is_currency(s)) {
        k += 1;
    }
    if t.get(k).is_some_and(|s| is_vat_code(s)) {
        k += 1;
    }
    if k != t.len() {
        return None;
    }
    Some(Detail {
        quantity,
        unit,
        line_price,
        computed: (quantity * unit_price as f64).round() as i64,
    })
}

/// The largest count read without a unit.
const MAX_COUNT: f64 = 9999.0;

/// `tokens` with a multiplication sign glued to a number split out:
/// `2x1,25` reads `2`, `x`, `1,25`; `0,432kgx3,90` reads `0,432kg`, `x`,
/// `3,90`; `2X` reads `2`, `x`.
fn split_times<'t>(tokens: &[&'t str]) -> Vec<&'t str> {
    let mut out = Vec::with_capacity(tokens.len() + 2);
    for &token in tokens {
        let at = token.starts_with(|c: char| c.is_ascii_digit()).then(|| {
            let mut previous = ' ';
            token.char_indices().find_map(|(at, c)| {
                let glued = matches!(c, 'x' | 'X' | '×' | '*')
                    && (previous.is_ascii_digit() || matches!(previous, 'g' | 'G' | 'l' | 'L'));
                previous = c;
                glued.then_some((at, c.len_utf8()))
            })
        });
        match at.flatten() {
            Some((at, len)) => {
                out.push(&token[..at]);
                out.push("x");
                if at + len < token.len() {
                    out.push(&token[at + len..]);
                }
            }
            None => out.push(token),
        }
    }
    out
}

/// The count that may open an article's name (`3 X CITRON`, `2X JUS`),
/// or 1, and the name.
fn counted<'s, 't>(label: &'s [&'t str]) -> (f64, &'s [&'t str]) {
    let small = |s: &str| {
        (1..=3).contains(&s.len())
            && s.bytes().all(|b| b.is_ascii_digit())
            && s != "0"
            && !s.starts_with('0')
    };
    match label {
        [count, times, rest @ ..] if small(count) && is_times(times) => {
            (count.parse().unwrap_or(1.0), rest)
        }
        [glued, rest @ ..] => {
            let count = glued
                .strip_suffix(['x', 'X', '×', '*'])
                .filter(|count| small(count));
            match count {
                Some(count) => (count.parse().unwrap_or(1.0), rest),
                None => (1.0, label),
            }
        }
        [] => (1.0, label),
    }
}

/// The price that ends `tokens`, after which only a currency and a VAT
/// code may come — the code spaced (`A`, `A T`) or glued to the price
/// (`2,21AT`) — and where the name before it ends.
fn trailing_price(tokens: &[&str]) -> Option<(i64, usize)> {
    let before = |mut end: usize| {
        while end > 0 && is_currency(tokens[end - 1]) {
            end -= 1;
        }
        let at = end.checked_sub(1)?;
        Some((price_token(tokens[at])?, at))
    };
    let n = tokens.len();
    if n > 0 && is_vat_code(tokens[n - 1]) {
        if let Some(found) = before(n - 1) {
            return Some(found);
        }
    }
    // Two codes spaced only when together they make one (`A T`): `X 6`
    // or `L A` after an amount end a name.
    let pair = n
        .checked_sub(2)
        .map(|at| format!("{}{}", tokens[at], tokens[at + 1]));
    if pair.is_some_and(|pair| VAT_CODES.contains(&pair.as_str())) {
        if let Some(found) = before(n - 2) {
            return Some(found);
        }
    }
    let glued = n.checked_sub(1).and_then(|last| {
        let (cents, rest) = money(tokens[last])?;
        is_glued_vat_code(rest).then_some((cents, last))
    });
    glued.or_else(|| before(n))
}

/// What the words before an article's price say of its count.
#[derive(Debug, PartialEq)]
enum Column {
    /// Not a unit price and a count.
    None,
    /// The count, and where the name ends.
    Count(f64, usize),
    /// A unit price and a count that do not give the price: one of the
    /// three amounts is misread.
    Mismatch,
    /// A single article whose unit price and price disagree only on the
    /// digits the OCR makes of a 0 (see `zero_misread`): the amount read
    /// with those 0s, and where the name ends. Kept only if the ticket's
    /// total agrees.
    Recovered(i64, usize),
}

/// `label`, the words before an article's `price`, read as the columns of
/// a supermarket ticket (`<name> 1,79 2` for 3,58): a unit price, then a
/// count. The ticket's column header decides (#1103). Under a unit price
/// or count column, the count is any one to three characters without a
/// letter; a unit price equal to the price makes it 1, whatever the OCR
/// made of it; a count that does not give the price leaves the line read
/// back (see `zero_misread`) or reported. Under a capacity column, there
/// is no count. Without a header, the count is a whole number of one to
/// three digits that gives the price; anything else makes the amount a
/// capacity, part of the name (`BIERE BLONDE 0,33 6` for 5,10). Under a
/// count column before a unit price one, see `count_first`.
fn column(label: &[&str], total: &str, price: i64, columns: Columns) -> Column {
    if columns == Columns::Capacity {
        return Column::None;
    }
    if columns == Columns::CountUnitPrice {
        return count_first(label, price);
    }
    let [.., unit_price, count] = label else {
        return Column::None;
    };
    let unit_price_token = *unit_price;
    let Some(unit_price) = price_token(unit_price).filter(|p| *p > 0) else {
        return Column::None;
    };
    let is_count = match columns {
        Columns::UnitPriceCount => {
            (1..=3).contains(&count.chars().count())
                && !count.chars().any(char::is_alphabetic)
                && money(count).is_none()
        }
        _ => (1..=3).contains(&count.len()) && count.bytes().all(|b| b.is_ascii_digit()),
    };
    if !is_count || label.len() < 3 {
        return Column::None;
    }
    let name = label.len() - 2;
    let counted = count
        .parse::<i64>()
        .ok()
        .filter(|&n| n > 0 && unit_price.checked_mul(n) == Some(price));
    match counted {
        Some(n) => Column::Count(n as f64, name),
        // Without a header, a count that does not give the price makes the
        // amount a capacity (#1103).
        None if columns == Columns::Unknown => Column::None,
        None if unit_price == price => Column::Count(1.0, name),
        None => match zero_misread(unit_price_token, amount_of(total)) {
            Some(read) => Column::Recovered(read, name),
            None => Column::Mismatch,
        },
    }
}

/// `label`, the words before an article's `price`, read as a count then a
/// unit price (`FIESTA COLA 1,5L 2 0,79` for 1,58, #1124): a whole number
/// of one to three digits, then an amount, after a name. The count stands
/// only if it gives the price; else it is 1, the price being the amount
/// printed last, and the line stays read.
fn count_first(label: &[&str], price: i64) -> Column {
    let [.., count, unit_price] = label else {
        return Column::None;
    };
    let whole = (1..=3).contains(&count.len()) && count.bytes().all(|b| b.is_ascii_digit());
    let Some(unit_price) = price_token(unit_price).filter(|p| *p > 0) else {
        return Column::None;
    };
    if !whole || label.len() < 3 {
        return Column::None;
    }
    let counted = count
        .parse::<i64>()
        .ok()
        .filter(|&n| n > 0 && unit_price.checked_mul(n) == Some(price));
    Column::Count(counted.map_or(1.0, |n| n as f64), label.len() - 2)
}

/// The amount that opens `token`, without what is glued after it (a
/// currency, a VAT code).
fn amount_of(token: &str) -> &str {
    match money(token) {
        Some((_, rest)) => &token[..token.len() - rest.len()],
        None => token,
    }
}

/// The digits the OCR reads off a printed 0 on these tickets.
const ZERO_LIKE: &[u8] = b"0689";

/// `a` and `b`, two readings of the same positive amount (the unit price
/// and the total of a single article), that disagree only where both read
/// a digit the OCR makes of a 0: the amount with those digits made 0.
fn zero_misread(a: &str, b: &str) -> Option<i64> {
    let positive = |t: &str| money(t).is_some_and(|(cents, rest)| cents >= 0 && rest.is_empty());
    if a.len() != b.len() || !positive(a) || !positive(b) {
        return None;
    }
    let mut differs = false;
    let mut read = Vec::with_capacity(a.len());
    for (x, y) in a.bytes().zip(b.bytes()) {
        if x == y {
            read.push(x);
        } else if ZERO_LIKE.contains(&x) && ZERO_LIKE.contains(&y) {
            differs = true;
            read.push(b'0');
        } else {
            return None;
        }
    }
    let read = String::from_utf8(read).ok()?;
    differs
        .then(|| money(&read).map(|(cents, _)| cents))
        .flatten()
}

/// `token`, a positive amount, with the euro digits the OCR makes of a 0
/// made 0 (`6,02` reads 0,02); `None` when it has none.
fn zeroed(token: &str) -> Option<i64> {
    let (cents, rest) = money(token)?;
    if cents < 0 || !rest.is_empty() {
        return None;
    }
    let sep = token.find([',', '.'])?;
    let euros: String = token[..sep]
        .chars()
        .map(|c| if matches!(c, '6' | '8' | '9') { '0' } else { c })
        .collect();
    if euros == token[..sep] {
        return None;
    }
    money(&format!("{euros}{}", &token[sep..])).map(|(cents, _)| cents)
}

/// Whether the name `discount` gives a discount names the article
/// `label`: the same words, one of them cut short as the printer cuts
/// names.
fn names(label: &str, discount: &str) -> bool {
    let folded = |s: &str| s.split_whitespace().map(fold).collect::<Vec<_>>().join(" ");
    let (label, discount) = (folded(label), folded(discount));
    !discount.is_empty() && (label.starts_with(&discount) || discount.starts_with(&label))
}

/// An amount alone or with its currency: `1,25`, `1,25€`, `-0,50`, `0,50-`.
fn price_token(token: &str) -> Option<i64> {
    let (cents, rest) = money(token)?;
    (rest.is_empty() || is_currency(rest)).then_some(cents)
}

/// An amount in euros — at most seven digits, a comma or a point, exactly
/// two decimals, a minus before or after — in cents, and what follows it.
fn money(token: &str) -> Option<(i64, &str)> {
    let bytes = token.as_bytes();
    let leading_minus = bytes.first() == Some(&b'-');
    let start = usize::from(leading_minus);
    let digits = bytes[start..]
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .count();
    if digits == 0 || digits > 7 {
        return None;
    }
    let sep = start + digits;
    if !matches!(bytes.get(sep), Some(b',' | b'.')) {
        return None;
    }
    let (tens, units) = (*bytes.get(sep + 1)?, *bytes.get(sep + 2)?);
    if !tens.is_ascii_digit() || !units.is_ascii_digit() {
        return None;
    }
    if bytes.get(sep + 3).is_some_and(u8::is_ascii_digit) {
        return None;
    }
    let euros: i64 = token[start..sep].parse().ok()?;
    let cents = euros * 100 + i64::from(tens - b'0') * 10 + i64::from(units - b'0');
    let rest = &token[sep + 3..];
    let (trailing_minus, rest) = match rest.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, rest),
    };
    if leading_minus && trailing_minus {
        return None;
    }
    let cents = if leading_minus || trailing_minus {
        -cents
    } else {
        cents
    };
    Some((cents, rest))
}

/// A quantity: digits, and up to three decimals after a comma or a
/// point; and what follows it.
fn number(token: &str) -> Option<(f64, &str)> {
    let whole = token.bytes().take_while(u8::is_ascii_digit).count();
    if whole == 0 || whole > 9 {
        return None;
    }
    let mut end = whole;
    if let Some(b',' | b'.') = token.as_bytes().get(whole) {
        let decimals = token.as_bytes()[whole + 1..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        if decimals == 0 || decimals > 3 {
            return None;
        }
        end = whole + 1 + decimals;
    }
    let value = token[..end].replace(',', ".").parse().ok()?;
    Some((value, &token[end..]))
}

fn is_times(token: &str) -> bool {
    matches!(token, "x" | "X" | "×" | "*")
}

fn is_metric(token: &str) -> bool {
    ["g", "kg", "mg", "l", "cl", "ml", "dl"]
        .iter()
        .any(|unit| token.eq_ignore_ascii_case(unit))
}

fn is_currency(token: &str) -> bool {
    token == "€" || token.eq_ignore_ascii_case("eur") || token.eq_ignore_ascii_case("euros")
}

/// What may follow a unit price: a currency, `/kg`, both (`€/kg`,
/// `EUR/kg`), or one of the pieces when the OCR spaced them.
fn is_per_unit(token: &str) -> bool {
    let rest = token.strip_prefix('€').unwrap_or(token);
    let rest = match rest.get(..3) {
        Some(eur) if eur.eq_ignore_ascii_case("eur") => &rest[3..],
        _ => rest,
    };
    rest.is_empty()
        || rest == "/"
        || is_metric(rest)
        || rest.strip_prefix('/').is_some_and(is_metric)
}

/// The VAT codes seen on tickets beyond a single character: a code, the
/// meal-voucher mark `T` the OCR glues to it (`AT`), and a code the OCR
/// doubled (`8B`). A closed list: two capitals are as often a unit that
/// ends a name (`VIN ROUGE 0,75 CL`, `HUILE 1,00 LT`, `COMTE 0,25 GR`).
const VAT_CODES: &[&str] = &["A", "B", "C", "D", "T", "AT", "BT", "CT", "DT", "8B"];

/// The VAT code a ticket prints after a price, spaced from it: one letter,
/// one digit or `*`, or one of `VAT_CODES`.
fn is_vat_code(token: &str) -> bool {
    let mut chars = token.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => c.is_ascii_alphanumeric() || c == '*',
        _ => VAT_CODES.contains(&token),
    }
}

/// The VAT code the OCR glues to a price (`2,21AT`): one of `VAT_CODES`
/// only, a letter glued to an amount being as often its unit (`0,75L`).
fn is_glued_vat_code(rest: &str) -> bool {
    VAT_CODES.contains(&rest)
}

/// How many letters `tokens` hold.
fn letters(tokens: &[&str]) -> usize {
    tokens
        .iter()
        .map(|t| t.chars().filter(|c| c.is_alphabetic()).count())
        .sum()
}

/// `line` as reported, cut to `SHOWN` characters.
fn shown(line: &str) -> String {
    match line.char_indices().nth(SHOWN) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line.to_string(),
    }
}

/// `line` with its runs of spaces made one.
fn collapse(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `word` in capitals without accents, its closing `:` or `.` dropped, to
/// compare with the phrases above.
fn fold(word: &str) -> String {
    word.trim_end_matches([':', '.'])
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'À' | 'Â' | 'Ä' => 'A',
            'ç' | 'Ç' => 'C',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'E',
            'î' | 'ï' | 'Î' | 'Ï' => 'I',
            'ô' | 'ö' | 'Ô' | 'Ö' => 'O',
            'ù' | 'û' | 'ü' | 'Ù' | 'Û' | 'Ü' => 'U',
            c => c.to_ascii_uppercase(),
        })
        .collect()
}

/// The first valid date among the words of `line`: day, month and year
/// separated twice by the same `/`, `-` or `.`, a year of two digits being
/// in the 2000s — or year, month and day when the year opens in four
/// digits. The year runs from 2000 to `latest` (#1103).
fn find_date(line: &str, latest: i32) -> Option<NaiveDate> {
    date_in(line, 2000..=latest)
}

/// Whether `line` holds a date as `find_date` reads one, whatever its year.
fn has_date(line: &str) -> bool {
    date_in(line, i32::MIN..=i32::MAX).is_some()
}

/// The first valid date of `line` (see `find_date`) whose year is in `years`.
fn date_in(line: &str, years: std::ops::RangeInclusive<i32>) -> Option<NaiveDate> {
    line.split_whitespace().find_map(|word| {
        let word = word.trim_matches(|c: char| !c.is_ascii_digit());
        ['/', '-', '.'].iter().find_map(|&sep| {
            let mut parts = word.split(sep);
            let (d, m, y) = (parts.next()?, parts.next()?, parts.next()?);
            if parts.next().is_some() {
                return None;
            }
            let digits = |s: &str, lens: &[usize]| {
                (lens.contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()))
                    .then(|| s.parse::<u32>().ok())
                    .flatten()
            };
            // Year first when it opens in four digits (`2026-05-30`).
            let (d, y) = if d.len() == 4 { (y, d) } else { (d, y) };
            let (d, m) = (digits(d, &[1, 2])?, digits(m, &[1, 2])?);
            // Two digits are in the 2000s; four are the year as printed
            // (`0026` is no 2026).
            let y = if y.len() == 2 {
                2000 + digits(y, &[2])?
            } else {
                digits(y, &[4])?
            };
            let y = i32::try_from(y).ok().filter(|y| years.contains(y))?;
            NaiveDate::from_ymd_opt(y, m, d)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(label: &str, quantity: f64, unit: Option<&str>, price_cents: i64) -> ReceiptItem {
        ReceiptItem {
            label: label.to_string(),
            quantity,
            unit: unit.map(str::to_string),
            price_cents,
        }
    }

    fn date(y: i32, m: u32, d: u32) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(y, m, d)
    }

    /// A hypermarket ticket: the price, then a VAT code; the count or the
    /// weight on the line below the article; a discount on its own line;
    /// the date at the foot, after payment and the VAT table.
    const HYPER: &str = "\
HYPER DES TILLEULS
12 RUE DES LILAS
69000 LYON
TEL 04 00 00 00 00
LAIT DEMI ECR 1L              0,95 A
YAOURT NAT. X4                2,50 A
   2 x 1,25
TOMATES GRAPPE                1,68 A
   0,432 kg x 3,90 EUR/kg
REMISE IMMEDIATE             -0,50
BIERE BLONDE 6X25CL           5,40 B
SOUS-TOTAL                   10,03
TOTAL                        10,03
CB                           10,03
TVA A  5,50%  HT 4,34  TVA 0,24
TVA B 20,00%  HT 4,50  TVA 0,90
28/11/2026 10:42 CAISSE 003 TICKET 0815
MERCI DE VOTRE VISITE
";

    #[test]
    fn a_hypermarket_ticket() {
        let r = parse_receipt(HYPER);
        assert_eq!(r.store.as_deref(), Some("HYPER DES TILLEULS"));
        assert_eq!(r.purchased_on, date(2026, 11, 28));
        assert_eq!(r.total_cents, Some(1003));
        assert_eq!(
            r.items,
            vec![
                item("LAIT DEMI ECR 1L", 1.0, None, 95),
                item("YAOURT NAT. X4", 2.0, None, 250),
                // 1,68 less the 0,50 discount that follows it.
                item("TOMATES GRAPPE", 0.432, Some("kg"), 118),
                item("BIERE BLONDE 6X25CL", 1.0, None, 540),
            ]
        );
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    /// A discounter ticket: the euro sign after each price, mixed case,
    /// the count printed *before* its article, a weighed article whose name
    /// stands alone above its weight line, a two-digit year.
    const DISCOUNT: &str = "\
MARCHE DISCOUNT
Zone artisanale du Moulin
21/11/26  18:05
PAIN COMPLET                1,19 €  A
2 x  0,89 €
COMPOTE POMME               1,78 €  A
BANANES
0,850 kg x 1,99 €/kg        1,69 €  A
Total                       4,66 €
Carte bancaire              4,66
Points fidelite cumules     12
";

    #[test]
    fn a_discounter_ticket() {
        let r = parse_receipt(DISCOUNT);
        assert_eq!(r.store.as_deref(), Some("MARCHE DISCOUNT"));
        assert_eq!(r.purchased_on, date(2026, 11, 21));
        assert_eq!(r.total_cents, Some(466));
        assert_eq!(
            r.items,
            vec![
                item("PAIN COMPLET", 1.0, None, 119),
                item("COMPOTE POMME", 2.0, None, 178),
                item("BANANES", 0.85, Some("kg"), 169),
            ]
        );
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    /// A greengrocer's ticket: the count before the name (`3 X`), the
    /// weight inline with a glued unit and euro sign, `NET A PAYER` for the
    /// total, cash and change — and a price the OCR misread (`1,1O`).
    const GREENGROCER: &str = "\
PRIMEUR LE PANIER VERT
Le 05-10-2026 a 09h12
3 X CITRON JAUNE            1,50
SALADE BATAVIA              1,1O
POMMES GOLDEN 1,234kg x 2,49€/kg  3,07
NET A PAYER                 5,67
ESPECES                    10,00
RENDU                       4,33
";

    #[test]
    fn a_greengrocer_ticket_with_an_unreadable_line() {
        let r = parse_receipt(GREENGROCER);
        assert_eq!(r.store.as_deref(), Some("PRIMEUR LE PANIER VERT"));
        assert_eq!(r.purchased_on, date(2026, 10, 5));
        assert_eq!(r.total_cents, Some(567));
        assert_eq!(
            r.items,
            vec![
                item("CITRON JAUNE", 3.0, None, 150),
                item("POMMES GOLDEN", 1.234, Some("kg"), 307),
            ]
        );
        // The salad is reported, never priced by guess.
        assert_eq!(r.unreadable, vec!["SALADE BATAVIA              1,1O"]);
        // 5,67 read against 1,50 + 3,07: the missing salad shows.
        assert_eq!(r.total_mismatch, Some(110));
    }

    #[test]
    fn a_weight_line_without_its_total_is_priced_from_the_unit_price() {
        let r = parse_receipt("ENSEIGNE\nCAROTTES\n1,500 kg x 1,29 €/kg\nTOTAL 1,94\n");
        // 1,5 × 1,29 = 1,935, rounded to the cent.
        assert_eq!(r.items, vec![item("CAROTTES", 1.5, Some("kg"), 194)]);
        assert_eq!(r.total_mismatch, None);
    }

    #[test]
    fn a_count_above_the_first_article_is_not_bound_to_the_header() {
        // `2 x 0,89` gives the compote's price: the address line above it
        // is not an article.
        let r = parse_receipt("ENSEIGNE\nZone artisanale\n2 x 0,89\nCOMPOTE 1,78\nTOTAL 1,78\n");
        assert_eq!(r.items, vec![item("COMPOTE", 2.0, None, 178)]);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_name_that_opens_like_a_discount_is_an_article() {
        // `RED` opens a discount only written `RED.`; `PROMO` only with a
        // negative amount.
        let r = parse_receipt(
            "ENSEIGNE\nPAIN 1,00\nRED BULL 25CL 1,35\nPROMO LESSIVE 5,99\nRED. FIDELITE 0,50\nTOTAL 7,84\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("PAIN", 1.0, None, 100),
                item("RED BULL 25CL", 1.0, None, 135),
                item("PROMO LESSIVE", 1.0, None, 549),
            ]
        );
        assert_eq!(r.total_mismatch, None);
    }

    #[test]
    fn a_percent_sign_in_a_name_keeps_the_article() {
        // Only a VAT row (`A 5,50% …`, a rate) is left out for its `%`.
        let r = parse_receipt(
            "ENSEIGNE\nYAOURT 0% MG 1,50\nCHOCOLAT NOIR 70% 2,10\nA 5,50% 3,41 0,19\nTOTAL 3,60\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("YAOURT 0% MG", 1.0, None, 150),
                item("CHOCOLAT NOIR 70%", 1.0, None, 210),
            ]
        );
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_discount_whose_amount_is_misread_is_reported() {
        let r = parse_receipt("ENSEIGNE\nPAIN 1,00\nREMISE IMMEDIATE -O,50\nTOTAL 0,50\n");
        assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)]);
        assert_eq!(r.unreadable, vec!["REMISE IMMEDIATE -O,50"]);
        assert_eq!(r.total_mismatch, Some(-50));
    }

    #[test]
    fn a_count_glued_to_its_x_and_a_trailing_minus_discount() {
        let r = parse_receipt("ENSEIGNE\n2X JUS ORANGE 1L  3,00\nPROMO  0,60-\nTOTAL 2,40\n");
        assert_eq!(r.items, vec![item("JUS ORANGE 1L", 2.0, None, 240)]);
        assert_eq!(r.total_mismatch, None);
    }

    #[test]
    fn a_discount_with_no_article_before_it_is_reported() {
        let r = parse_receipt("ENSEIGNE\nREMISE FIDELITE -1,00\nTOTAL 0,00\n");
        assert!(r.items.is_empty());
        assert_eq!(r.unreadable, vec!["REMISE FIDELITE -1,00"]);
    }

    #[test]
    fn a_count_line_that_matches_nothing_is_reported() {
        let r = parse_receipt("ENSEIGNE\nPAIN 1,00\n3 x 0,70\nTOTAL 1,00\n");
        assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)]);
        assert_eq!(r.unreadable, vec!["3 x 0,70"]);
    }

    #[test]
    fn a_name_with_its_price_on_the_next_line() {
        let r = parse_receipt("ENSEIGNE\nCAFE MOULU\n3,45 A\nTOTAL 3,45\n");
        assert_eq!(r.items, vec![item("CAFE MOULU", 1.0, None, 345)]);
    }

    #[test]
    fn a_name_that_never_gets_a_price_is_reported() {
        let r = parse_receipt("ENSEIGNE\nPAIN 1,00\nFROMAGE RAPE\nTOTAL 1,00\n");
        assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)]);
        assert_eq!(r.unreadable, vec!["FROMAGE RAPE"]);
        assert_eq!(r.total_mismatch, None);
    }

    #[test]
    fn a_word_that_opens_a_payment_line_does_not_hide_an_article_inside_a_name() {
        // `CARTE` alone opens nothing: only `CARTE BANCAIRE` and the like do.
        let r = parse_receipt("ENSEIGNE\nCARTE D'OR VANILLE 4,50\nTOTAL 4,50\n");
        assert_eq!(r.items, vec![item("CARTE D'OR VANILLE", 1.0, None, 450)]);
    }

    #[test]
    fn total_tva_and_total_ht_are_not_the_total() {
        let r =
            parse_receipt("ENSEIGNE\nPAIN 1,00\nTOTAL HT 0,95\nTOTAL TVA 0,05\nTOTAL TTC 1,00\n");
        assert_eq!(r.total_cents, Some(100));
    }

    #[test]
    fn a_ticket_without_any_article_gives_an_empty_list() {
        let r = parse_receipt("BOULANGERIE\n01/02/2026\nTOTAL 0,00\nMERCI\n");
        assert!(r.items.is_empty());
        assert_eq!(r.total_cents, Some(0));
        assert_eq!(r.total_mismatch, None);
        assert_eq!(r.purchased_on, date(2026, 2, 1));
    }

    #[test]
    fn a_missing_total_exposes_no_mismatch() {
        let r = parse_receipt("ENSEIGNE\nPAIN 1,00\n");
        assert_eq!(r.total_cents, None);
        assert_eq!(r.total_mismatch, None);
    }

    #[test]
    fn an_impossible_date_is_not_read() {
        let r = parse_receipt("ENSEIGNE\n31/02/2026\n12/03/2026\n");
        assert_eq!(r.purchased_on, date(2026, 3, 12));
    }

    #[test]
    fn a_date_written_year_first() {
        // `2026-05-30 18:34`: the year in four digits opens the date.
        assert_eq!(
            find_date("2026-05-30 18:34 Caisse 001", 2030),
            date(2026, 5, 30)
        );
        assert_eq!(find_date("2026/05/30", 2030), date(2026, 5, 30));
        assert_eq!(find_date("2026-02-31", 2030), None);
        // Two digits first stay the day.
        assert_eq!(find_date("26-05-30", 2030), date(2030, 5, 26));
        // A till sequence of dashes is no date.
        assert_eq!(find_date("7-40-40-20260530183438-113-2361", 2030), None);
    }

    #[test]
    fn empty_and_blank_text() {
        assert_eq!(parse_receipt(""), ParsedReceipt::default());
        assert_eq!(parse_receipt(" \n\t\n  "), ParsedReceipt::default());
    }

    /// Deterministic noise: printable ASCII, the characters a ticket's
    /// grammar turns on (digits, `,`, `x`, `-`, `€`, `/`), accented and
    /// multi-byte characters, and line breaks.
    fn noise(len: usize, seed: u64) -> String {
        const ALPHABET: &[char] = &[
            'A', 'Z', 'x', 'X', '×', '*', '0', '1', '9', ',', '.', '-', '/', '€', 'é', 'É', '%',
            ' ', ' ', ' ', '\n', '\t', 'k', 'g', 'L', '😀', '\u{202E}', '\0',
        ];
        let mut state = seed;
        let mut out = String::with_capacity(len);
        while out.len() < len {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            out.push(ALPHABET[(state >> 33) as usize % ALPHABET.len()]);
        }
        out
    }

    #[test]
    fn a_megabyte_of_noise_does_not_panic() {
        for seed in 1..=3 {
            let r = parse_receipt(&noise(1 << 20, seed));
            for unreadable in &r.unreadable {
                assert!(unreadable.chars().count() <= 201);
            }
        }
    }

    #[test]
    fn lines_of_a_hundred_thousand_characters_do_not_panic() {
        let long = 100_000;
        let lines = [
            "A".repeat(long),
            format!("{} 1,00", "B".repeat(long)),
            "1,00 ".repeat(long / 5),
            "2 x ".repeat(long / 4),
            format!("{} 0,432 kg x 3,90 €/kg 1,68", "é".repeat(long / 2)),
            "9".repeat(long),
            format!("9{}", ",9".repeat(long / 2)),
            "-".repeat(long),
            "😀".repeat(long / 4),
            format!("TOTAL {}", "9".repeat(long)),
        ];
        for line in &lines {
            let text = format!("ENSEIGNE\nPAIN 1,00\n{line}\nTOTAL 1,00\n");
            let r = parse_receipt(&text);
            for unreadable in &r.unreadable {
                assert!(unreadable.chars().count() <= 201);
            }
        }
        // A single line, no header, no break.
        for line in &lines {
            parse_receipt(line);
        }
    }

    #[test]
    fn a_long_name_keeps_its_article() {
        let name = "B".repeat(100_000);
        let r = parse_receipt(&format!("ENSEIGNE\n{name} 1,00\nTOTAL 1,00\n"));
        assert_eq!(r.items, vec![item(&name, 1.0, None, 100)]);
    }

    /// A supermarket ticket in columns (#1084): unit price, count, total,
    /// then a VAT code and the meal-voucher mark `T`; a discount that names
    /// its article (`Rem …`), a `Prix en baisse` banner with the amount it
    /// takes off, names cut at 20 characters by the printer, a weighed
    /// article whose weight line follows it, and the lines count and the
    /// meal-voucher total among the lines to leave out. Every name, amount
    /// and line is made up.
    const SUPERMARKET: &str = "\
SUPERMARCHE DES PLATANES
12 avenue des Platanes
00000 VILLE
Ticket de vente
Article              P.U.EUR Qté   EUR
Poireaux botte         1,49  2    2,98 A T
Rem Poireaux botte               -0,30
-----------
Filet de merlu MSC     6,10  2   12,20 A T
Biscuits sablés choc   1,10  1    1,10 A T
    Prix en baisse               -0,05
Lessive liquide 2L     6,20  1    6,20 B
Potimarron vrac                   3,36 A T
 1,120 kg x 3,00  EUR/kg
Nombre de lignes: 5
---------------------
A payer                          25,49
                                 24,10 HT
Total éligible TR (T) :          19,29
Carte                            25,49
 TVA Taux  MONT.TTC  MONT.TVA  TOTAL HT
  A   5,5%    19,29     1,01     18,28
  B   20%      6,20     1,03      5,17
Total Promotion                   0,35
05/12/2026 12:28:50
";

    #[test]
    fn a_supermarket_ticket_in_columns() {
        let r = parse_receipt(SUPERMARKET);
        assert_eq!(r.purchased_on, date(2026, 12, 5));
        assert_eq!(r.total_cents, Some(2549));
        assert_eq!(
            r.items,
            vec![
                item("Poireaux botte", 2.0, None, 268),
                item("Filet de merlu MSC", 2.0, None, 1220),
                item("Biscuits sablés choc", 1.0, None, 105),
                item("Lessive liquide 2L", 1.0, None, 620),
                item("Potimarron vrac", 1.12, Some("kg"), 336),
            ]
        );
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_column_line_reads_its_unit_price_count_and_total() {
        let r = parse_receipt(
            "ENSEIGNE\nArticle P.U.EUR Qté EUR\nPoireaux botte 1,49 2 2,98 A T\n\
             6 oeufs plein air 2,35 1 2,35 A\nLessive 6,20 1 6,20 B\nA payer 11,53\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("Poireaux botte", 2.0, None, 298),
                // The count that opens a name is part of it, not a column.
                item("6 oeufs plein air", 1.0, None, 235),
                item("Lessive", 1.0, None, 620),
            ]
        );
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_column_line_with_its_vat_code_glued() {
        // The OCR often reads `A T` as `AT`, and glues it to the total.
        let r = parse_receipt(
            "ENSEIGNE\nPoireaux botte 1,49 2 2,98 AT\nChocolat noir 1,85 1 1,85BT\n\
             Lessive 6,20 1 6,20 B\nTOTAL 11,03\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("Poireaux botte", 2.0, None, 298),
                item("Chocolat noir", 1.0, None, 185),
                item("Lessive", 1.0, None, 620),
            ]
        );
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_misread_count_under_a_unit_price_equal_to_the_total_is_one() {
        // 1,29 a piece for 1,29 under a count column: the count can only
        // be 1, whatever the OCR made of it.
        let r = parse_receipt(
            "ENSEIGNE\nArticle P.U.EUR Qté EUR\nBatavia 1,29 ? 1,29 AT\nPoitrine fumée 2,39 7 2,39 AT\n\
             TOTAL 3,68\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("Batavia", 1.0, None, 129),
                item("Poitrine fumée", 1.0, None, 239),
            ]
        );
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_column_whose_count_does_not_give_its_total_is_reported() {
        // 1,49 × 3 is not 2,98, nor 2,69 × 1 2,89: one of the amounts is
        // misread, and which one cannot be told.
        let r = parse_receipt(
            "ENSEIGNE\nArticle P.U.EUR Qté EUR\nPAIN 1,00\nPoireaux 1,49 3 2,98 A T\nCrème UHT 2,69 7 2,89 AT\nTOTAL 6,87\n",
        );
        assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)]);
        assert_eq!(
            r.unreadable,
            vec!["Poireaux 1,49 3 2,98 A T", "Crème UHT 2,69 7 2,89 AT"]
        );
        assert_eq!(r.total_mismatch, Some(587));
    }

    #[test]
    fn a_count_written_as_a_name_is_not_a_column() {
        // `X 4` is no count column: the line is the article's name.
        let r = parse_receipt("ENSEIGNE\nPILES AA 2,00 X 4 8,00 B\nTOTAL 8,00\n");
        assert_eq!(r.items, vec![item("PILES AA 2,00 X 4", 1.0, None, 800)]);
        // Nor is a word after an amount: a count holds no letter.
        let r = parse_receipt("ENSEIGNE\nRiz basmati 1,00 kg 2,50 A\nTOTAL 2,50\n");
        assert_eq!(r.items, vec![item("Riz basmati 1,00 kg", 1.0, None, 250)]);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_discount_after_an_unreadable_article_is_reported() {
        // The discount belongs to the line that could not be read: taking
        // it off the article above would be a guess.
        let r = parse_receipt(
            "ENSEIGNE\nArticle P.U.EUR Qté EUR\nPAIN 1,00\nPapier alu 3,65 1 3,85 B\nPrix en baisse 0,06\nTOTAL 4,99\n",
        );
        assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)]);
        assert_eq!(
            r.unreadable,
            vec!["Papier alu 3,65 1 3,85 B", "Prix en baisse 0,06"]
        );
    }

    #[test]
    fn a_discount_after_a_line_that_cannot_be_read_is_reported() {
        // 1,49 × 3 is not 2,98, and no 0 is misread: the line is reported
        // as it is, and the discount after it with it.
        let r = parse_receipt(
            "ENSEIGNE\nArticle P.U.EUR Qté EUR\nPAIN 1,00\nPoireaux 1,49 3 2,98 A T\nPrix en baisse -0,10\nTOTAL 3,88\n",
        );
        assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)]);
        assert_eq!(
            r.unreadable,
            vec!["Poireaux 1,49 3 2,98 A T", "Prix en baisse -0,10"]
        );
    }

    #[test]
    fn a_discount_larger_than_its_article_is_reported() {
        // A price drop of 6,02 on a 4,45 article: its amount is misread,
        // and 0,02 does not give the total either.
        let r = parse_receipt(
            "ENSEIGNE\nSaumon fumé 4,45 1 4,45 AT\nPrix en baisse 6,02\nTOTAL 4,45\n",
        );
        assert_eq!(r.items, vec![item("Saumon fumé", 1.0, None, 445)]);
        assert_eq!(r.unreadable, vec!["Prix en baisse 6,02"]);
    }

    #[test]
    fn two_readings_of_an_amount_give_its_zeros() {
        // The printer's 0 comes out 6, 8 or 9: where the unit price and the
        // total of a single article disagree on such digits, it was a 0.
        assert_eq!(zero_misread("6,89", "9,89"), Some(89));
        assert_eq!(zero_misread("6,95", "8,95"), Some(95));
        assert_eq!(zero_misread("2,69", "2,89"), Some(209));
        assert_eq!(zero_misread("3,65", "3,85"), Some(305));
        assert_eq!(zero_misread("0,89", "9,89"), Some(89));
        assert_eq!(zero_misread("16,90", "19,90"), Some(1090));
        // A disagreement on any other digit, or none at all, says nothing.
        assert_eq!(zero_misread("1,49", "2,98"), None);
        assert_eq!(zero_misread("2,69", "2,59"), None);
        assert_eq!(zero_misread("2,69", "2,69"), None);
        assert_eq!(zero_misread("6,89", "16,89"), None);
        assert_eq!(zero_misread("6,89", "VIB"), None);
        assert_eq!(zero_misread("6,89-", "9,89"), None);
    }

    #[test]
    fn vat_codes_as_printed_and_as_misread() {
        // Spaced, any one character still makes a code, as it did before
        // the columns were read — `L` included, unless the ticket's total
        // makes it a litre after an amount (see
        // `an_l_after_an_amount_is_a_litre_when_the_total_agrees`).
        for code in ["A", "B", "L", "1", "*", "AT", "BT", "8B"] {
            assert!(is_vat_code(code), "{code}");
        }
        // Two digits are a count; lowercase is a word.
        for other in ["12", "ab", "Ab", "ABC", "", "A,"] {
            assert!(!is_vat_code(other), "{other}");
        }
        // Two capitals that make a unit end a name (`VIN ROUGE 0,75 CL`):
        // past one character, only the codes seen on tickets are codes.
        for unit in ["CL", "KG", "ML", "DL", "MG", "LT", "GR", "XL"] {
            assert!(!is_vat_code(unit), "{unit}");
        }
        // Glued to the price, only those codes: `0,75L` is a size.
        for code in ["A", "B", "AT", "BT"] {
            assert!(is_glued_vat_code(code), "{code}");
        }
        for unit in ["L", "l", "g", "CL", "cl", "KG", "LT", "GR", "1", "*", ""] {
            assert!(!is_glued_vat_code(unit), "{unit}");
        }
    }

    #[test]
    fn a_name_ending_with_its_size_takes_the_price_below() {
        for (label, price) in [
            ("VIN ROUGE 0,75 CL", "4,50"),
            ("VIN ROUGE 0,75L", "4,50"),
            ("VIN ROUGE 0,75l", "4,50"),
            ("HUILE OLIVE 1,00 LT", "6,90"),
            ("COMTE AFFINE 0,25 GR", "3,90"),
            // Two one-character words are a code only together (`A T`).
            ("BIERE 0,50 X 6", "4,50"),
            ("BIERE 0,50 x 6", "4,50"),
            ("EAU 1,00 L 6", "4,50"),
            ("EAU 1,00 L X", "4,50"),
            ("EAU 1,00 L A", "4,50"),
            // A size, a count and its unit: no misread total (#1084).
            ("BIERE BLONDE 0,33 6 CL", "4,50"),
            ("BIERE BLONDE 0,25 6 KG", "4,50"),
            ("BIERE BLONDE 0,75 6 LT", "4,50"),
            ("BIERE BLONDE 0,75 6 CL A", "4,50"),
            ("COMTE AFFINE 0,25 2 GR", "4,50"),
        ] {
            let cents = money(price).unwrap().0;
            let total = 100 + cents;
            let text = format!(
                "ENSEIGNE\nPAIN 1,00\n{label}\n{price}\nTOTAL {},{:02}\n",
                total / 100,
                total % 100
            );
            let r = parse_receipt(&text);
            assert_eq!(
                r.items,
                vec![item("PAIN", 1.0, None, 100), item(label, 1.0, None, cents)],
                "{text}"
            );
            assert!(r.unreadable.is_empty(), "{text}: {:?}", r.unreadable);
            assert_eq!(r.total_mismatch, None, "{text}");
        }
    }

    #[test]
    fn a_misread_amount_has_its_zero_like_digits_made_zeros() {
        assert_eq!(zeroed("6,02"), Some(2));
        assert_eq!(zeroed("8,06"), Some(6));
        // Only the euros: a misread 0 among the cents cannot be told.
        assert_eq!(zeroed("9,60"), Some(60));
        assert_eq!(zeroed("1,25"), None);
        assert_eq!(zeroed("0,25"), None);
        assert_eq!(zeroed("O,25"), None);
    }

    /// Three single articles whose zeros the OCR misread, unit price and
    /// total disagreeing under a count column; the ticket's total settles
    /// them.
    const ZEROS: &str = "\
ENSEIGNE
Article P.U.EUR Qté EUR
Crème dessert pista 6,89 1 9,89 AT
Fromage blanc 6,75 1 8,75 AT
Yaourt brebis 18% 2,69 7 2,89 AT
Mâche 6,99 71 8,99 AT
";

    #[test]
    fn misread_zeros_are_recovered_when_the_total_agrees() {
        let r = parse_receipt(&format!("{ZEROS}TOTAL 4,72\n"));
        assert_eq!(
            r.items,
            vec![
                item("Crème dessert pista", 1.0, None, 89),
                item("Fromage blanc", 1.0, None, 75),
                item("Yaourt brebis 18%", 1.0, None, 209),
                item("Mâche", 1.0, None, 99),
            ]
        );
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn misread_zeros_are_reported_when_the_total_disagrees_or_is_missing() {
        for (text, mismatch) in [
            (format!("{ZEROS}TOTAL 9,00\n"), Some(900)),
            (ZEROS.to_string(), None),
        ] {
            let r = parse_receipt(&text);
            assert!(r.items.is_empty(), "{text}: {:?}", r.items);
            assert_eq!(r.unreadable, ZEROS.lines().skip(2).collect::<Vec<_>>());
            assert_eq!(r.total_mismatch, mismatch);
        }
    }

    #[test]
    fn an_unreadable_total_is_the_unit_price_times_the_count_when_the_total_agrees() {
        let text = "ENSEIGNE\nPAIN 1,00\nCroûtons ail 1,18 2 VIB AT\nTOTAL 3,36\n";
        let r = parse_receipt(text);
        assert_eq!(
            r.items,
            vec![
                item("PAIN", 1.0, None, 100),
                item("Croûtons ail", 2.0, None, 236),
            ]
        );
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
        let r = parse_receipt(&text.replace("3,36", "2,18"));
        assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)]);
        assert_eq!(r.unreadable, vec!["Croûtons ail 1,18 2 VIB AT"]);
    }

    #[test]
    fn a_misread_discount_and_the_discount_of_a_recovered_article_when_the_total_agrees() {
        // 6,02 off 4,45 is 0,02 misread; 0,06 is the aluminium's, whose
        // amounts are recovered. Only the total says all of it is right.
        let text =
            "ENSEIGNE\nArticle P.U.EUR Qté EUR\nSaumon fumé 4,45 1 4,45 AT\nPrix en baisse 6,02\n\
                    Papier alu 3,65 1 3,85 8B\nPrix en baisse 0,06\nTOTAL 7,42\n";
        let r = parse_receipt(text);
        assert_eq!(
            r.items,
            vec![
                item("Saumon fumé", 1.0, None, 443),
                item("Papier alu", 1.0, None, 299),
            ]
        );
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
        let r = parse_receipt(&text.replace("7,42", "7,50"));
        assert_eq!(r.items, vec![item("Saumon fumé", 1.0, None, 445)]);
        assert_eq!(
            r.unreadable,
            vec![
                "Prix en baisse 6,02",
                "Papier alu 3,65 1 3,85 8B",
                "Prix en baisse 0,06"
            ]
        );
    }

    #[test]
    fn a_discount_word_without_its_minus_still_takes_off() {
        // The OCR drops the minus of `Rem … -0,36` and `Prix en baisse
        // -0,02`: the words say it is a discount.
        let r = parse_receipt(
            "ENSEIGNE\nOignons 1,79 2 3,58 AT\nRem Oignons 0,36\nSaumon fumé 4,45 1 4,45 AT\n\
             Prix en baisse 0,02\nTOTAL 7,65\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("Oignons", 2.0, None, 322),
                item("Saumon fumé", 1.0, None, 443),
            ]
        );
        assert_eq!(r.total_mismatch, None);
    }

    #[test]
    fn a_discount_that_names_its_article_comes_off_that_article() {
        // The discount follows another article: it still comes off the one
        // it names, and no article is made of it.
        let r = parse_receipt(
            "ENSEIGNE\nPoireaux botte 1,49 2 2,98 A T\nLessive 6,20 1 6,20 B\n\
             Rem Poireaux botte -0,30\nTOTAL 8,88\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("Poireaux botte", 2.0, None, 268),
                item("Lessive", 1.0, None, 620),
            ]
        );
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_discount_names_its_article_by_a_cut_name_either_way() {
        // The printer cuts names at 20 characters: the discount's name may
        // be cut shorter than the article's, or the other way round.
        // Neither article is the last one.
        let r = parse_receipt(
            "ENSEIGNE\nBiscuits sablés choc 1,10 1 1,10 A T\nCafé moulu 3,45 1 3,45 A\n\
             Lessive 6,20 1 6,20 B\nRem Biscuits sablés -0,10\nRem Café moulu arabica -0,20\n\
             TOTAL 10,45\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("Biscuits sablés choc", 1.0, None, 100),
                item("Café moulu", 1.0, None, 325),
                item("Lessive", 1.0, None, 620),
            ]
        );
        assert_eq!(r.total_mismatch, None);
    }

    #[test]
    fn a_discount_naming_no_article_comes_off_the_article_above() {
        let r = parse_receipt(
            "ENSEIGNE\nPoireaux 2,98 A\nLessive 6,20 B\nRem Chocolat noir -0,20\nTOTAL 8,98\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("Poireaux", 1.0, None, 298),
                item("Lessive", 1.0, None, 600),
            ]
        );
    }

    #[test]
    fn a_price_drop_banner_takes_its_amount_off_the_article_above() {
        // On the banner's line, or on the line below it.
        for text in [
            "ENSEIGNE\nSaumon fumé 4,45 1 4,45 A T\n  Prix en baisse   -0,02\nTOTAL 4,43\n",
            "ENSEIGNE\nSaumon fumé 4,45 1 4,45 A T\n  Prix en baisse\n   -0,02\nTOTAL 4,43\n",
        ] {
            let r = parse_receipt(text);
            assert_eq!(r.items, vec![item("Saumon fumé", 1.0, None, 443)], "{text}");
            assert_eq!(r.total_mismatch, None, "{text}");
            assert!(r.unreadable.is_empty(), "{text}: {:?}", r.unreadable);
        }
    }

    #[test]
    fn a_weighed_article_in_columns_takes_its_weight_line() {
        let r = parse_receipt(
            "ENSEIGNE\nPotimarron vrac 3,36 A T\n 1,120 kg x 3,00  EUR/kg\nTOTAL 3,36\n",
        );
        assert_eq!(
            r.items,
            vec![item("Potimarron vrac", 1.12, Some("kg"), 336)]
        );
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_name_cut_by_the_printer_is_kept_as_printed() {
        let r = parse_receipt("ENSEIGNE\nCrème dessert pista 0,89 1 0,89 A T\nTOTAL 0,89\n");
        assert_eq!(r.items, vec![item("Crème dessert pista", 1.0, None, 89)]);
    }

    #[test]
    fn the_lines_count_and_the_meal_voucher_total_are_left_out() {
        // Before the total as after it: neither is an article nor the total.
        let r = parse_receipt(
            "ENSEIGNE\nPoireaux 2,98 A T\nNombre de lignes: 1\nTotal éligible TR (T) : 1,20\n\
             A payer 2,98\nTotal éligible TR (T) : 1,20\n",
        );
        assert_eq!(r.items, vec![item("Poireaux", 1.0, None, 298)]);
        assert_eq!(r.total_cents, Some(298));
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn the_total_of_promotions_is_not_the_total() {
        for line in ["Total promotion 0,50", "Total promotions 0,50"] {
            let text = format!("ENSEIGNE\nPoireaux 2,98 A\n{line}\nA payer 2,98\n");
            let r = parse_receipt(&text);
            assert_eq!(r.items, vec![item("Poireaux", 1.0, None, 298)], "{text}");
            assert_eq!(r.total_cents, Some(298), "{text}");
            assert!(r.unreadable.is_empty(), "{text}: {:?}", r.unreadable);
        }
    }

    #[test]
    fn an_amount_too_large_to_be_a_price_is_not_one() {
        let r = parse_receipt("ENSEIGNE\nPAIN 99999999999999999999,00\nTOTAL 1,00\n");
        assert!(r.items.is_empty());
        assert_eq!(r.total_cents, Some(100));
    }

    #[test]
    fn a_reference_line_prices_the_name_above_it() {
        // A DIY store prints the name alone, then the EAN after the VAT
        // code (`H`) with the price at the end (#1088).
        let r = parse_receipt(
            "ENSEIGNE\nPAIN 1.00\nPERCEUSE VISSEUSE 18V\nH 0000000000017    59.90\n\
             CHEVILLES NYLON 6MM\n0000000000024 4.49\nTOTAL 65.39\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("PAIN", 1.0, None, 100),
                item("PERCEUSE VISSEUSE 18V", 1.0, None, 5990),
                item("CHEVILLES NYLON 6MM", 1.0, None, 449),
            ]
        );
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_priced_reference_without_a_name_above_it_is_reported() {
        let r = parse_receipt("ENSEIGNE\nPAIN 1.00\nH 0000000000017 59.90\nTOTAL 60.90\n");
        assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)]);
        assert_eq!(r.unreadable, vec!["H 0000000000017 59.90"]);
    }

    #[test]
    fn a_reference_alone_under_its_article_is_left_out() {
        // A sports store prints the article with its price, then its
        // reference alone, with or without the VAT code before it.
        let r = parse_receipt(
            "ENSEIGNE\nSHORT RUNNING 25.99 €\n0000017\nTAPIS DE YOGA 19.99 €\nH 0000000000024\n\
             TOTAL 45.98 €\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("SHORT RUNNING", 1.0, None, 2599),
                item("TAPIS DE YOGA", 1.0, None, 1999),
            ]
        );
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
        // A short number is no reference: it may be a misread amount.
        let r = parse_receipt("ENSEIGNE\nSHORT RUNNING 25.99 €\n2599\nTOTAL 25.99 €\n");
        assert_eq!(r.unreadable, vec!["2599"]);
    }

    #[test]
    fn a_serial_number_line_is_left_out() {
        let r = parse_receipt(
            "ENSEIGNE\nSHORT RUNNING 25.99 €\nNuméro de série: 000000000017\n\
             TAPIS DE YOGA 19.99 €\nNuméro de série : 000000000024\nTOTAL 45.98 €\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("SHORT RUNNING", 1.0, None, 2599),
                item("TAPIS DE YOGA", 1.0, None, 1999),
            ]
        );
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_department_title_is_left_out() {
        // A name in capitals without a digit, followed by another name
        // alone on its line, is the department heading the articles.
        let r = parse_receipt(
            "ENSEIGNE\nQUINCAILLERIE\nPILES BOUTON CR2032\nH 0000000000017 9.59\n\
             PEINTURE ET DECO\nROULEAU LAQUE 110MM\nH 0000000000024 6.50\nTOTAL 16.09\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("PILES BOUTON CR2032", 1.0, None, 959),
                item("ROULEAU LAQUE 110MM", 1.0, None, 650),
            ]
        );
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
        // A name with a digit or in mixed case left without its price is
        // still reported.
        for name in ["PILES AA 4", "Fromage rapé"] {
            let text = format!("ENSEIGNE\nPAIN 1.00\n{name}\nCAFE MOULU\n3.45\nTOTAL 4.45\n");
            let r = parse_receipt(&text);
            assert_eq!(r.unreadable, vec![name], "{text}");
        }
    }

    #[test]
    fn a_price_with_a_point_and_a_euro_sign_glued_or_spaced() {
        let r = parse_receipt(
            "ENSEIGNE\nSHORT RUNNING 25.99 €\nTAPIS DE YOGA 19.99€\nGOURDE INOX 32.90\nTOTAL 78.88 €\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("SHORT RUNNING", 1.0, None, 2599),
                item("TAPIS DE YOGA", 1.0, None, 1999),
                item("GOURDE INOX", 1.0, None, 3290),
            ]
        );
        assert_eq!(r.total_mismatch, None);
    }

    #[test]
    fn a_count_opening_a_name_without_a_times_sign_is_part_of_the_name() {
        // `4+2 PILES`, `250 CROISILLONS`: what the pack holds, not a count
        // bought.
        let r = parse_receipt(
            "ENSEIGNE\n4+2 PILES BOUTON CR2032\nH 0000000000017 9.59\n\
             250 CROISILLONS 5MM\nH 0000000000024 2.69\n250 CHEVILLES 6MM 4.49\nTOTAL 16.77\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("4+2 PILES BOUTON CR2032", 1.0, None, 959),
                item("250 CROISILLONS 5MM", 1.0, None, 269),
                item("250 CHEVILLES 6MM", 1.0, None, 449),
            ]
        );
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    /// A DIY store's ticket (#1088): department titles, each name alone
    /// with its price on the EAN line below, prices with a point, then the
    /// loyalty points, the VAT and the sale conditions after the total.
    /// Every name, number and amount is made up.
    const DIY: &str = "\
BRICO DES PLATANES
12 avenue des Platanes
Tel. : 00 00 00 00 00

                 Vente
                                    EUR
QUINCAILLERIE
4+2 PILES BOUTON LITHIUM CR2032
H 0000000000017                    9.59

PEINTURE ET DECO
ENDUIT DE REBOUCHAGE PATE 1KG
H 0000000000024                   12.90

ROULEAU LAQUE 110MM
H 0000000000031                    6.50

250 CHEVILLES NYLON 6MM
H 0000000000048                    4.49
                            __________
TOTAL (EUR)              33.48
  ____________________________________
Carte bancaire               33.48 EUR
Ancien solde de points        :      100
Points de fidélité acquis     :       33
N° Fidélité: 0000000000000000
            *** TVA EUR ***
Tva H 20.00% :    5.58    HT :   27.90
Total    TVA :    5.58    HT :   27.90
    Nos produits bénéficient auprès
  du vendeur d'une garantie légale de
    conformité de deux ans
 000-00000000-000 0000 19/09/2026 10:40
";

    #[test]
    fn a_diy_store_ticket() {
        let r = parse_receipt(DIY);
        assert_eq!(r.store.as_deref(), Some("BRICO DES PLATANES"));
        assert_eq!(r.purchased_on, date(2026, 9, 19));
        assert_eq!(r.total_cents, Some(3348));
        assert_eq!(
            r.items,
            vec![
                item("4+2 PILES BOUTON LITHIUM CR2032", 1.0, None, 959),
                item("ENDUIT DE REBOUCHAGE PATE 1KG", 1.0, None, 1290),
                item("ROULEAU LAQUE 110MM", 1.0, None, 650),
                item("250 CHEVILLES NYLON 6MM", 1.0, None, 449),
            ]
        );
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    /// A sports store's ticket (#1088): the price after a spaced or glued
    /// `€`, the reference and the serial number under each article, then
    /// the lines count, the VAT, the loyalty points and the till sequence
    /// after the total. Every name, number and amount is made up.
    const SPORT: &str = "\
SPORTS DU MOULIN
1 chemin du Moulin
00000 VILLE
00.00.00.00.00
SIRET : 00000000000000
------------------------------------------
SHORT RUNNING NOIR                 25.99 €
0000017
Numéro de série: 000000000017
TAPIS DE YOGA                      19.99€
0000024
Numéro de série: 000000000024
GOURDE INOX 500ML                   6.99 €
0000031
Numéro de série: 000000000031
                              ============
TOTAL                              52.97 €
3 Article(s)
CB                                 52.97 €
Sous-totaux H.T.        Mnt
20.00%      44.14 €     8.83 €
Numéro de carte client : 0000000000000
Votre achat vous rapporte: +530 pts
2026-05-30 18:34 Caisse 001 Trans
  Ce(s) produit(s) bénéficie(nt) d`une
      garantie légale de conformité
Sequence Number: 0001
";

    #[test]
    fn a_sports_store_ticket() {
        let r = parse_receipt(SPORT);
        assert_eq!(r.store.as_deref(), Some("SPORTS DU MOULIN"));
        assert_eq!(r.purchased_on, date(2026, 5, 30));
        assert_eq!(r.total_cents, Some(5297));
        assert_eq!(
            r.items,
            vec![
                item("SHORT RUNNING NOIR", 1.0, None, 2599),
                item("TAPIS DE YOGA", 1.0, None, 1999),
                item("GOURDE INOX 500ML", 1.0, None, 699),
            ]
        );
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    // The readings #1103 settled, one rule each.

    #[test]
    fn a_column_header_decides_what_the_amount_before_the_price_is() {
        // Unit price and count columns: `€` is a misread count, which 1,29
        // for 1,29 makes 1 and 0,75 for 4,50 leaves unreadable.
        let r = parse_receipt(
            "ENSEIGNE\nArticle P.U.EUR Qté EUR\nBatavia 1,29 ? 1,29 AT\nVIN ROUGE 0,75 € 4,50 A\n\
             TOTAL 5,79\n",
        );
        assert_eq!(r.items, vec![item("Batavia", 1.0, None, 129)]);
        assert_eq!(r.unreadable, vec!["VIN ROUGE 0,75 € 4,50 A"]);
        assert_eq!(r.total_mismatch, Some(450));
        // A capacity column: 0,75 is what the bottle holds, even where
        // 0,75 × 6 would give 4,50.
        let r = parse_receipt(
            "ENSEIGNE\nDésignation Cont. Prix\nVIN ROUGE 0,75 6 4,50 A\nTOTAL 4,50\n",
        );
        assert_eq!(r.items, vec![item("VIN ROUGE 0,75 6", 1.0, None, 450)]);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn without_a_column_header_only_a_count_that_gives_the_price_is_a_count() {
        // A whole number of one to three digits that gives the price is
        // the count; anything else after the amount makes it a capacity.
        let r = parse_receipt(
            "ENSEIGNE\nPoireaux 1,49 2 2,98 A\nVIN ROUGE 0,75 € 4,50 A\nBatavia 1,29 ? 1,29 AT\n\
             TOTAL 8,77\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("Poireaux", 2.0, None, 298),
                item("VIN ROUGE 0,75 €", 1.0, None, 450),
                item("Batavia 1,29 ?", 1.0, None, 129),
            ]
        );
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
        assert_eq!(r.total_mismatch, None);
        // A whole number that does not give the price is no count either:
        // the amount is a capacity — a pack's size and count included, and
        // a unit price equal to the price too.
        let r = parse_receipt(
            "ENSEIGNE\nBIERE 0,25 6 4,50 A\nBIERE BLONDE 0,33 6 5,10 A\nPoitrine 2,39 7 2,39 AT\n\
             TOTAL 11,99\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("BIERE 0,25 6", 1.0, None, 450),
                item("BIERE BLONDE 0,33 6", 1.0, None, 510),
                item("Poitrine 2,39 7", 1.0, None, 239),
            ]
        );
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
        assert_eq!(r.total_mismatch, None);
    }

    #[test]
    fn an_l_after_an_amount_is_a_litre_when_the_total_agrees() {
        let text = "ENSEIGNE\nPAIN 1,00\nVIN 0,75 L\n4,50\nTOTAL 5,50\n";
        let r = parse_receipt(text);
        assert_eq!(
            r.items,
            vec![
                item("PAIN", 1.0, None, 100),
                item("VIN 0,75 L", 1.0, None, 450)
            ]
        );
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
        assert_eq!(r.total_mismatch, None);
        // Else a VAT code, the total agreeing or not, or missing.
        for text in [
            text.replace("5,50", "1,75"),
            text.replace("5,50", "9,99"),
            text.replace("TOTAL 5,50\n", ""),
        ] {
            let r = parse_receipt(&text);
            assert_eq!(
                r.items,
                vec![item("PAIN", 1.0, None, 100), item("VIN", 1.0, None, 75)],
                "{text}"
            );
            assert_eq!(r.unreadable, vec!["4,50"], "{text}");
        }
    }

    #[test]
    fn a_card_discount_comes_off_the_ticket_not_an_article() {
        // `CARTE` names no article, even `CARTE D'OR`: the discount is the
        // ticket's, and the total still agrees with the articles.
        for text in [
            "ENSEIGNE\nCARTE D'OR VANILLE 4,50\nREMISE CARTE -0,20\nTOTAL 4,30\n",
            "ENSEIGNE\nREMISE CARTE FIDELITE -0,20\nCARTE D'OR VANILLE 4,50\nTOTAL 4,30\n",
            "ENSEIGNE\nPAIN 1,00\nBIERE 0,25 6 4,50 A\nREMISE CARTE -0,20\nTOTAL 5,30\n",
        ] {
            let r = parse_receipt(text);
            assert_eq!(r.ticket_discount_cents, -20, "{text}");
            assert!(
                !r.unreadable.iter().any(|l| l.starts_with("REMISE")),
                "{text}: {:?}",
                r.unreadable
            );
        }
        let r =
            parse_receipt("ENSEIGNE\nCARTE D'OR VANILLE 4,50\nREMISE CARTE -0,20\nTOTAL 4,30\n");
        assert_eq!(r.items, vec![item("CARTE D'OR VANILLE", 1.0, None, 450)]);
        assert_eq!(r.total_mismatch, None);
    }

    #[test]
    fn the_total_after_promotions_is_the_total() {
        let r = parse_receipt(
            "ENSEIGNE\nPoireaux 2,98 A\nRem Poireaux -0,30\nTOTAL APRES PROMOTIONS 2,68\n\
             CB 2,68\n",
        );
        assert_eq!(r.total_cents, Some(268));
        assert_eq!(r.items, vec![item("Poireaux", 1.0, None, 268)]);
        assert_eq!(r.total_mismatch, None);
        // A total of the promotions themselves is still not the total.
        let r = parse_receipt("ENSEIGNE\nPoireaux 2,98 A\nTotal promotions 0,30\nTOTAL 2,98\n");
        assert_eq!(r.total_cents, Some(298));
    }

    #[test]
    fn a_greeting_banner_is_not_the_store() {
        for (text, store) in [
            (
                "BIENVENUE\nHYPER DES TILLEULS\nPAIN 1,00\nTOTAL 1,00\n",
                Some("HYPER DES TILLEULS"),
            ),
            (
                "Bienvenue chez nous\nMARCHE DISCOUNT\nPAIN 1,00\nTOTAL 1,00\n",
                Some("MARCHE DISCOUNT"),
            ),
            ("BONJOUR\nPAIN 1,00\nTOTAL 1,00\n", None),
            ("DUPLICATA\nPAIN 1,00\nTOTAL 1,00\n", None),
        ] {
            let r = parse_receipt(text);
            assert_eq!(r.store.as_deref(), store, "{text}");
            assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)], "{text}");
        }
    }

    #[test]
    fn a_name_in_capitals_without_its_price_is_reported_unless_the_total_vouches() {
        // Read as a department title, it is dropped only when the total
        // agrees with the articles; missing or disagreeing, it is reported.
        let text = "ENSEIGNE\nPAIN 1.00\nFROMAGE RAPE\nCAFE MOULU\n3.45\nTOTAL 4.45\n";
        let r = parse_receipt(text);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
        for text in [
            text.replace("TOTAL 4.45\n", ""),
            text.replace("4.45", "6.45"),
        ] {
            let r = parse_receipt(&text);
            assert_eq!(
                r.items,
                vec![
                    item("PAIN", 1.0, None, 100),
                    item("CAFE MOULU", 1.0, None, 345)
                ],
                "{text}"
            );
            assert_eq!(r.unreadable, vec!["FROMAGE RAPE"], "{text}");
        }
    }

    #[test]
    fn a_name_in_capitals_before_the_first_article_is_reported_unless_the_total_vouches() {
        let text = "MAGASIN\nFROMAGE RAPE\nCAFE MOULU\n3,45\nTOTAL 3,45\n";
        let r = parse_receipt(text);
        assert_eq!(r.items, vec![item("CAFE MOULU", 1.0, None, 345)]);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
        let r = parse_receipt(&text.replace("TOTAL 3,45\n", ""));
        assert_eq!(r.items, vec![item("CAFE MOULU", 1.0, None, 345)]);
        assert_eq!(r.unreadable, vec!["FROMAGE RAPE"]);
    }

    #[test]
    fn a_name_in_capitals_before_an_article_priced_on_its_line_is_reported_unless_the_total_vouches(
    ) {
        // The first article carries its price on its own line: the name
        // above it is no less a heading or an article that lost its price.
        let text = "MAXI\nFROMAGE RAPE\nCAFE MOULU 3,45\nTOTAL 3,45\n";
        let r = parse_receipt(text);
        assert_eq!(r.items, vec![item("CAFE MOULU", 1.0, None, 345)]);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
        for text in [
            text.replace("TOTAL 3,45\n", ""),
            text.replace("TOTAL 3,45", "TOTAL 5,45"),
        ] {
            let r = parse_receipt(&text);
            assert_eq!(r.items, vec![item("CAFE MOULU", 1.0, None, 345)], "{text}");
            assert_eq!(r.unreadable, vec!["FROMAGE RAPE"], "{text}");
        }
        // A header line in mixed case is not read as one: it stays dropped.
        let r = parse_receipt("MAXI\nRue de la Paix\nCAFE MOULU 3,45\n");
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_date_out_of_range_is_still_no_store_nor_article() {
        // Shaped as a date, a line is left out whatever its year: it is
        // only not the purchase's date.
        let r = parse_receipt("Le 06/05/1998 10:12\nENSEIGNE\nPAIN 1,00\nTOTAL 1,00\n");
        assert_eq!(r.store.as_deref(), Some("ENSEIGNE"));
        assert_eq!(r.purchased_on, None);
        let r = parse_receipt("ENSEIGNE\nPAIN 1,00\nDate 12/03/1026 caisse\n2,00\nTOTAL 1,00\n");
        assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)]);
        assert_eq!(r.purchased_on, None);
    }

    #[test]
    fn a_date_is_read_from_2000_to_next_year() {
        assert_eq!(find_date("01/02/2000", 2027), date(2000, 2, 1));
        assert_eq!(find_date("31/12/2027", 2027), date(2027, 12, 31));
        assert_eq!(find_date("01/02/1999", 2027), None);
        assert_eq!(find_date("01/01/2028", 2027), None);
        assert_eq!(find_date("1234-05-06", 2027), None);
        assert_eq!(find_date("9999-05-06", 2027), None);
        // Four digits are the year as printed, never two in the 2000s.
        assert_eq!(find_date("0026-05-06", 2027), None);
        // Two digits past next year read no date either.
        assert_eq!(find_date("26-05-30", 2027), None);
        // The ticket's first date in range wins.
        let r = parse_receipt("ENSEIGNE\n0000-01-01\n06/05/1998\n12/03/2026\n");
        assert_eq!(r.purchased_on, date(2026, 3, 12));
    }

    /// A Belgian supermarket ticket (#1124): the count, the unit price and
    /// the amount in columns after the name, departments and their
    /// sub-totals between stars.
    const COUNT_COLUMNS: &str = "\
ENSEIGNE
 Description              Qté. P.pc/kg     Montant
                                     EUR       EUR
*** ALIMENTAIRE ***
 FIESTA COLA 1,5L            2      0,79      1,58
 AOP CAR MOZZA.BUFF          1      1,65      1,65
 MELON GALIA (800G)          1      2,49      2,49
*** S/Total ALIMENTAIRE ***                    5,72
*** NON ALIMENTAIRE ***
 CURE-DENTS X600             1      0,99      0,99
*** S/Total NON ALIMENTAIRE ***               0,99
       Total                                   6,71
";

    #[test]
    fn a_count_before_a_unit_price_is_read_under_its_column_header() {
        assert_eq!(
            column_header("Description Qté. P.pc/kg Montant"),
            Some(Columns::CountUnitPrice)
        );
        // A unit price before the count keeps its own order.
        assert_eq!(
            column_header("Article P.U.EUR Qté EUR"),
            Some(Columns::UnitPriceCount)
        );
        let r = parse_receipt(COUNT_COLUMNS);
        assert_eq!(r.store.as_deref(), Some("ENSEIGNE"));
        assert_eq!(r.total_cents, Some(671));
        assert_eq!(
            r.items,
            vec![
                item("FIESTA COLA 1,5L", 2.0, None, 158),
                item("AOP CAR MOZZA.BUFF", 1.0, None, 165),
                // The size between brackets stays in the name, for the
                // recognition of the pack size.
                item("MELON GALIA (800G)", 1.0, None, 249),
                item("CURE-DENTS X600", 1.0, None, 99),
            ]
        );
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn the_carrefour_ticket_of_the_corpus_agrees_with_its_total() {
        let r = parse_receipt(include_str!(
            "../../tests/fixtures/receipts/corpus/carrefour-market-2026-07-14.txt"
        ));
        assert_eq!(r.items.len(), 8, "{:?}", r.items);
        assert_eq!(r.total_cents, Some(1529));
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_count_that_does_not_give_the_amount_is_not_guessed() {
        // 3 x 1,42 is no 2,84: the amount is the price, the count unknown.
        let r = parse_receipt(
            "ENSEIGNE\nDescription Qté. P.pc/kg Montant\nCAR OLIVES VERTES 3 1,42 2,84\n\
             Total 2,84\n",
        );
        assert_eq!(r.items, vec![item("CAR OLIVES VERTES", 1.0, None, 284)]);
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_misread_amount_is_not_read_back_under_a_count_column_first() {
        // `1,50 2` is a unit price and a count in the other order only: the
        // count first, nothing tells what the misread `X9` was.
        let r = parse_receipt(
            "ENSEIGNE\nDescription Qté. P.pc/kg Montant\nPAIN BLANC 1,50 2 X9\nTotal 3,00\n",
        );
        assert!(r.items.is_empty(), "{:?}", r.items);
    }

    #[test]
    fn a_card_number_between_stars_is_still_reported() {
        assert_eq!(starred("**** **** **** 1234"), None);
        let r = parse_receipt("ENSEIGNE\nPAIN 1,00\n**** **** **** 1234\nTotal 1,00\n");
        assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)]);
        assert_eq!(r.unreadable, vec!["**** **** **** 1234".to_string()]);
    }

    #[test]
    fn a_department_between_stars_is_neither_article_nor_unreadable() {
        // Even when the total says an article is missing.
        let r = parse_receipt(
            "ENSEIGNE\n*** ALIMENTAIRE ***\nPAIN 1,00\n*** NON ALIMENTAIRE ***\n\
             LESSIVE 6,20\nTotal 9,99\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("PAIN", 1.0, None, 100),
                item("LESSIVE", 1.0, None, 620)
            ]
        );
        assert_eq!(r.total_mismatch, Some(279));
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_department_sub_total_between_stars_is_neither_article_nor_total() {
        let r = parse_receipt(
            "ENSEIGNE\nPAIN 1,00\n*** S/Total ALIMENTAIRE ***   1,00\nLESSIVE 6,20\n\
             *** S/Total NON ALIMENTAIRE *** 6,20\nTotal 7,20\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("PAIN", 1.0, None, 100),
                item("LESSIVE", 1.0, None, 620)
            ]
        );
        assert_eq!(r.total_cents, Some(720));
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_line_between_stars_keeps_what_its_amount_says() {
        // A total between stars is still the total; a line of stars alone
        // or a card number is no department (see also
        // `a_card_number_between_stars_is_still_reported`).
        let r = parse_receipt("ENSEIGNE\nPAIN 1,00\n*** TOTAL *** 1,00\nLAIT 0,95\n");
        assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)]);
        assert_eq!(r.total_cents, Some(100));
        assert_eq!(
            starred("*** S/Total ALIMENTAIRE *** 14,30"),
            Some("S/Total ALIMENTAIRE 14,30".into())
        );
        assert_eq!(starred("*** ACTION PYREX***"), Some("ACTION PYREX".into()));
        assert_eq!(starred("**************"), None);
        assert_eq!(starred("************0000"), None);
        assert_eq!(starred("PAIN 1,00"), None);
    }

    #[test]
    fn a_line_with_its_vat_rate_reads_its_count_unit_price_and_total() {
        // `<name>  <count> TVA <rate> % <unit price> € <total> €` (#1125):
        // the rate is neither a count nor a price.
        let r = parse_receipt(
            "ENSEIGNE\nORANGE A JUS I 5/6         1 TVA 5.5 % 3.29 € 3.29 €\n\
             SACHET MAOCROQUI 2         1   TVA 20 % 1.99 € 1.99 €\n\
             EAU SOURC.GAZ.6X1L         2 TVA 5.5% 2.04 € 4.08 €\n\
             TOTAL 9.36 €\nTVA à 5.5 %   0.41 €\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("ORANGE A JUS I 5/6", 1.0, None, 329),
                item("SACHET MAOCROQUI 2", 1.0, None, 199),
                item("EAU SOURC.GAZ.6X1L", 2.0, None, 408),
            ]
        );
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_vat_rate_line_whose_count_does_not_give_its_total_is_reported() {
        let line = "EAU SOURC.GAZ.6X1L         3 TVA 5.5 % 2.04 € 4.08 €";
        let r = parse_receipt(&format!("ENSEIGNE\nPAIN 1,00\n{line}\nTOTAL 5.08 €\n"));
        assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)]);
        assert_eq!(r.unreadable, vec![line.to_string()]);
        // A VAT row has no name: it stays left out.
        let r = parse_receipt("ENSEIGNE\nPAIN 1,00\nTVA 5.5 % 0.95 € 0.05 €\nTOTAL 1,00\n");
        assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)]);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_department_title_above_an_article_is_reported_unless_the_total_vouches() {
        // A line of text alone, without a price, followed by an article
        // priced on its line: a department title, in any case (#1125).
        let text = "ENSEIGNE\nFruits\nORANGE A JUS 3,29\nDroguerie Parfumerie Hygiène\n\
                    BATONN.OUATES PPX 0,42\nÉpicerie sucrée\nSACHET MAOCROQUI 1,99\n\
                    TOTAL 5,70\n";
        let r = parse_receipt(text);
        assert_eq!(
            r.items,
            vec![
                item("ORANGE A JUS", 1.0, None, 329),
                item("BATONN.OUATES PPX", 1.0, None, 42),
                item("SACHET MAOCROQUI", 1.0, None, 199),
            ]
        );
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
        // The total disagreeing, either may be an article that lost its
        // price: both are reported.
        let r = parse_receipt(&text.replace("TOTAL 5,70", "TOTAL 7,70"));
        assert_eq!(r.items.len(), 3);
        assert_eq!(
            r.unreadable,
            vec!["Droguerie Parfumerie Hygiène", "Épicerie sucrée"]
        );
    }

    #[test]
    fn a_name_with_a_digit_above_an_article_is_reported_even_when_the_total_agrees() {
        // A misread price (`1,1O`) is no department title: the line is
        // reported, whatever the total says.
        let r = parse_receipt(
            "ENSEIGNE\nLAIT 1,15\nSALADE BATAVIA      1,1O\nPAIN DE MIE 1,89\nTOTAL 3,04\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("LAIT", 1.0, None, 115),
                item("PAIN DE MIE", 1.0, None, 189)
            ]
        );
        assert_eq!(r.total_mismatch, None);
        assert_eq!(r.unreadable, vec!["SALADE BATAVIA      1,1O"]);
    }

    #[test]
    fn the_total_before_benefits_is_not_the_total_and_a_benefit_comes_off_its_article() {
        // `Total hors avantages` is the total before the loyalty benefits;
        // a benefit below it names the article it comes off — the last one
        // so named — and `TOTAL` is the total (#1125).
        let r = parse_receipt(
            "ENSEIGNE\nPAIN MIE COMPLET C 1.55 €\nPAIN MIE COMPLET C 1.55 €\nEAU GAZ 2.04 €\n\
             Total hors avantages    5.14 €\n  PAIN MIE COMPLET C     0.47 €\n\
             TOTAL    4.67 €\n",
        );
        assert_eq!(r.total_cents, Some(467));
        assert_eq!(
            r.items,
            vec![
                item("PAIN MIE COMPLET C", 1.0, None, 155),
                item("PAIN MIE COMPLET C", 1.0, None, 108),
                item("EAU GAZ", 1.0, None, 204),
            ]
        );
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_benefit_that_names_no_article_or_exceeds_it_is_reported() {
        for benefit in ["  CAFE MOULU     0.47 €", "  EAU GAZ     3.00 €"] {
            let text = format!(
                "ENSEIGNE\nPAIN 1.55 €\nEAU GAZ 2.04 €\nTotal hors avantages 3.59 €\n\
                 {benefit}\nTOTAL 3.12 €\n"
            );
            let r = parse_receipt(&text);
            assert_eq!(
                r.items,
                vec![
                    item("PAIN", 1.0, None, 155),
                    item("EAU GAZ", 1.0, None, 204)
                ],
                "{text}"
            );
            assert_eq!(r.total_cents, Some(312), "{text}");
            assert_eq!(r.unreadable, vec![benefit.trim().to_string()], "{text}");
        }
    }

    /// `rows` as `pdftotext -layout` prints a page in two columns: each
    /// left text padded to `RIGHT`, then the right text.
    fn two_columns(rows: &[(&str, &str)]) -> String {
        const RIGHT: usize = 57;
        rows.iter()
            .map(|(left, right)| {
                let pad = RIGHT.saturating_sub(left.chars().count());
                format!("{left}{}{right}\n", " ".repeat(pad))
                    .trim_end()
                    .to_string()
                    + "\n"
            })
            .collect()
    }

    #[test]
    fn the_right_column_of_a_page_in_two_columns_is_left_out() {
        // A card slip printed beside the ticket (#1125): its lines are
        // neither articles, nor unreadable, nor the store.
        let text = two_columns(&[
            ("", "       FACTURETTE PAIEMENT"),
            ("ENSEIGNE", "    CARTE BANCAIRE"),
            ("", "BANQUE TIERCE"),
            ("", "SUPERMARCHE EXEMPLE"),
            ("", "MONTANT"),
            ("", "  4,67 EUR"),
            ("Fruits", "DEBIT"),
            (
                "ORANGE A JUS         1 TVA 5.5 % 3.29 € 3.29 €",
                "     A CONSERVER",
            ),
            ("", "Vous avez obtenu : 1 timbre"),
            ("Épicerie sucrée", "N° visite: 7"),
            (
                "SACHET MAOCROQUI   1 TVA 20 % 1.38 € 1.38 €",
                "Pour votre santé, mangez",
            ),
            ("", "légumes par jour."),
            ("TOTAL                     4.67 €", ""),
        ]);
        let r = parse_receipt(&text);
        assert_eq!(r.store.as_deref(), Some("ENSEIGNE"), "{text}");
        assert_eq!(
            r.items,
            vec![
                item("ORANGE A JUS", 1.0, None, 329),
                item("SACHET MAOCROQUI", 1.0, None, 138),
            ],
            "{text}"
        );
        assert_eq!(r.total_cents, Some(467));
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
        assert_eq!(right_column(&text.lines().collect::<Vec<_>>()), Some(57));
    }

    #[test]
    fn a_page_in_one_wide_column_is_read_whole() {
        // An address block on the right of a wide page reads as a right
        // column; the prices beyond its edge tell it is none: the ticket
        // read whole agrees with its total, read cut it does not.
        let text = two_columns(&[
            ("ENSEIGNE", "M. CLIENT"),
            ("", "RUE DES LILAS"),
            ("", "VILLE EXEMPLE"),
            ("", "75000 PARIS"),
            ("PAIN", "     1,00"),
            ("LAIT", "     0,95"),
            ("TOTAL", "     1,95"),
        ]);
        assert_eq!(right_column(&text.lines().collect::<Vec<_>>()), Some(57));
        let r = parse_receipt(&text);
        assert_eq!(
            r.items,
            vec![item("PAIN", 1.0, None, 100), item("LAIT", 1.0, None, 95)],
            "{text}"
        );
        assert_eq!(r.total_mismatch, None);
        // A ticket without text that far right has no right column.
        assert_eq!(right_column(&HYPER.lines().collect::<Vec<_>>()), None);
    }

    #[test]
    fn a_wide_page_whose_total_disagrees_or_is_missing_is_not_read_cut() {
        // An address block on the right of a page in one column, and the
        // total wrong or missing: neither reading agrees, and the cut one
        // would lose the prices and the total — the ticket is read whole.
        let rows: &[(&str, &str)] = &[
            ("ENSEIGNE", "M. CLIENT"),
            ("", "RUE DES LILAS"),
            ("", "VILLE EXEMPLE"),
            ("", "75000 PARIS"),
            ("PAIN", "     1,00"),
            ("LAIT", "     0,95"),
            ("BEURRE", "     2,10"),
        ];
        for total in [Some("     9,99"), None] {
            let mut rows = rows.to_vec();
            if let Some(total) = total {
                rows.push(("TOTAL", total));
            }
            let text = two_columns(&rows);
            let r = parse_receipt(&text);
            assert_eq!(
                r.items,
                vec![
                    item("PAIN", 1.0, None, 100),
                    item("LAIT", 1.0, None, 95),
                    item("BEURRE", 1.0, None, 210),
                ],
                "{text}"
            );
            assert_eq!(r.total_cents, total.map(|_| 999), "{text}");
        }
    }

    /// A page whose right column is an address block, then `rows`.
    fn beside_an_address(rows: &[(&'static str, &'static str)]) -> String {
        let mut page = vec![
            ("ENSEIGNE", "FACTURETTE PAIEMENT"),
            ("", "BANQUE TIERCE"),
            ("", "SUPERMARCHE EXEMPLE"),
            ("", "VILLEBOURG EST"),
        ];
        page.extend_from_slice(rows);
        two_columns(&page)
    }

    #[test]
    fn a_page_read_whole_that_agrees_wins_over_a_cut_one_that_does_not() {
        // Cut, the milk keeps its article and the ticket its total, but its
        // price past the edge is lost: only the page read whole agrees.
        let text = beside_an_address(&[
            ("PAIN 1,00", ""),
            ("LAIT  0,95", "1,95"),
            ("TOTAL 2,95", ""),
        ]);
        let r = parse_receipt(&text);
        assert_eq!(
            r.items,
            vec![
                item("PAIN", 1.0, None, 100),
                item("LAIT 0,95", 1.0, None, 195)
            ],
            "{text}"
        );
        assert_eq!(r.total_mismatch, None, "{text}");
    }

    #[test]
    fn neither_reading_agreeing_the_one_that_keeps_the_total_wins() {
        // Cut, the total loses its amount: the page is read whole, total
        // and all, though it disagrees with the articles.
        let text = beside_an_address(&[("PAIN 1,00", ""), ("LAIT 0,95", ""), ("TOTAL", "9,99")]);
        let r = parse_receipt(&text);
        assert_eq!(r.items.len(), 2, "{text}");
        assert_eq!(r.total_cents, Some(999), "{text}");
    }

    #[test]
    fn neither_reading_agreeing_the_cut_one_wins_with_as_many_articles() {
        // The total misread, both readings give the same articles: the cut
        // one, without the card slip, names the store.
        let text = beside_an_address(&[("PAIN 1,00", ""), ("LAIT 0,95", ""), ("TOTAL 9,99", "")]);
        let r = parse_receipt(&text);
        assert_eq!(
            r.items,
            vec![item("PAIN", 1.0, None, 100), item("LAIT", 1.0, None, 95)],
            "{text}"
        );
        assert_eq!(r.total_cents, Some(999), "{text}");
        assert_eq!(r.store.as_deref(), Some("ENSEIGNE"), "{text}");
    }

    #[test]
    fn a_right_column_needs_three_lines_and_a_gap_of_two_spaces() {
        // Two lines alone that far right make no column.
        let page = two_columns(&[
            ("ENSEIGNE", ""),
            ("", "RUE DES LILAS"),
            ("", "VILLE EXEMPLE"),
        ]);
        assert_eq!(right_column(&page.lines().collect::<Vec<_>>()), None);
        // A word past the edge one space from the text before it continues
        // that text; two spaces part a column.
        assert_eq!(
            left_of("PAIN DE MIE COMPLET 1,55", 10),
            "PAIN DE MIE COMPLET 1,55"
        );
        assert_eq!(left_of("PAIN 1,55   DEBIT", 10), "PAIN 1,55   ");
        assert_eq!(left_of("PAIN 1,55  DEBIT", 10), "PAIN 1,55  ");
        assert_eq!(left_of("            DEBIT", 10), "            ");
    }

    #[test]
    fn the_match_ticket_of_the_corpus_agrees_with_its_total() {
        let r = parse_receipt(include_str!(
            "../../tests/fixtures/receipts/corpus/match-2026-12-09.txt"
        ));
        assert_eq!(r.items.len(), 6, "{:?}", r.items);
        assert_eq!(r.total_cents, Some(1037));
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_courtesy_line_is_left_out_only_without_an_article_price() {
        // `MERCI` opens a brand's name as well as a thank-you (#1127): with
        // a price, the line is an article.
        let text = "ENSEIGNE\nMERCI FARINE DE BLE       0,96 EUR A\nPAIN 1,00\n\
                    MERCI DE VOTRE VISITE\nBONNE JOURNEE\nA BIENTOT\nTOTAL 1,96\n";
        let r = parse_receipt(text);
        assert_eq!(
            r.items,
            vec![
                item("MERCI FARINE DE BLE", 1.0, None, 96),
                item("PAIN", 1.0, None, 100),
            ]
        );
        assert_eq!(r.total_mismatch, None);
        // Without a price, among the articles, it is neither an article nor
        // unreadable.
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_loyalty_stamp_line_is_neither_an_article_nor_unreadable() {
        let text = "ENSEIGNE\nPAIN 1,00\n      1   10E=1Vignette\n\
                    1   Total Vign. GALIMARD\nVIGNETTES OFFERTES 2\nTOTAL 1,00\n";
        let r = parse_receipt(text);
        assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)]);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
        assert_eq!(r.total_mismatch, None);
        // With an article's price, a vignette is an article.
        let r = parse_receipt("ENSEIGNE\nVIGNETTE AUTOROUTE 40,00\nTOTAL 40,00\n");
        assert_eq!(r.items, vec![item("VIGNETTE AUTOROUTE", 1.0, None, 4000)]);
    }

    #[test]
    fn an_address_is_never_the_store() {
        for (text, store) in [
            // A business park, a postal code: no store.
            (
                "Parc d'Activite Centre\n00000 VILLE-EST\nTel: 00.00.00.00.00\nPAIN 1,00\n",
                None,
            ),
            (
                "12 RUE DES LILAS\nHYPER DES TILLEULS\nPAIN 1,00\n",
                Some("HYPER DES TILLEULS"),
            ),
            ("Avenue de la Gare\nFR00000 VILLEBOURG\nPAIN 1,00\n", None),
            (
                "ZI DU MOULIN\nCENTRE COMMERCIAL DES PINS\nMARCHE DISCOUNT\nPAIN 1,00\n",
                Some("MARCHE DISCOUNT"),
            ),
        ] {
            let r = parse_receipt(text);
            assert_eq!(r.store.as_deref(), store, "{text}");
            assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)], "{text}");
            assert!(r.unreadable.is_empty(), "{text}: {:?}", r.unreadable);
        }
    }

    #[test]
    fn a_payment_mention_is_never_the_store() {
        let r = parse_receipt("FACTURETTE PAIEMENT\nENSEIGNE\nPAIN 1,00\nTOTAL 1,00\n");
        assert_eq!(r.store.as_deref(), Some("ENSEIGNE"));
        let r = parse_receipt("FACTURETTE\nPAIN 1,00\nTOTAL 1,00\n");
        assert_eq!(r.store, None);
    }

    #[test]
    fn the_site_of_the_ticket_names_a_store_its_header_does_not() {
        let text = "Parc d'Activite Centre\n00000 VILLE-EST\nPAIN 1,00\nTOTAL 1,00\n\
                    MERCI DE VOTRE VISITE\n  www.intermarche-villeest.com\n";
        let r = parse_receipt(text);
        assert_eq!(r.store.as_deref(), Some("Intermarche"));
        // A name in the header stands: the site may be the group's.
        let r = parse_receipt("LEROY MERLIN 000\nwww.leroymerlin.fr\nPAIN 1,00\nTOTAL 1,00\n");
        assert_eq!(r.store.as_deref(), Some("LEROY MERLIN 000"));
        // A site without a name in it names none.
        let r = parse_receipt("PAIN 1,00\nTOTAL 1,00\nwww.\n");
        assert_eq!(r.store, None);
    }

    #[test]
    fn a_supermarket_named_in_a_sentence_is_the_store() {
        let text = "Bonjour Madame Lambert\nVillebourg Est\n\
                    dans votre supermarché Match de\nVILLEBOURG-EST\nPAIN 1,00\nTOTAL 1,00\n";
        let r = parse_receipt(text);
        assert_eq!(r.store.as_deref(), Some("Match"));
        assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)]);
        // A header that holds the name stands, more precise.
        let r = parse_receipt("SUPERMARCHE MATCH VILLEBOURG\nPAIN 1,00\nTOTAL 1,00\n");
        assert_eq!(r.store.as_deref(), Some("SUPERMARCHE MATCH VILLEBOURG"));
        // No known brand after the word: a lower-case word, a stop word, a
        // sign.
        for tail in [
            "de nos supermarchés, vous pouvez",
            "Votre supermarché >",
            "HYPERMARCHE DES TILLEULS",
            "votre supermarché vous remercie",
        ] {
            let r = parse_receipt(&format!("ENSEIGNE\nPAIN 1,00\nTOTAL 1,00\n{tail}\n"));
            assert_eq!(r.store.as_deref(), Some("ENSEIGNE"), "{tail}");
        }
    }

    #[test]
    fn the_intermarche_ticket_of_the_corpus_agrees_with_its_total() {
        let r = parse_receipt(include_str!(
            "../../tests/fixtures/receipts/corpus/intermarche-2026-12-05.txt"
        ));
        assert_eq!(r.items.len(), 9, "{:?}", r.items);
        assert_eq!(r.items[0], item("MERCI FARINE DE BLE", 1.0, None, 96));
        // Four identical lines stay four articles.
        let pyros = r.items.iter().filter(|i| i.label == "PYROS B.NRJ POMME CA");
        assert_eq!(pyros.count(), 4);
        assert_eq!(r.total_cents, Some(1935));
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
        assert_eq!(r.store.as_deref(), Some("Intermarche"));
    }

    #[test]
    fn the_match_ticket_of_the_corpus_names_its_store() {
        let r = parse_receipt(include_str!(
            "../../tests/fixtures/receipts/corpus/match-2026-12-09.txt"
        ));
        assert_eq!(r.store.as_deref(), Some("Match"));
    }

    #[test]
    fn a_supermarket_sentence_names_the_store_only_with_a_known_brand() {
        // A word after `SUPERMARCHE` that is no known brand leaves the
        // header's name, in capitals as in lower case.
        for tail in [
            "VOTRE SUPERMARCHE VOUS REMERCIE",
            "SUPERMARCHE OUVERT LE DIMANCHE",
            "SUPERMARCHE ET DRIVE",
            "Votre supermarché Ouvert le dimanche",
        ] {
            let r = parse_receipt(&format!("CASINO\nPAIN 1,00\nTOTAL 1,00\n{tail}\n"));
            assert_eq!(r.store.as_deref(), Some("CASINO"), "{tail}");
        }
        // A known brand replaces a header that does not hold it, in
        // capitals as in lower case.
        for (tail, store) in [
            ("SUPERMARCHE MATCH", "MATCH"),
            ("dans votre hypermarché Intermarché de", "Intermarché"),
        ] {
            let r = parse_receipt(&format!("VILLEBOURG EST\nPAIN 1,00\nTOTAL 1,00\n{tail}\n"));
            assert_eq!(r.store.as_deref(), Some(store), "{tail}");
        }
    }

    #[test]
    fn a_vignette_named_above_its_count_is_an_article() {
        let r = parse_receipt("ENSEIGNE\nVIGNETTE AUTOROUTE\n1 x 40,00  40,00\nTOTAL 40,00\n");
        assert_eq!(r.items, vec![item("VIGNETTE AUTOROUTE", 1.0, None, 4000)]);
        assert_eq!(r.total_mismatch, None);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_name_followed_by_a_postal_code_stays_the_store() {
        for (text, store) in [
            (
                "LEROY MERLIN 12345\nVille-Est\nPAIN 1,00\n",
                "LEROY MERLIN 12345",
            ),
            ("SUPER U 35000 RENNES\nPAIN 1,00\n", "SUPER U 35000 RENNES"),
        ] {
            let r = parse_receipt(text);
            assert_eq!(r.store.as_deref(), Some(store), "{text}");
        }
        // A postal code opening the line, with its town alone, is an
        // address.
        let r = parse_receipt("00000 VILLE-EST\nPAIN 1,00\n");
        assert_eq!(r.store, None);
    }

    // -- #1151: the leftovers of #1127, #1125 and #1124 ---------------------

    #[test]
    fn a_courtesy_word_above_a_price_alone_names_an_article() {
        // `MERCI` and words, without a price, the price alone on the next
        // line: an article, wherever it stands (#1151).
        for (text, store) in [
            (
                "ENSEIGNE\nPAIN 1,00\nMERCI FARINE DE BLE\n0,96 EUR A\nTOTAL 1,96\n",
                Some("ENSEIGNE"),
            ),
            (
                "ENSEIGNE\nMERCI FARINE DE BLE\n   0,96\nPAIN 1,00\nTOTAL 1,96\n",
                Some("ENSEIGNE"),
            ),
            // Before any name of the header, still no store.
            ("MERCI FARINE DE BLE\n0,96\nPAIN 1,00\nTOTAL 1,96\n", None),
        ] {
            let r = parse_receipt(text);
            let mut items = vec![
                item("MERCI FARINE DE BLE", 1.0, None, 96),
                item("PAIN", 1.0, None, 100),
            ];
            if text.find("PAIN") < text.find("MERCI") {
                items.reverse();
            }
            assert_eq!(r.items, items, "{text}");
            assert_eq!(r.store.as_deref(), store, "{text}");
            assert_eq!(r.total_mismatch, None, "{text}");
            assert!(r.unreadable.is_empty(), "{text}: {:?}", r.unreadable);
        }
    }

    #[test]
    fn a_courtesy_line_above_anything_but_a_price_alone_is_left_out() {
        // A thank-you above an article, above a name: left out.
        let r =
            parse_receipt("ENSEIGNE\nPAIN 1,00\nMERCI DE VOTRE VISITE\nLAIT 0,95\nTOTAL 1,95\n");
        assert_eq!(
            r.items,
            vec![item("PAIN", 1.0, None, 100), item("LAIT", 1.0, None, 95)]
        );
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
        // `MERCI` alone names nothing, nor does another courtesy phrase:
        // the amount below it is reported, never dropped.
        for courtesy in ["MERCI", "BONNE JOURNEE", "A BIENTOT"] {
            let text = format!("ENSEIGNE\nPAIN 1,00\n{courtesy}\n0,96\nTOTAL 1,96\n");
            let r = parse_receipt(&text);
            assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)], "{text}");
            assert_eq!(r.unreadable, vec!["0,96"], "{text}");
        }
    }

    #[test]
    fn a_stamp_line_between_an_article_and_its_count_is_reported() {
        // The count gives the price of the article above the stamp line:
        // it is that article's, and the stamp line is reported (#1151).
        let r = parse_receipt(
            "ENSEIGNE\nPAIN DE MIE 2,00\n10E=1Vignette\n2 x 1,00  2,00\nTOTAL 2,00\n",
        );
        assert_eq!(r.items, vec![item("PAIN DE MIE", 2.0, None, 200)]);
        assert_eq!(r.unreadable, vec!["10E=1Vignette"]);
        assert_eq!(r.total_mismatch, None);
        // A count that does not give it: the vignette above is an article.
        let r = parse_receipt(
            "ENSEIGNE\nPAIN 1,00\nVIGNETTE AUTOROUTE\n1 x 40,00  40,00\nTOTAL 41,00\n",
        );
        assert_eq!(
            r.items,
            vec![
                item("PAIN", 1.0, None, 100),
                item("VIGNETTE AUTOROUTE", 1.0, None, 4000)
            ]
        );
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_stamp_line_heading_the_ticket_is_never_the_store() {
        // Above a count, before any name: reported, and the store is the
        // name below it (#1151).
        let r = parse_receipt("VIGNETTE\n1 x 2,00\nENSEIGNE\nPAIN 1,00\nTOTAL 1,00\n");
        assert_eq!(r.store.as_deref(), Some("ENSEIGNE"));
        assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)]);
        assert_eq!(r.unreadable.first().map(String::as_str), Some("VIGNETTE"));
        // Without a count below it, it is left out, as anywhere.
        let r = parse_receipt("10E=1Vignette\nENSEIGNE\nPAIN 1,00\nTOTAL 1,00\n");
        assert_eq!(r.store.as_deref(), Some("ENSEIGNE"));
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
    }

    #[test]
    fn a_supermarket_sentence_reads_its_brand_without_its_punctuation() {
        for (tail, store) in [
            ("dans votre supermarché Match, merci", "Match"),
            ("SUPERMARCHE MATCH.", "MATCH"),
            ("Votre hypermarché Cora !", "Cora"),
        ] {
            let r = parse_receipt(&format!("VILLEBOURG EST\nPAIN 1,00\nTOTAL 1,00\n{tail}\n"));
            assert_eq!(r.store.as_deref(), Some(store), "{tail}");
        }
    }

    #[test]
    fn a_supermarket_sentence_reads_a_brand_of_several_words() {
        for (tail, store) in [
            (
                "dans votre supermarché Carrefour Market de",
                "Carrefour Market",
            ),
            ("SUPERMARCHE SUPER U,", "SUPER U"),
            ("votre supermarché AD Delhaize vous remercie", "AD Delhaize"),
            ("votre hypermarché Géant Casino", "Géant Casino"),
            // The longest brand that the words make; else a shorter one.
            (
                "votre supermarché Carrefour Ouvert le dimanche",
                "Carrefour",
            ),
        ] {
            let r = parse_receipt(&format!("VILLEBOURG EST\nPAIN 1,00\nTOTAL 1,00\n{tail}\n"));
            assert_eq!(r.store.as_deref(), Some(store), "{tail}");
        }
        // The header that holds the brand's words stands.
        let r = parse_receipt(
            "CARREFOUR MARKET VILLEBOURG\nPAIN 1,00\nTOTAL 1,00\n\
             dans votre supermarché Carrefour Market de\n",
        );
        assert_eq!(r.store.as_deref(), Some("CARREFOUR MARKET VILLEBOURG"));
    }

    #[test]
    fn a_header_holds_a_brand_only_as_whole_words() {
        // `MATCHING` holds the letters of `MATCH`, not the word (#1151).
        let r = parse_receipt("MATCHING\nPAIN 1,00\nTOTAL 1,00\nSUPERMARCHE MATCH\n");
        assert_eq!(r.store.as_deref(), Some("MATCH"));
    }

    #[test]
    fn an_address_reads_whatever_the_case_of_its_postal_code_and_its_number_suffix() {
        for address in [
            "fr35000 RENNES",
            "Fr35000 Rennes",
            "12 BIS RUE DES LILAS",
            "12bis rue des Lilas",
            "3 TER AVENUE DE LA GARE",
            "3 PLACE VERTE",
            "PLACE DE LA GARE",
            "Parc d'Activite Centre",
            "PARC COMMERCIAL DES PINS",
            "ZONE COMMERCIALE NORD",
            "Zone Industrielle Est",
            "ZONE D'ACTIVITES DU MOULIN",
        ] {
            let text = format!("{address}\nENSEIGNE\nPAIN 1,00\nTOTAL 1,00\n");
            let r = parse_receipt(&text);
            assert_eq!(r.store.as_deref(), Some("ENSEIGNE"), "{address}");
        }
    }

    #[test]
    fn an_activity_zone_without_its_preposition_is_an_address() {
        for address in [
            "ZONE ACTIVITES LES PINS",
            "ZONE ACTIVITE NORD",
            "PARC ACTIVITES",
            "Parc Activite du Moulin",
        ] {
            let text = format!("{address}\nENSEIGNE\nPAIN 1,00\nTOTAL 1,00\n");
            let r = parse_receipt(&text);
            assert_eq!(r.store.as_deref(), Some("ENSEIGNE"), "{address}");
        }
    }

    #[test]
    fn a_name_that_opens_with_parc_place_or_zone_is_the_store() {
        // Without a street number or the words of an address after them,
        // they open a name (#1151).
        for name in ["PARC ASTERIX BOUTIQUE", "PLACE VERTE", "ZONE BIO"] {
            let r = parse_receipt(&format!("{name}\nPAIN 1,00\nTOTAL 1,00\n"));
            assert_eq!(r.store.as_deref(), Some(name), "{name}");
        }
    }

    #[test]
    fn the_site_of_the_ticket_reads_after_its_scheme() {
        for (site, store) in [
            ("https://www.intermarche-villeest.com", "Intermarche"),
            ("http://WWW.carrefour.fr/magasins", "Carrefour"),
            ("HTTPS://www.leclerc.fr", "Leclerc"),
        ] {
            let text = format!("00000 VILLE-EST\nPAIN 1,00\nTOTAL 1,00\n{site}\n");
            let r = parse_receipt(&text);
            assert_eq!(r.store.as_deref(), Some(store), "{site}");
        }
        let r = parse_receipt("PAIN 1,00\nTOTAL 1,00\nhttps://www.\n");
        assert_eq!(r.store, None);
    }

    #[test]
    fn a_vat_line_after_words_is_read_and_reported() {
        // `Base HT TVA 20 %` before the total names no article and gives
        // no count: it is reported, not dropped (#1125, #1151).
        let line = "Base HT TVA 20 % 0.83 € 0.17 €";
        let r = parse_receipt(&format!("ENSEIGNE\nPAIN 1,00\n{line}\nTOTAL 1,00\n"));
        assert_eq!(r.items, vec![item("PAIN", 1.0, None, 100)]);
        assert_eq!(r.unreadable, vec![line]);
        assert_eq!(r.total_mismatch, None);
    }
}
