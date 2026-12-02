//! Data export (Art. 15 accès, Art. 20 portabilité) — pure logic.
//!
//! Split from the DB-fetching handler in `mod.rs` so the shape of the
//! export (which categories are included, under which key) and the choice
//! of the groups it walks are unit testable without a DB, per CLAUDE.md's
//! TDD process. All the values passed in are already scoped to the
//! requesting user (fetched per-group via `scoped_tx`, filtered at the SQL
//! layer on the column that names them) — `build_export` only assembles
//! them into one document.

use serde_json::{json, Value};
use uuid::Uuid;

/// One bag of already-fetched, already-user-scoped category rows (each a
/// `Vec<serde_json::Value>` produced by the handler's queries), passed to
/// `build_export` as a single struct rather than positional arguments
/// (clippy's `too_many_arguments`).
#[derive(Default)]
pub struct ExportCategories {
    pub group_memberships: Vec<Value>,
    pub former_groups: Vec<Value>,
    pub agenda_events: Vec<Value>,
    pub event_assignments: Vec<Value>,
    pub event_reminders: Vec<Value>,
    pub reminder_notifications: Vec<Value>,
    pub event_attachments: Vec<Value>,
    pub event_completions: Vec<Value>,
    pub stock_items: Vec<Value>,
    pub recipes: Vec<Value>,
    pub meal_history: Vec<Value>,
    pub recipe_selections: Vec<Value>,
    pub grocery_items: Vec<Value>,
    pub budget_entries: Vec<Value>,
    pub budget_settings: Vec<Value>,
    pub messages: Vec<Value>,
    pub message_read_state: Vec<Value>,
    pub calendar_imports: Vec<Value>,
    pub invitations_sent: Vec<Value>,
    pub invitations_received: Vec<Value>,
    pub sessions: Vec<Value>,
    pub oauth_identities: Vec<Value>,
    pub email_verifications: Vec<Value>,
    pub password_resets: Vec<Value>,
    pub audit_log: Vec<Value>,
    pub push_subscriptions: Vec<Value>,
    pub notifications: Vec<Value>,
    pub allergies: Vec<Value>,
    pub dislikes: Vec<Value>,
    /// The recipes the person published to the shared library (#905),
    /// each with its ingredients.
    pub library_recipes: Vec<Value>,
    /// The reports the person made on publications of the library (#908).
    pub library_reports: Vec<Value>,
    /// The till receipts the person uploaded (#1042), each with a
    /// presigned link to its file.
    pub receipts: Vec<Value>,
}

/// Assembles the final export document from already-fetched, already-user-
/// scoped rows. Every key is always present, empty or not, so the shape of
/// the file does not depend on what the person happens to have.
pub fn build_export(profile: Value, categories: ExportCategories) -> Value {
    json!({
        "profile": profile,
        "group_memberships": categories.group_memberships,
        "former_groups": categories.former_groups,
        "agenda_events": categories.agenda_events,
        "event_assignments": categories.event_assignments,
        "event_reminders": categories.event_reminders,
        "reminder_notifications": categories.reminder_notifications,
        "event_attachments": categories.event_attachments,
        "event_completions": categories.event_completions,
        "stock_items": categories.stock_items,
        "recipes": categories.recipes,
        "meal_history": categories.meal_history,
        "recipe_selections": categories.recipe_selections,
        "grocery_items": categories.grocery_items,
        "budget_entries": categories.budget_entries,
        "budget_settings": categories.budget_settings,
        "messages": categories.messages,
        "message_read_state": categories.message_read_state,
        "calendar_imports": categories.calendar_imports,
        "invitations_sent": categories.invitations_sent,
        "invitations_received": categories.invitations_received,
        "sessions": categories.sessions,
        "oauth_identities": categories.oauth_identities,
        "email_verifications": categories.email_verifications,
        "password_resets": categories.password_resets,
        "audit_log": categories.audit_log,
        "push_subscriptions": categories.push_subscriptions,
        "notifications": categories.notifications,
        "allergies": categories.allergies,
        "dislikes": categories.dislikes,
        "library_recipes": categories.library_recipes,
        "library_reports": categories.library_reports,
        "receipts": categories.receipts,
    })
}

/// A family's budget settings (#532) as the export hands them to an owner or
/// an admin: the monthly cap for the whole family, in euros (`null`
/// without one), and its categories as given. These rows name no one — they
/// are the family's, not the person's — so the export only reaches them
/// through the budget's own bar (`can_access_budget`), applied by the
/// caller. `None` for a family that set neither, so the key does not fill
/// with empty shells.
pub fn budget_settings_entry(
    group_id: Uuid,
    monthly_cap_cents: Option<i64>,
    categories: Vec<Value>,
) -> Option<Value> {
    if monthly_cap_cents.is_none() && categories.is_empty() {
        return None;
    }
    Some(json!({
        "group_id": group_id,
        "monthly_cap": monthly_cap_cents.map(|c| c as f64 / 100.0),
        "categories": categories,
    }))
}

/// One group the export walks, and whether the caller is still a member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupScope {
    pub group_id: Uuid,
    pub is_member: bool,
}

/// The groups the export reads, in order: the caller's current groups as
/// given (already sorted by name), then every other group still holding a
/// row that names them — a group they left or were removed from (#140) —
/// in the order given. Each group once.
pub fn export_scope(member_of: &[Uuid], holding_my_rows: &[Uuid]) -> Vec<GroupScope> {
    let mut scope: Vec<GroupScope> = Vec::new();
    let members = member_of.iter().map(|id| (id, true));
    let former = holding_my_rows.iter().map(|id| (id, false));
    for (&group_id, is_member) in members.chain(former) {
        if !scope.iter().any(|g| g.group_id == group_id) {
            scope.push(GroupScope {
                group_id,
                is_member,
            });
        }
    }
    scope
}

/// An attachment's entry: its metadata, plus `download_url` — the presigned
/// link, or `null` when it could not be signed. One attachment that cannot
/// be signed must not cost the person the rest of their export.
pub fn with_download_url<E>(mut attachment: Value, url: Result<String, E>) -> Value {
    attachment["download_url"] = match url {
        Ok(url) => Value::String(url),
        Err(_) => Value::Null,
    };
    attachment
}

/// Each recipe with its ingredients under `ingredients` (an empty list for a
/// recipe that has none). `ingredients` pairs a recipe id with the
/// ingredient's JSON, in the order to keep; a recipe is matched on its `id`.
pub fn nest_ingredients(recipes: Vec<Value>, ingredients: Vec<(Uuid, Value)>) -> Vec<Value> {
    recipes
        .into_iter()
        .map(|mut recipe| {
            let own: Vec<Value> = ingredients
                .iter()
                .filter(|(recipe_id, _)| recipe["id"] == json!(recipe_id))
                .map(|(_, ingredient)| ingredient.clone())
                .collect();
            recipe["ingredients"] = Value::Array(own);
            recipe
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_export_nests_every_category_under_its_own_key() {
        let profile = json!({"id": "u1", "email": "a@example.test"});
        let doc = build_export(
            profile.clone(),
            ExportCategories {
                group_memberships: vec![json!({"id": "gm"})],
                former_groups: vec![json!({"id": "fg"})],
                agenda_events: vec![json!({"id": "ev"})],
                event_assignments: vec![json!({"id": "ea"})],
                event_reminders: vec![json!({"id": "er"})],
                reminder_notifications: vec![json!({"id": "rn"})],
                event_attachments: vec![json!({"id": "at"})],
                event_completions: vec![json!({"id": "ec"})],
                stock_items: vec![json!({"id": "si"})],
                recipes: vec![json!({"id": "re"})],
                meal_history: vec![json!({"id": "mh"})],
                recipe_selections: vec![json!({"id": "rs"})],
                grocery_items: vec![json!({"id": "gi"})],
                budget_entries: vec![json!({"id": "be"})],
                budget_settings: vec![json!({"id": "bs"})],
                messages: vec![json!({"id": "ms"})],
                message_read_state: vec![json!({"id": "mr"})],
                calendar_imports: vec![json!({"id": "ci"})],
                invitations_sent: vec![json!({"id": "is"})],
                invitations_received: vec![json!({"id": "ir"})],
                sessions: vec![json!({"id": "se"})],
                oauth_identities: vec![json!({"id": "oi"})],
                email_verifications: vec![json!({"id": "ev2"})],
                password_resets: vec![json!({"id": "pr"})],
                audit_log: vec![json!({"id": "al"})],
                push_subscriptions: vec![json!({"id": "ps"})],
                notifications: vec![json!({"id": "no"})],
                allergies: vec![json!({"id": "al2"})],
                dislikes: vec![json!({"id": "di"})],
                library_recipes: vec![json!({"id": "lr"})],
                library_reports: vec![json!({"id": "lrr"})],
                receipts: vec![json!({"id": "rc"})],
            },
        );

        assert_eq!(doc["profile"], profile);
        for (key, id) in [
            ("group_memberships", "gm"),
            ("former_groups", "fg"),
            ("agenda_events", "ev"),
            ("event_assignments", "ea"),
            ("event_reminders", "er"),
            ("reminder_notifications", "rn"),
            ("event_attachments", "at"),
            ("event_completions", "ec"),
            ("stock_items", "si"),
            ("recipes", "re"),
            ("meal_history", "mh"),
            ("recipe_selections", "rs"),
            ("grocery_items", "gi"),
            ("budget_entries", "be"),
            ("budget_settings", "bs"),
            ("messages", "ms"),
            ("message_read_state", "mr"),
            ("calendar_imports", "ci"),
            ("invitations_sent", "is"),
            ("invitations_received", "ir"),
            ("sessions", "se"),
            ("oauth_identities", "oi"),
            ("email_verifications", "ev2"),
            ("password_resets", "pr"),
            ("audit_log", "al"),
            ("push_subscriptions", "ps"),
            ("notifications", "no"),
            ("allergies", "al2"),
            ("dislikes", "di"),
            ("library_recipes", "lr"),
            ("library_reports", "lrr"),
            ("receipts", "rc"),
        ] {
            assert_eq!(doc[key][0]["id"], id, "{key}");
        }
        // The profile and the 32 categories, nothing else.
        assert_eq!(doc.as_object().unwrap().len(), 33);
    }

    #[test]
    fn build_export_keeps_every_key_when_empty() {
        let doc = build_export(json!({"id": "u1"}), ExportCategories::default());
        let object = doc.as_object().unwrap();
        assert_eq!(object.len(), 33);
        for (key, value) in object {
            if key != "profile" {
                assert_eq!(value.as_array().map(Vec::len), Some(0), "{key}");
            }
        }
    }

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn member(n: u128) -> GroupScope {
        GroupScope {
            group_id: id(n),
            is_member: true,
        }
    }

    fn former(n: u128) -> GroupScope {
        GroupScope {
            group_id: id(n),
            is_member: false,
        }
    }

    #[test]
    fn export_scope_lists_current_groups_first_in_the_given_order() {
        let scope = export_scope(&[id(2), id(1)], &[id(1), id(2)]);
        assert_eq!(scope, [member(2), member(1),]);
    }

    #[test]
    fn export_scope_adds_the_groups_left_after_the_current_ones() {
        let scope = export_scope(&[id(1)], &[id(3), id(1), id(2)]);
        assert_eq!(scope, [member(1), former(3), former(2),]);
    }

    #[test]
    fn export_scope_walks_a_current_group_holding_nothing_of_mine() {
        // A member who wrote nothing yet still gets their membership.
        let scope = export_scope(&[id(1)], &[]);
        assert_eq!(scope, [member(1)]);
    }

    #[test]
    fn export_scope_lists_each_group_once() {
        let scope = export_scope(&[id(1), id(1)], &[id(2), id(2), id(1)]);
        assert_eq!(scope, [member(1), former(2),]);
    }

    #[test]
    fn with_download_url_adds_the_signed_link() {
        let entry = with_download_url::<()>(
            json!({"id": "a1", "filename": "f.pdf"}),
            Ok("https://s3/f?X-Amz-Signature=x".to_string()),
        );
        assert_eq!(entry["download_url"], "https://s3/f?X-Amz-Signature=x");
        assert_eq!(entry["filename"], "f.pdf");
    }

    #[test]
    fn with_download_url_keeps_the_metadata_when_signing_fails() {
        let entry = with_download_url(json!({"id": "a1", "filename": "f.pdf"}), Err("no signer"));
        assert!(entry["download_url"].is_null());
        assert!(entry.as_object().unwrap().contains_key("download_url"));
        assert_eq!(entry["filename"], "f.pdf");
        assert_eq!(entry["id"], "a1");
    }

    #[test]
    fn nest_ingredients_puts_each_ingredient_under_its_recipe_in_order() {
        let recipes = vec![
            json!({"id": id(1).to_string(), "name": "Crepes"}),
            json!({"id": id(2).to_string(), "name": "Soupe"}),
        ];
        let nested = nest_ingredients(
            recipes,
            vec![
                (id(2), json!({"name": "Poireau"})),
                (id(1), json!({"name": "Farine"})),
                (id(1), json!({"name": "Lait"})),
            ],
        );
        assert_eq!(
            nested[0]["ingredients"],
            json!([{"name": "Farine"}, {"name": "Lait"}])
        );
        assert_eq!(nested[1]["ingredients"], json!([{"name": "Poireau"}]));
        assert_eq!(nested[0]["name"], "Crepes");
    }

    #[test]
    fn nest_ingredients_gives_an_empty_list_to_a_recipe_without_any() {
        let nested = nest_ingredients(vec![json!({"id": id(1).to_string()})], vec![]);
        assert_eq!(nested[0]["ingredients"], json!([]));
    }

    #[test]
    fn nest_ingredients_drops_nothing_and_invents_nothing() {
        // An ingredient whose recipe is not in the list has nowhere to go:
        // the handler only ever passes ingredients of the recipes it passes.
        let nested = nest_ingredients(
            vec![json!({"id": id(1).to_string()})],
            vec![(id(9), json!({"name": "Orphelin"}))],
        );
        assert_eq!(nested.len(), 1);
        assert_eq!(nested[0]["ingredients"], json!([]));
    }

    #[test]
    fn export_scope_is_empty_without_any_group() {
        assert!(export_scope(&[], &[]).is_empty());
    }

    #[test]
    fn budget_settings_entry_holds_the_cap_in_euros_and_the_categories() {
        let entry = budget_settings_entry(
            id(7),
            Some(50_000),
            vec![json!({"name": "Loisirs"}), json!({"name": "Maison"})],
        )
        .unwrap();
        assert_eq!(entry["group_id"], json!(id(7)));
        assert_eq!(entry["monthly_cap"], 500.0);
        assert_eq!(
            entry["categories"],
            json!([{"name": "Loisirs"}, {"name": "Maison"}])
        );
    }

    #[test]
    fn budget_settings_entry_without_a_cap_keeps_its_categories() {
        let entry = budget_settings_entry(id(7), None, vec![json!({"name": "Santé"})]).unwrap();
        assert!(entry["monthly_cap"].is_null());
        assert!(entry.as_object().unwrap().contains_key("monthly_cap"));
        assert_eq!(entry["categories"][0]["name"], "Santé");
    }

    #[test]
    fn budget_settings_entry_with_a_cap_and_no_category() {
        let entry = budget_settings_entry(id(7), Some(1), vec![]).unwrap();
        assert_eq!(entry["monthly_cap"], 0.01);
        assert_eq!(entry["categories"], json!([]));
    }

    #[test]
    fn a_family_without_cap_or_category_adds_no_budget_settings_entry() {
        assert_eq!(budget_settings_entry(id(7), None, vec![]), None);
    }
}
