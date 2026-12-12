//! Page shell + small render helpers shared by `src/routes/auth/*`.
//!
//! Each route builds its page *content* with Leptos's `view!` macro,
//! rendered server-side to a string via `leptos::ssr::render_to_string`
//! (`apps/web` is server-rendered only — no client-side hydration/WASM
//! bundle, see `Cargo.toml`'s doc comment for why). `shell` then wraps
//! that fragment in the surrounding `<html>`/`<head>`/`<body>` document,
//! plain-string templated since it never needs reactivity.

use manage_our_home_shared::dto::auth::MeResponse;
use manage_our_home_shared::dto::groups::GroupSummary;
use manage_our_home_shared::validation::auth::{MAX_PASSWORD_LEN, MIN_PASSWORD_LEN};
use manage_our_home_shared::validation::budget::can_access_budget;
use manage_our_home_shared::validation::groups::{Accent, Feature};
use uuid::Uuid;

use crate::icons::{icon, Icon as Glyph};

/// The content width a page asks for — DESIGN.md → Layout names three, and
/// `shell` takes one instead of imposing the single 28rem column that used
/// to wrap the month grid, the admin tables and the messagerie alike
/// (audit §3.1: on a workstation the app was a ribbon in an empty screen).
///
/// The choice is made at the call site rather than looked up from the path:
/// a route knows what it renders, and a central table would be one more
/// thing to keep in step with the router.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// 28 rem — authentication, create/edit forms, confirmations and the
    /// short error pages. The auth screens are the one part of the app the
    /// old single column served correctly; they keep exactly this.
    Form,
    /// 65 rem — a detail page, a recipe, the account hub, the privacy
    /// policy. Long text at 28 rem is *too narrow*, not too wide.
    Read,
    /// The whole column — the agenda grid, the admin tables, the messagerie
    /// and the list screens, i.e. everything the narrow column broke.
    Full,
}

impl Width {
    /// The modifier `<main class="content…">` wears. `Full` adds nothing:
    /// filling the column is what `.content` already does, so the widest
    /// case costs no class and no rule.
    fn class(self) -> &'static str {
        match self {
            Width::Form => " w-form",
            Width::Read => " w-read",
            Width::Full => "",
        }
    }
}

/// The three public legal documents, as the footer links them (#419): the
/// path, then the link's text — which is also the name the e2e suite clicks.
pub const LEGAL_DOCUMENTS: [(&str, &str); 3] = [
    ("/privacy-policy", "Politique de confidentialité"),
    ("/terms-of-service", "Conditions générales d'utilisation"),
    ("/legal-notice", "Mentions légales"),
];

/// The footer both shells close on (#419), signed in or not. It is not a
/// navigation — no `<nav>`, so DESIGN.md → Layout's "a page without a
/// session renders no navigation" still holds — but the `contentinfo`
/// landmark, which is why it sits after `<main>` and never inside it.
/// Before it, the legal documents were lines of the login and register
/// forms' account links, and a signed-in member reached them through
/// "Mon compte" only.
fn footer() -> String {
    let links: Vec<String> = LEGAL_DOCUMENTS
        .iter()
        .map(|(href, label)| format!(r#"<a href="{href}">{label}</a>"#))
        .collect();
    // `links centered`: the row the login page's account links use, so the
    // footer adds no rule of its own to the sheet's budget.
    format!(
        "<footer class=\"links centered\">\n{}\n</footer>",
        links.join("\n")
    )
}

/// A page with no navigation: the authentication screens, the public legal
/// documents served to a signed-out visitor, and the short error pages a route
/// renders when it has no family context to build a header from.
///
/// The width comes first so that adding it to the 73 existing call sites was
/// a mechanical edit rather than 73 chances to move a comma.
pub fn shell(width: Width, title: &str, body_html: &str) -> String {
    document(
        title,
        Session::Without,
        &format!(
            r#"<main id="main" class="content{width}">
{body_html}
</main>
{footer}"#,
            width = width.class(),
            body_html = body_html,
            footer = footer(),
        ),
    )
}

/// A page of the application proper: the navigation and the content are
/// **siblings**, because the navigation is a grid column beside the content
/// above 861 px and a bottom tab bar below it (#70).
///
/// Until this issue every route pasted `app_header`'s output at the top of
/// its own body, so `<header>` rendered *inside* `<main>` — which no grid
/// can lay out side by side, and which mislabelled the landmark besides.
pub fn shell_with_header(width: Width, title: &str, header_html: &str, body_html: &str) -> String {
    document(
        title,
        Session::With,
        &format!(
            r#"<div class="app">
{header_html}
<main id="main" class="content{width}">
{body_html}
</main>
</div>
{footer}"#,
            header_html = header_html,
            width = width.class(),
            body_html = body_html,
            footer = footer(),
        ),
    )
}

/// The `<html>`/`<head>`/`<body>` skeleton both shells share.
///
/// The stylesheet used to be `include_str!`'d into this template, one copy
/// per response. Since #89 it is a `<link>` to `crate::assets`, which
/// serves the same `include_str!`'d constant under a URL made of its own
/// digest — so a browser that has the sheet never asks again, and a
/// browser that is handed new HTML can never resolve the link to old CSS.
/// See DESIGN.md → Livraison du CSS for the trade this makes (one blocking
/// round trip on a cold cache, against ~6.6 kB of gzip on every page view)
/// and for the budget that still bounds the sheet.
///
/// The `<head>` also loads `ENHANCE_SCRIPT` (#325) the same way, and
/// without `defer`: a `data-confirm` form must not be submittable before
/// its question is in place. It is one more blocking request on a cold
/// cache, made alongside the sheet's, and none after that. After it, on a
/// page of the application proper only, the watch over the cooking timers
/// (#1018, `recipes::cook::WATCH_SCRIPT`), which rings a timer's end on
/// whatever page is open: a page without navigation — the login page, a
/// public legal document — shows no recipe's name and opens no window.
///
/// Between the two, the favicons, the home-screen icon and the manifest
/// (#542, `crate::brand::head_links`). None of them blocks the rendering.
///
/// `<html>` carries `data-theme` when the visitor chose Clair or Sombre
/// (#585): `crate::theme::scope` reads the cookie for every request, so no
/// route passes the choice down. Automatique writes nothing.
///
/// It carries `data-accent` too, the active family's colour (#538), which
/// the shared header records (`crate::family::record_active_accent`) — so
/// the header is built before the shell, as every route already does.
fn document(title: &str, session: Session, body: &str) -> String {
    format!(
        r##"<!DOCTYPE html>
<html lang="fr"{theme}{accent}>
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width, initial-scale=1"/>
<title>{title} — MHome</title>
<link rel="stylesheet" href="{css}"/>
{brand}
{enhance}
{cook_watch}{local_reminders}
</head>
<body>
<a class="skip-link" href="#main">Aller au contenu</a>
{body}
</body>
</html>"##,
        theme = html_theme_attribute(crate::theme::current()),
        accent = html_accent_attribute(crate::family::active_accent()),
        title = html_escape(title),
        css = crate::assets::stylesheet_href(),
        brand = crate::brand::head_links(),
        enhance = crate::assets::Script::Enhance.tag(),
        cook_watch = match session {
            Session::With => crate::assets::Script::CookWatch.tag(),
            Session::Without => String::new(),
        },
        local_reminders = local_reminders_tag(),
        body = body,
    )
}

/// Which shell a page is in: `shell_with_header`'s pages are the
/// application's, behind a session; `shell`'s are not, or not all.
#[derive(Clone, Copy)]
enum Session {
    With,
    Without,
}

/// The local reminders' script (#668), on a new line, in the app's pages
/// only (`crate::mobile_app::scope` reads the User-Agent of every
/// request); nothing in a browser's. On every page, the login page
/// included: that is where a 401 cancels the reminders of a member who
/// logged out.
fn local_reminders_tag() -> String {
    if crate::mobile_app::current() {
        format!("\n{}", crate::assets::Script::LocalReminders.tag())
    } else {
        String::new()
    }
}

/// ` data-theme="…"` for a forced theme, nothing for Automatique.
fn html_theme_attribute(appearance: crate::theme::Appearance) -> String {
    appearance
        .data_theme()
        .map(|theme| format!(r#" data-theme="{theme}""#))
        .unwrap_or_default()
}

/// ` data-accent="…"` for the active family's accent (#538), nothing on a
/// page without one: the sheet's own accent, sarcelle, then applies.
fn html_accent_attribute(accent: Option<Accent>) -> String {
    accent
        .map(|accent| format!(r#" data-accent="{}""#, accent.as_str()))
        .unwrap_or_default()
}

/// The first path segment of a URL path, query and fragment dropped —
/// `"agenda"` for `/agenda`, `/agenda/new` and `/agenda?month=2026-07`
/// alike, and `""` for `/`.
fn first_segment(path: &str) -> &str {
    path.split(['?', '#'])
        .next()
        .unwrap_or(path)
        .trim_start_matches('/')
        .split('/')
        .next()
        .unwrap_or("")
}

/// Whether a nav link leads to the section `current_path` is in — the one
/// thing `aria-current="page"` needs to know (#69).
///
/// Matching is on the **first path segment**, not a prefix. A prefix test
/// would light two tabs at once in both directions: `/` prefixes every path
/// in the app, and `/groups` prefixes nothing but `/grocery-list` is the kind
/// of near-miss it invites. The segment also keeps the Admin link — which
/// points at `/admin/users`, one of two admin screens — lit on the other one,
/// and keeps a section lit on the pages below it (`/agenda/new` is still the
/// agenda).
pub fn nav_link_is_current(href: &str, current_path: &str) -> bool {
    first_segment(href) == first_segment(current_path)
}

/// One `<a class="navlink">`, carrying `aria-current="page"` when `current`.
/// `class` follows `navlink` in the class list (`pc`, `profile`) or is
/// empty; `inner` is the link's whole content, already escaped.
fn navlink(href: &str, class: &str, current: bool, inner: &str) -> String {
    let class = if class.is_empty() {
        "navlink".to_string()
    } else {
        format!("navlink {class}")
    };
    let current = if current {
        r#" aria-current="page""#
    } else {
        ""
    };
    format!(r#"<a class="{class}" href="{href}"{current}>{inner}</a>"#)
}

/// The red count the Messagerie tab wears when the active family has unread
/// messages (#463), or nothing at all at zero.
///
/// The figure is drawn for the eye and said for the ear separately: the
/// visible pastille is `aria-hidden` and stops at "99+", and a visually
/// hidden " (3 non lus)" carries the exact count into the link's accessible
/// name — "Messagerie (3 non lus)" on a PC, "Messages (3 non lus)" on a
/// phone.
pub(crate) fn unread_badge(unread: u64) -> String {
    if unread == 0 {
        return String::new();
    }
    let shown = if unread > 99 {
        "99+".to_string()
    } else {
        unread.to_string()
    };
    let words = if unread == 1 { "non lu" } else { "non lus" };
    format!(
        r#"<span class="badge warn" aria-hidden="true">{shown}</span><span class="sr-only"> ({unread} {words})</span>"#
    )
}

/// The count the Notifications entry of the sidebar and the home's bell
/// wear (#535), or nothing at all at zero — as `unread_badge`, in the
/// feminine of the word: "Notifications (3 non lues)". The parentheses are
/// the Messagerie tab's, and not the issue's comma: a browser reads the
/// visually hidden words as a block of their own, and puts a space before
/// them — "Notifications , 3 non lues".
pub(crate) fn notifications_badge(unread: u64) -> String {
    if unread == 0 {
        return String::new();
    }
    let shown = if unread > 99 {
        "99+".to_string()
    } else {
        unread.to_string()
    };
    let words = if unread == 1 { "non lue" } else { "non lues" };
    format!(
        r#"<span class="badge warn" aria-hidden="true">{shown}</span><span class="sr-only"> ({unread} {words})</span>"#
    )
}

/// The count the Stocks entry of the sidebar and the phone's Cuisine tab
/// wear (#564): the active family's articles in stock whose date is past or
/// within `EXPIRY_SOON_DAYS` — or nothing at all at zero. Drawn and said
/// as `unread_badge`: "Stocks (2 bientôt périmés)" on a PC, "Cuisine (2
/// bientôt périmés)" on a phone, the articles already past included. The
/// link stays `/stocks`: an `<a>` cannot hold a second one for the count,
/// and the list's own « À consommer en premier » sort is one tap away.
pub(crate) fn expiring_badge(expiring: u64) -> String {
    if expiring == 0 {
        return String::new();
    }
    let shown = if expiring > 99 {
        "99+".to_string()
    } else {
        expiring.to_string()
    };
    let words = if expiring == 1 {
        "bientôt périmé"
    } else {
        "bientôt périmés"
    };
    format!(
        r#"<span class="badge warn" aria-hidden="true">{shown}</span><span class="sr-only"> ({expiring} {words})</span>"#
    )
}

/// The main navigation, in order (#523): `href`, the label on a PC, the
/// label on a phone, the icon.
///
/// A label of `None` keeps the destination off that layout. On a phone,
/// Recettes is reached through Cuisine's segment (`kitchen_segment`), Budget
/// through its card on the home page. Cuisine is a link of its own rather
/// than a second label of Stocks: it stands for the stocks and the recipes
/// both, so it is the current tab on either (`app_header`), where the PC
/// lights Stocks or Recettes. Budget is left out for a member under the
/// active family's `budget` threshold (#531, #865, `can_access_budget`):
/// a standard member by default. Notifications (#535) is
/// on a PC only: a phone reaches the centre through the home's bell.
///
/// `/admin/users` is appended for the single technical superadmin only,
/// on a PC — everyone else never sees the door. The profile closes the list,
/// outside the table: its content is the caller's, not a literal.
const NAV: [(&str, Option<&str>, Option<&str>, Glyph); 9] = [
    ("/", Some("Accueil"), Some("Accueil"), Glyph::Home),
    ("/agenda", Some("Agenda"), Some("Agenda"), Glyph::Calendar),
    (
        "/grocery-list",
        Some("Courses"),
        Some("Courses"),
        Glyph::Groceries,
    ),
    ("/stocks", None, Some("Cuisine"), Glyph::Stocks),
    ("/stocks", Some("Stocks"), None, Glyph::Stocks),
    ("/recipes", Some("Recettes"), None, Glyph::Recipes),
    ("/budget", Some("Budget"), None, Glyph::Budget),
    (
        "/messagerie",
        Some("Messagerie"),
        Some("Messages"),
        Glyph::Messages,
    ),
    ("/notifications", Some("Notifications"), None, Glyph::Bell),
];

/// The application's navigation, rendered once and laid out twice (#70,
/// #523): a persistent sidebar from 861 px up, a bottom tab bar of six
/// below. One markup for both, so `aria-current="page"` lands on exactly
/// one drawn element whatever the viewport — two navs would light two tabs.
///
/// What differs between the two is said by two classes the stylesheet
/// hides on the other layout: `pc` (the brand, Stocks, Recettes, Budget,
/// Notifications, Admin, the caller's name and family) and `phone` (the Cuisine tab, a
/// tab's short label). A link that keeps the same label on both carries
/// neither. What is hidden leaves the accessibility tree too, so a link is
/// read by the label it shows, and on the stocks and the recipes each
/// layout has its own current link: Cuisine on a phone, Stocks or Recettes
/// on a PC.
///
/// The last link is the profile (`/account`, #529): the caller's initial
/// and "Profil" on a phone; the initial, the name and the active family on
/// a PC, where a visually hidden "Profil : " keeps the word the phone shows
/// in its name. The profile is where the active family is chosen (a
/// `POST /groups/switch` form that works without JS), where the families
/// are managed and where one logs out — none of which the header carries
/// any more. It is lit on the families' pages too (`/groups/…`), which have
/// no tab of their own.
///
/// `redirect_to` is the current path, which decides the link that carries
/// `aria-current="page"` (#69). It kept its name from when the header held
/// the family switcher, which came back to it.
///
/// `unread_messages` is the active family's unread count, which the
/// Messagerie tab shows as a pastille (`unread_badge`, #463); 0 shows none.
/// `unread_notifications` is the caller's, from every family, worn by the
/// Notifications entry (`notifications_badge`, #535); 0 shows none either.
/// `expiring_stocks` is the active family's articles past or close to
/// their date, worn by Stocks on a PC and Cuisine on a phone
/// (`expiring_badge`, #564); 0 shows none.
pub fn app_header(
    me: &MeResponse,
    active: Option<&GroupSummary>,
    redirect_to: &str,
    unread_messages: u64,
    unread_notifications: u64,
    expiring_stocks: u64,
) -> String {
    // No family yet: the link stays, `/budget` sends to `/groups/new`.
    let budget = active.is_none_or(|g| can_access_budget(&g.role, g.min_role(Feature::Budget)));
    let links: String = NAV
        .iter()
        .copied()
        .filter(|&(href, ..)| budget || href != "/budget")
        .chain(
            me.is_superadmin
                .then_some(("/admin/users", Some("Admin"), None, Glyph::Settings)),
        )
        .map(|(href, pc, phone, glyph)| {
            let (class, label) = match (pc, phone) {
                (Some(pc), None) => ("pc", pc.to_string()),
                (None, Some(phone)) => ("phone", phone.to_string()),
                (Some(pc), Some(phone)) if pc == phone => ("", pc.to_string()),
                (Some(pc), Some(phone)) => (
                    "",
                    format!(r#"<span class="pc">{pc}</span><span class="phone">{phone}</span>"#),
                ),
                (None, None) => unreachable!("a navigation entry drawn on no layout"),
            };
            let badge = match href {
                "/messagerie" => unread_badge(unread_messages),
                "/notifications" => notifications_badge(unread_notifications),
                "/stocks" => expiring_badge(expiring_stocks),
                _ => String::new(),
            };
            // The phone's Cuisine tab stands for the recipes as well.
            let current = nav_link_is_current(href, redirect_to)
                || (pc.is_none()
                    && href == "/stocks"
                    && nav_link_is_current("/recipes", redirect_to));
            navlink(
                href,
                class,
                current,
                &format!("{}{label}{badge}", icon(glyph)),
            )
        })
        .collect();
    let profile = navlink(
        "/account",
        "profile",
        nav_link_is_current("/account", redirect_to) || nav_link_is_current("/groups", redirect_to),
        &format!(
            r#"{avatar}<span class="phone">Profil</span><span class="pc"><span class="sr-only">Profil : </span><span>{name}</span> <span class="muted">{family}</span></span>"#,
            avatar = member_avatar(me.user_id, &me.display_name, None),
            name = html_escape(&me.display_name),
            family = html_escape(active.map_or("Aucune famille", |g| g.name.as_str())),
        ),
    );
    format!(
        r#"<header>
<p class="brand pc">{brand}MHome</p>
<nav class="tabs" aria-label="Navigation principale">{links}{profile}</nav>
</header>"#,
        brand = crate::brand::SIDEBAR_MARK,
    )
}

/// The segment at the head of the stocks and the recipes (#523): the
/// phone's Cuisine tab opens the stocks — or, while a recipe is being
/// cooked, its Cuisiner page (#1085, `cook-watch.js`), the stocks then
/// staying one tap away through this segment — and this is how it reaches
/// the recipes. A PC has both in its sidebar, so the stylesheet keeps the
/// segment to phones. The link of the page it is on carries
/// `aria-current="page"`.
pub fn kitchen_segment(current_path: &str) -> String {
    let link = |href: &str, label: &str| {
        let current = if nav_link_is_current(href, current_path) {
            r#" aria-current="page""#
        } else {
            ""
        };
        format!(r#"<a href="{href}"{current}>{label}</a>"#)
    };
    format!(
        r#"<nav class="segment" aria-label="Cuisine">{}{}</nav>"#,
        link("/stocks", "Stocks"),
        link("/recipes", "Recettes"),
    )
}

/// The behaviours the markup asks for through `data-*` attributes —
/// `password_field`'s toggle, `data-confirm`, `data-submit-on-change`,
/// `data-all-day`, `data-min-of`, `data-expiry-shortcuts`, `data-keep-scroll`, and the tab
/// bar's current tab brought into view (#456) — loaded by every page (`document`) from
/// `/assets` (`assets::Script::Enhance`). They were inline event handlers
/// until #325, which infra/Caddyfile's CSP no longer runs (`csp.rs`).
pub(crate) const ENHANCE_SCRIPT: &str = include_str!("enhance.js");

/// A setting that applies itself (#844): its fields carry
/// `data-submit-on-change` and its form `data-keep-scroll`, so a click
/// sends it and the page comes back with the focus on that field. This
/// sentence says so (WCAG 3.2.2); rendered `hidden`, `enhance.js` shows it
/// (`data-shown-with-js`), since without the script nothing applies itself.
pub(crate) const APPLIES_ON_CHANGE: &str = r#"<p class="muted" data-shown-with-js hidden>Le choix s'applique dès que vous le touchez.</p>"#;

/// The other half of `APPLIES_ON_CHANGE`: the form's button and the
/// sentence that says it sends the choice, which `enhance.js` hides
/// (`data-hidden-with-js`, on each). Without the script, or when it fails
/// to load, they stay and the form posts as before. No wrapper: the button
/// stays a child of the form, whose column stretches it to the full width
/// like any form's button.
pub(crate) fn submit_fallback(label: &str) -> String {
    format!(
        "<p class=\"muted\" data-hidden-with-js>Sans JavaScript, le choix s'envoie avec le bouton.</p>\n<button type=\"submit\" data-hidden-with-js>{label}</button>"
    )
}

/// Password `<label>` block shared by login/register/reset-password
/// (embed via `<div inner_html=...></div>` like `app_header`).
/// The show/hide toggle is progressive enhancement: with JS disabled the
/// button does nothing and the form still submits normally. `with_rules`
/// states the password rules upfront and adds the matching `minlength`,
/// so browsers reject a too-short password *before* the form round-trips
/// (a server-rendered error page can't refill the password field without
/// echoing the password back into the HTML, so avoiding the round trip is
/// what keeps the field from being wiped). It also marks a password being
/// chosen, which `enhance.js` gives a strength gauge (`data-pw-meter`,
/// #461); the gauge reads its minimum from the `minlength` set here.
pub fn password_field(label: &str, name: &str, autocomplete: &str, with_rules: bool) -> String {
    let (rules_attr, hint) = if with_rules {
        (
            format!(
                r#" minlength="{MIN_PASSWORD_LEN}" maxlength="{MAX_PASSWORD_LEN}" data-pw-meter"#
            ),
            format!(
                r#"<span class="muted">Au moins {MIN_PASSWORD_LEN} caractères — une phrase de passe (plusieurs mots) est idéale. Pas de règle de majuscules ou de chiffres.</span>"#
            ),
        )
    } else {
        (String::new(), String::new())
    };
    password_label(label, name, autocomplete, &rules_attr, &hint)
}

/// The second entry of a password being chosen (#461), named `name`: every
/// form that sets a password asks for it twice. No rules and no gauge, the
/// first field has them. An `error` (`password_confirmation_error`) is
/// shown after the label and joins the field by `aria-describedby`, not by
/// sitting in the label, so it is not read a second time as part of its
/// name.
///
/// Its name is its visible label and nothing else (`aria-label`). A name
/// taken from the `<label>` would also hold the toggle's "Afficher le mot de
/// passe", and the first field is found by "Mot de passe", as a substring,
/// by the e2e suite on every page that has one.
pub fn password_confirmation_field(name: &str, error: Option<&str>) -> String {
    const LABEL: &str = "Confirmation";
    let named = format!(r#" aria-label="{LABEL}""#);
    let Some(error) = error else {
        return password_label(LABEL, name, "new-password", &named, "");
    };
    let id = format!("{}-error", html_escape(name));
    format!(
        r#"{label}
<span class="field-error" id="{id}">{error}</span>"#,
        label = password_label(
            LABEL,
            name,
            "new-password",
            &format!(r#"{named} aria-invalid="true" aria-describedby="{id}""#),
            "",
        ),
        error = html_escape(error),
    )
}

/// The `<label>` of a password field and its show/hide toggle. `attrs` are
/// appended to the `<input>` as they are; `hint` follows the field inside
/// the label.
fn password_label(label: &str, name: &str, autocomplete: &str, attrs: &str, hint: &str) -> String {
    format!(
        r#"<label>
{label}
<div class="pw-wrap">
<input type="password" name="{name}" autocomplete="{autocomplete}" required{attrs} />
<button type="button" class="pw-toggle" aria-label="Afficher le mot de passe" data-pw-toggle><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M1 12s4-7 11-7 11 7 11 7-4 7-11 7-11-7-11-7z"/><circle cx="12" cy="12" r="3"/></svg></button>
</div>
{hint}
</label>"#,
        label = html_escape(label),
        name = html_escape(name),
        autocomplete = html_escape(autocomplete),
    )
}

/// The error of a confirmation field that does not repeat its password
/// (#461), `None` when it does. Compared exactly as typed: the second entry
/// exists to catch a slip of the finger, and a capital or a space is one.
pub fn password_confirmation_error(password: &str, confirmation: &str) -> Option<&'static str> {
    (password != confirmation).then_some("Les deux mots de passe ne correspondent pas.")
}

/// French form message for a `validate_password` error code, shared by
/// register and reset-password so the two pages can't drift apart.
pub fn password_error_message(code: &str) -> String {
    match code {
        "password_too_short" => {
            format!("Le mot de passe doit contenir au moins {MIN_PASSWORD_LEN} caractères.")
        }
        "password_too_long" => {
            format!("Le mot de passe ne peut pas dépasser {MAX_PASSWORD_LEN} caractères.")
        }
        "password_too_common" => {
            "Ce mot de passe est trop courant, choisissez-en un autre.".to_string()
        }
        _ => "Mot de passe invalide.".to_string(),
    }
}

pub fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The member colour ramp of DESIGN.md → Couleur → Couleurs par membre, as
/// the token names the stylesheet defines. Eight muted hues, one per member,
/// so a family's members are told apart at a glance in both themes.
const MEMBER_RAMP: [&str; 8] = [
    "--m1", "--m2", "--m3", "--m4", "--m5", "--m6", "--m7", "--m8",
];

/// The ramp token for a member, picked by a stable hash of the user id.
///
/// Deriving it from the id is what keeps `GroupMember` out of a migration:
/// there is no colour column and none is needed. The hash has to be stable
/// across processes and releases — a member whose colour changed between two
/// page loads would be worse than no colour at all — so it is a plain sum of
/// the id's bytes rather than anything from `std::hash`, whose `SipHash`
/// keys are randomised per process.
pub fn member_colour(user_id: Uuid) -> &'static str {
    MEMBER_RAMP[member_index(user_id)]
}

/// Where a member falls on the ramp, `0..8`: the one hash behind both
/// `member_colour` and the agenda's chip tints
/// (`routes::agenda::calendar::member_tint`, #525).
pub(crate) fn member_index(user_id: Uuid) -> usize {
    let sum: u32 = user_id.as_bytes().iter().map(|b| u32::from(*b)).sum();
    sum as usize % MEMBER_RAMP.len()
}

/// The CSS colour expression for an event's assignees (issue #73): a single
/// member's own token, or — for several assignees — the running average of
/// their tokens, mixed *in the browser* via chained `color-mix(in srgb, …)`
/// rather than averaged into one fixed hex value on the server.
///
/// That distinction is not an implementation detail: `member_colour` hands
/// back a token name (`--m3`), never a hex value, precisely because the
/// concrete colour behind it differs between the light and dark theme
/// (`:root` vs. `@media (prefers-color-scheme: dark)`). Pre-computing a
/// server-side RGB average would have to pick *one* theme's hex table to
/// average from, freezing the result at that theme forever — reintroducing,
/// for this one dynamic case, the exact bug class DESIGN.md's ban on
/// hardcoded `var(--x, #hex)` fallbacks exists to prevent (the agenda dark
/// theme regression named in `.claude/CLAUDE.md`). `color-mix()` mixes the
/// *tokens*, so the mixed result still tracks each one's own light/dark
/// declaration.
///
/// `color-mix(in srgb, …)` blends each channel linearly, which is what
/// "average per RGB channel" means operationally — the browser is doing
/// that arithmetic instead of this function, on values this function never
/// has to know as numbers. Chained one colour at a time (each new colour
/// mixed in at weight `1/(k+1)` where `k+1` is the count mixed so far) is
/// how a running *unweighted* mean is expressed as pairwise mixes: after
/// mixing colour `k+1`, the accumulator is provably the average of the
/// first `k+1` colours.
///
/// A result of this function is deliberately not one of the eight `--m*`
/// ramp tokens for more than one assignee — an accepted, narrow exception
/// to the token system (DESIGN.md journal), not a precedent for computed
/// colours generally.
///
/// The `[]` arm is **unreachable from this function's only caller** and is
/// kept for exhaustiveness, not as a fallback anyone should rely on.
///
/// It used to be justified by "an event always keeps at least its creator as
/// an assignee, see `resolve_assignees`", with historical rows named as the
/// one way to hit it. Both halves were wrong: the Google Calendar mirror
/// wrote `events` without ever writing `event_assignees` (#106), so
/// unassigned events were being minted continuously, not left over from a
/// migration. That is now closed on the writing side — the import assigns
/// the account that ran it and repairs the rows it wrote before — and on the
/// reading side `home.rs::row_assignee_ids` (#104) substitutes the creator
/// before calling here, so the slice this receives is never empty.
///
/// It still has to compile: this is a `pub fn` over an arbitrary slice and
/// the `match` must be total. `--accent` remains the answer rather than an
/// empty `color:` declaration, which would be an invalid one.
pub fn combined_member_colour(tokens: &[&str]) -> String {
    match tokens {
        [] => "var(--accent)".to_string(),
        [only] => format!("var({only})"),
        [first, rest @ ..] => {
            let mut acc = format!("var({first})");
            for (i, token) in rest.iter().enumerate() {
                // After mixing this (i+2)-th colour in, weight it 1/(i+2)
                // against the accumulator's (i+1)/(i+2) — the running-mean
                // identity above.
                let weight = 100.0 / (i as f64 + 2.0);
                acc = format!("color-mix(in srgb, {acc}, var({token}) {weight:.4}%)");
            }
            acc
        }
    }
}

/// The initial shown in a member's `.avatar`, uppercased.
///
/// Colour is never the only carrier of the information (WCAG 1.4.1): the
/// avatar always pairs the hue with this letter, and the member's full name
/// is next to it. An unusable name (empty, or punctuation only) falls back
/// to `?` rather than rendering an empty box.
pub fn member_initial(display_name: &str) -> String {
    display_name
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".to_string())
}

/// A member's `.avatar`: their initial, in their ramp hue (DESIGN.md →
/// Composants). The hue is the one thing a class cannot carry, so this is
/// the one `style=` the avatars of the member list, the messagerie and a
/// member's profile go through (#466: the first two each had their own).
/// The home page's agenda rows keep theirs (`routes/home.rs`): their colour
/// can be several assignees' mixed, `app::combined_member_colour`.
///
/// With `photo`, the URL of the member's profile photo (#468), the photo
/// takes the initial's place and the hue stays on the border, the
/// `currentColor` of `.avatar`. Its `alt` is empty, and its size is fixed
/// in the markup (`AVATAR_PHOTO_SIDE`) so that nothing moves when it loads.
///
/// `aria-hidden`: the member's name is always right beside it, or names the
/// link that holds it, and a screen reader would otherwise read the initial
/// before the name it duplicates. Colour never carries the information on
/// its own (WCAG 1.4.1).
pub fn member_avatar(user_id: Uuid, display_name: &str, photo: Option<&str>) -> String {
    let content = match photo {
        Some(src) => avatar_photo(src),
        None => html_escape(&member_initial(display_name)),
    };
    format!(
        r#"<span class="avatar" style="color:var({colour})" aria-hidden="true">{content}</span>"#,
        colour = member_colour(user_id),
    )
}

/// Side, in CSS pixels, of a photo inside a `.avatar`: the `--s6` box less
/// its 1px border on each side (`box-sizing: border-box`).
pub const AVATAR_PHOTO_SIDE: u32 = 22;

/// The photo at `src` as the content of a `.avatar` (#468): decorative,
/// `alt=""`, the member's name being beside it, and sized in the markup so
/// that the row does not move when it loads.
pub fn avatar_photo(src: &str) -> String {
    format!(
        r#"<img src="{src}" alt="" width="{side}" height="{side}">"#,
        src = html_escape(src),
        side = AVATAR_PHOTO_SIDE,
    )
}

/// The page that serves a member's photo to a member of `group_id`
/// (`routes::groups::avatar`, #468).
pub fn member_photo_url(group_id: Uuid, user_id: Uuid) -> String {
    format!("/groups/{group_id}/members/{user_id}/avatar")
}

/// What a `member_link` shows before the name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// The name alone.
    None,
    /// The member's `.avatar` with their initial.
    Initial,
    /// The member's `.avatar` with their photo (#468).
    Photo,
}

impl Icon {
    /// A member's `.avatar`: their photo when they have one (`has_avatar`
    /// in the API's answers, #468), their initial otherwise.
    pub fn avatar(has_photo: bool) -> Self {
        if has_photo {
            Icon::Photo
        } else {
            Icon::Initial
        }
    }
}

/// A member's name — after the `icon` it asks for — as a link to their
/// profile in `group_id` (#466). The link's accessible name is the display
/// name: the avatar inside it is `aria-hidden`. `.member` gives it the 44px
/// target DESIGN.md → Espacement asks of anything a finger aims at.
pub fn member_link(group_id: Uuid, user_id: Uuid, display_name: &str, icon: Icon) -> String {
    let icon = match icon {
        Icon::None => String::new(),
        Icon::Initial => format!("{} ", member_avatar(user_id, display_name, None)),
        Icon::Photo => format!(
            "{} ",
            member_avatar(
                user_id,
                display_name,
                Some(&member_photo_url(group_id, user_id))
            )
        ),
    };
    format!(
        r#"<a class="member" href="/groups/{group_id}/members/{user_id}">{icon}<strong>{name}</strong></a>"#,
        name = html_escape(display_name),
    )
}

/// The stylesheet with its `/* … */` comments removed, so prose about a
/// token is never mistaken for a declaration of one.
///
/// Test-only, but at module level rather than inside `mod tests`: the
/// `/assets` route tests in `crate::assets` read the font file names off
/// the stylesheet through `stylesheet_font_files` below, so that what the
/// route is asked to serve and what the browser is told to fetch come from
/// one place.
#[cfg(test)]
pub(crate) fn css_without_comments() -> String {
    crate::theme::without_comments(&crate::assets::STYLESHEET)
}

/// Every `url(…)` the stylesheet loads, unquoted.
#[cfg(test)]
pub(crate) fn stylesheet_urls() -> Vec<String> {
    let css = css_without_comments();
    let mut out = Vec::new();
    let mut rest = css.as_str();
    while let Some(at) = rest.find("url(") {
        rest = &rest[at + "url(".len()..];
        let inner = &rest[..rest.find(')').unwrap_or(rest.len())];
        out.push(inner.trim().trim_matches(['"', '\'']).to_string());
    }
    out
}

/// The file names under `/assets/fonts/` the stylesheet asks the browser
/// to fetch — the other half of the contract `crate::assets` serves.
#[cfg(test)]
pub(crate) fn stylesheet_font_files() -> Vec<String> {
    const PREFIX: &str = "/assets/fonts/";
    stylesheet_urls()
        .iter()
        .filter_map(|url| url.strip_prefix(PREFIX))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    // -- password_field ------------------------------------------------

    #[test]
    fn with_rules_shows_hint_and_minlength_upfront() {
        let html = password_field("Mot de passe", "password", "new-password", true);
        assert!(html.contains(r#"name="password""#));
        assert!(html.contains(r#"type="password""#));
        assert!(html.contains(r#"minlength="12""#));
        assert!(html.contains(r#"maxlength="128""#));
        assert!(html.contains("Au moins 12 caractères"));
        assert!(html.contains("phrase de passe"));
        assert!(html.contains(r#"autocomplete="new-password""#));
    }

    #[test]
    fn without_rules_has_no_hint_or_minlength() {
        let html = password_field("Mot de passe", "password", "current-password", false);
        assert!(!html.contains("minlength"));
        assert!(!html.contains("maxlength"));
        assert!(!html.contains("Au moins"));
        assert!(html.contains(r#"autocomplete="current-password""#));
    }

    #[test]
    fn always_renders_a_visibility_toggle() {
        for with_rules in [true, false] {
            let html = password_field("Mot de passe", "password", "new-password", with_rules);
            assert!(html.contains("pw-toggle"));
            assert!(html.contains("Afficher le mot de passe"));
        }
    }

    /// #461: a password being chosen gets the gauge, one being typed to log
    /// in does not.
    #[test]
    fn only_a_password_being_chosen_asks_for_the_strength_gauge() {
        assert!(
            password_field("Mot de passe", "password", "new-password", true)
                .contains("data-pw-meter")
        );
        assert!(
            !password_field("Mot de passe", "password", "current-password", false)
                .contains("data-pw-meter")
        );
    }

    #[test]
    fn the_confirmation_field_is_a_bare_second_entry() {
        let html = password_confirmation_field("password_confirm", None);
        assert!(html.contains(r#"name="password_confirm""#), "{html}");
        assert!(html.contains(r#"type="password""#), "{html}");
        assert!(html.contains(r#"autocomplete="new-password""#), "{html}");
        assert!(html.contains("pw-toggle"), "{html}");
        for absent in [
            "data-pw-meter",
            "Au moins",
            "aria-invalid",
            "aria-describedby",
            "field-error",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        // Its name holds no "mot de passe", the toggle's included: the first
        // field is found by that name, as a substring.
        assert!(html.contains("<label>\nConfirmation\n"), "{html}");
        assert!(
            html.contains(r#"autocomplete="new-password" required aria-label="Confirmation" />"#),
            "{html}"
        );
    }

    #[test]
    fn a_confirmation_in_error_is_described_by_its_message() {
        let html = password_confirmation_field("password_confirm", Some("Pas <pareil>."));
        assert!(
            html.contains(r#"aria-invalid="true" aria-describedby="password_confirm-error""#),
            "{html}"
        );
        assert!(
            html.contains(r#"<span class="field-error" id="password_confirm-error">Pas &lt;pareil&gt;.</span>"#),
            "{html}"
        );
        // Outside the label: in it, the message would also be read as part
        // of the field's name.
        assert!(html.find("</label>") < html.find("field-error"), "{html}");
    }

    // -- password_confirmation_error (#461) ----------------------------
    //
    // Every form that sets a password asks for it twice. The two entries are
    // compared exactly as typed: what the confirmation catches is a slip of
    // the finger, and a case or a space is one.

    #[test]
    fn a_confirmation_that_repeats_the_password_is_accepted() {
        assert_eq!(
            password_confirmation_error("correct horse battery", "correct horse battery"),
            None
        );
        assert_eq!(
            password_confirmation_error("mot de passe épatant 🔑", "mot de passe épatant 🔑"),
            None
        );
    }

    #[test]
    fn a_confirmation_that_differs_is_refused_with_a_french_message() {
        assert_eq!(
            password_confirmation_error("correct horse battery", "correct horse batterie"),
            Some("Les deux mots de passe ne correspondent pas.")
        );
    }

    #[test]
    fn the_comparison_ignores_neither_case_nor_spaces() {
        for typo in [
            "Correct horse battery",
            "correct horse battery ",
            " correct horse battery",
            "",
        ] {
            assert!(
                password_confirmation_error("correct horse battery", typo).is_some(),
                "{typo:?}"
            );
        }
    }

    // -- password_error_message ----------------------------------------

    #[test]
    fn maps_each_password_error_code_to_a_french_message() {
        assert_eq!(
            password_error_message("password_too_short"),
            "Le mot de passe doit contenir au moins 12 caractères."
        );
        assert_eq!(
            password_error_message("password_too_long"),
            "Le mot de passe ne peut pas dépasser 128 caractères."
        );
        assert_eq!(
            password_error_message("password_too_common"),
            "Ce mot de passe est trop courant, choisissez-en un autre."
        );
    }

    #[test]
    fn unknown_password_error_code_gets_a_generic_message() {
        assert_eq!(
            password_error_message("something_else"),
            "Mot de passe invalide."
        );
    }

    // -- member colours and initials (#68) -----------------------------

    /// Ids differing by one byte, which is all a v4 id is to a byte hash.
    fn sample_ids() -> Vec<Uuid> {
        (0u8..64)
            .map(|i| Uuid::from_bytes([i, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0, 1, 2, 3, 4, 5]))
            .collect()
    }

    #[test]
    fn member_colour_only_ever_names_a_ramp_token() {
        for id in sample_ids() {
            assert!(
                MEMBER_RAMP.contains(&member_colour(id)),
                "{id} got {}, which is not in the ramp",
                member_colour(id)
            );
        }
    }

    #[test]
    fn member_colour_is_stable_for_the_same_id() {
        // A colour that changed between two page loads would be worse than
        // no colour: the member's identity is what it encodes.
        let id = Uuid::parse_str("11111111-2222-3333-4444-555555555555").expect("valid uuid");
        assert_eq!(member_colour(id), member_colour(id));
        assert_eq!(member_colour(id), "--m5");
    }

    #[test]
    fn member_colour_uses_the_whole_ramp() {
        // A hash that collapses onto two hues makes a four-person family
        // look like a two-person one.
        let used: BTreeSet<&str> = sample_ids().into_iter().map(member_colour).collect();
        assert_eq!(
            used.len(),
            MEMBER_RAMP.len(),
            "hues actually used: {used:?}"
        );
    }

    // -- the chip tints (#525) --------------------------------------------

    #[test]
    fn every_tint_class_mixes_its_hue_into_the_surface() {
        // DESIGN.md → Couleur → « Fond d'événement par membre »: 16 % of the
        // hue into --surface, the text staying --fg. The contrast test below
        // measures exactly that mix, so the rule has to say it.
        let sheet = css();
        for token in MEMBER_RAMP {
            let class = token.trim_start_matches("--");
            let (block, _) = block_after(&sheet, &format!("\n.{class} {{"), 0);
            assert!(
                block.contains(&format!(
                    "background: color-mix(in srgb, {}, {} 16%)",
                    var_of("--surface"),
                    var_of(token)
                )),
                "`.{class}` does not tint --surface with {token} at 16%: {block}"
            );
        }
    }

    // -- combined_member_colour (#73) -----------------------------------

    #[test]
    fn one_colour_is_returned_unmixed() {
        assert_eq!(combined_member_colour(&["--m3"]), "var(--m3)");
    }

    #[test]
    fn two_colours_mix_at_an_even_split() {
        assert_eq!(
            combined_member_colour(&["--m1", "--m2"]),
            "color-mix(in srgb, var(--m1), var(--m2) 50.0000%)"
        );
    }

    #[test]
    fn three_colours_chain_into_a_running_average() {
        // Sequential mixing computes a true unweighted average: after
        // mixing in colour k+1 at weight 1/(k+1), the accumulator holds the
        // average of the first k+1 colours — same identity a running mean
        // uses. Weight of the 3rd colour is 1/3 ≈ 33.3333%.
        assert_eq!(
            combined_member_colour(&["--m1", "--m2", "--m3"]),
            "color-mix(in srgb, color-mix(in srgb, var(--m1), var(--m2) 50.0000%), var(--m3) 33.3333%)"
        );
    }

    /// Evaluates a `combined_member_colour` expression numerically, giving
    /// each `--mN` token the stand-in value `N`. One channel is enough:
    /// `color-mix(in srgb, …)` blends every channel by the same linear
    /// rule, so what holds for one holds for red, green and blue alike.
    ///
    /// Written as a parser over the produced string, not as a second copy
    /// of the weight chain: a reimplementation would agree with a wrong
    /// implementation. The grammar is exactly the two shapes the function
    /// emits — `var(--mN)`, and `color-mix(in srgb, <expr>, var(--mN)
    /// W%)`. The accumulator always nests on the *left*, so the last
    /// `", var("` in the body separates the two operands (the right-hand
    /// one holds no comma).
    fn eval_mix(expr: &str) -> f64 {
        // Assembled, like `var_of` and `inline_styles` above: this file is
        // one of the sources `every_token_referenced_anywhere_is_defined_in_root`
        // scans, and a literal `var(--m` here would read as a reference to
        // a token named `--m`.
        let ramp_prefix = format!("var({}m", "--");
        let Some(rest) = expr.strip_prefix("color-mix(in srgb, ") else {
            let n = expr
                .strip_prefix(&ramp_prefix)
                .and_then(|r| r.strip_suffix(')'))
                .unwrap_or_else(|| panic!("not a ramp token: {expr}"));
            return n.parse().expect("ramp token index");
        };
        let body = rest.strip_suffix(')').expect("closing paren");
        let split = body.rfind(", var(").expect("two operands");
        let (left, right) = body.split_at(split);
        let (token, weight) = right
            .trim_start_matches(", ")
            .split_once(' ')
            .expect("weighted operand");
        let weight: f64 = weight
            .trim_end_matches('%')
            .parse::<f64>()
            .expect("percentage")
            / 100.0;
        eval_mix(left) * (1.0 - weight) + eval_mix(token) * weight
    }

    /// How far an evaluated mix may sit from the exact arithmetic mean.
    /// Not slack for a wrong chain: `combined_member_colour` writes each
    /// weight with four decimals (`33.3333%` for a third), so the error is
    /// the rounding the CSS itself carries — about 1e-6 relative, over a
    /// stand-in range of 1..8. A wrong chain is off by whole units.
    const MIX_EPS: f64 = 1e-4;

    #[test]
    fn the_evaluator_reads_back_what_the_mixer_writes() {
        // Guard on the guard: the two tests below are only worth something
        // if this parser really understands the expressions.
        assert!((eval_mix("var(--m3)") - 3.0).abs() < MIX_EPS);
        assert!((eval_mix(&combined_member_colour(&["--m1", "--m3"])) - 2.0).abs() < MIX_EPS);
    }

    #[test]
    fn the_chain_computes_the_plain_average_of_its_colours() {
        // The `1/(k+1)` weight chain is claimed to be a running *unweighted*
        // mean; this is that claim, checked on the emitted expression.
        for tokens in [
            vec!["--m2", "--m6"],
            vec!["--m1", "--m2", "--m3"],
            vec!["--m1", "--m2", "--m3", "--m8"],
            vec!["--m4", "--m4", "--m7", "--m1", "--m5"],
        ] {
            let expected: f64 = tokens
                .iter()
                .map(|t| t.trim_start_matches("--m").parse::<f64>().unwrap())
                .sum::<f64>()
                / tokens.len() as f64;
            let got = eval_mix(&combined_member_colour(&tokens));
            assert!(
                (got - expected).abs() < MIX_EPS,
                "{tokens:?}: {got} != {expected}"
            );
        }
    }

    #[test]
    fn order_does_not_change_the_colour_that_comes_out() {
        // The name of this test used to promise an order property that its
        // body did not check — it only asserted both tokens appeared
        // somewhere in each string (#98 verification, round 2). The two
        // expressions genuinely differ as text (the nesting order does),
        // so the property has to be checked on what they *evaluate to*.
        let permutations = [
            vec!["--m1", "--m4", "--m6"],
            vec!["--m4", "--m6", "--m1"],
            vec!["--m6", "--m1", "--m4"],
            vec!["--m6", "--m4", "--m1"],
        ];
        let first = eval_mix(&combined_member_colour(&permutations[0]));
        for tokens in &permutations[1..] {
            let got = eval_mix(&combined_member_colour(tokens));
            assert!(
                (got - first).abs() < MIX_EPS,
                "{tokens:?}: {got} != {first}"
            );
        }
    }

    #[test]
    fn no_assignees_falls_back_to_the_accent_token() {
        // Not expected in practice (an event always has at least the
        // creator as assignee — `resolve_assignees` on the backend), but
        // historical data or a future relaxation of that rule should still
        // render *something* rather than an empty `color:` declaration.
        assert_eq!(combined_member_colour(&[]), "var(--accent)");
    }

    #[test]
    fn a_mix_expression_never_hardcodes_a_hex_colour() {
        // The whole point of mixing `var()` references in the browser
        // instead of averaging RGB numbers on the server: the result keeps
        // tracking each token's own light/dark declaration instead of
        // freezing at whichever theme was active when it was computed —
        // the exact failure mode DESIGN.md's `var(--x, #hex)` ban exists
        // to prevent (see the module doc comment on `combined_member_colour`).
        let expr = combined_member_colour(&["--m1", "--m2", "--m3", "--m4"]);
        assert!(!expr.contains('#'), "{expr}");
    }

    #[test]
    fn every_ramp_token_is_defined_by_the_stylesheet() {
        let (root, _) = block_after(&css(), ":root", 0);
        let defined = declared_tokens(&root);
        for token in MEMBER_RAMP {
            assert!(
                defined.contains(token),
                "the ramp names `{token}`, which `:root` does not define"
            );
        }
    }

    #[test]
    fn member_initial_is_the_first_letter_uppercased() {
        assert_eq!(member_initial("alice"), "A");
        assert_eq!(member_initial("Bob Martin"), "B");
        // French display names are the common case, not an edge one.
        assert_eq!(member_initial("Édouard"), "É");
        assert_eq!(member_initial("  camille"), "C");
        assert_eq!(member_initial("3615 Papa"), "3");
    }

    #[test]
    fn member_initial_falls_back_when_there_is_no_letter() {
        // Better a `?` than an empty avatar, which reads as a rendering bug.
        assert_eq!(member_initial(""), "?");
        assert_eq!(member_initial("   "), "?");
        assert_eq!(member_initial("!?"), "?");
    }

    // -- #466: a member's name or icon opens their profile ---------------

    #[test]
    fn member_avatar_is_the_initial_in_the_member_hue_hidden_from_readers() {
        let id = Uuid::from_u128(7);
        let html = member_avatar(id, "alice", None);
        assert!(html.contains(r#"class="avatar""#), "{html}");
        assert!(
            html.contains(&format!("color:var({})", member_colour(id))),
            "{html}"
        );
        assert!(html.contains(">A<"), "{html}");
        assert!(!html.contains("<img"), "no photo, no image: {html}");
        // The name is always next to it, or in the link that holds it.
        assert!(html.contains(r#"aria-hidden="true""#), "{html}");
    }

    // -- #468: a member's photo in place of their initial -----------------

    /// The photo replaces the letter; the box, its hue (on the border, as
    /// `currentColor`) and `aria-hidden` stay. The image is decorative, the
    /// name being beside it, and sized in the markup so that nothing moves
    /// when it loads.
    #[test]
    fn member_avatar_with_a_photo_shows_it_in_place_of_the_initial() {
        let id = Uuid::from_u128(7);
        let html = member_avatar(id, "alice", Some("/photo"));
        assert_eq!(
            avatar_photo("/photo"),
            r#"<img src="/photo" alt="" width="22" height="22">"#
        );
        // The same span as the initial's, the photo in the letter's place.
        let initial = member_avatar(id, "alice", None);
        assert_eq!(
            html,
            initial.replace(">A<", &format!(">{}<", avatar_photo("/photo")))
        );
        assert!(!html.contains(">A<"), "{html}");
    }

    #[test]
    fn member_avatar_escapes_the_photo_url() {
        let html = member_avatar(Uuid::nil(), "alice", Some("/a\"><script>"));
        assert!(!html.contains("<script>"), "{html}");
        assert!(html.contains("/a&quot;&gt;&lt;script&gt;"), "{html}");
    }

    /// The fixed size is the box inside the border: `.avatar` is `--s6`
    /// wide with a 1px border, under `box-sizing: border-box`.
    #[test]
    fn the_photo_fills_the_avatar_inside_its_border() {
        let sheet = css_without_comments();
        assert!(sheet.contains("--s6: 24px"), "the avatar box changed");
        let (avatar, _) = block_after(&sheet, "\n.avatar {", 0);
        assert!(avatar.contains("width: var(--s6)"), "{avatar}");
        assert!(avatar.contains("border: 1px solid"), "{avatar}");
        assert!(sheet.contains("* { box-sizing: border-box; }"));
        assert_eq!(AVATAR_PHOTO_SIDE, 24 - 2);
    }

    #[test]
    fn a_member_photo_is_served_under_their_profile() {
        let (g, u) = (Uuid::from_u128(1), Uuid::from_u128(2));
        assert_eq!(
            member_photo_url(g, u),
            format!("/groups/{g}/members/{u}/avatar")
        );
    }

    #[test]
    fn the_avatar_icon_is_the_photo_only_for_a_member_who_has_one() {
        assert_eq!(Icon::avatar(true), Icon::Photo);
        assert_eq!(Icon::avatar(false), Icon::Initial);
    }

    /// With a photo, the link's icon is the member's photo as that group
    /// serves it; the name still names the link.
    #[test]
    fn member_link_with_a_photo_holds_the_photo_of_that_group() {
        let (g, u) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let html = member_link(g, u, "Alice", Icon::Photo);
        let photo = member_photo_url(g, u);
        assert!(
            html.contains(&member_avatar(u, "Alice", Some(&photo))),
            "{html}"
        );
        assert!(html.contains("<strong>Alice</strong>"), "{html}");
    }

    #[test]
    fn member_link_leads_to_the_profile_in_that_group() {
        let (g, u) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let html = member_link(g, u, "Alice", Icon::Initial);
        assert!(
            html.starts_with(&format!(
                r#"<a class="member" href="/groups/{g}/members/{u}">"#
            )),
            "{html}"
        );
        assert!(html.ends_with("</a>"), "{html}");
    }

    /// The link's accessible name is the member's name: the avatar inside it
    /// stays `aria-hidden`, so a screen reader does not say the initial
    /// before the name it duplicates.
    #[test]
    fn member_link_is_named_by_the_member_and_holds_the_icon() {
        let (g, u) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let html = member_link(g, u, "Alice", Icon::Initial);
        assert!(html.contains(&member_avatar(u, "Alice", None)), "{html}");
        assert!(html.contains("<strong>Alice</strong>"), "{html}");
        let bare = member_link(g, u, "Alice", Icon::None);
        assert!(!bare.contains("avatar"), "{bare}");
        assert!(bare.contains("Alice"), "{bare}");
    }

    #[test]
    fn member_link_escapes_the_display_name() {
        let html = member_link(Uuid::nil(), Uuid::nil(), "<b>\"x\"</b>", Icon::Initial);
        assert!(!html.contains("<b>"), "{html}");
        assert!(html.contains("&lt;b&gt;"), "{html}");
    }

    #[test]
    fn escapes_label_and_name() {
        let html = password_field("a<b>", "x\"y", "new-password", false);
        assert!(html.contains("a&lt;b&gt;"));
        assert!(html.contains("x&quot;y"));
        assert!(!html.contains("a<b>"));
    }

    // -- navigation, current page (#69) --------------------------------
    //
    // The eight nav links rendered identically whatever page was open, so
    // nothing said where you were. `aria-current="page"` is the answer for
    // assistive tech and the hook the stylesheet tints; the only piece of
    // logic it needs is "does this link lead to the page I am on", and that
    // is the function below.

    #[test]
    fn a_nav_link_is_current_on_its_own_page() {
        assert!(nav_link_is_current("/", "/"));
        assert!(nav_link_is_current("/agenda", "/agenda"));
        assert!(nav_link_is_current("/grocery-list", "/grocery-list"));
    }

    #[test]
    fn a_nav_link_is_current_on_the_pages_below_it() {
        // A section link stays lit while you are inside the section: the
        // agenda tab is still where `/agenda/new` lives.
        for path in ["/agenda/new", "/agenda/imports", "/agenda/imports/new"] {
            assert!(nav_link_is_current("/agenda", path), "{path}");
        }
        assert!(nav_link_is_current("/groups", "/groups/new"));
        // The Admin link points at one of the two admin screens, and has to
        // stay lit on the other.
        assert!(nav_link_is_current("/admin/users", "/admin/groups"));
    }

    #[test]
    fn only_one_nav_link_is_current_on_any_page() {
        // Two lit tabs are worse than none. `/` matching by prefix would
        // light Accueil on every page of the app, and a plain `starts_with`
        // would light Groupes on `/grocery-list`.
        // Not named `NAV`: `e2e/scripts/lib/measure-core.ts` reads the real
        // table out of this file and refuses a second one, on purpose.
        const HREFS: [&str; 9] = [
            "/",
            "/agenda",
            "/stocks",
            "/recipes",
            "/grocery-list",
            "/budget",
            "/messagerie",
            "/groups",
            "/admin/users",
        ];
        for path in [
            "/",
            "/agenda",
            "/agenda/new",
            "/stocks/new",
            "/recipes",
            "/grocery-list",
            "/budget/new",
            "/messagerie",
            "/groups/new",
            "/admin/groups",
        ] {
            let lit: Vec<&str> = HREFS
                .into_iter()
                .filter(|href| nav_link_is_current(href, path))
                .collect();
            assert_eq!(lit.len(), 1, "on `{path}`, lit links: {lit:?}");
        }
    }

    #[test]
    fn a_page_outside_the_nav_lights_nothing() {
        // The three public legal documents, reachable from the footer, and
        // the account screens, reachable from the header, are not nav tabs.
        for path in [
            "/privacy-policy",
            "/legal-notice",
            "/terms-of-service",
            "/account",
            "/account/export",
        ] {
            for href in ["/", "/agenda", "/groups", "/admin/users"] {
                assert!(!nav_link_is_current(href, path), "{href} on {path}");
            }
        }
    }

    #[test]
    fn the_query_string_is_not_part_of_the_page() {
        // Every mutating action bounces back with `?notice=…`/`?error=…`
        // (PRG), so the current path routinely arrives with one attached.
        assert!(nav_link_is_current("/", "/?notice=x"));
        assert!(nav_link_is_current(
            "/groups",
            "/groups?notice=group_created"
        ));
        assert!(nav_link_is_current(
            "/agenda",
            "/agenda?month=2026-07#day-3"
        ));
        assert!(!nav_link_is_current("/agenda", "/?month=2026-07"));
    }

    #[test]
    fn a_trailing_slash_does_not_change_the_page() {
        assert!(nav_link_is_current("/agenda", "/agenda/"));
        assert!(nav_link_is_current("/", "/"));
    }

    /// A session, for the two header tests below.
    fn me(is_superadmin: bool) -> MeResponse {
        MeResponse {
            user_id: Uuid::nil(),
            email: "alice@example.test".to_string(),
            display_name: "Alice".to_string(),
            email_verified: true,
            is_superadmin,
            has_password: true,
            deletion_requested_at: None,
            terms_accepted_version: None,
        }
    }

    /// The active family of the header tests below.
    fn family(name: &str) -> GroupSummary {
        GroupSummary {
            group_id: Uuid::from_u128(1),
            name: name.to_string(),
            role: "owner".to_string(),
            accent: "sarcelle".to_string(),
            ownership_notice: None,
            access_policies: Vec::new(),
        }
    }

    /// The two dispositions of the one navigation markup (#523).
    #[derive(Clone, Copy, PartialEq)]
    enum Layout {
        Phone,
        Pc,
    }

    /// `html` without the spans opened by `open`, and their content: the
    /// ones the layout under test does not draw, spans nested in them
    /// included.
    fn without_spans(html: &str, open: &str) -> String {
        let mut out = html.to_string();
        while let Some(at) = out.find(open) {
            out.replace_range(at..span_end(&out, at), "");
        }
        out
    }

    /// The offset just past the `</span>` that closes the span opened at
    /// `at`.
    fn span_end(html: &str, at: usize) -> usize {
        let mut depth = 0;
        let mut i = at;
        loop {
            let next_open = html[i + 1..].find("<span").map(|o| i + 1 + o);
            let next_close = i + 1 + html[i + 1..].find("</span>").expect("a closed span");
            match next_open {
                Some(o) if o < next_close => {
                    depth += 1;
                    i = o;
                }
                _ if depth == 0 => return next_close + "</span>".len(),
                _ => {
                    depth -= 1;
                    i = next_close;
                }
            }
        }
    }

    /// `html` without its `aria-hidden` spans — the pastille, the avatar's
    /// initial — which hold text only. An icon keeps its place: it holds
    /// no text.
    fn without_hidden_spans(html: &str) -> String {
        let hidden = r#"aria-hidden="true">"#;
        let mut out = html.to_string();
        let mut from = 0;
        while let Some(found) = out[from..].find(hidden) {
            let attr = from + found;
            let at = out[..attr].rfind('<').expect("an opening tag");
            if !out[at..].starts_with("<span") {
                from = attr + hidden.len();
                continue;
            }
            let end = span_end(&out, at);
            out.replace_range(at..end, "");
            from = at;
        }
        out
    }

    /// The text of `html`, tags dropped and whitespace collapsed.
    fn text_of(html: &str) -> String {
        let mut text = String::new();
        let mut in_tag = false;
        for c in html.chars() {
            match c {
                '<' => in_tag = true,
                '>' => in_tag = false,
                c if !in_tag => text.push(c),
                _ => {}
            }
        }
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// What one layout of `header` shows in its navigation: each link's
    /// `href` and the name it is read by. A link classed `pc` is not drawn
    /// on a phone, nor a `phone` one on a PC; the same goes for the spans
    /// inside a link, which is how one link carries two labels. The
    /// `aria-hidden` pastille is left out, its words are not.
    fn destinations(header: &str, layout: Layout) -> Vec<(String, String)> {
        drawn_links(header, layout)
            .into_iter()
            .map(|(href, name, _)| (href, name))
            .collect()
    }

    /// The links one layout of `header` draws and marks `aria-current`:
    /// what an assistive technology announces as the current page there.
    fn current_links(header: &str, layout: Layout) -> Vec<(String, String)> {
        drawn_links(header, layout)
            .into_iter()
            .filter(|(_, _, current)| *current)
            .map(|(href, name, _)| (href, name))
            .collect()
    }

    /// `destinations`, each link with whether it carries `aria-current`.
    fn drawn_links(header: &str, layout: Layout) -> Vec<(String, String, bool)> {
        let hidden = match layout {
            Layout::Phone => "pc",
            Layout::Pc => "phone",
        };
        let nav = &header[header.find("<nav").expect("a nav")..];
        let nav = &nav[..nav.find("</nav>").expect("the nav's end")];
        nav.split("<a ")
            .skip(1)
            .filter_map(|link| {
                let tag = &link[..link.find('>').expect("an opening tag")];
                let class = tag
                    .split(r#"class=""#)
                    .nth(1)
                    .and_then(|c| c.split('"').next())
                    .unwrap_or("");
                if class.split(' ').any(|c| c == hidden) {
                    return None;
                }
                let href = tag
                    .split(r#"href=""#)
                    .nth(1)?
                    .split('"')
                    .next()?
                    .to_string();
                let inner = &link[link.find('>').expect("an opening tag") + 1..];
                let inner = &inner[..inner.find("</a>").expect("a closed link")];
                let shown = without_spans(inner, &format!(r#"<span class="{hidden}">"#));
                let shown = without_hidden_spans(&shown);
                let current = tag.contains(r#"aria-current="page""#);
                Some((href, text_of(&shown), current))
            })
            .collect()
    }

    fn hrefs_and_names(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(h, n)| (h.to_string(), n.to_string()))
            .collect()
    }

    #[test]
    fn a_phone_gets_six_tabs() {
        // #523: Accueil, Agenda, Courses, Cuisine (which opens the stocks),
        // Messages and Profil. Budget is reached from its card on the home
        // page; the families and the account are under Profil.
        let header = app_header(&me(false), Some(&family("Famille Martin")), "/", 0, 0, 0);
        assert_eq!(
            destinations(&header, Layout::Phone),
            hrefs_and_names(&[
                ("/", "Accueil"),
                ("/agenda", "Agenda"),
                ("/grocery-list", "Courses"),
                ("/stocks", "Cuisine"),
                ("/messagerie", "Messages"),
                ("/account", "Profil"),
            ])
        );
    }

    #[test]
    fn a_standard_member_is_shown_no_budget_link() {
        // #531: a child of the family is a standard member, kept out of the
        // budget; an admin and the owner keep the link.
        let mut standard = family("Famille Martin");
        standard.role = "standard".to_string();
        let header = app_header(&me(false), Some(&standard), "/", 0, 0, 0);
        assert!(!header.contains("/budget"), "{header}");
        assert_eq!(destinations(&header, Layout::Pc).len(), 8);
        let mut admin = family("Famille Martin");
        admin.role = "admin".to_string();
        let header = app_header(&me(false), Some(&admin), "/", 0, 0, 0);
        assert!(header.contains(r#"href="/budget""#), "{header}");
    }

    #[test]
    fn the_budget_link_follows_the_familys_threshold() {
        // #865: the owner lowers the budget to `standard`, or raises it to
        // `owner`.
        let with = |role: &str, min_role: &str| {
            let mut g = family("Famille Martin");
            g.role = role.to_string();
            g.access_policies = vec![manage_our_home_shared::dto::groups::AccessPolicy {
                feature: "budget".to_string(),
                min_role: min_role.to_string(),
            }];
            app_header(&me(false), Some(&g), "/", 0, 0, 0)
        };
        let header = with("standard", "standard");
        assert!(header.contains(r#"href="/budget""#), "{header}");
        let header = with("admin", "owner");
        assert!(!header.contains("/budget"), "{header}");
        let header = with("owner", "owner");
        assert!(header.contains(r#"href="/budget""#), "{header}");
    }

    #[test]
    fn a_pc_gets_the_whole_list_and_the_profile_block_last() {
        // The owner's list: Budget is for owners and admins (#531);
        // Notifications closes it (#535).
        let header = app_header(&me(false), Some(&family("Famille Martin")), "/", 0, 0, 0);
        assert_eq!(
            destinations(&header, Layout::Pc),
            hrefs_and_names(&[
                ("/", "Accueil"),
                ("/agenda", "Agenda"),
                ("/grocery-list", "Courses"),
                ("/stocks", "Stocks"),
                ("/recipes", "Recettes"),
                ("/budget", "Budget"),
                ("/messagerie", "Messagerie"),
                ("/notifications", "Notifications"),
                ("/account", "Profil : Alice Famille Martin"),
            ])
        );
    }

    #[test]
    fn the_admin_link_is_on_the_pc_list_of_the_superadmin_only() {
        let admin = app_header(&me(true), Some(&family("F")), "/", 0, 0, 0);
        let pc = destinations(&admin, Layout::Pc);
        assert_eq!(
            pc[pc.len() - 2],
            ("/admin/users".to_string(), "Admin".to_string())
        );
        // The phone bar keeps its six tabs.
        assert_eq!(destinations(&admin, Layout::Phone).len(), 6);
        let member = app_header(&me(false), Some(&family("F")), "/", 0, 0, 0);
        assert!(!member.contains("/admin"), "{member}");
    }

    #[test]
    fn the_notifications_entry_is_on_the_pc_list_only() {
        // #535: a phone reaches the centre through the home's bell, and
        // keeps its six tabs.
        let header = app_header(&me(false), Some(&family("F")), "/", 0, 0, 0);
        assert!(!destinations(&header, Layout::Phone)
            .iter()
            .any(|(href, _)| href == "/notifications"));
        assert!(destinations(&header, Layout::Pc)
            .contains(&("/notifications".to_string(), "Notifications".to_string())));
    }

    #[test]
    fn the_notifications_entry_wears_its_own_count() {
        let header = app_header(&me(false), Some(&family("F")), "/agenda", 2, 3, 0);
        assert!(
            destinations(&header, Layout::Pc).contains(&(
                "/notifications".to_string(),
                "Notifications (3 non lues)".to_string()
            )),
            "{header}"
        );
        // The messages keep theirs, apart.
        assert!(destinations(&header, Layout::Pc).contains(&(
            "/messagerie".to_string(),
            "Messagerie (2 non lus)".to_string()
        )));
        assert_eq!(header.matches(r#"class="badge warn""#).count(), 2);
        // None at zero.
        let header = app_header(&me(false), Some(&family("F")), "/agenda", 0, 0, 0);
        assert!(!header.contains("badge"), "{header}");
    }

    #[test]
    fn every_destination_but_the_profile_carries_its_icon() {
        let header = app_header(&me(true), Some(&family("F")), "/", 0, 0, 0);
        let nav = &header[header.find("<nav").unwrap()..header.find("</nav>").unwrap()];
        for link in nav.split("<a ").skip(1) {
            let link = &link[..link.find("</a>").unwrap()];
            if link.contains(r#"href="/account""#) {
                // The caller's own initial stands in for an icon.
                assert!(link.contains(r#"class="avatar""#), "{link}");
            } else {
                assert!(link.contains(r#"<svg class="icon""#), "{link}");
            }
        }
    }

    #[test]
    fn the_profile_block_names_the_caller_and_the_active_family() {
        let header = app_header(&me(false), Some(&family("Les <Martin>")), "/", 0, 0, 0);
        let link = &header[header.find(r#"href="/account""#).unwrap()..];
        let link = &link[..link.find("</a>").unwrap()];
        // The name alone in its element: the suite finds it by its exact text.
        assert!(link.contains("<span>Alice</span>"), "{link}");
        assert!(link.contains("Les &lt;Martin&gt;"), "{link}");
        assert!(!link.contains("<Martin>"), "{link}");
        // Without a family, the block says so rather than leaving a gap.
        let header = app_header(&me(false), None, "/", 0, 0, 0);
        assert!(header.contains("Aucune famille"), "{header}");
    }

    #[test]
    fn the_header_holds_no_form() {
        // The family switcher and the logout button moved to the profile
        // (#529), which posts to the same `POST /groups/switch` without JS.
        let header = app_header(&me(false), Some(&family("F")), "/", 0, 0, 0);
        assert!(!header.contains("<form"), "{header}");
        assert!(!header.contains("<select"), "{header}");
    }

    #[test]
    fn exactly_one_drawn_link_is_current_on_every_page_of_the_navigation() {
        // Counted per layout: a link one layout does not draw is out of its
        // accessibility tree too (`display: none`). `None`: the page has no
        // entry in that layout, and nothing is lit rather than a guess.
        for (path, phone, pc) in [
            ("/", Some(("/", "Accueil")), Some(("/", "Accueil"))),
            (
                "/agenda/new",
                Some(("/agenda", "Agenda")),
                Some(("/agenda", "Agenda")),
            ),
            (
                "/grocery-list",
                Some(("/grocery-list", "Courses")),
                Some(("/grocery-list", "Courses")),
            ),
            (
                "/stocks/new",
                Some(("/stocks", "Cuisine")),
                Some(("/stocks", "Stocks")),
            ),
            // The recipes have no tab on a phone: Cuisine, which leads to
            // their segment, is the current one there.
            (
                "/recipes",
                Some(("/stocks", "Cuisine")),
                Some(("/recipes", "Recettes")),
            ),
            ("/budget", None, Some(("/budget", "Budget"))),
            (
                "/messagerie",
                Some(("/messagerie", "Messages")),
                Some(("/messagerie", "Messagerie")),
            ),
            (
                "/notifications",
                None,
                Some(("/notifications", "Notifications")),
            ),
            ("/admin/groups", None, Some(("/admin/users", "Admin"))),
            (
                "/account",
                Some(("/account", "Profil")),
                Some(("/account", "Profil : Alice F")),
            ),
            (
                "/account/export",
                Some(("/account", "Profil")),
                Some(("/account", "Profil : Alice F")),
            ),
            // The families are under Profil, so their pages light it.
            (
                "/groups",
                Some(("/account", "Profil")),
                Some(("/account", "Profil : Alice F")),
            ),
            (
                "/groups/new",
                Some(("/account", "Profil")),
                Some(("/account", "Profil : Alice F")),
            ),
        ] {
            let header = app_header(&me(true), Some(&family("F")), path, 0, 0, 0);
            for (layout, expected) in [(Layout::Phone, phone), (Layout::Pc, pc)] {
                assert_eq!(
                    current_links(&header, layout),
                    hrefs_and_names(expected.as_slice()),
                    "on {path}: {header}"
                );
            }
        }
        let header = app_header(&me(true), Some(&family("F")), "/privacy-policy", 0, 0, 0);
        assert!(!header.contains("aria-current"), "{header}");
    }

    #[test]
    fn the_header_marks_exactly_one_link_as_the_current_page() {
        let header = app_header(&me(true), None, "/agenda/new", 0, 0, 0);
        assert_eq!(
            header.matches(r#"aria-current="page""#).count(),
            1,
            "header: {header}"
        );
        assert!(header.contains(r#"<a class="navlink" href="/agenda" aria-current="page">"#));
        // Every nav link wears the component class, current or not — that is
        // what takes the navigation out of `.muted`: seven destinations and
        // the phone's Cuisine tab, Notifications (#535), the Admin one a
        // superadmin gets, and the profile.
        assert_eq!(header.matches(r#"class="navlink"#).count(), 11);
    }

    // -- unread badge on the Messagerie tab (#463) -------------------------

    #[test]
    fn no_unread_message_means_no_badge() {
        assert_eq!(unread_badge(0), "");
    }

    #[test]
    fn the_badge_shows_the_count_and_says_it_in_words() {
        let badge = unread_badge(3);
        assert!(
            badge.contains(r#"<span class="badge warn" aria-hidden="true">3</span>"#),
            "{badge}"
        );
        assert!(
            badge.contains(r#"<span class="sr-only"> (3 non lus)</span>"#),
            "{badge}"
        );
    }

    #[test]
    fn one_unread_message_is_singular() {
        assert!(
            unread_badge(1).contains(" (1 non lu)<"),
            "{}",
            unread_badge(1)
        );
    }

    #[test]
    fn no_unread_notification_means_no_badge() {
        assert_eq!(notifications_badge(0), "");
    }

    #[test]
    fn the_notifications_badge_says_its_count_in_the_feminine() {
        // #535: "Notifications (3 non lues)" — the form of the Messagerie
        // tab's name, the gender of the word.
        assert_eq!(
            notifications_badge(3),
            r#"<span class="badge warn" aria-hidden="true">3</span><span class="sr-only"> (3 non lues)</span>"#
        );
        assert!(notifications_badge(1).contains("> (1 non lue)<"));
    }

    #[test]
    fn the_notifications_badge_stops_at_99_plus_for_the_eye_only() {
        assert!(notifications_badge(99).contains(r#"aria-hidden="true">99</span>"#));
        let badge = notifications_badge(100);
        assert!(
            badge.contains(r#"aria-hidden="true">99+</span>"#),
            "{badge}"
        );
        assert!(badge.contains(" (100 non lues)"), "{badge}");
    }

    #[test]
    fn the_visible_count_stops_at_99_plus_and_the_spoken_one_does_not() {
        assert!(unread_badge(99).contains(r#"aria-hidden="true">99</span>"#));
        let badge = unread_badge(250);
        assert!(
            badge.contains(r#"aria-hidden="true">99+</span>"#),
            "{badge}"
        );
        assert!(badge.contains(" (250 non lus)"), "{badge}");
    }

    // -- expiring badge on the Stocks tab (#564) ---------------------------

    #[test]
    fn no_expiring_article_means_no_badge() {
        assert_eq!(expiring_badge(0), "");
    }

    #[test]
    fn the_expiring_badge_says_its_count_in_words() {
        assert_eq!(
            expiring_badge(3),
            r#"<span class="badge warn" aria-hidden="true">3</span><span class="sr-only"> (3 bientôt périmés)</span>"#
        );
        assert!(
            expiring_badge(1).contains("> (1 bientôt périmé)<"),
            "{}",
            expiring_badge(1)
        );
    }

    #[test]
    fn the_expiring_badge_stops_at_99_plus_for_the_eye_only() {
        assert!(expiring_badge(99).contains(r#"aria-hidden="true">99</span>"#));
        let badge = expiring_badge(100);
        assert!(
            badge.contains(r#"aria-hidden="true">99+</span>"#),
            "{badge}"
        );
        assert!(badge.contains(" (100 bientôt périmés)"), "{badge}");
    }

    #[test]
    fn the_stocks_tab_wears_the_expiring_count_on_both_layouts() {
        let header = app_header(&me(false), Some(&family("F")), "/agenda", 0, 0, 2);
        for (layout, name) in [
            (Layout::Phone, "Cuisine (2 bientôt périmés)"),
            (Layout::Pc, "Stocks (2 bientôt périmés)"),
        ] {
            assert!(
                destinations(&header, layout).contains(&("/stocks".to_string(), name.to_string())),
                "{header}"
            );
        }
        // The phone's Cuisine tab and the PC's Stocks entry, nothing else.
        assert_eq!(header.matches(r#"class="badge warn""#).count(), 2);
        let header = app_header(&me(false), Some(&family("F")), "/agenda", 0, 0, 0);
        assert!(!header.contains("badge"), "{header}");
    }

    #[test]
    fn the_header_puts_the_badge_on_the_messagerie_tab_only() {
        let header = app_header(&me(false), None, "/agenda", 3, 0, 0);
        let link = &header[header
            .find(r#"href="/messagerie""#)
            .expect("messagerie tab")..];
        let link = &link[..link.find("</a>").expect("end of the tab")];
        assert!(link.contains(">Messagerie<"), "{link}");
        assert!(link.contains(" (3 non lus)"), "{link}");
        assert_eq!(header.matches(r#"class="badge warn""#).count(), 1);
        // Both labels of the tab carry the count in their name.
        for (layout, name) in [
            (Layout::Phone, "Messages (3 non lus)"),
            (Layout::Pc, "Messagerie (3 non lus)"),
        ] {
            assert!(
                destinations(&header, layout)
                    .contains(&("/messagerie".to_string(), name.to_string())),
                "{header}"
            );
        }
        assert_eq!(header.matches(r#"aria-current="page""#).count(), 1);
    }

    #[test]
    fn the_header_has_no_badge_without_unread_messages() {
        let header = app_header(&me(false), None, "/agenda", 0, 0, 0);
        assert!(!header.contains("badge"), "{header}");
    }

    #[test]
    fn the_account_link_is_current_on_the_account_screens() {
        // The profile is a destination like any other; on /account/export
        // the header has to say so too.
        let header = app_header(&me(false), None, "/account/export", 0, 0, 0);
        assert!(header.contains(r#"href="/account" aria-current="page""#));
        assert_eq!(header.matches(r#"aria-current="page""#).count(), 1);
    }

    #[test]
    fn the_header_navigation_is_not_secondary_content() {
        // The nav sat in a `.muted` block: grey, 0.875rem, ranked below the
        // content it leads to (#69). The family under the caller's name in
        // the profile block is the one secondary line it holds.
        let header = app_header(&me(false), Some(&family("F")), "/", 0, 0, 0);
        let nav = &header[..header.find(r#"href="/account""#).expect("the profile link")];
        assert!(
            !nav.contains("muted"),
            "the main navigation is still styled as secondary content: {nav}"
        );
    }

    // -- the kitchen segment (#523) ----------------------------------------

    #[test]
    fn the_kitchen_segment_lights_the_page_it_is_on() {
        let stocks = kitchen_segment("/stocks");
        assert!(
            stocks.starts_with(r#"<nav class="segment" aria-label="Cuisine">"#),
            "{stocks}"
        );
        assert!(
            stocks.contains(r#"<a href="/stocks" aria-current="page">Stocks</a>"#),
            "{stocks}"
        );
        assert!(
            stocks.contains(r#"<a href="/recipes">Recettes</a>"#),
            "{stocks}"
        );
        let recipes = kitchen_segment("/recipes?notice=x");
        assert!(
            recipes.contains(r#"<a href="/stocks">Stocks</a>"#),
            "{recipes}"
        );
        assert!(
            recipes.contains(r#"<a href="/recipes" aria-current="page">Recettes</a>"#),
            "{recipes}"
        );
    }

    // -- style.css tokens (#65) ----------------------------------------
    //
    // The dark theme broke because two tokens were referenced with a light
    // `var(--x, #hex)` fallback and never defined anywhere: the fallback
    // always won, so light mode looked correct and dark mode silently
    // painted near-white behind near-white text. Nothing in the build or
    // the browser reports that. These tests are the guard for both halves
    // of it — the undefined token, and the fallback that hid it.

    use super::css_without_comments as css;

    /// The body of the first `<selector> {` … `}` block starting at or
    /// after `from`, plus the offset just past it.
    fn block_after(css: &str, selector: &str, from: usize) -> (String, usize) {
        let head = from
            + css[from..]
                .find(selector)
                .unwrap_or_else(|| panic!("`{selector}` not found in style.css"));
        let open = head
            + css[head..]
                .find('{')
                .unwrap_or_else(|| panic!("`{selector}` has no opening brace"));
        // No closing brace means the caller handed us a slice that was
        // already cut at one — the nested `:root` of the dark media query.
        let close = css[open..].find('}').map_or(css.len(), |i| open + i);
        (css[open + 1..close].to_string(), close + 1)
    }

    /// The custom properties *declared* in a block — `--name:` on the left
    /// of a colon, ignoring `var(--name)` references on the right.
    fn declared_tokens(block: &str) -> BTreeSet<String> {
        block
            .split(';')
            .filter_map(|decl| decl.split_once(':'))
            .map(|(name, _)| name.trim())
            .filter(|name| name.starts_with("--"))
            .map(str::to_string)
            .collect()
    }

    /// The tokens a block declares with a *literal* colour — `#hex`,
    /// `rgb(…)`, `hsl(…)` — anywhere in the value, not only at its start: a
    /// shadow (`--shadow`, #521) holds its colour after the offsets. Those
    /// are the ones each theme has to restate. A token holding a length, a
    /// font size, or a reference to another token resolves the same way
    /// whatever the theme, so it needs no dark entry.
    fn literal_colour_tokens(block: &str) -> BTreeSet<String> {
        block
            .split(';')
            .filter_map(|decl| decl.split_once(':'))
            .map(|(name, value)| (name.trim(), value.trim()))
            .filter(|(name, value)| {
                name.starts_with("--")
                    && (value.contains('#') || value.contains("rgb") || value.contains("hsl"))
            })
            .map(|(name, _)| name.to_string())
            .collect()
    }

    /// `var(--name)`, assembled instead of written out: the reference scan
    /// below reads this file too, and a literal `var(--…)` inside a test
    /// expectation would register as a reference to satisfy.
    fn var_of(token: &str) -> String {
        format!("var({token})")
    }

    /// Every custom-property reference in `src`, paired with whether it
    /// carries a fallback value.
    ///
    /// Whole-line comments are skipped: this module documents the very
    /// pattern it forbids, and prose about a rule is not a breach of it.
    fn var_references(src: &str) -> Vec<(String, bool)> {
        let mut refs = Vec::new();
        for line in src.lines().filter(|l| !l.trim_start().starts_with("//")) {
            let mut rest = line;
            while let Some(at) = rest.find("var(") {
                rest = &rest[at + "var(".len()..];
                let inner = &rest[..rest.find(')').unwrap_or(rest.len())];
                if !inner.starts_with("--") {
                    continue;
                }
                let (name, has_fallback) = match inner.split_once(',') {
                    Some((name, _)) => (name.trim(), true),
                    None => (inner.trim(), false),
                };
                refs.push((name.to_string(), has_fallback));
            }
        }
        refs
    }

    /// `(path, contents)` for every `.rs` file under `src/`, so the scan
    /// covers the inline `style="…"` attributes in the routes and not just
    /// the stylesheet.
    fn rust_sources() -> Vec<(String, String)> {
        fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
            for entry in std::fs::read_dir(dir).expect("readable source dir") {
                let path = entry.expect("readable dir entry").path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let body = std::fs::read_to_string(&path).expect("readable source file");
                    out.push((path.display().to_string(), body));
                }
            }
        }
        let mut out = Vec::new();
        walk(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut out,
        );
        assert!(!out.is_empty(), "found no Rust sources to scan");
        out
    }

    /// `(path, contents)` for the stylesheet *and* every Rust source, which
    /// is what a rule about colour has to cover: 173 of the declarations that
    /// paint something live in inline `style="…"` attributes in the routes,
    /// not in the sheet.
    fn styled_sources() -> Vec<(String, String)> {
        let mut out = rust_sources();
        out.push(("style.css".to_string(), css()));
        out
    }

    /// Every run of declarations that paints a solid `--accent` or `--error`
    /// surface, cut at the end of the group it belongs to: the closing quote
    /// of a route's inline `style="…"` attribute, or the closing brace of a
    /// CSS rule. Whitespace after each `:` is dropped so one needle matches
    /// both syntaxes. `--accent-bg` and `--error-soft` do not match: the
    /// closing paren is part of the needle, and a tint is not a solid.
    fn solid_tinted_surfaces(src: &str) -> Vec<String> {
        let flat = src.replace(": ", ":");
        let mut out = Vec::new();
        for token in ["--accent", "--error"] {
            let needle = format!("background:var({token})");
            let mut from = 0;
            while let Some(at) = flat[from..].find(&needle) {
                let start = from + at;
                let end = flat[start..]
                    .find(['}', '"'])
                    .map_or(flat.len(), |i| start + i);
                out.push(flat[start..end].to_string());
                from = start + needle.len();
            }
        }
        out
    }

    #[test]
    fn every_token_referenced_anywhere_is_defined_in_root() {
        let (root, _) = block_after(&css(), ":root", 0);
        let defined = declared_tokens(&root);

        let mut missing = Vec::new();
        for (path, body) in rust_sources() {
            for (name, _) in var_references(&body) {
                if !defined.contains(&name) {
                    missing.push(format!("{name} ({path})"));
                }
            }
        }
        for (name, _) in var_references(&css()) {
            if !defined.contains(&name) {
                missing.push(format!("{name} (style.css)"));
            }
        }
        assert!(
            missing.is_empty(),
            "CSS custom properties used but never defined in `:root`: {missing:?}"
        );
    }

    #[test]
    fn no_var_reference_carries_a_hardcoded_fallback() {
        // DESIGN.md → Couleur → Règles bans the hardcoded fallback. It is
        // not a safety net, it is a way of shipping a missing token that
        // only misbehaves in the theme nobody screenshotted.
        let mut offenders = Vec::new();
        for (path, body) in rust_sources() {
            for (name, has_fallback) in var_references(&body) {
                if has_fallback {
                    offenders.push(format!("{name} ({path})"));
                }
            }
        }
        // The stylesheet is where the CSS is written first, so it is the most
        // likely home for the pattern — and it is exactly where #65 hid.
        for (name, has_fallback) in var_references(&css()) {
            if has_fallback {
                offenders.push(format!("{name} (style.css)"));
            }
        }
        assert!(
            offenders.is_empty(),
            "a hardcoded var() fallback is forbidden by DESIGN.md \
             (Couleur → Règles); offenders: {offenders:?}"
        );
    }

    #[test]
    fn every_colour_token_is_restated_in_the_dark_theme() {
        // A colour token left out of the dark block keeps its light value
        // there. #65 was that fault *behind* the text: `--fg` flipped to
        // near-white while `--accent-bg` stayed near-white. #74 is the same
        // fault in *front* of it: `--accent` was declared once, in light, and
        // serves as link colour, so every link sat at 2.71:1 in dark.
        // Naming the tokens by hand is what let the second one through — the
        // first list covered only what paints behind `--fg` — so the list is
        // now derived from the stylesheet: every literal colour, whichever
        // side of the text it lands on.
        //
        // Since #585 the dark theme has two triggers, and each is read on
        // its own: a token the served sheet left out of either keeps its
        // light value under that one.
        let sheet = css();
        let (root, _) = block_after(&sheet, ":root", 0);
        assert!(
            literal_colour_tokens(&root).contains("--accent"),
            "the light theme should declare `--accent` as a literal colour"
        );
        let faults = dark_theme_faults(&sheet);
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    /// What is wrong with the dark theme of `sheet`, one line per fault: a
    /// literal colour of `:root` that one trigger does not restate, a
    /// trigger that leaves the native controls light, and a forced Clair
    /// that leaves them dark (it keeps `:root`'s tokens, the derived block
    /// excluding it, but the device would still darken its controls).
    fn dark_theme_faults(sheet: &str) -> Vec<String> {
        let (root, _) = block_after(sheet, ":root", 0);
        let light = literal_colour_tokens(&root);
        let mut faults = Vec::new();
        for (trigger, dark) in dark_blocks(sheet) {
            if !dark.contains("color-scheme: dark") {
                faults.push(format!("`{trigger}` leaves the native controls light"));
            }
            let declared = declared_tokens(&dark);
            let missing: Vec<&String> = light.difference(&declared).collect();
            if !missing.is_empty() {
                faults.push(format!(
                    "colour tokens never restated under `{trigger}`, \
                     so they keep their light value in the dark theme: {missing:?}"
                ));
            }
        }
        let (forced_light, _) = block_after(sheet, r#":root[data-theme="light"] {"#, 0);
        if !forced_light.contains("color-scheme: light") {
            faults.push("a forced Clair leaves the native controls dark".to_string());
        }
        faults
    }

    /// The two blocks the dark tokens apply from (#585), each named by its
    /// trigger: the visitor's choice, and the device's when there is none.
    fn dark_blocks(sheet: &str) -> [(&'static str, String); 2] {
        let explicit = format!("{} {{", crate::theme::DARK_SELECTOR);
        let (chosen, _) = block_after(sheet, &explicit, 0);
        // `block_after` stops at the first `}`, which inside the media query
        // is the end of its nested rule — so the media body it hands back
        // *is* that rule, minus its closing brace.
        let (media, _) = block_after(sheet, crate::theme::DEVICE_DARK_MEDIA, 0);
        let (device, _) = block_after(&media, crate::theme::DEVICE_DARK_SELECTOR, 0);
        [
            (crate::theme::DARK_SELECTOR, chosen),
            (crate::theme::DEVICE_DARK_MEDIA, device),
        ]
    }

    /// A token missing from one trigger is caught on that trigger alone,
    /// whichever it is: the served sheet derives one block from the other,
    /// so this guards the derivation as much as the source.
    #[test]
    fn a_token_missing_from_either_dark_trigger_fails() {
        let sheet = |chosen: &str, device: &str| {
            format!(
                r#":root {{ --bg: #fff; --fg: #000; }}
:root[data-theme="light"] {{ color-scheme: light; }}
:root[data-theme="dark"] {{ color-scheme: dark; {chosen} }}
@media (prefers-color-scheme: dark) {{ :root:not([data-theme="light"]) {{ color-scheme: dark; {device} }} }}"#
            )
        };
        let both = "--bg: #111; --fg: #eee;";
        assert!(dark_theme_faults(&sheet(both, both)).is_empty());
        // The derived sheet is whole by construction.
        let derived = crate::theme::with_device_theme(
            r#":root { --bg: #fff; --fg: #000; }
:root[data-theme="light"] { color-scheme: light; }
:root[data-theme="dark"] { color-scheme: dark; --bg: #111; --fg: #eee; }"#,
        );
        assert!(dark_theme_faults(&derived).is_empty(), "{derived}");
        for (chosen, device, trigger) in [
            ("--bg: #111;", both, crate::theme::DARK_SELECTOR),
            (both, "--bg: #111;", crate::theme::DEVICE_DARK_MEDIA),
        ] {
            let faults = dark_theme_faults(&sheet(chosen, device));
            assert_eq!(faults.len(), 1, "{faults:?}");
            assert!(
                faults[0].contains(trigger) && faults[0].contains("--fg"),
                "{faults:?}"
            );
        }
    }

    #[test]
    fn a_token_that_holds_a_colour_anywhere_in_its_value_is_a_colour_token() {
        // A shadow is a colour too (#521): `--shadow` holds `rgba(…)` after
        // its offsets, and a light-only shadow is the #65 fault again — the
        // light value carried into the dark theme, where it does not show.
        let block = "--shadow: 0 1px 2px rgba(28, 26, 23, 0.06); --ring: 0 0 0 1px #2e2c28; \
                     --s1: 4px; --fg: #1c1a17; --dur: 150ms; --alias: var(--fg)";
        let found = literal_colour_tokens(block);
        for token in ["--shadow", "--ring", "--fg"] {
            assert!(found.contains(token), "{token} holds a colour: {found:?}");
        }
        for token in ["--s1", "--dur", "--alias"] {
            assert!(!found.contains(token), "{token} holds no colour: {found:?}");
        }
    }

    #[test]
    fn a_card_lifts_on_the_two_theme_shadow_token_over_the_surface() {
        // DESIGN.md → Layout → Élévation (#521): the card is the one lifted
        // surface. Its ground is `--surface`, never a literal white that
        // survives the theme switch, and its shadow is `--shadow`, which the
        // dark theme restates as a rim — a dark shadow does not show.
        let (card, _) = block_after(&css(), "\n.card {", 0);
        for decl in [
            format!("background: {}", var_of("--surface")),
            format!("box-shadow: {}", var_of("--shadow")),
        ] {
            assert!(
                card.contains(&decl),
                "`.card` should declare `{decl}`: {card}"
            );
        }
    }

    #[test]
    fn each_notice_variant_carries_its_own_semantic_colour() {
        // `.notice.success` borrowed the accent, so a confirmation was
        // indistinguishable from a neutral information, and there was no
        // warning variant at all (#66).
        for variant in ["success", "warning", "error"] {
            let (rule, _) = block_after(&css(), &format!(".notice.{variant}"), 0);
            assert!(
                rule.contains(&format!("color: {}", var_of(&format!("--{variant}")))),
                "`.notice.{variant}` should take its text colour from `--{variant}`"
            );
            assert!(
                rule.contains(&format!(
                    "background: {}",
                    var_of(&format!("--{variant}-soft"))
                )),
                "`.notice.{variant}` should sit on `--{variant}-soft`, not a hardcoded tint"
            );
        }
    }

    #[test]
    fn solid_accent_and_danger_surfaces_take_their_text_from_a_token() {
        // `color: #fff` survives the theme switch, the surface under it does
        // not: on the dark `--accent` white text measures 2.50:1 and on the
        // dark `--error` 2.70:1. `--accent-fg` is the token that flips with
        // the theme (#74).
        //
        // The scan covers the routes and not just the sheet, because the two
        // "Stock bas" badges are inline `style="…"` attributes and that is
        // exactly where this slipped through: while `--error` had no dark
        // value at all, white on it was safe in both themes, so giving the
        // token its dark value turned two passing badges into 2.70:1 ones.
        // A guard that only knew about the sheet's two rules described the
        // class of bug and checked two instances of it.
        let needle = format!("color:{}", var_of("--accent-fg"));
        let mut offenders = Vec::new();
        for (path, body) in styled_sources() {
            for surface in solid_tinted_surfaces(&body) {
                if !surface.contains(&needle) {
                    offenders.push(format!("{path}: {surface}"));
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "a solid --accent or --error surface has to name its text colour \
             with `--accent-fg`, which flips with the theme: {offenders:?}"
        );
    }

    // -- contrast, computed (#74) ----------------------------------------
    //
    // The guards above check that every colour token *exists* in both
    // themes; none of them checked that a pair of tokens is *legible*. That
    // was measured by hand, once per batch, and written down as prose: two
    // notices, two member hues and one tinted ground shipped under AA with
    // their ratio in a comment beside them. The ratio is now computed from
    // the sheet's own values, for the pairs its rules actually paint.

    /// The three channels of a `#rrggbb` literal, `None` for anything else.
    fn hex_channels(value: &str) -> Option<[f64; 3]> {
        let hex = value.trim().strip_prefix('#')?;
        if hex.len() != 6 || !hex.is_ascii() {
            return None;
        }
        let mut out = [0.0; 3];
        for (i, channel) in out.iter_mut().enumerate() {
            *channel = f64::from(u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?);
        }
        Some(out)
    }

    /// WCAG 2.x relative luminance of sRGB channels in 0–255.
    fn relative_luminance(rgb: [f64; 3]) -> f64 {
        let linear = |c: f64| {
            let c = c / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(rgb[0]) + 0.7152 * linear(rgb[1]) + 0.0722 * linear(rgb[2])
    }

    /// WCAG 2.x contrast ratio, from 1 (identical) to 21 (black on white).
    fn contrast_ratio(a: [f64; 3], b: [f64; 3]) -> f64 {
        let (la, lb) = (relative_luminance(a), relative_luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn hex_channels_reads_six_digit_literals_only() {
        assert_eq!(hex_channels("#14706e"), Some([20.0, 112.0, 110.0]));
        assert_eq!(hex_channels(" #FFFFFF "), Some([255.0, 255.0, 255.0]));
        assert_eq!(hex_channels("#fff"), None);
        assert_eq!(hex_channels("#gggggg"), None);
        assert_eq!(hex_channels("var(--fg)"), None);
    }

    #[test]
    fn relative_luminance_spans_zero_to_one() {
        assert!(relative_luminance([0.0, 0.0, 0.0]).abs() < 1e-12);
        assert!((relative_luminance([255.0, 255.0, 255.0]) - 1.0).abs() < 1e-12);
        // The green channel weighs most: 0.7152 of the total.
        assert!((relative_luminance([0.0, 255.0, 0.0]) - 0.7152).abs() < 1e-12);
    }

    #[test]
    fn contrast_ratio_matches_published_figures() {
        let white = [255.0; 3];
        let black = [0.0; 3];
        assert!((contrast_ratio(black, white) - 21.0).abs() < 1e-9);
        assert!((contrast_ratio(white, black) - 21.0).abs() < 1e-9);
        assert!((contrast_ratio(white, white) - 1.0).abs() < 1e-9);
        // #767676 is the lightest grey that passes AA on white (4.54:1),
        // #777777 the first that fails (4.48:1).
        let passes = contrast_ratio([118.0; 3], white);
        let fails = contrast_ratio([119.0; 3], white);
        assert!((passes - 4.54).abs() < 0.005, "{passes}");
        assert!((fails - 4.48).abs() < 0.005, "{fails}");
    }

    /// Every literal colour token of one theme, by name: the light `:root`,
    /// or that `:root` overlaid with a dark block's restatements.
    fn theme_colours(dark: Option<&str>) -> std::collections::BTreeMap<String, [f64; 3]> {
        fn colours(block: &str) -> Vec<(String, [f64; 3])> {
            block
                .split(';')
                .filter_map(|decl| decl.split_once(':'))
                .filter_map(|(name, value)| {
                    let name = name.trim();
                    let rgb = hex_channels(value)?;
                    name.starts_with("--").then(|| (name.to_string(), rgb))
                })
                .collect()
        }
        let css = css();
        let (root, _) = block_after(&css, ":root", 0);
        let mut out: std::collections::BTreeMap<_, _> = colours(&root).into_iter().collect();
        if let Some(block) = dark {
            out.extend(colours(block));
        }
        out
    }

    /// Text colour, the ground it is read on, and the rule that pairs them.
    /// A list by hand, unlike the restated-token guard above: which token
    /// lands on which ground is a fact about the rules, not about `:root`,
    /// and the sheet carries no machine-readable trace of it. A pair added
    /// to the sheet without a line here goes unmeasured — the cost of the
    /// list, written down rather than hidden.
    const TEXT_PAIRS: &[(&str, &str, &str)] = &[
        ("--fg", "--bg", "body"),
        ("--fg", "--surface", ".card, header, inputs, a .msg bubble"),
        ("--fg", "--border", ".badge, .chip:hover, .chip.done:hover"),
        ("--fg", "--hover", ".chip, a hovered row, a .thumb's name"),
        ("--fg", "--accent-soft", ".current, .dur (#823)"),
        ("--muted", "--bg", ".muted, th, dt, .mini .outside"),
        ("--muted", "--surface", ".muted in a card"),
        ("--muted", "--hover", "a hovered .list-row, .thumb .kind"),
        ("--muted", "--accent-soft", "today off the month, .outside"),
        ("--accent", "--bg", "links, summary"),
        ("--accent", "--surface", "links in a card"),
        (
            "--accent",
            "--hover",
            "a link in a hovered .list-row, .thumb .icon",
        ),
        ("--accent", "--warning-soft", "a link in .notice.warning"),
        ("--accent", "--success-soft", "a link in .notice.success"),
        (
            "--accent",
            "--accent-soft",
            ".navlink[aria-current], .badge.accent, a link on .list-row:target",
        ),
        (
            "--accent-fg",
            "--accent",
            "button, .filters [aria-current], a .msg.mine bubble, .mini .current",
        ),
        ("--accent-fg", "--accent-hover", "button:hover"),
        ("--accent-fg", "--error", "button.danger, .badge.warn"),
        ("--accent-fg", "--error-hover", "button.danger:hover"),
        (
            "--error",
            "--bg",
            ".field-error, button.secondary.danger, .pw-meter",
        ),
        ("--warning", "--bg", ".pw-meter (faible)"),
        (
            "--warning",
            "--surface",
            ".clash, in the choice's dialog (#795)",
        ),
        ("--success", "--bg", ".pw-meter (correct, solide)"),
        (
            "--success",
            "--surface",
            ".notify-state.ok in a card (#1018)",
        ),
        ("--error", "--surface", ".field-error in a card"),
        (
            "--error",
            "--error-soft",
            ".notice.error, .danger:hover, .badge.late",
        ),
        ("--success", "--success-soft", ".notice.success, .badge.ok"),
        (
            "--warning",
            "--warning-soft",
            ".notice.warning, .badge.soon, .trow.ended (#823)",
        ),
        ("--fg", "--warning-soft", ".ad.gen (#793), .allergy (#825)"),
        ("--fg", "--error-soft", ".consent.invalid (#911)"),
    ];

    /// `color-mix(in srgb, …)` of equal parts, which is what
    /// `combined_member_colour` asks the browser for: a straight average of
    /// each channel.
    fn srgb_mix(colours: &[[f64; 3]]) -> [f64; 3] {
        let n = colours.len() as f64;
        let mut out = [0.0; 3];
        for c in colours {
            for (o, v) in out.iter_mut().zip(c) {
                *o += v / n;
            }
        }
        out
    }

    #[test]
    fn every_text_colour_the_sheet_paints_meets_aa_in_both_themes() {
        // DESIGN.md → Couleur → Règles: 4.5:1 for text, in both themes. The
        // avatar's initial is 13px at weight 600, not large text, so the
        // member ramp is held to the same 4.5:1 — on `--surface`, the ground
        // the avatar paints for itself, alone and mixed two or three at a
        // time the way `combined_member_colour` mixes them for a shared
        // event.
        //
        // Two of the pairs hold only because a rule names its ground or its
        // colour, and the list above cannot see a rule: so those two rules
        // are read back here. Without its own ground, the initial sits on
        // whatever the row paints — `--hover` under the pointer, where six
        // hues measured 4.16–4.44:1 in light. Without its `color`, a hovered
        // `.chip.done` stays `--muted` on `--border`: 4.34:1 / 4.38:1.
        let sheet = css();
        let (avatar, _) = block_after(&sheet, "\n.avatar {", 0);
        assert!(
            avatar.contains(&format!("background: {}", var_of("--surface"))),
            "`.avatar` must paint its own --surface ground: {avatar}"
        );
        let (chip_hover, _) = block_after(&sheet, ".chip:hover {", 0);
        assert!(
            chip_hover.contains(&format!("color: {}", var_of("--fg"))),
            "`.chip:hover` must set --fg, or `.chip.done` stays --muted: {chip_hover}"
        );
        const AA: f64 = 4.5;
        let mut failures = Vec::new();
        // Since #585 the dark tokens apply from two blocks — the visitor's
        // choice and the device's — and each is measured on its own.
        let [(chosen_trigger, chosen), (device_trigger, device)] = dark_blocks(&sheet);
        let themes = [
            ("light".to_string(), None),
            (format!("dark ({chosen_trigger})"), Some(chosen.as_str())),
            (format!("dark ({device_trigger})"), Some(device.as_str())),
        ];
        for (theme, dark) in &themes {
            let colours = theme_colours(*dark);
            let get = |token: &str| {
                *colours
                    .get(token)
                    .unwrap_or_else(|| panic!("`{token}` is not a #rrggbb token in {theme}"))
            };
            let mut check = |text: String, rgb: [f64; 3], ground: &str, rule: &str| {
                let ratio = contrast_ratio(rgb, get(ground));
                if ratio < AA {
                    failures.push(format!("{theme}: {text} on {ground} = {ratio:.2} ({rule})"));
                }
            };
            for (text, ground, rule) in TEXT_PAIRS {
                check(text.to_string(), get(text), ground, rule);
            }
            let ramp: Vec<[f64; 3]> = MEMBER_RAMP.iter().map(|t| get(t)).collect();
            for ground in ["--surface"] {
                for (i, a) in ramp.iter().enumerate() {
                    check(MEMBER_RAMP[i].to_string(), *a, ground, ".avatar");
                    for (j, b) in ramp.iter().enumerate().skip(i + 1) {
                        let pair = srgb_mix(&[*a, *b]);
                        let name = format!("mix({}, {})", MEMBER_RAMP[i], MEMBER_RAMP[j]);
                        check(name, pair, ground, "shared event");
                        for (k, c) in ramp.iter().enumerate().skip(j + 1) {
                            let three = srgb_mix(&[*a, *b, *c]);
                            let name = format!(
                                "mix({}, {}, {})",
                                MEMBER_RAMP[i], MEMBER_RAMP[j], MEMBER_RAMP[k]
                            );
                            check(name, three, ground, "shared event");
                        }
                    }
                }
            }
            // An occurrence chip tinted for its member (#525, `.m1`…`.m8`):
            // --fg on 16 % of the hue mixed into --surface. Done chips are
            // never tinted (`--muted` there falls to 4.19:1 in dark), which
            // is the agenda's to hold, not the sheet's.
            let surface = get("--surface");
            for token in MEMBER_RAMP {
                let hue = get(token);
                let mut tint = [0.0; 3];
                for (k, channel) in tint.iter_mut().enumerate() {
                    *channel = surface[k] * 0.84 + hue[k] * 0.16;
                }
                let ratio = contrast_ratio(get("--fg"), tint);
                if ratio < AA {
                    failures.push(format!(
                        "{theme}: --fg on the {token} tint = {ratio:.2} (.chip.{})",
                        token.trim_start_matches("--")
                    ));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "text under the 4.5:1 DESIGN.md asks for:\n{}",
            failures.join("\n")
        );
    }

    // -- the family's accent (#538) -----------------------------------
    //
    // Each of the eight accents a family may pick is three literal tokens
    // per theme — `--<id>`, `--<id>-soft`, `--<id>-hover` — and a rule
    // `[data-accent="<id>"]` that points `--accent`, `--accent-soft` and
    // `--accent-hover` at them. `--accent-fg` is shared: white in light,
    // `#10201f` in dark, on every hue.

    /// The three tokens of an accent, in the order of the three it stands
    /// in for: `--accent`, `--accent-soft`, `--accent-hover`.
    fn accent_tokens(accent: Accent) -> [String; 3] {
        let id = accent.as_str();
        [
            format!("--{id}"),
            format!("--{id}-soft"),
            format!("--{id}-hover"),
        ]
    }

    const ACCENT_ROLES: [&str; 3] = ["--accent", "--accent-soft", "--accent-hover"];

    /// The acceptance criterion of #538: every pair the sheet paints with
    /// the accent — its text on `--bg`, `--surface` and its own tint,
    /// `--fg` and `--muted` on that tint, `--accent-fg` on the solid accent
    /// and on its hover — holds 4.5:1 for each of the eight, in light and
    /// under both dark triggers. Every `TEXT_PAIRS` line is measured with
    /// the family's three tokens in place of the default ones.
    #[test]
    fn every_family_accent_meets_aa_in_both_themes() {
        const AA: f64 = 4.5;
        let sheet = css();
        let [(chosen_trigger, chosen), (device_trigger, device)] = dark_blocks(&sheet);
        let themes = [
            ("light".to_string(), None),
            (format!("dark ({chosen_trigger})"), Some(chosen.as_str())),
            (format!("dark ({device_trigger})"), Some(device.as_str())),
        ];
        let mut failures = Vec::new();
        let mut measured = 0;
        for (theme, dark) in &themes {
            for accent in Accent::ALL {
                let mut colours = theme_colours(*dark);
                for (role, token) in ACCENT_ROLES.iter().zip(accent_tokens(accent)) {
                    let rgb = *colours
                        .get(&token)
                        .unwrap_or_else(|| panic!("`{token}` is not a #rrggbb token in {theme}"));
                    colours.insert(role.to_string(), rgb);
                }
                for (text, ground, rule) in TEXT_PAIRS {
                    if !(text.starts_with("--accent") || ground.starts_with("--accent")) {
                        continue;
                    }
                    let ratio = contrast_ratio(colours[*text], colours[*ground]);
                    measured += 1;
                    if ratio < AA {
                        failures.push(format!(
                            "{theme}, {}: {text} on {ground} = {ratio:.2} ({rule})",
                            accent.as_str()
                        ));
                    }
                }
            }
        }
        // 12 pairs of TEXT_PAIRS name an accent token (`--accent-fg` on
        // `--error` among them, unchanged by the hue), 8 accents, 3 themes:
        // a pair dropped from the list, or an accent from the loop, shows.
        assert_eq!(measured, 12 * 8 * 3);
        assert!(
            failures.is_empty(),
            "a family accent under the 4.5:1 DESIGN.md asks for:\n{}",
            failures.join("\n")
        );
    }

    /// Each accent is applied by its own rule, which beats the dark blocks
    /// on `<html>`: `:root[data-accent]` weighs what `:root[data-theme]`
    /// and `:root:not([data-theme])` weigh, and comes after them. The bare
    /// `[data-accent]` paints a swatch or a preview inside the page.
    #[test]
    fn every_family_accent_is_applied_by_its_own_rule() {
        let sheet = css();
        let dark_at = sheet
            .find(crate::theme::DEVICE_DARK_MEDIA)
            .expect("the derived dark block");
        for accent in Accent::ALL {
            let id = accent.as_str();
            let selector = format!(r#":root[data-accent="{id}"], [data-accent="{id}"] {{"#);
            let at = sheet
                .find(&selector)
                .unwrap_or_else(|| panic!("no `{selector}` rule in style.css"));
            assert!(at > dark_at, "`{selector}` must follow the dark blocks");
            let (rule, _) = block_after(&sheet, &selector, 0);
            for (role, token) in ACCENT_ROLES.iter().zip(accent_tokens(accent)) {
                let declaration = format!("{role}: {};", var_of(&token));
                assert!(rule.contains(&declaration), "{declaration}: {rule}");
            }
            assert_eq!(declared_tokens(&rule).len(), 3, "{rule}");
        }
    }

    /// Sarcelle is the accent a page without `data-accent` wears: its three
    /// tokens are the default ones, in each theme, so a swatch of it shows
    /// what the theme would.
    #[test]
    fn sarcelle_is_the_default_accent_in_every_theme() {
        let sheet = css();
        let [(_, chosen), (_, device)] = dark_blocks(&sheet);
        for dark in [None, Some(chosen.as_str()), Some(device.as_str())] {
            let colours = theme_colours(dark);
            for (role, token) in ACCENT_ROLES.iter().zip(accent_tokens(Accent::Sarcelle)) {
                assert_eq!(colours.get(*role), colours.get(&token), "{token} {dark:?}");
            }
        }
    }

    #[test]
    fn the_active_familys_accent_is_written_on_html() {
        assert_eq!(html_accent_attribute(None), "");
        assert_eq!(
            html_accent_attribute(Some(Accent::Ocean)),
            r#" data-accent="ocean""#
        );
        assert_eq!(
            html_accent_attribute(Some(Accent::Sarcelle)),
            r#" data-accent="sarcelle""#
        );
    }

    #[tokio::test]
    async fn a_page_wears_the_accent_its_header_recorded() {
        let ocean = GroupSummary {
            accent: "ocean".to_string(),
            ..family("F")
        };
        let page = crate::family::scope_accent(async {
            crate::family::record_active_accent(Some(&ocean));
            shell(Width::Form, "T", "")
        })
        .await;
        assert!(
            page.contains(r#"<html lang="fr" data-accent="ocean">"#),
            "{page}"
        );
        // No header, no family: no attribute.
        let bare = crate::family::scope_accent(async { shell(Width::Form, "T", "") }).await;
        assert!(bare.contains(r#"<html lang="fr">"#), "{bare}");
    }

    // -- component classes (#68) ---------------------------------------
    //
    // The audit counted 173 inline `style="…"` attributes, the same handful
    // of patterns retyped in 20 route files: changing what a list row looks
    // like meant editing seven of them, and reading the stylesheet told you
    // nothing about the cards, badges or calendar the app is made of. The
    // guards below keep the patterns in the sheet: one bounds what may stay
    // inline, the other names the declarations that are a component's job.

    /// Every inline `style` attribute in a route, one string per attribute.
    ///
    /// Both spellings are counted: the `style="…"` of the `format!` routes
    /// and the `style=expr` of the `view!` ones — a computed attribute is
    /// still an inline style, and counting only the quoted form would let
    /// the debt back in through the macro.
    ///
    /// Comment lines are skipped: this module documents the pattern it
    /// bounds, and prose about a rule is not a breach of it.
    fn inline_styles(src: &str) -> Vec<String> {
        // Assembled rather than written out, like `var_of` above: this file
        // is one of the sources the scan reads, and a literal needle in the
        // scanner would register as an inline style of its own.
        let needle = format!("style{}", '=');
        let mut out = Vec::new();
        for line in src.lines().filter(|l| !l.trim_start().starts_with("//")) {
            let mut rest = line;
            while let Some(at) = rest.find(&needle) {
                rest = &rest[at + needle.len()..];
                let end = rest.find(['"', '>', ' ']).unwrap_or(rest.len());
                let value = if let Some(after) = rest.strip_prefix('"') {
                    &after[..after.find('"').unwrap_or(after.len())]
                } else {
                    &rest[..end]
                };
                out.push(value.to_string());
            }
        }
        out
    }

    /// A ceiling, not a target: it exists so the 173 do not creep back one
    /// route at a time. What is left is what no class can carry — a member's
    /// computed hue, a control's one-off width, a table column's alignment —
    /// plus the messagerie bits #72 reworks, and since #793 the place of a
    /// block of the day view, to the minute (DESIGN.md, journal of
    /// 2026-11-13).
    ///
    /// At module level rather than inside the test below because
    /// `budget_report` prints it too, and a report that restated the number
    /// beside the guard would drift from it (#95).
    const INLINE_STYLE_CEILING: usize = 6;

    #[test]
    fn inline_styles_are_bounded_to_a_justified_residue() {
        const CEILING: usize = INLINE_STYLE_CEILING;
        let counted: Vec<(String, String)> = rust_sources()
            .iter()
            .flat_map(|(path, body)| {
                inline_styles(body)
                    .into_iter()
                    .map(move |s| (path.clone(), s))
            })
            .collect();
        assert!(
            counted.len() <= CEILING,
            "{} inline style attributes, ceiling is {CEILING}. Each recurring \
             pattern belongs in style.css as a class (DESIGN.md → Composants); \
             raising this number needs a reason in the PR: {counted:#?}",
            counted.len(),
        );
    }

    /// Every class name a source *asks for*: the `class="…"` attributes of
    /// the routes (escaped or not — `class=\"done\"` inside a Rust string is
    /// the same attribute) and the `className = "…"` the messagerie's JS
    /// fallback path assigns.
    ///
    /// Two things it deliberately does not see, so that the test below is
    /// not read as more than it is: a name reaching the attribute through a
    /// `format!` placeholder (`class="chip{done}"` is counted as `chip`, and
    /// whatever `{done}` expands to is invisible here), and
    /// `classList.toggle("…")`.
    fn referenced_classes(src: &str) -> Vec<String> {
        // Assembled, like `var_of` and `inline_styles` above: this file is
        // one of the sources the scan reads.
        let attr = format!("class{}\"", '=');
        let js = format!("className {} \"", '=');
        // Comment lines are dropped, as in `inline_styles`: this module
        // quotes the very attribute it scans for, and prose about a class is
        // not a reference to one.
        let unescaped: String = src
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n")
            .replace("\\\"", "\"");
        let mut out = Vec::new();
        for needle in [attr, js] {
            let mut rest = unescaped.as_str();
            while let Some(at) = rest.find(&needle) {
                rest = &rest[at + needle.len()..];
                let value = &rest[..rest.find('"').unwrap_or(rest.len())];
                for name in value.split_whitespace() {
                    // A `format!` placeholder starts the dynamic part of the
                    // attribute; what precedes it is a name all the same.
                    let name = name.split('{').next().unwrap_or(name);
                    if !name.is_empty() {
                        out.push(name.to_string());
                    }
                }
            }
        }
        out
    }

    /// Whether the stylesheet carries a selector for `.name`, the name ending
    /// where the identifier does — so `.field-error` cannot stand in for
    /// `.field`.
    fn stylesheet_defines_class(css: &str, name: &str) -> bool {
        let needle = format!(".{name}");
        let mut from = 0;
        while let Some(at) = css[from..].find(&needle) {
            from = from + at + needle.len();
            match css[from..].chars().next() {
                None => return true,
                Some(c) if !c.is_alphanumeric() && c != '-' && c != '_' => return true,
                _ => {}
            }
        }
        false
    }

    #[test]
    fn every_class_a_source_references_exists_in_the_stylesheet() {
        // Renaming `.button` to `.btn` left one reference behind: the JS
        // recovery path of the messagerie built `className = "button
        // secondary"`, and because it is an `<a>`, the `button` element
        // selector did not catch it either — the "Recharger" link of a lost
        // connection rendered as bare text. Nothing failed, nothing warned:
        // a class that does not exist is not an error in CSS.
        let css = css();
        let mut missing = Vec::new();
        for (path, body) in rust_sources() {
            for name in referenced_classes(&body) {
                if !stylesheet_defines_class(&css, &name) {
                    missing.push(format!("{name} ({path})"));
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(
            missing.is_empty(),
            "classes asked for by a source and defined nowhere in style.css: \
             {missing:#?}"
        );
    }

    // -- redundancy in the sheet -------------------------------------------
    //
    // These replace `DECLARATIONS_CEILING` (2026-10-20, DESIGN.md journal).
    // That ceiling weighed the declarations and was read as "a rule that
    // repeats another one goes" — but it counted bytes, not repeats, so it
    // only spoke once the total spilled over, and then about the whole sheet
    // rather than the line at fault. The three tests below name the line.

    /// One rule of a stylesheet: the at-rule it sits in (`""` at top level),
    /// its selector list normalised to `a, b c`, and its body.
    #[derive(Debug, PartialEq)]
    struct CssRule {
        context: String,
        selector: String,
        body: String,
    }

    /// Every rule of a comment-free stylesheet, in source order. A block
    /// whose prelude is a conditional at-rule (`@media`, `@supports`) is
    /// descended into and becomes the `context` of what it holds; any other
    /// prelude, `@font-face` included, is a rule of its own.
    fn css_rules(css: &str) -> Vec<CssRule> {
        let normalise = |prelude: &str| {
            prelude
                .split(',')
                .map(|part| part.split_whitespace().collect::<Vec<_>>().join(" "))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut out = Vec::new();
        let mut context = String::new();
        let mut rest = css;
        loop {
            let open = rest.find('{');
            let close = rest.find('}');
            match (open, close) {
                // The end of a conditional block comes before the next rule.
                (_, Some(c)) if open.is_none_or(|o| c < o) => {
                    context.clear();
                    rest = &rest[c + 1..];
                }
                (Some(o), _) => {
                    let prelude = normalise(&rest[..o]);
                    let conditional =
                        prelude.starts_with('@') && !prelude.starts_with("@font-face");
                    if conditional {
                        context = prelude;
                        rest = &rest[o + 1..];
                    } else {
                        let end = o + rest[o..].find('}').unwrap_or(rest.len() - o);
                        out.push(CssRule {
                            context: context.clone(),
                            selector: prelude,
                            body: rest[o + 1..end].to_string(),
                        });
                        rest = rest.get(end + 1..).unwrap_or("");
                    }
                }
                _ => break,
            }
        }
        out
    }

    /// `context { selector }` for every selector list declared more than
    /// once in the same context. `@font-face` is exempt: two of them are two
    /// families, not one rule written twice.
    fn duplicate_selectors(rules: &[CssRule]) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for rule in rules.iter().filter(|r| !r.selector.starts_with('@')) {
            if !seen.insert((&rule.context, &rule.selector)) {
                out.push(format!("{} {{ {} }}", rule.context, rule.selector));
            }
        }
        out
    }

    /// `selector: property` for every property set twice in one block.
    fn duplicate_properties(rules: &[CssRule]) -> Vec<String> {
        let mut out = Vec::new();
        for rule in rules {
            let mut seen = BTreeSet::new();
            for (name, _) in rule.body.split(';').filter_map(|d| d.split_once(':')) {
                let name = name.trim().to_ascii_lowercase();
                if !seen.insert(name.clone()) {
                    out.push(format!("{}: {name}", rule.selector));
                }
            }
        }
        out
    }

    /// Every class name a selector of the sheet styles.
    fn stylesheet_classes(rules: &[CssRule]) -> BTreeSet<String> {
        let ident = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        let mut out = BTreeSet::new();
        for rule in rules.iter().filter(|r| !r.selector.starts_with('@')) {
            for (at, _) in rule.selector.match_indices('.') {
                let name: String = rule.selector[at + 1..]
                    .chars()
                    .take_while(|&c| ident(c))
                    .collect();
                if name.starts_with(|c: char| c.is_ascii_alphabetic()) {
                    out.insert(name);
                }
            }
        }
        out
    }

    /// Every class name a source could put on an element: what
    /// `referenced_classes` reads, plus each word of a string literal made
    /// of class-like words only — `" mine"` appended through a `format!`
    /// placeholder, `classList.toggle("shown", …)` in the enhancement
    /// script. Lenient on purpose: a literal `"done"` written for another
    /// reason keeps `.done` alive, which errs towards a missed dead rule,
    /// never towards a red test on a live one.
    fn class_mentions(src: &str) -> BTreeSet<String> {
        let class_like = |w: &str| {
            w.starts_with(|c: char| c.is_ascii_lowercase())
                && w.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        };
        let mut out: BTreeSet<String> = referenced_classes(src).into_iter().collect();
        // Odd-numbered pieces between quotes are the literals; a raw string
        // holding quotes of its own throws the pairing off for a stretch,
        // which only ever adds words, never hides one.
        for literal in src.split('"').skip(1).step_by(2) {
            let words: Vec<_> = literal.split_whitespace().collect();
            if !words.is_empty() && words.iter().all(|w| class_like(w)) {
                out.extend(words.into_iter().map(str::to_string));
            }
        }
        out
    }

    #[test]
    fn css_rules_reads_top_level_and_media_rules_with_their_context() {
        let css = ".a, .b  .c { x: 1; }\n@media (min-width: 9px) {\n  .a { y: 2; }\n}\n@font-face { font-family: F; }";
        assert_eq!(
            css_rules(css),
            [
                CssRule {
                    context: String::new(),
                    selector: ".a, .b .c".into(),
                    body: " x: 1; ".into(),
                },
                CssRule {
                    context: "@media (min-width: 9px)".into(),
                    selector: ".a".into(),
                    body: " y: 2; ".into(),
                },
                CssRule {
                    context: String::new(),
                    selector: "@font-face".into(),
                    body: " font-family: F; ".into(),
                },
            ]
        );
    }

    #[test]
    fn a_selector_restated_in_the_same_context_is_a_duplicate() {
        let rules = css_rules(".a { x: 1; } .b { x: 1; } .a { y: 2; }");
        assert_eq!(duplicate_selectors(&rules), [" { .a }"]);
    }

    #[test]
    fn a_selector_restated_under_a_media_query_is_not() {
        let rules = css_rules(".a { x: 1; } @media (m) { .a { x: 2; } }");
        assert!(duplicate_selectors(&rules).is_empty());
    }

    #[test]
    fn two_font_faces_are_two_families_not_a_duplicate() {
        let rules = css_rules("@font-face { font-family: A; } @font-face { font-family: B; }");
        assert!(duplicate_selectors(&rules).is_empty());
    }

    #[test]
    fn a_property_set_twice_in_one_block_is_a_duplicate() {
        let rules = css_rules(".a { color: red; margin: 0; color: blue; }");
        assert_eq!(duplicate_properties(&rules), [".a: color"]);
    }

    #[test]
    fn custom_properties_and_a_multi_line_value_are_not_duplicates() {
        let rules = css_rules(
            ":root { --s1: 4px; --s2: 8px; }\n.a {\n  transition:\n    color 1s,\n    background 1s;\n}",
        );
        assert!(duplicate_properties(&rules).is_empty());
    }

    #[test]
    fn stylesheet_classes_reads_every_class_of_a_compound_selector() {
        let rules = css_rules(
            ".a.b > .c-d:hover, td > .e { x: 1; } .f:not(:has(.g)) { y: 2; } @font-face { src: url(\"/x.woff2\"); }",
        );
        let names: Vec<_> = stylesheet_classes(&rules).into_iter().collect();
        assert_eq!(names, ["a", "b", "c-d", "e", "f", "g"]);
    }

    #[test]
    fn class_mentions_sees_attributes_appended_words_and_toggles() {
        let src = concat!(
            r##"format!(r#"<li class="list-row{mine}">"#, mine = " mine");"##,
            "\nbutton.classList.toggle(\"shown\", show);",
            "\nlet message = \"Une phrase, pas une classe.\";",
        );
        let names: Vec<_> = class_mentions(src).into_iter().collect();
        assert_eq!(names, ["list-row", "mine", "shown"]);
    }

    #[test]
    fn no_selector_is_declared_twice_in_the_same_context() {
        let duplicates = duplicate_selectors(&css_rules(&css()));
        assert!(
            duplicates.is_empty(),
            "these selector lists open a second block where the first one \
             already lives — merge them: {duplicates:#?}"
        );
    }

    #[test]
    fn no_block_sets_the_same_property_twice() {
        let duplicates = duplicate_properties(&css_rules(&css()));
        assert!(
            duplicates.is_empty(),
            "the first of each pair is dead — the second wins: {duplicates:#?}"
        );
    }

    #[test]
    fn every_class_the_stylesheet_styles_is_worn_by_something() {
        // The other direction of `every_class_a_source_references_exists_in_
        // the_stylesheet`: a rule for a class no route emits any more is
        // weight every visitor downloads for nothing, and nothing else says
        // so — a selector that matches nothing is not an error in CSS.
        let mut worn = class_mentions(ENHANCE_SCRIPT);
        // The live scan's `ok` (#807) is put on by its script alone.
        worn.extend(class_mentions(crate::routes::stocks::new::LIVE_SCAN_SCRIPT));
        // The window at a timer's end (#1018) is built by its script alone.
        worn.extend(class_mentions(crate::routes::recipes::cook::WATCH_SCRIPT));
        // A line not read being added (#1122) is marked by its script alone.
        worn.extend(class_mentions(
            crate::routes::stocks::receipt::IMPORT_SCRIPT,
        ));
        // The article type's list (#1135) is built by its script alone.
        worn.extend(class_mentions(
            crate::routes::stocks::item_type::TYPE_PICKER_SCRIPT,
        ));
        for (_, body) in rust_sources() {
            worn.extend(class_mentions(&body));
        }
        let dead: Vec<_> = stylesheet_classes(&css_rules(&css()))
            .into_iter()
            .filter(|name| !worn.contains(name))
            .collect();
        assert!(
            dead.is_empty(),
            "style.css styles these classes and no source puts them on an \
             element — drop the rule, or the source lost a class: {dead:#?}"
        );
    }

    #[test]
    fn no_inline_style_hand_rolls_a_component() {
        // These are the declarations the audit found copied across routes.
        // A route that sets one of them is redefining a component instead
        // of wearing it, and the two copies drift: `1.05rem` in the account
        // subtitles against `1.1rem` in the agenda's, `3px` badges next to
        // `6px` buttons.
        const COMPONENT_PROPERTIES: [&str; 8] = [
            "font-size",
            "border",
            "border-radius",
            "background",
            "padding",
            "display",
            "justify-content",
            "list-style",
        ];
        let mut offenders = Vec::new();
        for (path, body) in rust_sources() {
            for style in inline_styles(&body) {
                for property in COMPONENT_PROPERTIES {
                    if style.contains(&format!("{property}:")) {
                        offenders.push(format!("{path}: {property} in `{style}`"));
                    }
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "these belong to a class in style.css, not to a route: {offenders:#?}"
        );
    }

    #[test]
    fn the_stylesheet_defines_every_class_the_design_system_names() {
        // DESIGN.md → Composants is the list; the point of the list is that
        // reading the stylesheet should tell you what the app is made of.
        //
        // **This is a sample, not the whole list, and nothing keeps it in
        // step.** DESIGN.md → Composants and its Classes de soutien name 39
        // selectors; the 20 below are the ones successive issues thought to
        // add. All 39 are defined today, so the gap is latent rather than
        // broken — but a component named by the document and absent from
        // both this array and any `class="…"` is caught by nothing. Closing
        // it properly means deriving the list from the document instead of
        // retyping it, which is an issue of its own.
        for class in [
            ".page-header",
            ".list-row",
            // #72, and all three of what it adds to DESIGN.md → Composants:
            // a message you wrote yourself, the disclosure trigger that
            // replaced a `<summary>` wearing `btn secondary sm`, and the
            // open disclosure that gives the edit form the row's width.
            // The last two are not classes — the list is "what
            // DESIGN.md → Composants names", and it names selectors.
            //
            // `.actions > details[open]` is here because nothing else can
            // catch it: it appears in no `class="…"`, so deleting the rule
            // left the whole suite green while the edit textarea silently
            // collapsed back to its ~20-column default. That is the hole
            // the inline `min-width: 16rem` used to plug.
            //
            // The message you wrote was `.list-row.mine` until #528 made
            // the thread a conversation of `.msg` bubbles.
            ".msg.mine",
            "summary {",
            ".actions > details[open]",
            ".card",
            ".badge",
            ".badge.warn",
            ".avatar",
            ".chip",
            ".field",
            ".btn",
            ".btn.secondary",
            ".btn.danger",
            ".btn.sm",
            ".notice",
            ".notice.success",
            ".notice.warning",
            ".notice.error",
            ".navlink",
            // #419: the centred row of links the footer shares with the
            // login page, and the action row that stacks the Google button
            // at the form button's width.
            ".links.centered",
            ".actions.stacked",
        ] {
            assert!(
                css().contains(class),
                "`{class}` is named by DESIGN.md → Composants but the \
                 stylesheet does not define it"
            );
        }
    }

    #[test]
    fn the_primary_button_wears_no_grey_border() {
        // Audit §4.4: the primary button painted itself with the accent
        // *and* took a 1px border from the neutral `--border`, so every
        // primary action was ringed in a warm grey that meant nothing.
        // `.danger` recoloured its border and the primary did not — the
        // oversight was there to be seen.
        let (button, _) = block_after(&css(), "button, .btn", 0);
        assert!(
            !button.contains(&var_of("--border")),
            "the primary button still takes its border from --border: {button}"
        );
    }

    #[test]
    fn buttons_inherit_the_page_font() {
        // Same trap as the fields below, and it stayed open when the
        // self-hosted fonts landed (#67): no form control inherits the
        // document font, so ~55 buttons rendered in the browser's UI face
        // next to text set in Source Sans 3.
        let (button, _) = block_after(&css(), "button, .btn", 0);
        assert!(
            button.contains("font-family: inherit"),
            "button rule: {button}"
        );
    }

    #[test]
    fn one_subtitle_size_comes_from_the_type_scale() {
        // 14 `h2`s carried an inline `font-size`, in two different values
        // for the same level. The scale (#66) is where the answer lives.
        for (heading, token) in [("h1", "--t-2xl"), ("h2", "--t-xl"), ("h3", "--t-lg")] {
            let (rule, _) = block_after(&css(), &format!("\n{heading} {{"), 0);
            assert!(
                rule.contains(&format!("font-size: {}", var_of(token))),
                "`{heading}` should size itself from `{token}`: {rule}"
            );
        }
    }

    // -- self-hosted fonts (#67) ---------------------------------------
    //
    // The failure these guard is silent by construction: `font-display:
    // swap` plus a fallback stack means a font that 404s, or one loaded
    // from a domain that is blocked or slow, renders the page in Georgia
    // and system-ui and reports nothing. The CDN variant is worse than
    // silent — it works, and quietly hands every visitor's IP to a third
    // party, which is a processing activity `docs/registre-traitements.md`
    // would have to declare.

    /// One string per `@font-face` block in the stylesheet.
    fn font_face_blocks() -> Vec<String> {
        let css = css();
        let mut out = Vec::new();
        let mut from = 0;
        while let Some(at) = css[from..].find("@font-face") {
            let start = from + at;
            let (block, next) = block_after(&css, "@font-face", start);
            out.push(block);
            from = next;
        }
        out
    }

    #[test]
    fn the_stylesheet_declares_both_families_of_the_design_system() {
        let families: Vec<String> = font_face_blocks()
            .iter()
            .filter_map(|b| {
                b.split(';')
                    .filter_map(|d| d.split_once(':'))
                    .find(|(name, _)| name.trim() == "font-family")
                    .map(|(_, value)| value.trim().trim_matches('"').to_string())
            })
            .collect();
        assert_eq!(
            families,
            vec!["Source Sans 3".to_string(), "Fraunces".to_string()],
            "DESIGN.md → Typographie names exactly these two, body face first"
        );
    }

    #[test]
    fn the_stylesheet_fetches_nothing_from_a_third_party() {
        // No CDN, no `@import`, no absolute URL of any kind: every byte the
        // browser loads for a page has to come from apps/web itself.
        let css = css();
        assert!(
            !css.contains("@import"),
            "`@import` pulls in a stylesheet at render time — inline it instead"
        );
        for url in stylesheet_urls() {
            assert!(
                url.starts_with("/assets/"),
                "the stylesheet loads `{url}`, which is not served by apps/web; \
                 self-hosting the fonts is what keeps visitors' IPs off a third \
                 party's logs (DESIGN.md → Typographie → Chargement)"
            );
        }
        for scheme in ["http://", "https://", "//fonts."] {
            assert!(
                !css.contains(scheme),
                "the stylesheet names an external origin (`{scheme}`)"
            );
        }
    }

    #[test]
    fn every_font_face_swaps_instead_of_blocking_the_text() {
        for block in font_face_blocks() {
            assert!(
                block.contains("font-display: swap"),
                "without `swap` the browser hides the text for up to 3s while \
                 the font loads: {block}"
            );
        }
    }

    #[test]
    fn every_font_face_declares_the_weight_range_it_covers() {
        // Both files are *variable*. Left undeclared, the browser assumes a
        // single 400 and synthesises bold by smearing the outlines instead
        // of moving the `wght` axis.
        for block in font_face_blocks() {
            let range = block
                .split(';')
                .filter_map(|d| d.split_once(':'))
                .find(|(name, _)| name.trim() == "font-weight")
                .map(|(_, value)| value.trim().to_string())
                .unwrap_or_else(|| panic!("no `font-weight` range in: {block}"));
            assert!(
                range.split_whitespace().count() == 2,
                "`font-weight: {range}` is a single weight, not a variable \
                 font's range"
            );
        }
    }

    #[test]
    fn every_font_file_the_stylesheet_names_is_committed() {
        // A renamed or forgotten file is a 404 nobody sees. `crate::assets`
        // asserts the other half — that the route actually serves these.
        let files = stylesheet_font_files();
        assert_eq!(files.len(), 2, "one file per family: {files:?}");
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
        for file in &files {
            assert!(
                dir.join(file).is_file(),
                "{} is referenced by style.css but not committed",
                dir.join(file).display()
            );
        }
        // The OFL requires the licence to travel with the files it covers.
        for licence in ["OFL-Fraunces.txt", "OFL-SourceSans3.txt"] {
            assert!(
                dir.join(licence).is_file(),
                "redistributing an OFL font without its licence file is a \
                 licence breach: {licence} missing"
            );
        }
    }

    #[test]
    fn the_body_and_heading_stacks_name_their_fallbacks() {
        // The stack is what renders during the swap, and for good on a
        // client that blocks font downloads. DESIGN.md fixes both.
        let (body, _) = block_after(&css(), "body", 0);
        assert!(
            body.contains(r#"font-family: "Source Sans 3", ui-sans-serif, system-ui, sans-serif"#),
            "body stack: {body}"
        );
        let (headings, _) = block_after(&css(), "h1, h2, h3", 0);
        assert!(
            headings.contains(r#"font-family: "Fraunces", Georgia, serif"#),
            "heading stack: {headings}"
        );
    }

    #[test]
    fn textarea_is_styled_alongside_the_other_form_fields() {
        // Left out of the field selector, the 14 `textarea`s fall back to
        // the browser's defaults — a white box with black text sitting next
        // to dark `input`s in the same form.
        let (fields, _) = block_after(&css(), "input, select, textarea", 0);
        assert!(fields.contains("background: var(--surface)"));
        assert!(fields.contains("color: var(--fg)"));
        // Browsers do not inherit the page font into a `textarea`.
        assert!(fields.contains("font-family: inherit"));
    }

    // -- interaction states (#69) --------------------------------------
    //
    // Nothing in a build or a browser reports a missing hover, and a focus
    // ring is invisible precisely to the people who never press Tab. The
    // e2e suite (`e2e/tests/interaction.spec.ts`) walks the app with the
    // keyboard in both themes; these guard the rules the sheet has to carry
    // for that walk to be possible at all.

    /// Every `transition:` value the stylesheet declares, whitespace
    /// collapsed so a multi-line value reads as one string.
    fn transition_values() -> Vec<String> {
        let css = css();
        // Read forward to the end of the declaration rather than splitting
        // the sheet on `;`: a selector list carries colons of its own
        // (`a:hover`, `input:focus-visible`), so `split_once(':')` on a chunk
        // would answer with the selector, not the property.
        let needle = format!("transition{}", ':');
        let mut out = Vec::new();
        let mut from = 0;
        while let Some(at) = css[from..].find(&needle) {
            let start = from + at + needle.len();
            let end = css[start..]
                .find([';', '}'])
                .map_or(css.len(), |i| start + i);
            out.push(
                css[start..end]
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
            );
            from = end;
        }
        out
    }

    /// The body of the top-level rule whose selector list is exactly
    /// `selector`, if the sheet has one.
    fn top_level_rule(selector: &str) -> Option<String> {
        css_rules(&css())
            .into_iter()
            .find(|rule| rule.context.is_empty() && rule.selector == selector)
            .map(|rule| rule.body)
    }

    #[test]
    fn the_root_turns_the_native_tap_highlight_off() {
        // #674: Chrome Android and Safari iOS paint their own blue flash on
        // every link or button touched, over the system's hover and focus.
        // The property inherits, so declaring it once on the root covers
        // every element.
        let root = top_level_rule("html").unwrap_or_default();
        assert!(
            root.contains("-webkit-tap-highlight-color: transparent"),
            "no `html {{ -webkit-tap-highlight-color: transparent }}` rule: {root:?}"
        );
    }

    #[test]
    fn the_current_filter_ignores_the_pointer_and_the_current_page_does_not() {
        // #674: the filter shown (`aria-current="true"`) and the kitchen
        // segment's current half link to the URL already displayed, so a
        // click only reloaded the page. A lit toggle (« Stock bas ») leads
        // elsewhere — it turns itself off — and a nav tab
        // (`aria-current="page"`) leads back to the list from a sub-page:
        // both stay clickable.
        let inert =
            top_level_rule(r#"[aria-current="true"]:not(.toggle), .segment [aria-current]"#)
                .unwrap_or_default();
        assert!(
            inert.contains("pointer-events: none"),
            "the current filter is still clickable: {inert:?}"
        );
        // A nav tab is reached by its class or by its `aria-current="page"`:
        // `[aria-current]:not(.toggle)` names no `.navlink` and still takes
        // every tab. An inert selector may name `aria-current` only with
        // the filter's value, or under the kitchen segment.
        for rule in css_rules(&css()) {
            if !rule.body.contains("pointer-events: none") {
                continue;
            }
            for part in rule.selector.split(", ") {
                assert!(
                    !part.contains(".navlink"),
                    "a nav link is made inert: {part}"
                );
                let filter_only = part
                    .match_indices("[aria-current")
                    .all(|(i, _)| part[i..].starts_with(r#"[aria-current="true"]"#));
                assert!(
                    filter_only || part.starts_with(".segment "),
                    "a nav link's `aria-current` is made inert: {part}"
                );
            }
        }
    }

    #[test]
    fn a_radio_row_puts_its_radio_beside_its_text() {
        // #674: `label` stacks its content for a field, which put the theme's
        // radios above their names. Every radio row, not just a family's,
        // sits on one line.
        let row = top_level_rule("label.list-row").unwrap_or_default();
        assert!(
            row.contains("flex-direction: row"),
            "`label.list-row` does not set its radio beside its text: {row:?}"
        );
    }

    #[test]
    fn every_interactive_surface_answers_the_pointer() {
        // Audit §3.3: not one `:hover` in the sheet, so on a PC nothing said
        // it could be clicked.
        let css = css();
        for selector in [
            "button:hover",
            ".btn:hover",
            ".list-row:hover",
            ".chip:hover",
            ".navlink:hover",
            "a:hover",
        ] {
            assert!(css.contains(selector), "no `{selector}` rule in style.css");
        }
    }

    /// The links #752 sets in bold rather than underlined: every link with
    /// no class of its own, but the kitchen segment's halves, plus the
    /// accent links that carry one (`.more`, `.replies`, the « … » of
    /// « Ce soir », `.more-recipes`, #814, « Changer ce plat », `.change`,
    /// #816, and « Quitter le mode cuisine », `.quit`, #823).
    const TEXT_LINK: &str =
        ":where(:not(.segment) > a:not([class]), .more, .replies, .more-recipes, .change, .quit)";

    #[test]
    fn a_text_link_is_bold_in_the_accent_and_not_underlined_at_rest() {
        // #752: « les textes cliquables en gras plutôt que soulignés ». In
        // `:where()`, the rule weighs nothing: any rule that names a link
        // with a box of its own (`.filters a`, `.mini a`, `.dash h2 > a`)
        // keeps its colour and its decoration.
        let rest = top_level_rule(TEXT_LINK).unwrap_or_default();
        for declaration in [
            "color: var(--accent)",
            "font-weight: 600",
            "text-decoration: none",
        ] {
            assert!(
                rest.contains(declaration),
                "`{TEXT_LINK}` lacks `{declaration}`: {rest:?}"
            );
        }
    }

    #[test]
    fn a_text_link_is_underlined_under_the_pointer_and_the_keyboard() {
        // WCAG 1.4.1: the accent is not the only sign of a link inside a
        // run of text. The underline comes back on hover and on keyboard
        // focus, beside the focus ring.
        let selector = format!("{TEXT_LINK}:is(:hover, :focus-visible)");
        let active = top_level_rule(&selector).unwrap_or_default();
        assert!(
            active.contains("text-decoration-line: underline"),
            "no underline on `{selector}`: {active:?}"
        );
    }

    #[test]
    fn a_card_title_keeps_its_underline_and_only_a_card_title_does() {
        // A card's title is its link (#584): the heading's colour, and the
        // underline that says it is a link — the text-link rule would take
        // it away. Keyed on `.dash` since #752: a bare `h2 > a` also took
        // any link a markdown document put in a heading.
        let title = top_level_rule(".dash h2 > a").unwrap_or_default();
        assert!(title.contains("color: inherit"), "{title:?}");
        assert!(title.contains("text-decoration: underline"), "{title:?}");
        assert!(
            top_level_rule("h2 > a").is_none(),
            "`h2 > a` still styles every link in a heading"
        );
    }

    #[test]
    fn focus_is_stated_on_clickables_and_on_fields() {
        let (clickable, _) = block_after(&css(), "a:focus-visible", 0);
        assert!(clickable.contains(&format!("outline: 2px solid {}", var_of("--accent"))));
        assert!(clickable.contains("outline-offset: 2px"));
        let (fields, _) = block_after(&css(), "input:focus-visible", 0);
        assert!(fields.contains(&format!(
            "box-shadow: 0 0 0 3px {}",
            var_of("--accent-soft")
        )));
    }

    #[test]
    fn no_focus_outline_is_removed_without_a_replacement() {
        // `outline: none` is how a keyboard user loses the caret. The fields
        // do neutralise the browser's own ring, but with a *transparent*
        // outline — forced-colors mode drops `box-shadow` and repaints
        // outlines in a system colour, so `none` there would leave nothing.
        let css = css();
        for spelling in ["outline: none", "outline:none", "outline: 0"] {
            assert!(
                !css.contains(spelling),
                "`{spelling}` in style.css removes a focus indicator"
            );
        }
    }

    #[test]
    fn only_the_three_allowed_properties_are_transitioned() {
        // DESIGN.md → Interaction et motion. Anything else — a width, a
        // transform, `all` — animates layout, which is what makes an
        // interface feel slower rather than more responsive.
        const ALLOWED: [&str; 3] = ["background", "border-color", "box-shadow"];
        let values = transition_values();
        assert!(
            !values.is_empty(),
            "the sheet declares no transition at all"
        );
        for value in &values {
            for part in value.split(',') {
                let property = part.split_whitespace().next().unwrap_or("");
                assert!(
                    ALLOWED.contains(&property),
                    "`transition: {value}` animates `{property}`"
                );
            }
        }
    }

    #[test]
    fn every_transition_is_timed_by_the_motion_tokens() {
        // Both halves have to come from the tokens, because the reduced-motion
        // override works by zeroing `--dur` — a hardcoded `150ms` would keep
        // running for a visitor who asked for no motion.
        for value in transition_values() {
            for part in value.split(',') {
                assert!(
                    part.contains(&var_of("--dur")) && part.contains(&var_of("--ease")),
                    "`{part}` does not take its timing from --dur/--ease"
                );
            }
        }
    }

    #[test]
    fn reduced_motion_neutralises_every_transition() {
        let (block, _) = block_after(&css(), "@media (prefers-reduced-motion: reduce)", 0);
        let (root, _) = block_after(&block, ":root", 0);
        assert!(
            root.contains("--dur: 0s"),
            "reduced motion has to zero the duration token: {root}"
        );
    }

    #[test]
    fn page_transitions_are_only_asked_for_without_a_reduced_motion_preference() {
        // #523: a cross-document view transition between pages, never for
        // someone who asked for less motion. It is opted into inside the
        // `no-preference` query, so no `reduce` rule has to undo it.
        let css = css();
        assert_eq!(css.matches("@view-transition").count(), 1, "{css}");
        let (block, _) = block_after(&css, "@media (prefers-reduced-motion: no-preference)", 0);
        let (rule, _) = block_after(&block, "@view-transition", 0);
        assert!(rule.contains("navigation: auto"), "{rule}");
    }

    #[test]
    fn a_busy_button_spins_in_its_own_colour_and_stands_still_under_reduced_motion() {
        // #778: the one animation of the sheet is a waiting state, not an
        // entry animation (DESIGN.md → Interaction et motion). Its wheel is
        // drawn in `currentColor`, so it takes the measured pair of the
        // button's own text in every variant and both themes; under
        // `prefers-reduced-motion: reduce` it stays, frozen.
        let css = css();
        let (wheel, _) = block_after(&css, r#"button[aria-busy="true"]::before"#, 0);
        assert!(wheel.contains("currentColor"), "{wheel}");
        assert!(wheel.contains("animation: busy-spin"), "{wheel}");
        assert_eq!(css.matches("@keyframes").count(), 1, "{css}");
        assert!(css.contains("@keyframes busy-spin"), "{css}");
        // The frozen wheel is the query's last rule: what follows it closes
        // the query.
        let media = css
            .find("@media (prefers-reduced-motion: reduce)")
            .expect("no reduced-motion query");
        let (frozen, end) = block_after(&css, r#"button[aria-busy="true"]::before"#, media);
        assert!(frozen.contains("animation: none"), "{frozen}");
        assert!(
            css[end..].trim_start().starts_with('}'),
            "the frozen wheel is not inside the reduced-motion query"
        );
    }

    #[test]
    fn a_busy_icon_button_keeps_its_box_the_wheel_laid_over_it() {
        // #778: a button named by its `aria-label` gets no « Envoi en
        // cours » (enhance.js); its icon stays in place, unseen, and the
        // wheel is laid over its box, which keeps its size.
        let css = css();
        let (own, _) = block_after(&css, r#"button[aria-busy="true"][aria-label] {"#, 0);
        assert!(own.contains("position: relative"), "{own}");
        let (content, _) = block_after(&css, r#"button[aria-busy="true"][aria-label] > *"#, 0);
        assert!(content.contains("visibility: hidden"), "{content}");
        let (wheel, _) = block_after(&css, r#"button[aria-busy="true"][aria-label]::before"#, 0);
        assert!(wheel.contains("position: absolute"), "{wheel}");
        assert!(wheel.contains("inset: 0"), "{wheel}");
        assert!(wheel.contains("margin: auto"), "{wheel}");
        assert!(
            ENHANCE_SCRIPT.contains(r#"button.hasAttribute("aria-label")"#),
            "enhance.js gives an icon button a label"
        );
    }

    #[test]
    fn the_enhancement_puts_a_sent_form_s_button_in_waiting() {
        // #778: the label from `data-busy-label` or the default, `aria-busy`,
        // and the reset of a page the back button restores from its cache.
        for needle in [
            "data-busy-label",
            "\"Envoi en cours\"",
            "aria-busy",
            "pageshow",
        ] {
            assert!(ENHANCE_SCRIPT.contains(needle), "enhance.js lacks {needle}");
        }
    }

    #[test]
    fn a_link_on_its_way_takes_the_buttons_wheel_and_keeps_its_label() {
        // #1086: a link touched waits for the next page with the wheel of
        // #778 — the same block, so the same colour, size and turn, frozen
        // under reduced motion —, no second click, and its label kept: a
        // tab's wheel takes its icon's place, at the icon's size.
        let css = css();
        let (wheel, _) = block_after(&css, r#"a[aria-busy="true"]::before,"#, 0);
        assert!(wheel.contains("animation: busy-spin"), "{wheel}");
        let (frozen, _) = block_after(
            &css,
            r#"a[aria-busy="true"]::before, button[aria-busy="true"]::before { animation: none; }"#,
            css.find("@media (prefers-reduced-motion: reduce)").unwrap(),
        );
        assert!(frozen.contains("animation: none"), "{frozen}");
        let (inert, _) = block_after(&css, "\na[aria-busy=\"true\"] {", 0);
        assert!(inert.contains("pointer-events: none"), "{inert}");
        let (icon, _) = block_after(&css, r#".tabs [aria-busy="true"] > :first-child"#, 0);
        assert!(icon.contains("display: none"), "{icon}");
        let (tab, _) = block_after(&css, r#".tabs [aria-busy="true"]::before"#, 0);
        assert!(
            tab.contains("width: var(--s6)") && tab.contains("height: var(--s6)"),
            "{tab}"
        );
        // A link-button's leading icon, likewise, at the icon's 1.25em.
        let (btn_icon, _) = block_after(&css, r#".btn[aria-busy="true"] > .icon:first-child"#, 0);
        assert!(btn_icon.contains("display: none"), "{btn_icon}");
        let (btn, _) = block_after(
            &css,
            r#".btn[aria-busy="true"]:has(> .icon:first-child)::before"#,
            0,
        );
        assert!(
            btn.contains("width: 1.25em") && btn.contains("height: 1.25em"),
            "{btn}"
        );
        let (glyph, _) = block_after(&css, "\n.tabs .icon {", 0);
        assert!(
            glyph.contains("width: var(--s6); height: var(--s6)"),
            "{glyph}"
        );
        for needle in [
            r#""a.btn, a.navlink, .segment a""#,
            r#""Chargement en cours""#,
            "GIVE_BACK = 10000",
            r#""leaving""#,
        ] {
            assert!(ENHANCE_SCRIPT.contains(needle), "enhance.js lacks {needle}");
        }
        assert!(
            crate::routes::recipes::cook::WATCH_SCRIPT
                .contains(r#"new Event("leaving", { bubbles: true })"#),
            "the Cuisine tab's resume does not say it is leaving"
        );
    }

    #[test]
    fn the_current_nav_link_is_told_apart_by_more_than_its_colour() {
        // WCAG 1.4.1: the active tab is the ground *and* the weight, so it
        // survives a colour-blind reading and a monochrome screenshot.
        let (current, _) = block_after(&css(), r#".navlink[aria-current="page"]"#, 0);
        assert!(current.contains(&format!("background: {}", var_of("--accent-soft"))));
        assert!(current.contains("font-weight: 600"));
    }

    // -- responsive layout (#70) ---------------------------------------
    //
    // `shell` used to wrap every page in one 28rem column, and the sheet
    // carried exactly one media query — the dark theme. The app fitted a
    // phone by being 448px wide, not by adapting, and a workstation got the
    // month grid and the admin tables in that same ribbon (audit §3.1).
    // These guards hold the three halves of the fix a machine can see: the
    // width a page asks for is a class the sheet defines, the breakpoint and
    // the sidebar exist, and the tab bar is actually touchable.

    #[test]
    fn each_content_width_wears_a_class_the_stylesheet_defines() {
        // A width that names a class nobody wrote is a page rendered at the
        // wrong width, silently — CSS does not report an unknown class.
        let css = css();
        assert!(
            stylesheet_defines_class(&css, "content"),
            "`.content` is the column every page sits in"
        );
        for width in [Width::Form, Width::Read] {
            let class = width.class().trim();
            assert!(
                !class.is_empty(),
                "{width:?} is a bounded width and needs a class"
            );
            assert!(
                stylesheet_defines_class(&css, class),
                "{width:?} asks for `.{class}`, which style.css does not define"
            );
        }
        // Full width is `.content`'s own behaviour, so it adds nothing.
        assert_eq!(Width::Full.class(), "");
    }

    #[test]
    fn the_three_widths_are_told_apart() {
        // Two widths collapsing onto one class would put the auth forms and
        // the agenda in the same column again, which is the bug being fixed.
        let classes: BTreeSet<&str> = [Width::Form, Width::Read, Width::Full]
            .into_iter()
            .map(Width::class)
            .collect();
        assert_eq!(classes.len(), 3, "classes: {classes:?}");
    }

    #[test]
    fn each_bounded_width_takes_its_value_from_the_layout_token() {
        // DESIGN.md → Layout fixes 28rem and 65rem as tokens; a class that
        // restated the number would drift from the document.
        for (width, token) in [(Width::Form, "--w-form"), (Width::Read, "--w-read")] {
            let (rule, _) = block_after(&css(), &format!(".{}", width.class().trim()), 0);
            assert!(
                rule.contains(&format!("max-width: {}", var_of(token))),
                "{width:?} should bound itself with `{token}`: {rule}"
            );
        }
    }

    #[test]
    fn the_page_wears_the_width_it_asked_for() {
        for (width, expected) in [
            (Width::Form, r#"<main id="main" class="content w-form">"#),
            (Width::Read, r#"<main id="main" class="content w-read">"#),
            (Width::Full, r#"<main id="main" class="content">"#),
        ] {
            let html = shell(width, "Titre", "<h1>x</h1>");
            assert!(html.contains(expected), "{width:?}: {html}");
        }
    }

    #[test]
    fn the_navigation_is_a_sibling_of_the_content_not_a_child() {
        // The sidebar is a grid column next to the content, so the header
        // cannot live inside `<main>` the way it did when every route
        // pasted it at the top of its own body — and `<header>` inside
        // `<main>` was a mislabelled landmark besides.
        let html = shell_with_header(Width::Full, "Titre", "<header>nav</header>", "<h1>x</h1>");
        let header_end = html.find("</header>").expect("a header");
        let main_start = html.find("<main").expect("a main");
        assert!(header_end < main_start, "{html}");
        assert!(html.contains(r#"<div class="app">"#), "{html}");
        // A page with no session renders no navigation at all, so it needs
        // no grid either.
        let bare = shell(Width::Form, "Connexion", "<h1>x</h1>");
        assert!(!bare.contains("<header"), "{bare}");
        assert!(!bare.contains(r#"class="app""#), "{bare}");
    }

    #[test]
    fn both_shells_close_on_a_footer_that_links_the_legal_documents() {
        // #419: the privacy policy, the CGU and the legal notice were linked
        // from the login and register forms, and a signed-in member reached
        // them through "Mon compte" only. Both shells now close on the same
        // `<footer>`, with a session or without.
        let pages = [
            shell_with_header(Width::Full, "Titre", "<header>nav</header>", "<h1>x</h1>"),
            shell(Width::Form, "Connexion", "<h1>x</h1>"),
        ];
        for html in pages {
            assert_eq!(html.matches("<footer").count(), 1, "{html}");
            // After `<main>` and outside it: a `<footer>` inside `<main>` is
            // that section's footer, not the page's `contentinfo` landmark.
            let main_end = html.find("</main>").expect("a main");
            let start = html.find("<footer").expect("a footer");
            let end = html.find("</footer>").expect("a closed footer");
            assert!(main_end < start, "the footer must follow <main>: {html}");
            let footer = &html[start..end];
            for (href, _) in LEGAL_DOCUMENTS {
                assert_eq!(
                    footer.matches(&format!(r#"href="{href}""#)).count(),
                    1,
                    "{href} in {footer}"
                );
            }
            // DESIGN.md → Layout: a page without a session renders no
            // navigation, and this footer is on those pages too.
            assert!(!footer.contains("<nav"), "{footer}");
        }
        // After the grid of the signed-in shell, not in it: inside, the
        // 861px layout would drop it into the sidebar's column, and placing
        // it under the content costs the sheet two declarations its budget
        // does not have. Out of the grid, it spans the page under both.
        let html = shell_with_header(Width::Full, "Titre", "<header>nav</header>", "<h1>x</h1>");
        let app_end = html.find("</div>\n<footer").expect("the .app grid closes");
        assert!(app_end > html.find("</main>").unwrap(), "{html}");
    }

    #[test]
    fn every_page_title_names_the_app_mhome() {
        // The app is called MHome (#521): the tab, the history and the
        // bookmarks read `{title} — MHome`, on both shells.
        let pages = [
            shell_with_header(Width::Full, "Agenda", "<header>nav</header>", "<h1>x</h1>"),
            shell(Width::Form, "Connexion", "<h1>x</h1>"),
        ];
        for (html, title) in pages.iter().zip(["Agenda", "Connexion"]) {
            assert!(
                html.contains(&format!("<title>{title} — MHome</title>")),
                "the page title should end with « — MHome »: {html}"
            );
        }
    }

    #[test]
    fn every_page_head_links_the_favicons_the_touch_icon_and_the_manifest() {
        // #542, on both shells: the links are in the `<head>`, where a
        // browser looks for them, and point at the files `brand` serves.
        let pages = [
            shell_with_header(Width::Full, "Agenda", "<header>nav</header>", "<h1>x</h1>"),
            shell(Width::Form, "Connexion", "<h1>x</h1>"),
        ];
        for html in pages {
            let head = &html[..html.find("</head>").expect("a head")];
            for expected in [
                format!(
                    r#"<link rel="icon" href="{}" sizes="32x32"/>"#,
                    crate::brand::Icon::FaviconIco.href()
                ),
                format!(
                    r#"<link rel="icon" href="{}" type="image/svg+xml"/>"#,
                    crate::brand::Icon::FaviconSvg.href()
                ),
                format!(
                    r#"<link rel="apple-touch-icon" href="{}"/>"#,
                    crate::brand::Icon::AppleTouch.href()
                ),
                r#"<link rel="manifest" href="/manifest.webmanifest"/>"#.to_string(),
            ] {
                assert!(head.contains(&expected), "{expected} missing: {head}");
            }
        }
    }

    #[test]
    fn the_sidebar_brand_is_the_logo_then_the_name() {
        // #542: the A5 symbol replaces the home icon in front of « MHome ».
        let header = app_header(&me(false), Some(&family("F")), "/", 0, 0, 0);
        assert!(
            header.contains(&format!(
                r#"<p class="brand pc">{}MHome</p>"#,
                crate::brand::SIDEBAR_MARK
            )),
            "{header}"
        );
    }

    #[test]
    fn every_page_opens_on_a_link_that_skips_to_the_content() {
        // WCAG 2.4.1 (#144): each navigation is a full reload, so without a
        // skip link a keyboard or screen-reader user walks the whole
        // navigation again on every page. The link is the first thing in
        // `<body>`, ahead of the header, and its target is the `<main>` of
        // both shells.
        let pages = [
            shell_with_header(Width::Full, "Titre", "<header>nav</header>", "<h1>x</h1>"),
            shell(Width::Form, "Connexion", "<h1>x</h1>"),
        ];
        for html in pages {
            let body = html.find("<body>").expect("a body") + "<body>".len();
            let first = html[body..].trim_start();
            assert!(
                first.starts_with(r##"<a class="skip-link" href="#main">Aller au contenu</a>"##),
                "the skip link must open the body: {html}"
            );
            let link = html.find(r##"href="#main""##).expect("a skip link");
            let main = html
                .find(r#"<main id="main""#)
                .expect("a main the link targets");
            assert!(link < main, "{html}");
            if let Some(header) = html.find("<header") {
                assert!(
                    link < header,
                    "the skip link must precede the navigation: {html}"
                );
            }
        }
    }

    #[test]
    fn the_skip_link_is_out_of_sight_until_it_takes_focus() {
        // Hidden with `clip-path`, not `display: none` nor `visibility`:
        // either of those would drop it from the tab order and from the
        // accessibility tree, which is the one place it must stay.
        let (hidden, _) = block_after(&css(), ".skip-link:not(:focus)", 0);
        assert!(hidden.contains("clip-path: inset(50%)"), "{hidden}");
        let (rule, _) = block_after(&css(), ".skip-link {", 0);
        for forbidden in ["display: none", "visibility: hidden"] {
            assert!(!rule.contains(forbidden), "{rule}");
            assert!(!hidden.contains(forbidden), "{hidden}");
        }
    }

    #[test]
    fn a_table_caption_is_named_to_assistive_tech_but_out_of_sight() {
        // #145: the agenda grid names its month in a `<caption>`, which the
        // `<h1>` above it already shows. Out of the flow — a caption box
        // would push the grid down by one line — and clipped rather than
        // `display: none`, which would take the name out of the
        // accessibility tree too.
        //
        // Every block whose selector names `caption` is held to the masking
        // values, whatever its place in the sheet or its specificity: no
        // cascade is computed here, so none may disagree. What this does not
        // see is a selector that reaches the caption without naming it
        // (`table.cal > *`, `*`).
        let rules = blocks_for(&css(), "caption");
        assert!(
            rules.iter().any(|r| r.contains("position: absolute")),
            "{rules:#?}"
        );
        assert!(
            rules.iter().any(|r| r.contains("clip-path: inset(50%)")),
            "{rules:#?}"
        );
        let unmasking = masking_violations(&rules);
        assert!(unmasking.is_empty(), "{unmasking:#?}");
    }

    /// The declarations in `blocks` that would bring a caption back into
    /// sight or out of the accessibility tree: a `position` other than
    /// `absolute`, a `clip-path` other than `inset(50%)`, `display: none`,
    /// a `visibility` of `hidden` or `collapse`. Names and values are
    /// compared lowercased, blanks and `!important` removed: none of those
    /// change what the declaration sets.
    fn masking_violations(blocks: &[String]) -> Vec<String> {
        blocks
            .iter()
            .flat_map(|b| b.split(';'))
            .filter_map(|decl| decl.split_once(':'))
            .map(|(name, value)| {
                let name = name.trim().to_ascii_lowercase();
                let value: String = value
                    .to_ascii_lowercase()
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .collect();
                let value = value
                    .strip_suffix("!important")
                    .map_or(value.clone(), str::to_string);
                (name, value)
            })
            .filter(|(name, value)| match name.as_str() {
                "position" => value != "absolute",
                "clip-path" => value != "inset(50%)",
                "display" => value == "none",
                "visibility" => value == "hidden" || value == "collapse",
                _ => false,
            })
            .map(|(name, value)| format!("{name}: {value}"))
            .collect()
    }

    #[test]
    fn any_caption_block_that_unmasks_is_a_violation() {
        let blocks = [
            " position: static; clip-path: none; color: red; ".to_string(),
            " position: absolute; clip-path: inset(50%); ".to_string(),
            " display: none; ".to_string(),
            " visibility: hidden; display: block; ".to_string(),
        ];
        assert_eq!(
            masking_violations(&blocks),
            [
                "position: static",
                "clip-path: none",
                "display: none",
                "visibility: hidden",
            ]
        );
        // `!important`, blanks and case change nothing about what is set.
        let blocks = [
            " display: none !important; ".to_string(),
            " POSITION: Static; ".to_string(),
            " visibility: collapse; ".to_string(),
            " position: absolute !important; clip-path: inset(50%)!important; ".to_string(),
        ];
        assert_eq!(
            masking_violations(&blocks),
            ["display: none", "position: static", "visibility: collapse"]
        );
    }

    /// The body of every block whose selector mentions `selector`, in
    /// source order. Reading them all is what lets the caller take the
    /// last value of a property rather than the first.
    fn blocks_for(css: &str, selector: &str) -> Vec<String> {
        let word = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        let mut out = Vec::new();
        let mut from = 0;
        while let Some(at) = css[from..].find(selector).map(|i| from + i) {
            let end = at + selector.len();
            let whole = !css[..at].ends_with(word) && !css[end..].starts_with(word);
            if whole {
                let (block, next) = block_after(css, selector, at);
                out.push(block);
                from = next.min(css.len());
            } else {
                from = end;
            }
        }
        out
    }

    #[test]
    fn blocks_for_reads_every_block_naming_the_selector() {
        let css = "caption { a: 1; } .x { b: 2; } main caption { c: 3; }";
        assert_eq!(blocks_for(css, "caption"), [" a: 1; ", " c: 3; "]);
        // A whole selector word, not a substring of another element's name.
        let css = "figcaption { a: 1; } caption { b: 2; }";
        assert_eq!(blocks_for(css, "caption"), [" b: 2; "]);
    }

    /// Whether a header-cell tag carries a real, non-empty `scope`
    /// attribute — not one that merely ends in `scope` (`data-scope`), nor
    /// `scope=` inside another attribute's quoted value.
    fn has_scope(tag: &str) -> bool {
        tag_attributes(tag)
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("scope") && !value.trim().is_empty())
    }

    /// `(name, value)` for each attribute of an opening tag, values
    /// unquoted (double, single or bare). A textual reading, enough for
    /// the literals this crate writes; not an HTML parser.
    fn tag_attributes(tag: &str) -> Vec<(String, String)> {
        let body = tag.trim_end_matches('>');
        // Past the tag name.
        let mut rest = body.trim_start_matches('<');
        rest = rest.trim_start_matches(|c: char| !c.is_whitespace());
        let mut out = Vec::new();
        loop {
            rest = rest.trim_start();
            if rest.is_empty() {
                break;
            }
            let name_end = rest
                .find(|c: char| c == '=' || c.is_whitespace())
                .unwrap_or(rest.len());
            let name = rest[..name_end].to_string();
            rest = rest[name_end..].trim_start();
            let value = match rest.strip_prefix('=') {
                None => String::new(),
                Some(after) => {
                    let after = after.trim_start();
                    match after.chars().next() {
                        Some(q @ ('"' | '\'')) => {
                            let inner = &after[1..];
                            let close = inner.find(q).unwrap_or(inner.len());
                            rest = inner.get(close + 1..).unwrap_or("");
                            inner[..close].to_string()
                        }
                        _ => {
                            let end = after.find(char::is_whitespace).unwrap_or(after.len());
                            rest = &after[end..];
                            after[..end].to_string()
                        }
                    }
                }
            };
            out.push((name, value));
        }
        out
    }

    #[test]
    fn a_header_cell_split_across_lines_is_still_a_header_cell() {
        let open = format!("<t{}", 'h');
        assert_eq!(header_cells(&format!("{open}\n>Nom</th>")).len(), 1);
        let cells = header_cells(&format!("{open}\n    scope=\"col\"\n>Nom</th>"));
        assert_eq!(cells.len(), 1, "{cells:?}");
        assert!(has_scope(&cells[0]), "{cells:?}");
        assert!(header_cells(&format!("{open}ead>")).is_empty());
        // HTML tag names are case-insensitive.
        assert_eq!(header_cells("<TH>Nom</TH>").len(), 1);
    }

    #[test]
    fn only_a_scope_attribute_counts_as_one() {
        let open = format!("<t{}", 'h');
        assert!(has_scope(&format!(r#"{open} scope="col">"#)));
        assert!(!has_scope(&format!(r#"{open} data-scope="x">"#)));
        assert!(!has_scope(&format!(r#"{open} title="scope=col">"#)));
        assert!(!has_scope(&format!(r#"{open} title='a scope=b'>"#)));
        assert!(has_scope(&format!(r#"{open} SCOPE="col">"#)));
        assert!(has_scope(&format!(r#"{open} title='x' scope='col'>"#)));
        // An empty value states nothing.
        assert!(!has_scope(&format!(r#"{open} scope="">"#)));
        assert!(!has_scope(&format!(r#"{open} scope=''>"#)));
    }

    /// Every header-cell opening tag in the routes, `<thead>` excluded.
    /// The needle is assembled, like `inline_styles`': this file is one of
    /// the sources scanned, and comment lines are skipped for the same
    /// reason. The kept lines are scanned as one text, so a tag broken
    /// across lines (`<th` then its attributes below) is still one tag, and
    /// case-insensitively, like HTML reads tag names.
    fn header_cells(src: &str) -> Vec<String> {
        let needle = format!("<t{}", 'h');
        let code: Vec<&str> = src
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect();
        let code = code.join("\n");
        // ASCII lowercasing keeps every byte offset, so positions found in
        // `lower` slice `code` as they are.
        let lower = code.to_ascii_lowercase();
        let mut out = Vec::new();
        let mut from = 0;
        while let Some(at) = lower[from..].find(&needle) {
            let start = from + at;
            from = start + needle.len();
            let rest = &code[from..];
            if rest.is_empty() || rest.starts_with(|c: char| c == '>' || c.is_whitespace()) {
                let end = rest.find('>').map_or(rest.len(), |i| i + 1);
                out.push(code[start..from + end].to_string());
            }
        }
        out
    }

    #[test]
    fn every_header_cell_says_what_it_heads() {
        // #145: browsers infer the direction of a `<th>` on a table with a
        // single header row, and stop guessing right the day a row header
        // appears. `scope` makes it explicit on every table built in the
        // Rust sources of apps/web *and* apps/shared — the latter renders
        // the legal documents' Markdown tables (`render_markdown`), which
        // /privacy-policy serves. Markup reaching a page from anywhere else
        // is not scanned.
        let found: Vec<(String, Vec<String>)> = markup_sources()
            .into_iter()
            .map(|(path, body)| {
                let cells = header_cells(crate::csp::production_code(&body));
                (path, cells)
            })
            .filter(|(_, cells)| !cells.is_empty())
            .collect();
        let unscoped: Vec<(&String, &String)> = found
            .iter()
            .flat_map(|(path, cells)| cells.iter().map(move |th| (path, th)))
            .filter(|(_, th)| !has_scope(th))
            .collect();
        assert!(
            unscoped.is_empty(),
            "header cells without scope: {unscoped:#?}"
        );
        // Coverage, not just "found something": the header cells served
        // today, file by file (the agenda's seven weekdays are one `<th>` in
        // a loop, a Markdown table's columns one in a map). A new table
        // changes this list on purpose; a table the scan stops seeing
        // changes it by accident.
        let mut counts: Vec<(&str, usize)> = found
            .iter()
            .map(|(path, cells)| (path.as_str(), cells.len()))
            .collect();
        counts.sort();
        assert_eq!(
            counts,
            [
                ("shared/src/validation/rgpd.rs", 1),
                ("web/src/routes/admin/groups.rs", 10),
                ("web/src/routes/admin/users.rs", 5),
                // The grid's weekdays and the mini grid's initials (#675).
                ("web/src/routes/agenda/calendar.rs", 2),
                // The day view's hours, each heading its rows (#793).
                ("web/src/routes/agenda/day.rs", 1),
                ("web/src/routes/agenda/imports.rs", 4),
            ],
        );
    }

    /// `(path under apps/, contents)` for every `.rs` file of apps/web/src
    /// and apps/shared/src — the two crates whose code writes HTML.
    fn markup_sources() -> Vec<(String, String)> {
        let apps = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("apps/web has a parent")
            .to_path_buf();
        let mut out = Vec::new();
        let mut stack = vec![apps.join("web/src"), apps.join("shared/src")];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).expect("readable source dir") {
                let path = entry.expect("readable dir entry").path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let body = std::fs::read_to_string(&path).expect("readable source file");
                    let rel = path.strip_prefix(&apps).expect("under apps/");
                    out.push((rel.display().to_string(), body));
                }
            }
        }
        assert!(
            out.iter().any(|(p, _)| p.starts_with("shared/")),
            "found no apps/shared source to scan"
        );
        out
    }

    #[test]
    fn the_sidebar_appears_at_the_breakpoint_the_design_system_names() {
        // 861px is DESIGN.md → Layout's threshold, and `--w-sidebar` its
        // width. Below it the same links are a bottom bar; there is one DOM
        // for both, so `aria-current="page"` is on exactly one element
        // whatever the viewport.
        let css = css();
        let at = css
            .find("@media (min-width: 861px)")
            .expect("no 861px breakpoint in style.css");
        let (wide, _) = block_after(&css, ".app", at);
        assert!(
            wide.contains("display: grid")
                && wide.contains("grid-template-columns")
                && wide.contains(&var_of("--w-sidebar")),
            "the wide layout should lay the sidebar out as a grid column \
             sized by --w-sidebar: {wide}"
        );
        // Below the breakpoint there is nothing to lay out side by side, so
        // the shell carries no rule at all — the header and the content are
        // two blocks, and the tab bar is out of flow.
        assert!(
            css[..at].find(".app").is_none(),
            "the narrow layout should need no `.app` rule"
        );
    }

    #[test]
    fn the_tab_bar_is_pinned_to_the_bottom_on_a_phone() {
        let css = css();
        let (tabs, _) = block_after(&css, "\n.tabs {", 0);
        assert!(tabs.contains("position: fixed"), "{tabs}");
        // Anchored to the bottom edge, not just taken out of flow.
        assert!(tabs.contains("inset: auto 0 0 0"), "{tabs}");
        // …and released again once there is room for a sidebar.
        let at = css
            .find("@media (min-width: 861px)")
            .expect("no 861px breakpoint in style.css");
        let (wide, _) = block_after(&css, ".tabs", at);
        assert!(
            wide.contains("position: static"),
            "the tab bar stays fixed on a wide screen: {wide}"
        );
    }

    #[test]
    fn nothing_in_the_content_is_painted_over_the_tab_bar() {
        // #981: the agenda's `.bar`, `.plus` and `.ad` carried `z-index: 1`
        // in the root stacking context, the tab bar's own value, and came
        // later in the document — so a phone scrolled them over the tabs.
        // Raising the bar only moves the race to the next `z-index: 2`;
        // isolating the content column ends it: every `z-index` inside
        // `<main>` is then ranked within `<main>` alone, and `<main>` as a
        // whole sits at the root's level 0, under any positive bar.
        //
        // On a phone only: on a PC the bar is a static sidebar that nothing
        // overlaps, and an isolated `<main>` is composited apart there,
        // which turns Chromium's subpixel text antialiasing into greyscale
        // across the whole column — a visible change the issue rules out.
        //
        // What is read, in source order: the `isolation` of every rule
        // whose selector list holds exactly `.content`, `main` or `#main`,
        // at top level, in `not all and (min-width: 861px)` (the phone) or
        // in `(min-width: 861px)` (the PC); the last one that applies to
        // each side wins. What is not: compound selectors (`main.content`,
        // `.content.w-form`), and any other media query (`max-width: 860px`,
        // `min-width: 1200px`…) — a rule written there escapes this test.
        const PHONE: &str = "@media not all and (min-width: 861px)";
        const PC: &str = "@media (min-width: 861px)";
        let css = css();
        let isolation: Vec<(String, String)> = css_rules(&css)
            .into_iter()
            .filter(|r| {
                r.selector
                    .split(", ")
                    .any(|s| matches!(s, ".content" | "main" | "#main"))
            })
            .flat_map(|r| {
                r.body
                    .split(';')
                    .filter_map(|d| d.split_once(':'))
                    .filter(|(name, _)| name.trim() == "isolation")
                    .map(|(_, value)| (r.context.clone(), value.trim().to_string()))
                    .collect::<Vec<_>>()
            })
            .collect();
        let effective = |media: &str| {
            isolation
                .iter()
                .rfind(|(context, _)| context.is_empty() || context == media)
                .map(|(_, value)| value.as_str())
        };
        assert_eq!(
            effective(PHONE),
            Some("isolate"),
            "on a phone the content column should be its own stacking \
             context, or a `z-index` in it can paint over the tab bar: \
             {isolation:?}"
        );
        assert!(
            matches!(effective(PC), None | Some("auto")),
            "on a PC the content column should not be isolated — it changes \
             how its text is antialiased: {isolation:?}"
        );
        let (tabs, _) = block_after(&css, "\n.tabs {", 0);
        let z = tabs
            .split(';')
            .filter_map(|d| d.split_once(':'))
            .find(|(name, _)| name.trim() == "z-index")
            .and_then(|(_, value)| value.trim().parse::<i32>().ok())
            .unwrap_or_else(|| panic!("`.tabs` states no integer z-index: {tabs}"));
        assert!(
            z > 0,
            "the tab bar needs a positive z-index to rank over the isolated \
             content, which sits at level 0: {tabs}"
        );
        // The isolation only holds while the bar is outside `<main>`:
        // `the_navigation_is_a_sibling_of_the_content_not_a_child` keeps it
        // there.
    }

    #[test]
    fn a_tab_is_at_least_the_forty_four_pixels_a_finger_needs() {
        // DESIGN.md → Espacement: ≥ 44px on every interactive element. The
        // height is read back through the spacing token rather than trusted
        // as a literal, because the token is what the rule names. It sits on
        // `.navlink` itself since #74, so the header's "Mon compte" — a nav
        // link outside the tab bar — has it too.
        let css = css();
        let (tab, _) = block_after(&css, "\n.navlink {", 0);
        let token = tab
            .split(';')
            .filter_map(|d| d.split_once(':'))
            .find(|(name, _)| name.trim() == "min-height")
            .map(|(_, value)| value.trim().to_string())
            .unwrap_or_else(|| panic!("`.navlink` states no min-height: {tab}"));
        let token = token
            .trim_start_matches("var(")
            .trim_end_matches(')')
            .to_string();
        let (root, _) = block_after(&css, ":root", 0);
        let value = root
            .split(';')
            .filter_map(|d| d.split_once(':'))
            .find(|(name, _)| name.trim() == token)
            .map(|(_, value)| value.trim().to_string())
            .unwrap_or_else(|| panic!("`{token}` is not a spacing token"));
        let px: f32 = value
            .trim_end_matches("px")
            .parse()
            .unwrap_or_else(|_| panic!("`{token}: {value}` is not a pixel length"));
        assert!(px >= 44.0, "a tab is {px}px tall, DESIGN.md asks for ≥ 44");
    }

    #[test]
    fn the_authentication_pages_keep_the_form_width() {
        // The one part of the app the old single column served correctly.
        // Widening a login form to 65rem would be a regression dressed up as
        // the fix, so the rule is checked against the sources rather than
        // trusted to review.
        let mut offenders = Vec::new();
        for (path, body) in rust_sources() {
            if !path.contains("routes/auth") {
                continue;
            }
            for call in shell_widths(&body) {
                if call != "Form" {
                    offenders.push(format!("{path}: Width::{call}"));
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "an authentication page asks for something other than the form \
             width: {offenders:?}"
        );
    }

    #[test]
    fn every_screen_of_the_app_states_a_width() {
        // The checklist item is "give each route its width", and the type
        // makes it unskippable — but a route can still be added tomorrow, so
        // the count is asserted rather than assumed: every `shell` call in
        // the routes hands over one of the three.
        let calls: usize = rust_sources()
            .iter()
            .filter(|(path, _)| path.contains("routes"))
            .map(|(_, body)| shell_widths(body).len())
            .sum();
        assert!(
            calls >= 70,
            "only {calls} route screens name a width; the app has ~73 of them"
        );
    }

    /// The `Width::…` variant handed to every `shell`/`shell_with_header`
    /// call in a source, in order.
    fn shell_widths(src: &str) -> Vec<String> {
        // Assembled like the other scanners in this module: this file is one
        // of the sources the scan reads.
        let needle = format!("Width{}", "::");
        let mut out = Vec::new();
        for line in src.lines().filter(|l| !l.trim_start().starts_with("//")) {
            let mut rest = line;
            while let Some(at) = rest.find(&needle) {
                rest = &rest[at + needle.len()..];
                let end = rest
                    .find(|c: char| !c.is_alphanumeric())
                    .unwrap_or(rest.len());
                out.push(rest[..end].to_string());
            }
        }
        out
    }

    // -- delivery budget (#83, re-derived by #89) ------------------------
    //
    // Inlining was a bet: a sheet that travels inside the document costs a
    // copy per page view and buys a first paint with no blocking round
    // trip. The bet only paid while the document *and* the sheet fit in
    // the first congestion window together, and #83 wrote down the size at
    // which it stopped being true. #89 is the moment it did — the sheet is
    // now a content-addressed response of its own (`crate::assets`), and
    // the document no longer carries it.
    //
    // **Both guards are still here, and neither has been weakened in
    // silence.** What changed is what they are guards *for*; DESIGN.md's
    // decision journal carries the same statement in prose:
    //
    // * `SHEET_CEILING` weighed the sheet's *share* of a window it shared
    //   with the document. It no longer shares one, so that derivation is
    //   void and the number moves — from 10 KiB to 11 KiB, bracketed
    //   between one round trip above and the ordering floor below (see its
    //   comment for both). That is a real relaxation, declared as one. Its
    //   old remedy ("move the sheet to /assets") is spent: there is no
    //   third place to put it.
    // * `DECLARATIONS_CEILING` is unchanged, value and motive both. It
    //   weighs the CSS alone and its remedy is editorial: a rule that
    //   repeats another one goes.
    //
    // The one thing the pair no longer does is push back on prose. It
    // never should have: charging comments to the visitor was a property
    // of inlining, and inlining is what just went away. The ordering of
    // the two guards survives that, but doing less than it used to — it
    // now only decides which question a red test asks first, which is
    // argued where it is calibrated rather than claimed twice.

    /// A string's size on the wire, as gzip — one of the two encodings
    /// Caddy is configured to produce (`encode zstd gzip`,
    /// infra/Caddyfile) and the one every client accepts.
    ///
    /// What it does **not** see. Stated plainly, because a guard that is
    /// believed to cover more than it does is worse than none:
    ///
    /// * It weighs the sheet, not the pages. Since #89 those are two
    ///   separate responses, so this says nothing at all about whether a
    ///   given page fits DESIGN.md's whole-response budget — measured on
    ///   2026-08-03 with a month of real household data, the eight nav
    ///   routes run 684–8 133 gzipped bytes, and that number tracks how
    ///   much data a family has, which no unit test can know.
    /// * It was measured against *empty* pages once, and that reading
    ///   under-stated the document by a factor of two to three. Anyone
    ///   re-measuring the whole-response budget has to seed the stack
    ///   first (`npm run seed`, then `npm run measure`).
    /// * This is not an upper bound over both encodings. flate2's default
    ///   level (6) sits one notch above Caddy's gzip default (5) — 7 199
    ///   against 7 211 bytes on today's sheet — and Caddy's zstd, tuned
    ///   for speed,
    ///   measured *larger* than its own gzip on every main route (8 159 vs
    ///   7 949 bytes on `/`, +2.6 %). The three figures agree to within
    ///   ~3 %, which is far inside the ceilings' margin, but the number
    ///   below is an estimate of the wire, not a ceiling on it.
    /// * A sheet is compressed here in isolation. Until #89 that
    ///   under-stated nothing and over-stated a little — inside a document
    ///   the two shared one window and cost less than the sum of the
    ///   parts. Since #89 the sheet *is* its own response, so this is now
    ///   the right unit of measure for it, and the only thing missing is
    ///   the response headers.
    fn gzipped(bytes: &[u8]) -> usize {
        use flate2::write::GzEncoder;
        use flate2::Compression;
        use std::io::Write;
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(bytes).expect("in-memory write");
        encoder.finish().expect("in-memory flush").len()
    }

    /// 11 KiB (11 264 bytes). **This was 10 KiB, and moving it is the one
    /// deliberate relaxation in #89** — written out here so nobody has to
    /// reconstruct it from a diff.
    ///
    /// Why the old value cannot simply stay. It was not a judgement about
    /// stylesheets, it was arithmetic: 14 336 minus the heaviest document
    /// (3 248 gzipped bytes on `/agenda`, `npm run seed`'s corpus) = 11 088,
    /// rounded down to 10 240. That subtraction has no meaning once the
    /// document travels without the sheet. And the old comment's "this
    /// ceiling is not raised — passing it means moving the sheet to
    /// /assets" is *spent*, not overruled: that move is what #89 is. A
    /// ceiling whose only remedy has been used has to be re-derived or
    /// dropped, and dropping it throws away the one pressure DESIGN.md
    /// credits with making #66 and #68 happen.
    ///
    /// The new value is **bracketed by two constraints**, not one. Both
    /// figures below are flate2 level 6 — the encoder `gzipped` uses, so
    /// they are the numbers this guard actually sees.
    ///
    /// * **Upper bound — one round trip.** The sheet is render-blocking on
    ///   a cold cache, so it should arrive in a single one: IW10, 10
    ///   segments of a 1 460-byte MSS ≈ 14 600 bytes, less headers and TLS
    ///   framing ⇒ 14 336. That bound is *conservative twice over*: the
    ///   sheet measures 10 131 bytes here (10 398 through Caddy), and it
    ///   does not even get a fresh IW10 — it is fetched on the connection
    ///   that just carried the document, one RTT in, with `cwnd` already
    ///   grown by slow start.
    /// * **Lower bound — the ordering of the two guards.**
    ///   `DECLARATIONS_CEILING` only trips first while this one stays above
    ///   `3 072 / (declarations / sheet)` = 3 072 / (2 995 / 10 131) =
    ///   **10 391.5 bytes**. Below that the pair inverts. This is the bound
    ///   that actually forces the move: 10 240 now sits *under* the floor.
    ///
    /// 11 264 sits inside that bracket with **1 133 bytes** of sheet growth
    /// and **872 bytes** of inversion margin. 14 336 would also have been
    /// defensible on the upper bound alone — it is the most permissive
    /// number that is, which is why it is not the one chosen. A ceiling
    /// 4 353 bytes above today's sheet would not fire for several issues.
    ///
    /// # Raised from 11 264 to 13 312 by #72, and why
    ///
    /// Everything above this heading is #89's reasoning, kept as the record
    /// of how 11 264 was picked. It is superseded, on a user arbitration,
    /// for a reason #89 could not see from where it stood.
    ///
    /// **The gap between 11 264 and the physical bound was discipline, not
    /// performance.** #89's own note above concedes it in passing: 14 336
    /// "would also have been defensible on the upper bound alone", and the
    /// upper bound itself is called "conservative twice over". What was
    /// actually holding the number down was the wish for a ceiling that
    /// fires *soon* — which is a policy about how the team is made to feel
    /// pressure, not a fact about what a browser can fetch. #72 hit it, and
    /// what it hit was the margin, not the round trip.
    ///
    /// **The derivation, redone from the physical side, and it no longer
    /// lands on 14 336** — and not because a term was missing from #89's.
    /// Read #89's own bound above: it goes from 14 600 "less headers and TLS
    /// framing" to 14 336, so it subtracted both already, and it was written
    /// *after* the move to /assets — it was not blind to the sheet being a
    /// response of its own. What it did not do is price them. 14 600 −
    /// 14 336 leaves **264 bytes** for the two together, an allowance the
    /// round number carries implicitly. What #72 changes is the size of that
    /// allowance, **264 → 346**, by measuring one of the two terms instead
    /// of leaving it inside a rounding:
    ///
    /// * **IW10** — 10 segments of a 1 460-byte MSS = **14 600 bytes** of
    ///   TCP payload in the first round trip.
    /// * **− response headers.** Measured, not guessed: `apps/web` answers
    ///   this route with **170 bytes** of HTTP/1.1 headers (`content-type`,
    ///   `cache-control`, `content-length`, `date`). Through Caddy the
    ///   deployed response also carries `server`, `content-encoding` and
    ///   `vary`, so budget **280**. (On HTTP/2, HPACK squeezes these to a
    ///   fraction; 280 is the pessimistic reading, which is the one a
    ///   ceiling wants.)
    /// * **− TLS record framing** — TLS 1.3 AEAD costs ~22 bytes a record
    ///   (5 header + 16 tag + 1 content type); allow 3 records ⇒ **66**.
    /// * ⇒ **14 254 bytes** for the compressed body.
    ///
    /// **14 KiB (14 336) does not fit. 13 KiB (13 312) is the largest KiB
    /// boundary that does**, and rounding down to a KiB boundary is what
    /// this document has done at every step. So the answer to "raise it to
    /// the physical bound" is 13 312, not 14 336 — and what separates
    /// 14 336 from 14 254 is exactly the 82 bytes the allowance grew by
    /// (346 − 264). The allowance itself is the thing `gzipped`'s own
    /// doc-note flags: it weighs a body and never the headers around it, so
    /// they come off the window here or nowhere.
    ///
    /// **And 13 312 is not that bound.** It sits **942 bytes** under the
    /// 14 254 derived just above. Those 942 are the price of landing on a
    /// KiB boundary — not a reserve anyone sized, and not a second margin
    /// on top of the conservatism already inside 14 254. Say so rather than
    /// letting "derived from its physical bound" stand for both numbers:
    /// what is not available is anything *above* 14 254; between 13 312 and
    /// 14 254 there is only an argument to make about round numbers.
    ///
    /// **What this abandons, stated rather than glossed.** DESIGN.md
    /// credits the budget with the "permanent pressure toward sobriety"
    /// that made #66 and #68 happen. That is an assertion of the document,
    /// and it has never been tested against the obvious alternative — that
    /// an audit naming 173 duplicated inline styles would have produced
    /// those two issues with or without a byte ceiling. It is not nothing,
    /// and it is not established. What is certain is that the pressure it
    /// bought was, by #72, being spent on paragraphs rather than on rules
    /// (see `DECLARATIONS_CEILING`), which is the opposite of the intent.
    ///
    /// **What it keeps.** The guard, its remedy, and its meaning: the sheet
    /// is render-blocking on a cold cache and must still arrive in one
    /// round trip. Exceeding *this* number is a real failure with no
    /// architectural escape left — the remedy would be splitting the sheet
    /// (critical CSS inline, the rest deferred), which is an issue of its
    /// own and not a line edited on the way past.
    ///
    /// **And it strengthens the pair rather than weakening it**, which is
    /// the asymmetry nobody had named: the ordering constraint is a *lower*
    /// bound on this ceiling, so raising it moves the pair further from
    /// inversion. With `DECLARATIONS_CEILING` at 3 136 the floor is
    /// 3 136 × 10 926 / 3 071 = 11 157.3, so the inversion margin goes from
    /// **107 bytes to 2 154.7** — the declarations guard keeps asking the
    /// cheap question first, now by a wide margin instead of a hair.
    ///
    /// As of #72 the sheet is **10 926 bytes**, so this leaves **2 386
    /// bytes** of growth for #73 and #74.
    ///
    /// **And it does not move again without an arbitration.** Room under
    /// the bound is not a self-service. What is unavailable is anything
    /// *above* 14 254; between 13 312 and 14 254 there is only an argument
    /// to make about round numbers — but *making* that argument is not a
    /// line edited on the way past. Both of #72's raises, and #89's before
    /// them, were arbitrated by the user before the value changed. So the
    /// rule here is `DECLARATIONS_CEILING`'s — redo the arithmetic against
    /// the sheet of the day and say so in the PR body — plus one step:
    /// **ask first**.
    ///
    /// # Raised from 13 312 to 43 008 on 2026-10-20, and why
    ///
    /// Everything above is the record of how 13 312 was picked. It is
    /// superseded on a user arbitration that changes the *question*, not
    /// the arithmetic: **"one round trip" is dropped as the bound, "two
    /// round trips" replaces it.**
    ///
    /// **Why the old question was too strict.** Missing one round trip
    /// costs one RTT, on a cold cache only — once per visitor and per
    /// deploy, since the sheet is `immutable` under a content-addressed
    /// URL. The users are a household that comes back every day, on phones
    /// at most ten years old; parsing 40 KiB of CSS is a few milliseconds
    /// on any of them. What the ceiling was buying was a single RTT on the
    /// first paint after a deploy, and it was buying it with a budget that
    /// had 1 349 bytes left. The user judged that trade not worth it.
    ///
    /// **The derivation, same method as #72's, one window further.** Slow
    /// start doubles `cwnd` after the first flight is acknowledged:
    ///
    /// * **First flight** — **14 254 bytes** of body, derived above (IW10
    ///   less 280 of headers and 66 of TLS framing).
    /// * **Second flight** — 20 segments × 1 460 = **29 200 bytes**, less
    ///   TLS framing for the two records it spans (2 × 22 = **44**) ⇒
    ///   **29 156**. No headers: they went out in the first flight.
    /// * ⇒ **43 410 bytes** of compressed body within two round trips.
    ///
    /// **42 KiB (43 008) is the largest KiB boundary that fits**, 402 bytes
    /// under the bound — the price of rounding, as before, not a reserve.
    /// The bound is still conservative: the sheet is fetched on the
    /// connection that just carried the document, with `cwnd` already
    /// grown, so in practice it often still lands in one.
    ///
    /// **What it gives up.** The sheet guard no longer fires in the course
    /// of ordinary work: at today's ~100 bytes a paragraph it leaves room
    /// for a few hundred. It is an alarm for accidents now — a vendored
    /// framework, a base64 font — not a pressure on style. **What it
    /// keeps**: the remedy past the bound (split the sheet) and the rule
    /// that the value does not move without asking.
    ///
    /// **The lower bound above is gone with it.** `DECLARATIONS_CEILING` was
    /// removed the same day: it weighed bytes and was read as "no rule
    /// repeats another", so it only spoke once the total spilled over. The
    /// redundancy it stood for is now held by three tests that name the
    /// line at fault (`no_selector_is_declared_twice_in_the_same_context`,
    /// `no_block_sets_the_same_property_twice`,
    /// `every_class_the_stylesheet_styles_is_worn_by_something`). Every
    /// mention of the ordering of "the two guards" in this comment is the
    /// record of a pair that no longer exists.
    const SHEET_CEILING: usize = 42 * 1024;

    /// A byte count with its thousands separated, as DESIGN.md writes
    /// numbers — `10 926`, not `10926`.
    ///
    /// A narrow no-break space (U+202F) rather than a plain one: the report
    /// is read in a terminal and a plain space lets a line break fall in the
    /// middle of a figure, which is how "10 926" becomes two numbers.
    fn thousands(n: usize) -> String {
        let digits = n.to_string();
        let mut out = String::with_capacity(digits.len() + digits.len() / 3);
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push('\u{202f}');
            }
            out.push(c);
        }
        out
    }

    /// A permille-precision percentage, French-style — `17,9`.
    fn percent(part: f64, whole: f64) -> String {
        format!("{:.1}", 100.0 * part / whole).replace('.', ",")
    }

    #[test]
    fn thousands_groups_from_the_right() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(65), "65");
        assert_eq!(thousands(1_024), "1\u{202f}024");
        assert_eq!(thousands(10_926), "10\u{202f}926");
        assert_eq!(thousands(1_000_000), "1\u{202f}000\u{202f}000");
    }

    #[test]
    fn percent_uses_the_french_decimal_comma() {
        assert_eq!(percent(2_386.0, 13_312.0), "17,9");
    }

    /// What is left under a ceiling — or, past it, by how much.
    ///
    /// One function for both sides because the first version had them apart:
    /// the byte count was a `saturating_sub` and the percentage on the same
    /// line was not, so the report panicked with a subtract overflow exactly
    /// when a guard went red. A report that is the single source of the
    /// budget cannot be the one thing that stops working the day the budget
    /// is blown.
    fn headroom(value: usize, ceiling: usize) -> String {
        if value <= ceiling {
            let left = ceiling - value;
            format!(
                "{} o  ({} % du plafond)",
                thousands(left),
                percent(left as f64, ceiling as f64)
            )
        } else {
            format!("DÉPASSÉ de {} o", thousands(value - ceiling))
        }
    }

    /// A ceiling written the way its constant is written — `13 × 1024`,
    /// `3 × 1024 + 64` — derived rather than copied beside it. A literal
    /// there would go on saying `13 × 1024` after the constant moved, which
    /// is the exact defect this whole report exists to remove.
    fn kib_expression(n: usize) -> String {
        match (n / 1024, n % 1024) {
            (kib, 0) => format!("{kib} × 1024"),
            (kib, rest) => format!("{kib} × 1024 + {rest}"),
        }
    }

    #[test]
    fn headroom_reports_both_sides_of_a_ceiling() {
        assert_eq!(
            headroom(10_926, 13_312),
            "2\u{202f}386 o  (17,9 % du plafond)"
        );
        assert_eq!(headroom(13_312, 13_312), "0 o  (0,0 % du plafond)");
    }

    /// The case that used to panic: over budget.
    #[test]
    fn headroom_does_not_panic_past_the_ceiling() {
        assert_eq!(headroom(13_400, 13_312), "DÉPASSÉ de 88 o");
        assert_eq!(headroom(30_000, 3_136), "DÉPASSÉ de 26\u{202f}864 o");
    }

    #[test]
    fn a_ceiling_prints_the_arithmetic_of_its_own_constant() {
        assert_eq!(kib_expression(13 * 1024), "13 × 1024");
        assert_eq!(kib_expression(3 * 1024 + 64), "3 × 1024 + 64");
    }

    /// **The one command that prints the budget** (#95).
    ///
    /// ```text
    /// cargo test -p manage_our_home_web budget_report -- --nocapture
    /// ```
    ///
    /// DESIGN.md used to restate these figures in prose, and they went stale
    /// at every PR: the verification of #72 spent five rounds on them and
    /// found the defect in the prose every single time, never in the code.
    /// So the document stopped carrying them and points here instead.
    ///
    /// **Why a test and not an `xtask` or a small binary.** The report has to
    /// be measured by *the same encoder as the guards*, not by one that
    /// merely claims to be the same — three verification findings came out of
    /// confusing flate2 level 6 with the system zlib and with Node's. A test
    /// in this module calls the very `gzipped` the sheet assertion calls and
    /// reads the very constant it compares against, so the two cannot drift.
    /// The alternatives cannot: `flate2` is deliberately a dev-dependency
    /// (see apps/web/Cargo.toml — nothing in the shipped binary compresses
    /// anything), and this crate has no `lib` target, so an `xtask` or a
    /// second `[[bin]]` would have to re-declare both the encoder and its
    /// level, which is exactly the ambiguity this report exists to close.
    ///
    /// It asserts nothing on purpose — the assertion is the test below.
    /// This one only reads what it reads out loud.
    #[test]
    fn budget_report() {
        let sheet_raw = crate::assets::STYLESHEET.len();
        let sheet = gzipped(crate::assets::STYLESHEET.as_bytes());
        let declarations_source = css();
        let declarations_raw = declarations_source.len();
        let declarations = gzipped(declarations_source.as_bytes());

        let inline_styles: usize = rust_sources()
            .iter()
            .map(|(_, body)| inline_styles(body).len())
            .sum();

        // One `String` per line rather than one long literal: a `\` line
        // continuation in a Rust string eats the following line's indentation,
        // which is exactly the indentation this report is made of.
        let rule = "─".repeat(66);
        let lines: Vec<String> = vec![
            String::new(),
            format!("┌{rule}"),
            "│ DESIGN.md · état du budget de la feuille".to_string(),
            format!("└{rule}"),
            String::new(),
            "Encodeur : flate2 niveau 6 (`Compression::default()`), celui de".to_string(),
            "`gzipped` dans apps/web/src/app.rs — le seul qui décide si les deux".to_string(),
            "garde-fous passent. Le zlib système et celui de Node".to_string(),
            "(`npm run measure`) rendent quelques octets de moins sur la même".to_string(),
            "feuille : un chiffre de budget sans le nom de son encodeur ne veut".to_string(),
            "rien dire.".to_string(),
            String::new(),
            "Feuille — apps/web/src/style.css, telle que le binaire la sert".to_string(),
            format!(
                "  brut ...................................... {} o",
                thousands(sheet_raw)
            ),
            format!(
                "  compressée ................................ {} o",
                thousands(sheet)
            ),
            format!(
                "  SHEET_CEILING ............................. {} o  ({})",
                thousands(SHEET_CEILING),
                kib_expression(SHEET_CEILING)
            ),
            format!(
                "  reste ..................................... {}",
                headroom(sheet, SHEET_CEILING)
            ),
            String::new(),
            "Déclarations — la même feuille, commentaires retirés (sans plafond".to_string(),
            "depuis le 2026-10-20 : la redondance est tenue par trois tests)".to_string(),
            format!(
                "  brut ...................................... {} o",
                thousands(declarations_raw)
            ),
            format!(
                "  compressées ............................... {} o",
                thousands(declarations)
            ),
            String::new(),
            "Part des commentaires — ce que la prose pèse dans la feuille".to_string(),
            format!(
                "  du brut ................................... {} %",
                percent((sheet_raw - declarations_raw) as f64, sheet_raw as f64)
            ),
            format!(
                "  du compressé .............................. {} %",
                percent((sheet - declarations) as f64, sheet as f64)
            ),
            String::new(),
            "Styles inline résiduels dans les routes".to_string(),
            format!("  comptés ................................... {inline_styles}"),
            format!("  plafond ................................... {INLINE_STYLE_CEILING}"),
            String::new(),
            "Ce que ce rapport ne sait pas".to_string(),
            "  Le budget de réponse (14 KiB, seuil 1 de DESIGN.md) dépend du".to_string(),
            "  volume de données d'un foyer : aucun test unitaire ne peut le".to_string(),
            "  connaître, et son encodeur est celui de Caddy, pas celui-ci. Il".to_string(),
            "  se mesure sur une stack semée — `npm run seed` puis".to_string(),
            "  `npm run measure` dans e2e/ — et une stack vide sous-estime le".to_string(),
            "  document d'un facteur deux à trois.".to_string(),
            String::new(),
            format!("└{rule}"),
            String::new(),
        ];
        println!("{}", lines.join("\n"));
    }

    #[test]
    fn the_compressed_stylesheet_arrives_within_two_round_trips() {
        let sheet = gzipped(crate::assets::STYLESHEET.as_bytes());
        assert!(
            sheet <= SHEET_CEILING,
            "the stylesheet compresses to {sheet} bytes; the budget is \
             {SHEET_CEILING} (DESIGN.md → Livraison du CSS). The sheet is \
             render-blocking on a cold cache, so past this it needs a third \
             round trip before anything paints. There is no /assets to move \
             it to any more — that move already happened (#89) — so the \
             remedy would be splitting the sheet, which is an issue of its \
             own. Do not answer this by deleting comments: the sheet is \
             cached now, the prose is paid once per deploy, not per page view."
        );
    }
}
