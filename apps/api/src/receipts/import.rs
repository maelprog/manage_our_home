//! `POST /groups/{id}/receipts/{receipt_id}/import` (#1041): the lines of a
//! till receipt, as the member corrected them, written to the stock and,
//! on request (`to_budget`), to the budget — all in one transaction, so an
//! import with a single bad line writes nothing.
//!
//! The stock as the reception writes it (`stocks::reception`): each line
//! merges into a stock line of the same name and unit, or makes one of its
//! own, planned by the same `plan`; any member may import, as any member
//! receives. A line that merges adds its quantity only: the stock line
//! keeps its name, its category and its date.
//!
//! The budget, with `to_budget`: one expense per line priced above 0
//! (arbitrage of 2026-11-28), dated the day the ticket was read for
//! (`receipts.purchased_on`, today in Paris when none was read), with
//! `receipt_id` set, each written as `create_budget_entry` writes one, its
//! cap alerts included; the ticket's discount (`ticket_discount_cents`,
//! #1103) comes off them, in proportion to their amounts. `to_budget` takes
//! the family's threshold of the budget (#865); a member under it is
//! refused 403 before anything is written, the stock included.
//!
//! The ticket is kept only as the proof of its expenses: imported with
//! `to_budget`, its row is marked `imported_at`; without, its object and
//! its row are deleted. A ticket imported already is a 409 — or a 404 once
//! deleted, as a ticket of another family.
//!
//! A line may carry the article's type (#1136, `item_type`): written as the
//! family's link for the line's name (`stocks::ingredient_links`), as the
//! article forms write it (#1135), within the same transaction.
//!
//! In that order: membership (403), the body (400), the budget's threshold
//! with `to_budget` (403), the ticket, locked (404, 409), the budget
//! category and the payer (404, 400), the stock (409 `no_stock_to_merge`,
//! 400 `quantity_too_large`), the links (409 `link_limit_reached`), the
//! expenses, the ticket's row, its object.

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::response::IntoResponse;
use axum::Json;
use chrono::{NaiveDate, Utc};
use manage_our_home_shared::validation::budget::{
    can_access_budget, EntryFormError, AMOUNT_MAX_EUROS, AMOUNT_TOO_LARGE,
};
use manage_our_home_shared::validation::stocks::{normalize_unit, ReceptionMode, MAX_QUANTITY};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use uuid::Uuid;

use crate::agenda::attachments::delete_objects;
use crate::auth::session::{scoped_tx, AuthUser};
use crate::budget::alerts;
use crate::budget::entries::{
    insert_receipt_entry, require_category, require_payer, BudgetEntryResponse,
};
use crate::error::{AppError, AppResult};
use crate::groups::access::{min_role_for, Feature};
use crate::groups::require_role;
use crate::recipes::taxonomy::taxonomy;
use crate::stocks::ingredient_links::{put_links, validate_link, LinkTag};
use crate::stocks::items::{day_or_today, today, StockItemResponse, StockItemRow};
use crate::stocks::reception::{candidates, in_scanned_unit, plan, write_line, Line, Target};
use crate::AppState;

/// One line of the ticket, as the import wrote it.
#[derive(Serialize, utoipa::ToSchema)]
pub struct ImportedLineResponse {
    /// Its index in the request's `lines`.
    pub index: usize,
    pub mode: ReceptionMode,
    /// The stock line as the import left it.
    pub stock_item: StockItemResponse,
    /// The expense the line gave; `null` without `to_budget`, and for a
    /// line without a price or at 0.
    pub budget_entry: Option<BudgetEntryResponse>,
}

/// `POST /groups/{id}/receipts/{receipt_id}/import` response.
#[derive(Serialize, utoipa::ToSchema)]
pub struct ReceiptImportResponse {
    pub receipt_id: Uuid,
    /// Whether the ticket is kept, as the proof of its expenses: `true`
    /// with `to_budget`; `false` without, its file deleted.
    pub kept: bool,
    /// The lines not excluded, in the request's order.
    pub lines: Vec<ImportedLineResponse>,
}

/// Imports a till receipt's lines into the stock and, with `to_budget`,
/// the budget. See the module comment for the order of the checks.
#[utoipa::path(
    post,
    path = "/groups/{id}/receipts/{receipt_id}/import",
    tag = "receipts",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
        ("receipt_id" = uuid::Uuid, Path, description = "Receipt id, as `POST /groups/{id}/receipts` answered it"),
    ),
    request_body = ImportRequest,
    responses(
        (status = 200, description = "Lines written to the stock and, with `to_budget`, one expense per priced line, the ticket's discount taken off them; the ticket kept with `to_budget`, deleted without", body = ReceiptImportResponse),
        (status = 400, description = "`lines_required`, `too_many_lines`, `name_required`, `quantity_must_be_positive`, `quantity_too_large`, `amount_must_be_non_negative`, `amount_too_large`, `ticket_discount_must_be_negative`, `paid_by_not_a_member`, or, for a line's type, `unknown_tag`, `name_too_long` or `name_required`. Nothing written", body = manage_our_home_shared::dto::auth::ErrorResponse),
        (status = 404, description = "`not_found`: no such receipt in the family (or deleted by an import without `to_budget`), or no such budget category", body = manage_our_home_shared::dto::auth::ErrorResponse),
        (status = 409, description = "`receipt_already_imported`, `no_stock_to_merge`, or `link_limit_reached`. Nothing written", body = manage_our_home_shared::dto::auth::ErrorResponse),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn import_receipt(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((group_id, receipt_id)): Path<(Uuid, Uuid)>,
    body: Result<Json<ImportRequest>, JsonRejection>,
) -> AppResult<impl IntoResponse> {
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    let role = require_role(&mut tx, group_id, auth.user_id).await?;
    let Json(body) = body?;
    let mut articles = compose(&body.lines, body.to_budget)?;
    if body.to_budget {
        deduct(&mut articles, body.ticket_discount_cents.unwrap_or(0))?;
    }
    if body.to_budget {
        let min_role = min_role_for(&mut tx, group_id, Feature::Budget).await?;
        if !can_access_budget(&role, &min_role) {
            return Err(AppError::Forbidden);
        }
    }

    // Locked: a second import of the ticket waits for this one, then finds
    // it imported (409) or gone (404).
    let receipt = sqlx::query!(
        r#"SELECT storage_key, purchased_on, imported_at FROM receipts
           WHERE id = $1 AND group_id = $2 FOR UPDATE"#,
        receipt_id,
        group_id,
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    if receipt.imported_at.is_some() {
        return Err(AppError::Conflict("receipt_already_imported".into()));
    }
    if body.to_budget {
        let categories: BTreeSet<Uuid> = articles
            .iter()
            .filter_map(|a| a.expense.as_ref()?.category_id)
            .collect();
        for category_id in categories {
            require_category(&mut tx, group_id, category_id).await?;
        }
        if let Some(payer) = body.paid_by {
            require_payer(&mut tx, group_id, payer).await?;
        }
    }

    // The stock, planned as the reception plans a lot: in the unit of a
    // scanned stock line of the same name, then line by line in order.
    let stock = sqlx::query_as!(
        StockItemRow,
        r#"SELECT id, group_id, created_by, name, category, quantity, unit, reorder_threshold, expires_on, barcode
           FROM stock_items WHERE group_id = $1"#,
        group_id,
    )
    .fetch_all(&mut *tx)
    .await?;
    let entered: Vec<Line> = articles
        .iter()
        .map(|a| in_scanned_unit(&a.line, &stock))
        .collect();
    let lot: Vec<_> = articles
        .iter()
        .zip(&entered)
        .map(|(a, line)| (Uuid::new_v4(), line, a.mode))
        .collect();
    let targets = plan(&lot, &candidates(&stock))?;
    // The id of the line each article ended on, for the articles that
    // merge into a line an earlier one created.
    let mut landed: Vec<Uuid> = Vec::with_capacity(articles.len());
    let mut rows = Vec::with_capacity(articles.len());
    for ((article, line), target) in articles.iter().zip(&entered).zip(&targets) {
        let merge_into = match *target {
            Target::Stock(id) => Some(id),
            Target::Lot(creator) => Some(landed[creator]),
            Target::New => None,
        };
        let row = write_line(
            &mut tx,
            group_id,
            auth.user_id,
            line,
            article.category.as_deref(),
            merge_into,
        )
        .await?;
        landed.push(row.id);
        rows.push(row);
    }
    // The types (#1136): the link of each name, as the article forms set
    // it (#1135).
    put_links(&mut tx, group_id, auth.user_id, &links_to_write(&articles)).await?;

    let spent_at = day_or_today(receipt.purchased_on, Utc::now());
    let mut alerted = Vec::new();
    let mut entries = Vec::with_capacity(articles.len());
    for (article, line) in articles.iter().zip(&entered) {
        let entry = match &article.expense {
            Some(expense) => {
                let (entry, sent) = insert_receipt_entry(
                    &mut tx,
                    group_id,
                    auth.user_id,
                    &line.name,
                    expense.amount_cents,
                    spent_at,
                    expense.category_id,
                    body.paid_by,
                    receipt_id,
                )
                .await?;
                alerted.extend(sent);
                Some(entry)
            }
            None => None,
        };
        entries.push(entry);
    }

    if body.to_budget {
        sqlx::query!(
            "UPDATE receipts SET imported_at = now() WHERE id = $1 AND group_id = $2",
            receipt_id,
            group_id,
        )
        .execute(&mut *tx)
        .await?;
    } else {
        // The object before the commit, as an attachment's delete: storage
        // failing, nothing of the import is written.
        sqlx::query!(
            "DELETE FROM receipts WHERE id = $1 AND group_id = $2",
            receipt_id,
            group_id,
        )
        .execute(&mut *tx)
        .await?;
        delete_objects(&state.storage, &[receipt.storage_key]).await?;
    }
    tx.commit().await?;
    alerts::push_in_background(&state, alerted);

    let today = today();
    let lines = articles
        .iter()
        .zip(targets)
        .zip(rows)
        .zip(entries)
        .map(
            |(((article, target), row), budget_entry)| ImportedLineResponse {
                index: article.index,
                mode: target.mode(),
                stock_item: StockItemResponse::from_row(row, today),
                budget_entry,
            },
        )
        .collect();
    Ok(Json(ReceiptImportResponse {
        receipt_id,
        kept: body.to_budget,
        lines,
    }))
}

/// The most lines one import takes, excluded ones included.
pub const LINES_MAX: usize = 200;

/// `POST /groups/{id}/receipts/{receipt_id}/import` body.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct ImportRequest {
    pub lines: Vec<ImportLine>,
    /// Besides the stock, one expense per line priced above 0.
    #[serde(default)]
    pub to_budget: bool,
    /// The member who paid the expenses; read only with `to_budget`.
    pub paid_by: Option<Uuid>,
    /// The discounts off the whole ticket (`REMISE CARTE`), in cents,
    /// negative or 0, as `POST /groups/{id}/receipts` answered them: taken
    /// off the expenses in proportion to their amounts, no expense of its
    /// own (#1103). Read only with `to_budget`.
    pub ticket_discount_cents: Option<i64>,
}

/// One line of the ticket, as corrected by the member.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct ImportLine {
    pub name: String,
    /// The stock line's category, set on a line the import creates.
    pub category: Option<String>,
    pub quantity: f64,
    /// Blank or left out: the default unit.
    #[serde(default)]
    pub unit: String,
    /// Left out: the reception's proposal (`merge_target`).
    pub mode: Option<ReceptionMode>,
    pub expires_on: Option<NaiveDate>,
    /// What the line cost, in cents; read only with `to_budget`.
    pub price_cents: Option<i64>,
    /// The expense's budget category; read only with `to_budget`.
    pub budget_category_id: Option<Uuid>,
    /// A line left out of the import: neither validated nor written.
    #[serde(default)]
    pub excluded: bool,
    /// The article's type (#1136): a value `PUT …/ingredient-links/{name}`
    /// takes — a category id the taxonomy has, or `non-food` — written as
    /// the family's link for the line's name along with the stock. Blank or
    /// left out: no link written, none removed.
    #[serde(default)]
    pub item_type: Option<String>,
}

/// An expense a line of the ticket gives.
#[derive(Debug, PartialEq)]
pub(crate) struct Expense {
    pub(crate) amount_cents: i64,
    pub(crate) category_id: Option<Uuid>,
}

/// A line of the ticket as it is imported.
#[derive(Debug, PartialEq)]
pub(crate) struct Article {
    /// Its index in the request's `lines`.
    pub(crate) index: usize,
    pub(crate) line: Line,
    pub(crate) category: Option<String>,
    pub(crate) mode: Option<ReceptionMode>,
    pub(crate) expense: Option<Expense>,
    /// The link its type gives its name (#1136): the name's key, and what
    /// it points to.
    pub(crate) link: Option<(String, LinkTag)>,
}

/// The lines of an import, validated and composed into what is written: the
/// lines not excluded, in their order, each with the codes of the
/// reception (`name_required`, `quantity_must_be_positive`,
/// `quantity_too_large`) and its unit normalised. With `to_budget`, a line
/// priced above 0 gives one expense, its price checked as an expense's
/// amount (`amount_must_be_non_negative`, `amount_too_large`); without, the
/// prices and the budget categories are not read. A line's type is checked
/// last, as a link is (`unknown_tag`, `name_too_long`, `name_required`).
/// `lines_required` when no line is left to write, `too_many_lines` past
/// [`LINES_MAX`].
pub(crate) fn compose(lines: &[ImportLine], to_budget: bool) -> AppResult<Vec<Article>> {
    if lines.len() > LINES_MAX {
        return Err(AppError::BadRequest("too_many_lines".into()));
    }
    let mut articles = Vec::with_capacity(lines.len());
    for (index, l) in lines.iter().enumerate().filter(|(_, l)| !l.excluded) {
        let name = l.name.trim();
        if name.is_empty() {
            return Err(AppError::BadRequest("name_required".into()));
        }
        // Not a number fails both comparisons: refused as too large, as
        // the reception does.
        if l.quantity <= 0.0 {
            return Err(AppError::BadRequest("quantity_must_be_positive".into()));
        }
        if !l.quantity.is_finite() || l.quantity > MAX_QUANTITY {
            return Err(AppError::BadRequest("quantity_too_large".into()));
        }
        let expense = match l.price_cents {
            Some(cents) if to_budget => {
                let amount_cents = price(cents)?;
                (amount_cents > 0).then_some(Expense {
                    amount_cents,
                    category_id: l.budget_category_id,
                })
            }
            _ => None,
        };
        // Last, as `PUT …/ingredient-links/{name}` checks it.
        let link = match l.item_type.as_deref().map(str::trim) {
            Some(tag) if !tag.is_empty() => {
                let (_, key, tag) = validate_link(taxonomy(), name, tag)
                    .map_err(|code| AppError::BadRequest(code.into()))?;
                Some((key, tag))
            }
            _ => None,
        };
        articles.push(Article {
            index,
            line: Line {
                name: name.to_string(),
                quantity: l.quantity,
                unit: normalize_unit(&l.unit),
                expires_on: l.expires_on,
            },
            category: l
                .category
                .as_deref()
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .map(str::to_string),
            mode: l.mode,
            expense,
            link,
        });
    }
    if articles.is_empty() {
        return Err(AppError::BadRequest("lines_required".into()));
    }
    Ok(articles)
}

/// The links an import writes (#1136): one per name, the type of the last
/// line of that name, in the order the names first come.
pub(crate) fn links_to_write(articles: &[Article]) -> Vec<(String, &str, LinkTag)> {
    let mut links: Vec<(String, &str, LinkTag)> = Vec::new();
    for article in articles {
        let Some((key, tag)) = &article.link else {
            continue;
        };
        let name = article.line.name.as_str();
        match links.iter_mut().find(|(k, ..)| k == key) {
            Some(link) => *link = (key.clone(), name, *tag),
            None => links.push((key.clone(), name, *tag)),
        }
    }
    links
}

/// Takes the ticket's discount (`REMISE CARTE`, #1103), negative or 0,
/// off the expenses, so that they add up to what the ticket was paid: no
/// expense of its own, each one lowered in proportion to its amount, the
/// cents the division leaves going to the largest remainders, the first of
/// equal ones first. A discount past the expenses (lines left out) takes
/// them all to 0, and an expense at 0 is not written; above 0,
/// `ticket_discount_must_be_negative`.
pub(crate) fn deduct(articles: &mut [Article], discount_cents: i64) -> AppResult<()> {
    if discount_cents > 0 {
        return Err(AppError::BadRequest(
            "ticket_discount_must_be_negative".into(),
        ));
    }
    let amounts: Vec<i128> = articles
        .iter()
        .filter_map(|a| a.expense.as_ref().map(|e| i128::from(e.amount_cents)))
        .collect();
    let total: i128 = amounts.iter().sum();
    if total == 0 || discount_cents == 0 {
        return Ok(());
    }
    let off = i128::from(discount_cents).abs().min(total);
    let mut shares: Vec<(i128, i128)> = amounts
        .iter()
        .map(|a| (a * off / total, a * off % total))
        .collect();
    let left = off - shares.iter().map(|(s, _)| s).sum::<i128>();
    let mut order: Vec<usize> = (0..shares.len()).collect();
    order.sort_by(|a, b| shares[*b].1.cmp(&shares[*a].1));
    for &at in order.iter().take(left as usize) {
        shares[at].0 += 1;
    }
    let mut shares = shares.into_iter();
    for article in articles.iter_mut() {
        if let Some(expense) = article.expense.take() {
            let (share, _) = shares.next().unwrap_or_default();
            // `share` is at most the amount, an `i64` already.
            let amount_cents = expense.amount_cents - share as i64;
            article.expense = (amount_cents > 0).then_some(Expense {
                amount_cents,
                ..expense
            });
        }
    }
    Ok(())
}

/// A line's price as an expense's amount: `>= 0` and at most the budget's
/// bound (`AMOUNT_MAX_EUROS`), with the codes of `amount_to_cents`.
fn price(cents: i64) -> AppResult<i64> {
    if cents < 0 {
        return Err(AppError::BadRequest(
            EntryFormError::AmountNegative.code().into(),
        ));
    }
    if cents as f64 > AMOUNT_MAX_EUROS * 100.0 {
        return Err(AppError::BadRequest(AMOUNT_TOO_LARGE.into()));
    }
    Ok(cents)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipes::taxonomy::taxonomy;
    use crate::stocks::ingredient_links::{link_key, LINK_NAME_MAX};

    fn line(name: &str, quantity: f64, unit: &str, price_cents: Option<i64>) -> ImportLine {
        ImportLine {
            name: name.into(),
            category: None,
            quantity,
            unit: unit.into(),
            mode: None,
            expires_on: None,
            price_cents,
            budget_category_id: None,
            excluded: false,
            item_type: None,
        }
    }

    fn bad_request(r: AppResult<Vec<Article>>) -> String {
        match r {
            Err(AppError::BadRequest(code)) => code,
            Err(other) => panic!("expected a 400, got {other:?}"),
            Ok(articles) => panic!("expected a 400, got {articles:?}"),
        }
    }

    #[test]
    fn each_line_becomes_an_article_trimmed_and_normalised() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 10);
        let lines = [
            ImportLine {
                category: Some("  Produits laitiers ".into()),
                mode: Some(ReceptionMode::New),
                expires_on: date,
                ..line("  Lait demi-écrémé ", 2.0, " L ", Some(230))
            },
            ImportLine {
                category: Some("   ".into()),
                ..line("Pain", 1.0, "", Some(189))
            },
        ];
        assert_eq!(
            compose(&lines, false).unwrap(),
            vec![
                Article {
                    index: 0,
                    line: Line {
                        name: "Lait demi-écrémé".into(),
                        quantity: 2.0,
                        unit: "L".into(),
                        expires_on: date,
                    },
                    category: Some("Produits laitiers".into()),
                    mode: Some(ReceptionMode::New),
                    expense: None,
                    link: None,
                },
                Article {
                    index: 1,
                    line: Line {
                        name: "Pain".into(),
                        quantity: 1.0,
                        unit: "unité".into(),
                        expires_on: None,
                    },
                    category: None,
                    mode: None,
                    expense: None,
                    link: None,
                },
            ]
        );
    }

    /// With `to_budget`, one expense per line with a price, in its budget
    /// category; a line without a price, or at 0, gives none.
    #[test]
    fn to_the_budget_each_priced_line_gives_one_expense() {
        let food = Uuid::from_u128(7);
        let lines = [
            ImportLine {
                budget_category_id: Some(food),
                ..line("Lait", 1.0, "L", Some(115))
            },
            line("Sac", 1.0, "", None),
            line("Offert", 1.0, "", Some(0)),
            line("Café", 250.0, "g", Some(349)),
        ];
        let expenses: Vec<_> = compose(&lines, true)
            .unwrap()
            .into_iter()
            .map(|a| a.expense)
            .collect();
        assert_eq!(
            expenses,
            vec![
                Some(Expense {
                    amount_cents: 115,
                    category_id: Some(food),
                }),
                None,
                None,
                Some(Expense {
                    amount_cents: 349,
                    category_id: None,
                }),
            ]
        );
    }

    /// Without `to_budget`, prices and budget categories are not read: a
    /// negative price is no error and gives no expense.
    #[test]
    fn without_the_budget_the_prices_are_not_read() {
        let lines = [ImportLine {
            budget_category_id: Some(Uuid::from_u128(7)),
            ..line("Remise", 1.0, "", Some(-30))
        }];
        let articles = compose(&lines, false).unwrap();
        assert_eq!(articles.len(), 1);
        assert_eq!(articles[0].expense, None);
    }

    /// An excluded line is neither validated nor composed; the others keep
    /// their index in the request.
    #[test]
    fn an_excluded_line_is_left_out_unchecked() {
        let lines = [
            ImportLine {
                excluded: true,
                ..line("  ", -1.0, "", Some(-5))
            },
            line("Pain", 1.0, "", Some(189)),
        ];
        let articles = compose(&lines, true).unwrap();
        assert_eq!(articles.len(), 1);
        assert_eq!(articles[0].index, 1);
        assert_eq!(articles[0].line.name, "Pain");
    }

    #[test]
    fn an_import_with_no_line_to_write_is_refused() {
        assert_eq!(bad_request(compose(&[], false)), "lines_required");
        let excluded = [ImportLine {
            excluded: true,
            ..line("Pain", 1.0, "", None)
        }];
        assert_eq!(bad_request(compose(&excluded, true)), "lines_required");
    }

    #[test]
    fn more_lines_than_the_bound_are_refused() {
        let at_bound: Vec<_> = (0..LINES_MAX)
            .map(|_| line("Pain", 1.0, "", None))
            .collect();
        assert_eq!(compose(&at_bound, false).unwrap().len(), LINES_MAX);
        let past: Vec<_> = (0..=LINES_MAX)
            .map(|_| ImportLine {
                excluded: true,
                ..line("Pain", 1.0, "", None)
            })
            .collect();
        assert_eq!(bad_request(compose(&past, false)), "too_many_lines");
    }

    #[test]
    fn a_blank_name_is_refused() {
        assert_eq!(
            bad_request(compose(&[line("   ", 1.0, "", None)], false)),
            "name_required"
        );
    }

    #[test]
    fn a_zero_or_negative_quantity_is_refused() {
        for q in [0.0, -1.0, f64::NEG_INFINITY] {
            assert_eq!(
                bad_request(compose(&[line("Pain", q, "", None)], false)),
                "quantity_must_be_positive",
                "{q}"
            );
        }
    }

    /// The stocks' bound, `MAX_QUANTITY`, itself accepted; past it, or not
    /// a number, refused.
    #[test]
    fn a_quantity_past_the_bound_is_refused() {
        assert!(compose(&[line("Riz", MAX_QUANTITY, "g", None)], false).is_ok());
        for q in [MAX_QUANTITY * 1.000_001, f64::INFINITY, f64::NAN] {
            assert_eq!(
                bad_request(compose(&[line("Riz", q, "g", None)], false)),
                "quantity_too_large",
                "{q}"
            );
        }
    }

    /// To the budget, a price is `>= 0` and at most the budget's bound
    /// (`AMOUNT_MAX_EUROS`), with the codes of an expense.
    #[test]
    fn to_the_budget_a_price_is_non_negative_and_bounded() {
        assert_eq!(
            bad_request(compose(&[line("Pain", 1.0, "", Some(-1))], true)),
            "amount_must_be_non_negative"
        );
        let max = (manage_our_home_shared::validation::budget::AMOUNT_MAX_EUROS * 100.0) as i64;
        assert_eq!(
            compose(&[line("Or", 1.0, "", Some(max))], true).unwrap()[0].expense,
            Some(Expense {
                amount_cents: max,
                category_id: None,
            })
        );
        for cents in [max + 1, i64::MAX] {
            assert_eq!(
                bad_request(compose(&[line("Or", 1.0, "", Some(cents))], true)),
                "amount_too_large",
                "{cents}"
            );
        }
    }

    fn amounts(articles: &[Article]) -> Vec<Option<i64>> {
        articles
            .iter()
            .map(|a| a.expense.as_ref().map(|e| e.amount_cents))
            .collect()
    }

    /// The ticket's discount (#1103) comes off the expenses in proportion
    /// to their amounts, the cents left by the division to the largest
    /// remainders: the expenses then add up to what was paid.
    #[test]
    fn the_ticket_discount_comes_off_the_expenses_in_proportion() {
        let lines = [
            line("Lait", 1.0, "L", Some(594)),
            line("Sac", 1.0, "", None),
            line("Pâtes", 1.0, "", Some(129)),
            line("Poulet", 1.0, "", Some(1140)),
            line("Yaourts", 1.0, "", Some(320)),
        ];
        let mut articles = compose(&lines, true).unwrap();
        deduct(&mut articles, -240).unwrap();
        // 2 183 cents of articles, 240 off: 65,30 + 14,18 + 125,33 + 35,18
        // floored to 65 + 14 + 125 + 35 = 239; the last cent to the
        // largest remainder, Poulet's.
        assert_eq!(
            amounts(&articles),
            vec![Some(529), None, Some(115), Some(1014), Some(285)]
        );
        let paid: i64 = amounts(&articles).into_iter().flatten().sum();
        assert_eq!(paid, 2183 - 240);
    }

    /// No discount, or none to take: the expenses are left as they are.
    #[test]
    fn without_a_discount_the_expenses_are_unchanged() {
        let lines = [line("Pain", 1.0, "", Some(189))];
        let mut articles = compose(&lines, true).unwrap();
        deduct(&mut articles, 0).unwrap();
        assert_eq!(amounts(&articles), vec![Some(189)]);
        // Without the budget, no expense to take it off.
        let mut articles = compose(&lines, false).unwrap();
        deduct(&mut articles, -50).unwrap();
        assert_eq!(amounts(&articles), vec![None]);
    }

    /// A discount larger than the expenses left after the lines left out
    /// takes them all to 0, which writes none; a discount above 0 is no
    /// discount.
    #[test]
    fn a_discount_takes_the_expenses_to_zero_at_most_and_is_never_positive() {
        let lines = [
            line("Pain", 1.0, "", Some(100)),
            line("Lait", 1.0, "", Some(50)),
        ];
        let mut articles = compose(&lines, true).unwrap();
        deduct(&mut articles, -1_000).unwrap();
        assert_eq!(amounts(&articles), vec![None, None]);
        let mut articles = compose(&lines, true).unwrap();
        match deduct(&mut articles, 1) {
            Err(AppError::BadRequest(code)) => assert_eq!(code, "ticket_discount_must_be_negative"),
            other => panic!("expected a 400, got {other:?}"),
        }
    }

    /// One bad line refuses the whole import, wherever it stands.
    #[test]
    fn one_bad_line_refuses_the_import() {
        let lines = [
            line("Pain", 1.0, "", Some(189)),
            line("Lait", 0.0, "L", Some(115)),
        ];
        assert_eq!(
            bad_request(compose(&lines, true)),
            "quantity_must_be_positive"
        );
    }

    /// A line's type (#1136) is checked as a link is, keyed on the line's
    /// name; blank, or left out, it is no type.
    #[test]
    fn a_line_s_type_is_checked_and_keyed_on_its_name() {
        let t = taxonomy();
        let lines = [
            ImportLine {
                item_type: Some("en:pastas".into()),
                ..line(" Spaghetti n°5 ", 1.0, "", None)
            },
            ImportLine {
                item_type: Some("non-food".into()),
                ..line("Lessive", 1.0, "", None)
            },
            ImportLine {
                item_type: Some("  ".into()),
                ..line("Pain", 1.0, "", None)
            },
            line("Riz", 1.0, "", None),
        ];
        let links: Vec<_> = compose(&lines, false)
            .unwrap()
            .into_iter()
            .map(|a| a.link)
            .collect();
        assert_eq!(
            links,
            vec![
                Some((
                    link_key("Spaghetti n°5"),
                    LinkTag::Category(t.tag("en:pastas").unwrap())
                )),
                Some((link_key("Lessive"), LinkTag::NonFood)),
                None,
                None,
            ]
        );
    }

    /// A type no link takes refuses the whole import with the code of
    /// `PUT …/ingredient-links/{name}`; a line left out is not checked.
    #[test]
    fn a_type_no_link_takes_refuses_the_import() {
        let typed = |name: &str, tag: &str| ImportLine {
            item_type: Some(tag.into()),
            ..line(name, 1.0, "", None)
        };
        assert_eq!(
            bad_request(compose(&[typed("Pâtes", "en:not-a-category")], false)),
            "unknown_tag"
        );
        let long = "é".repeat(LINK_NAME_MAX + 1);
        assert_eq!(
            bad_request(compose(&[typed(&long, "en:pastas")], false)),
            "name_too_long"
        );
        // The same name without a type is a stock line like any other.
        assert!(compose(&[line(&long, 1.0, "", None)], false).is_ok());
        assert_eq!(
            bad_request(compose(&[typed("!!!", "en:pastas")], false)),
            "name_required"
        );
        let excluded = [
            ImportLine {
                excluded: true,
                ..typed("Pâtes", "en:not-a-category")
            },
            line("Pain", 1.0, "", None),
        ];
        assert!(compose(&excluded, false).is_ok());
    }

    /// One link per name: two lines of one name (as `link_key` reads it)
    /// write the type of the last, as two links set one after the other.
    #[test]
    fn a_name_typed_twice_keeps_the_last_type() {
        let t = taxonomy();
        let lines = [
            ImportLine {
                item_type: Some("en:pastas".into()),
                ..line("Pâtes", 1.0, "", None)
            },
            line("Riz", 1.0, "", None),
            ImportLine {
                item_type: Some("en:spaghetti".into()),
                ..line("pâtes", 2.0, "", None)
            },
            ImportLine {
                item_type: Some("non-food".into()),
                ..line("Lessive", 1.0, "", None)
            },
        ];
        let articles = compose(&lines, false).unwrap();
        assert_eq!(
            links_to_write(&articles),
            vec![
                (
                    link_key("Pâtes"),
                    "pâtes",
                    LinkTag::Category(t.tag("en:spaghetti").unwrap())
                ),
                (link_key("Lessive"), "Lessive", LinkTag::NonFood),
            ]
        );
    }
}
