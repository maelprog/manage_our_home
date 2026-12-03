//! The blocks a line entering the stock is written with, shared by the
//! reception of the groceries (`grocery_list::reception`, #472) and the
//! review of a till receipt (`stocks::review`, #1044): the wording of the
//! « add to the existing stock » choice, the choice itself, and the expiry
//! date with its shortcuts. The unit and the category's suggestions are
//! `stocks::new`'s (`combo_control`, `datalist`).
//!
//! Every field is numbered by its line (`mode.0`, `expires_on.0`…): one form
//! carries the whole lot, without JavaScript.

use manage_our_home_shared::dto::stocks::StockItemResponse;
use manage_our_home_shared::validation::stocks::{format_quantity, ReceptionMode};

use crate::app::html_escape;

use super::fmt_date;

/// The wording of the « add to the existing stock » choice for a line
/// apps/api proposes (`mode`, and the stock line a merge adds to); empty
/// when the proposal is a new line, which is then the only choice. A merge
/// without a stock line is one into the line an earlier article of the lot
/// creates.
pub(crate) fn merge_label(
    name: &str,
    mode: ReceptionMode,
    stock_item: Option<&StockItemResponse>,
) -> String {
    match (mode, stock_item) {
        (ReceptionMode::New, _) => String::new(),
        (ReceptionMode::Merge, Some(stock)) => {
            format!("Ajouter au stock existant ({})", stock_summary(stock))
        }
        (ReceptionMode::Merge, None) => {
            format!("Ajouter à la ligne « {name} » créée plus haut")
        }
    }
}

/// A stock line as the merge choice names it: what it holds, and its date.
pub(crate) fn stock_summary(stock: &StockItemResponse) -> String {
    let held = format_quantity(stock.quantity, &stock.unit);
    match stock.expires_on {
        Some(d) => format!("{held}, péremption le {}", fmt_date(d)),
        None => held,
    }
}

/// The choice between the existing stock line and a new one, for line `i`.
/// Without a merge label, a new line is the only choice: said, and sent in
/// a hidden field. Neither radio is checked when `mode` is `None` (a value
/// that came back unreadable): apps/api then applies its proposal.
/// `invalid` goes on the radio group as is: its `aria-invalid` and
/// `aria-describedby` when the choice is in error, else empty.
pub(crate) fn mode_choice(
    i: usize,
    merge_label: &str,
    mode: Option<ReceptionMode>,
    invalid: &str,
) -> String {
    let checked = |on: bool| if on { " checked" } else { "" };
    if merge_label.is_empty() {
        format!(
            r#"<input type="hidden" name="mode.{i}" value="new"/>
<p class="muted">Nouvelle ligne de stock</p>"#
        )
    } else {
        format!(
            r#"<div class="field" role="radiogroup" aria-label="Entrée en stock"{invalid}>
<label class="field inline"><input type="radio" name="mode.{i}" value="merge"{merge}/> {merge_label}</label>
<label class="field inline"><input type="radio" name="mode.{i}" value="new"{new}/> Nouvelle ligne de stock</label>
</div>"#,
            merge = checked(mode == Some(ReceptionMode::Merge)),
            new = checked(mode == Some(ReceptionMode::New)),
            merge_label = html_escape(merge_label),
        )
    }
}

/// The expiry date of line `i`, typed by hand or through the « +3 j »,
/// « +1 sem. », « +1 mois » shortcuts `enhance.js` puts after the label
/// (`data-expiry-shortcuts`, #404).
pub(crate) fn expiry_field(i: usize, value: &str) -> String {
    format!(
        r#"<label>Date de péremption
<input type="date" name="expires_on.{i}" value="{value}" data-expiry-shortcuts/>
</label>"#,
        value = html_escape(value),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_line_is_the_only_choice_and_says_so() {
        assert_eq!(merge_label("Lait", ReceptionMode::New, None), "");
        let html = mode_choice(3, "", Some(ReceptionMode::New), "");
        assert!(html.contains(r#"<input type="hidden" name="mode.3" value="new"/>"#));
        assert!(!html.contains("radio"));
    }

    #[test]
    fn a_merge_into_a_line_of_the_lot_names_it() {
        assert_eq!(
            merge_label("Lait <bio>", ReceptionMode::Merge, None),
            "Ajouter à la ligne « Lait <bio> » créée plus haut"
        );
        let html = mode_choice(0, "Ajouter à « <b> »", Some(ReceptionMode::Merge), "");
        assert!(html.contains(r#"name="mode.0" value="merge" checked/> Ajouter à « &lt;b&gt; »"#));
        assert!(html.contains(r#"name="mode.0" value="new"/>"#));
    }

    #[test]
    fn an_unreadable_mode_checks_neither_radio() {
        let html = mode_choice(1, "Ajouter au stock existant (1 L)", None, "");
        assert!(!html.contains("checked"));
    }

    #[test]
    fn the_expiry_field_is_numbered_and_carries_its_shortcuts() {
        assert_eq!(
            expiry_field(7, "2026-12-24\""),
            "<label>Date de péremption\n<input type=\"date\" name=\"expires_on.7\" value=\"2026-12-24&quot;\" data-expiry-shortcuts/>\n</label>"
        );
    }
}
