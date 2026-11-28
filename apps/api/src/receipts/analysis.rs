//! An article of a till receipt as the import proposes it to the stock
//! (#1040): what the ticket printed (`parse::ReceiptItem`) and what its
//! label reads as (`recognise::Recognition`), joined into one stock line —
//! a name, a quantity and its unit — before the reception's rule proposes
//! a merge or a new line for it (`stocks::reception::plan`).

use manage_our_home_shared::validation::stocks::{normalize_unit, MAX_QUANTITY};

use crate::receipts::parse::ReceiptItem;
use crate::receipts::recognise::Recognition;

/// The quantity and unit an article enters the stock with:
///
/// - weighed or measured on the ticket (`0,432 kg x 3,90 €/kg`): what the
///   ticket weighed, in its unit;
/// - otherwise, a size printed in the label (`LAIT 1L`, `4X125G`, `X6`)
///   times the count the ticket gives (`2 x 1,25`): 2 × `LAIT 1L` is 2 L,
///   2 × `OEUFS X6` 12;
/// - otherwise the count alone.
///
/// The unit is the one the stock stores (`normalize_unit`): `unité` for a
/// count. A product past `MAX_QUANTITY` is no size at all: the count alone.
pub fn entry_quantity(item: &ReceiptItem, recognition: &Recognition) -> (f64, String) {
    if let Some(unit) = &item.unit {
        return (item.quantity, normalize_unit(unit));
    }
    match recognition.quantity {
        Some(size) if item.quantity * size <= MAX_QUANTITY => (
            item.quantity * size,
            normalize_unit(recognition.unit.as_deref().unwrap_or("")),
        ),
        _ => (item.quantity, normalize_unit("")),
    }
}

/// The name proposed for the stock line: the recognised one, or the label
/// as printed when the label was nothing but a quantity.
pub fn entry_name(item: &ReceiptItem, recognition: &Recognition) -> String {
    let name = recognition.name.trim();
    if name.is_empty() {
        item.label.clone()
    } else {
        name.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::receipts::recognise::Confidence;
    use manage_our_home_shared::validation::stocks::DEFAULT_UNIT;

    fn item(label: &str, quantity: f64, unit: Option<&str>) -> ReceiptItem {
        ReceiptItem {
            label: label.into(),
            quantity,
            unit: unit.map(str::to_string),
            price_cents: 100,
        }
    }

    fn read(name: &str, quantity: Option<f64>, unit: Option<&str>) -> Recognition {
        Recognition {
            name: name.into(),
            category: None,
            confidence: Confidence::None,
            quantity,
            unit: unit.map(str::to_string),
        }
    }

    #[test]
    fn a_weighed_article_enters_at_its_weight() {
        let entry = entry_quantity(
            &item("POMMES GOLDEN", 0.432, Some("kg")),
            &read("Pommes golden", None, None),
        );
        assert_eq!(entry, (0.432, "kg".to_string()));
    }

    #[test]
    fn the_weight_wins_over_a_size_in_the_label() {
        let entry = entry_quantity(
            &item("CAFE 250G", 0.5, Some("kg")),
            &read("Café", Some(250.0), Some("g")),
        );
        assert_eq!(entry, (0.5, "kg".to_string()));
    }

    #[test]
    fn a_size_in_the_label_is_multiplied_by_the_count() {
        let entry = entry_quantity(
            &item("LAIT DEMI ECR 1L", 2.0, None),
            &read("Lait demi écrémé", Some(1.0), Some("L")),
        );
        assert_eq!(entry, (2.0, "L".to_string()));
        let entry = entry_quantity(
            &item("YAOURT 4X125G", 1.0, None),
            &read("Yaourt", Some(500.0), Some("g")),
        );
        assert_eq!(entry, (500.0, "g".to_string()));
    }

    #[test]
    fn a_count_in_the_label_is_a_count_of_units() {
        let entry = entry_quantity(
            &item("OEUFS X6", 2.0, None),
            &read("Oeufs", Some(6.0), None),
        );
        assert_eq!(entry, (12.0, DEFAULT_UNIT.to_string()));
    }

    #[test]
    fn without_a_size_the_count_alone() {
        let entry = entry_quantity(&item("PAIN", 3.0, None), &read("Pain", None, None));
        assert_eq!(entry, (3.0, DEFAULT_UNIT.to_string()));
    }

    #[test]
    fn a_product_past_the_bound_is_the_count_alone() {
        let entry = entry_quantity(
            &item("EAU 1000L", 9999.0, None),
            &read("Eau", Some(MAX_QUANTITY), Some("L")),
        );
        assert_eq!(entry, (9999.0, DEFAULT_UNIT.to_string()));
        // At the bound, still the product.
        let entry = entry_quantity(
            &item("EAU", 1.0, None),
            &read("Eau", Some(MAX_QUANTITY), Some("L")),
        );
        assert_eq!(entry, (MAX_QUANTITY, "L".to_string()));
    }

    #[test]
    fn the_name_is_the_recognised_one_or_the_label() {
        let lait = item("LAIT DEMI ECR 1L", 1.0, None);
        assert_eq!(
            entry_name(&lait, &read("Lait demi écrémé", Some(1.0), Some("L"))),
            "Lait demi écrémé"
        );
        let bare = item("1L", 1.0, None);
        assert_eq!(entry_name(&bare, &read("  ", Some(1.0), Some("L"))), "1L");
    }
}
