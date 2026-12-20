import { expect, Page, test } from "@playwright/test";
import { parisDay } from "../lib/dates";
import { fetchVerificationToken } from "../lib/db";
import { skipMealStart } from "../lib/meal-start";
import { fillIngredients } from "../lib/recipe-form";

// Front epic #4 — Stocks (issue #19) + follow-up #39: every user journey the
// epic introduces, happy paths plus the documented error states from
// apps/api/src/stocks/'s error tables. Note the two-tier permission bar: a
// quantity-only adjustment is open to any family member (shared inventory), so
// every member sees the adjust form; the full-record edit and delete stay
// behind can_modify (the creator, or a role meeting the family's `stocks_edit`
// threshold, #866 — admin/owner by default), so under that default a standard
// member gets no edit/delete controls on another member's item.

function uniqueEmail(prefix: string): string {
  return `${prefix}-${Date.now()}-${Math.floor(Math.random() * 1e6)}@example.test`;
}

const PASSWORD = "e2e-stocks-password-1";

/** Register + verify + login a fresh user on the given page. */
async function registerAndLogin(page: Page, prefix: string, displayName: string): Promise<string> {
  const email = uniqueEmail(prefix);
  await page.goto("/register");
  await page.getByLabel("Email").fill(email);
  await page.getByLabel("Nom affiché").fill(displayName);
  await page.getByRole("textbox", { name: "Mot de passe" }).fill(PASSWORD);
  await page.getByRole("textbox", { name: "Confirmation" }).fill(PASSWORD);
  await page.getByRole("checkbox", { name: "Je déclare avoir 15 ans ou plus." }).check();
  await page.getByRole("checkbox", { name: "J'accepte les conditions générales d'utilisation." }).check();
  await page.getByRole("button", { name: "Créer mon compte" }).click();
  await expect(page).toHaveURL(/\/register\/check-email$/);
  const token = await fetchVerificationToken(email);
  await page.goto(`/verify-email?token=${token}`);
  await page.goto("/login");
  await page.getByLabel("Email").fill(email);
  await page.getByRole("textbox", { name: "Mot de passe" }).fill(PASSWORD);
  await page.getByRole("button", { name: "Se connecter" }).click();
  await expect(page).toHaveURL("/");
  return email;
}

async function createGroup(page: Page, name: string): Promise<void> {
  await page.goto("/groups/new");
  await page.getByLabel("Nom du groupe").fill(name);
  await page.getByRole("button", { name: "Créer le groupe" }).click();
  await expect(page).toHaveURL(/\/groups\?notice=group_created$/);
}

/** Creates an invitation link for `groupName` (caller must be owner/admin). */
async function createInvitationLink(page: Page, groupName: string): Promise<string> {
  await page.goto("/groups");
  await page.locator("li", { hasText: groupName }).getByRole("link", { name: "Membres" }).click();
  await page.getByRole("button", { name: "Créer une invitation" }).click();
  const href = await page.locator(".notice.success a").getAttribute("href");
  if (!href) throw new Error("no invitation link");
  return href;
}

interface ItemOpts {
  name: string;
  quantity: string;
  unit: string;
  threshold?: string;
  category?: string;
  /** `YYYY-MM-DD`, as an `<input type="date">` takes it. */
  expiresOn?: string;
  /** Saved without the type its name proposes (#1138). */
  untyped?: boolean;
}

/** `YYYY-MM-DD` → the `DD/MM/YYYY` the pages print. */
function frDate(iso: string): string {
  const [y, m, d] = iso.split("-");
  return `${d}/${m}/${y}`;
}

/** Fill and submit /stocks/new; asserts the redirect + notice. */
async function createItem(page: Page, opts: ItemOpts): Promise<void> {
  await page.goto("/stocks/new");
  const name = page.getByLabel("Nom");
  await name.fill(opts.name);
  // #1138: with the script, the name typed proposes a type. Waited for, so
  // that what is saved does not depend on timing; emptied when asked.
  const type = page.locator('[data-type-picker] input[role="combobox"]');
  if (await type.count()) {
    await name.blur();
    await expect(type).not.toHaveValue("");
    if (opts.untyped) await page.getByRole("button", { name: "Effacer le type d'article" }).click();
  }
  await page.getByLabel("Quantité").fill(opts.quantity);
  await page.getByLabel("Unité", { exact: true }).fill(opts.unit);
  if (opts.category) await page.getByLabel("Lieu", { exact: true }).fill(opts.category);
  if (opts.threshold !== undefined) await page.getByLabel("Seuil de réappro").fill(opts.threshold);
  if (opts.expiresOn !== undefined) await page.getByLabel(/^Date de péremption/).fill(opts.expiresOn);
  await page.getByRole("button", { name: "Ajouter l'article" }).click();
  await expect(page).toHaveURL(/\/stocks\?notice=item_created$/);
  await expect(page.getByText("Article créé.")).toBeVisible();
}

/** Opens an item's detail by clicking its name in the list. */
async function openItemDetail(page: Page, name: string): Promise<void> {
  await page.goto("/stocks");
  await page.getByRole("link", { name, exact: true }).click();
  await expect(page.getByRole("heading", { name })).toBeVisible();
}

test.describe("Stocks — list & create", () => {
  // #527: the stepper of a card, the quantity with its unit, the place
  // filters and the search, without JavaScript in the way of any of them.
  test("add a product, one up and one down from the list, then find it with its unit", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-ststep", "Stepper User");
    await createGroup(page, "Famille Placard");
    await createItem(page, { name: "Pâtes complètes", quantity: "2", unit: "paquet", category: "Placard" });
    await createItem(page, { name: "Crème", quantity: "1", unit: "pot", category: "Frigo" });
    await createItem(page, { name: "Beurre", quantity: "2", unit: "plaquette", category: "Frigo" });

    const qty = (name: string) => page.locator("li", { hasText: name }).locator(".stepper > span");
    await page.goto("/stocks");
    await expect(qty("Pâtes complètes")).toHaveText("2 paquets");
    await expect(qty("Crème")).toHaveText("1 pot");

    await page.getByRole("button", { name: "Ajouter 1 à Pâtes complètes" }).click();
    await expect(page).toHaveURL(/\/stocks\?notice=quantity_adjusted$/);
    await expect(page.getByText("Quantité mise à jour.")).toBeVisible();
    await expect(qty("Pâtes complètes")).toHaveText("3 paquets");
    await page.getByRole("button", { name: "Retirer 1 à Pâtes complètes" }).click();
    await page.getByRole("button", { name: "Retirer 1 à Pâtes complètes" }).click();
    await expect(qty("Pâtes complètes")).toHaveText("1 paquet");

    // A place filter, kept by the stepper's way back.
    const filters = page.getByRole("navigation", { name: "Filtres" });
    await filters.getByRole("link", { name: "Frigo", exact: true }).click();
    await expect(page).toHaveURL(/\/stocks\?lieu=Frigo$/);
    await expect(page.locator("li", { hasText: "Pâtes complètes" })).toHaveCount(0);
    // #800: the last pot of an article without a threshold empties it — it
    // leaves the stock, and the list says so, on the same filter.
    await page.getByRole("button", { name: "Retirer 1 à Crème" }).click();
    await expect(page).toHaveURL(/\/stocks\?lieu=Frigo&notice=item_depleted$/);
    await expect(page.getByText("Article épuisé, retiré du stock.")).toBeVisible();
    await expect(page.locator("li", { hasText: "Crème" })).toHaveCount(0);

    // The search, which keeps the place it was typed in.
    await filters.getByRole("link", { name: "Tout", exact: true }).click();
    await expect(qty("Beurre")).toHaveText("2 plaquettes");
    await page.getByRole("searchbox", { name: "Chercher un produit" }).fill("pâtes");
    await page.getByRole("searchbox", { name: "Chercher un produit" }).press("Enter");
    await expect(page).toHaveURL(/\/stocks\?q=p%C3%A2tes$/);
    await expect(qty("Pâtes complètes")).toHaveText("1 paquet");
    await expect(page.locator("li", { hasText: "Beurre" })).toHaveCount(0);
  });

  test("create an item; low-stock badge shows when quantity is at/below threshold", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-stcreate", "Stock Creator");
    await createGroup(page, "Famille Stock");

    // Above threshold: no badge.
    await createItem(page, { name: "Farine", quantity: "2", unit: "kg", threshold: "0.5" });
    await page.goto("/stocks");
    await expect(page.getByRole("link", { name: "Farine", exact: true })).toBeVisible();
    await expect(
      page.locator("li", { hasText: "Farine" }).getByText("Stock bas"),
    ).toHaveCount(0);

    // At/below threshold: badge shows.
    await createItem(page, { name: "Sucre", quantity: "0.3", unit: "kg", threshold: "0.5" });
    await page.goto("/stocks");
    await expect(page.locator("li", { hasText: "Sucre" }).getByText("Stock bas")).toBeVisible();
  });

  test("low-stock filter shows only low items", async ({ page }) => {
    await registerAndLogin(page, "e2e-stfilter", "Filter User");
    await createGroup(page, "Famille Filtre");
    await createItem(page, { name: "Riz plein", quantity: "5", unit: "kg", threshold: "1" });
    await createItem(page, { name: "Lait bas", quantity: "0", unit: "L", threshold: "2" });

    await page.goto("/stocks?low_stock=1");
    await expect(page.getByRole("link", { name: "Lait bas", exact: true })).toBeVisible();
    await expect(page.getByRole("link", { name: "Riz plein", exact: true })).toHaveCount(0);
  });

  test("empty name is rejected before an API round-trip", async ({ page }) => {
    await registerAndLogin(page, "e2e-stvalid", "Validation User");
    await createGroup(page, "Famille Validation");
    await page.goto("/stocks/new");
    // Bypass the browser's `required` by removing the attribute, so the
    // server-side shared validation is what rejects it.
    await page.getByLabel("Nom").evaluate((el) => el.removeAttribute("required"));
    await page.getByLabel("Unité", { exact: true }).fill("kg");
    await page.getByRole("button", { name: "Ajouter l'article" }).click();
    await expect(page.getByText("Le nom est obligatoire.")).toBeVisible();
  });

  // #458: the unit field is optional; left empty, the article gets « unité ».
  test("an empty unit is saved as « unité »", async ({ page }) => {
    await registerAndLogin(page, "e2e-stunit", "Unit User");
    await createGroup(page, "Famille Oeufs");
    await createItem(page, { name: "Oeufs", quantity: "6", unit: "" });
    await openItemDetail(page, "Oeufs");
    await expect(page.getByText("Quantité : 6", { exact: true })).toBeVisible();
  });

  // #803: a ▾ beside the unit and the place opens all their values, on a
  // phone as on a PC, by touch, pointer or keyboard; the fields stay free.
  test("the ▾ of the unit and the place opens their lists, by pointer and by keyboard", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-stcombo", "Combo User");
    await createGroup(page, "Famille Placards");
    await page.goto("/stocks/new");
    const unit = page.getByLabel("Unité", { exact: true });
    const place = page.getByLabel("Lieu", { exact: true });
    const units = page.getByRole("button", { name: "Voir les unités" });
    const places = page.getByRole("button", { name: "Voir les lieux" });
    const unitList = page.getByRole("listbox", { name: "Unités" });
    const placeList = page.getByRole("listbox", { name: "Lieux" });
    await expect(units).toHaveAttribute("aria-expanded", "false");
    await expect(unitList).toBeHidden();
    // With the button shown, the field opens onto it.
    await expect(unit).toHaveCSS("border-right-width", "0px");

    // Pointer: every unit, the default named so; a pick fills the field.
    await units.click();
    await expect(units).toHaveAttribute("aria-expanded", "true");
    await expect(unitList.getByRole("option")).toHaveCount(10);
    await expect(unitList.getByRole("option", { name: "unité défaut" })).toBeVisible();
    await unitList.getByRole("option", { name: "kg", exact: true }).click();
    await expect(unit).toHaveValue("kg");
    await expect(unitList).toBeHidden();
    await expect(units).toHaveAttribute("aria-expanded", "false");
    // Reopened, the value held is the selected option.
    await units.click();
    await expect(unitList.getByRole("option", { name: "kg", exact: true })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    // ▾ again closes it; the open list lies over the place's ▾.
    await units.click();
    await expect(unitList).toBeHidden();
    await places.click();
    await expect(placeList.getByRole("option")).toHaveText(["Frigo", "Placard", "Congélateur"]);
    // Opening the other list closes this one; a click elsewhere, both.
    await units.click();
    await expect(placeList).toBeHidden();
    await expect(unitList).toBeVisible();
    await page.getByLabel("Nom").click();
    await expect(unitList).toBeHidden();

    // Keyboard: Enter opens on the first value, ↓ moves, Enter picks.
    await places.focus();
    await page.keyboard.press("Enter");
    await expect(places).toHaveAttribute("aria-expanded", "true");
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");
    await expect(place).toHaveValue("Placard");
    await expect(placeList).toBeHidden();
    await expect(place).toBeFocused();
    // Space opens too; Escape closes and leaves the focus on ▾.
    await places.focus();
    await page.keyboard.press(" ");
    await expect(placeList).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(placeList).toBeHidden();
    await expect(places).toHaveAttribute("aria-expanded", "false");
    await expect(places).toBeFocused();
    // The field stays free text.
    await place.fill("Cave");
    await page.getByLabel("Nom").fill("Confiture");
    await page.getByRole("button", { name: "Ajouter l'article" }).click();
    await expect(page).toHaveURL(/\/stocks\?notice=item_created$/);

    // The edit form carries the same ▾.
    await openItemDetail(page, "Confiture");
    await page.getByRole("link", { name: "Modifier l'article" }).click();
    await expect(page.getByLabel("Lieu", { exact: true })).toHaveValue("Cave");
    await page.getByRole("button", { name: "Voir les lieux" }).click();
    await expect(page.getByRole("listbox", { name: "Lieux" })).toBeVisible();
  });

  test("unknown item id shows the not-found page", async ({ page }) => {
    await registerAndLogin(page, "e2e-st404", "Stock 404");
    await createGroup(page, "Famille 404");
    await page.goto("/stocks/00000000-0000-4000-8000-000000000000");
    await expect(page.getByRole("heading", { name: "Article introuvable" })).toBeVisible();
  });
});

test.describe("Stocks — sans JavaScript (#803)", () => {
  test.use({ javaScriptEnabled: false });

  test("the unit and the place keep their datalist alone", async ({ page }) => {
    await registerAndLogin(page, "e2e-stnojs", "No Script User");
    await createGroup(page, "Famille Sans Script");
    await page.goto("/stocks/new");
    await expect(page.getByLabel("Unité", { exact: true })).toHaveAttribute("list", "units");
    await expect(page.getByLabel("Lieu", { exact: true })).toHaveAttribute("list", "places");
    const buttons = page.locator("button[data-combo]");
    await expect(buttons).toHaveCount(2);
    await expect(buttons.first()).toBeHidden();
    await expect(buttons.last()).toBeHidden();
    // Each field keeps its whole border: no open right edge for a button
    // that is not there.
    for (const name of ["Unité", "Lieu"]) {
      const field = page.getByLabel(name, { exact: true });
      await expect(field).toHaveCSS("border-right-width", "1px");
      await expect(field).toHaveCSS("border-top-right-radius", "12px");
    }
  });

  // #804: the server wins — a date sent with the box checked is not saved.
  test("« Pas de date de péremption » checked drops the date typed beside it", async ({ page }) => {
    await registerAndLogin(page, "e2e-stnoexpnojs", "No Expiry No Script");
    await createGroup(page, "Famille Sans Date");
    await page.goto("/stocks/new");
    await page.getByLabel("Nom").fill("Sel");
    await page.getByLabel(/^Date de péremption/).fill(parisDay(10));
    await page.getByRole("checkbox", { name: "Pas de date de péremption" }).check();
    await page.getByRole("button", { name: "Ajouter l'article" }).click();
    await expect(page).toHaveURL(/\/stocks\?notice=item_created$/);
    await openItemDetail(page, "Sel");
    await expect(page.getByText("Aucune date de péremption.")).toBeVisible();
  });

  // #804: the same on the edit form — checked, the article's date is cleared
  // although the field still sends it.
  test("« Pas de date de péremption » checked on the edit form clears the date", async ({ page }) => {
    await registerAndLogin(page, "e2e-stnoexpeditnojs", "No Expiry Edit No Script");
    await createGroup(page, "Famille Sans Date Édition");
    await createItem(page, { name: "Farine", quantity: "1", unit: "kg", expiresOn: parisDay(10) });
    await openItemDetail(page, "Farine");
    await page.getByRole("link", { name: "Modifier l'article" }).click();
    await expect(page.getByLabel(/^Date de péremption/)).toHaveValue(parisDay(10));
    const box = page.getByRole("checkbox", { name: "Pas de date de péremption" });
    await expect(box).not.toBeChecked();
    await box.check();
    await page.getByRole("button", { name: "Enregistrer" }).click();
    await expect(page.getByText("Article mis à jour.")).toBeVisible();
    await expect(page.getByText("Aucune date de péremption.")).toBeVisible();
  });
});

// #401: one expiry date per article (the nearest). Dates are built in
// Europe/Paris (`lib/dates.ts`), the day the app judges "today" against.
test.describe("Stocks — expiry date", () => {
  test("the list shows each date with a worded status and can put the soonest first", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-stexpiry", "Expiry User");
    await createGroup(page, "Famille Fraîcheur");
    const yesterday = parisDay(-1);
    const inTwoDays = parisDay(2);
    const inAMonth = parisDay(30);
    await createItem(page, { name: "Yaourt", quantity: "4", unit: "pot", expiresOn: yesterday });
    await createItem(page, { name: "Lait", quantity: "1", unit: "L", expiresOn: inTwoDays });
    await createItem(page, { name: "Riz", quantity: "2", unit: "kg", expiresOn: inAMonth });
    await createItem(page, { name: "Sel", quantity: "1", unit: "kg" });

    // The pastilles of #527: red from the day before, amber for the rest
    // of the week (named by its weekday), a later date written out.
    await page.goto("/stocks");
    const row = (name: string) => page.locator("li", { hasText: name });
    await expect(row("Yaourt").locator(".badge.late")).toHaveText("périmé");
    await expect(row("Lait").locator(".badge.soon")).toContainText("périme ");
    await expect(row("Riz").locator(".badge")).toHaveText(`jusqu'au ${frDate(inAMonth)}`);
    await expect(row("Riz").locator(".badge.late, .badge.soon")).toHaveCount(0);
    await expect(row("Sel").locator(".badge")).toHaveCount(0);

    const names = page.locator("ul.stock li strong");
    await expect(names).toHaveText(["Lait", "Riz", "Sel", "Yaourt"]);
    await page.getByRole("link", { name: "À consommer en premier" }).click();
    await expect(page).toHaveURL(/\/stocks\?sort=expires_on$/);
    await expect(names).toHaveText(["Yaourt", "Lait", "Riz", "Sel"]);
    await page.getByRole("link", { name: "Trier par nom" }).click();
    await expect(names).toHaveText(["Lait", "Riz", "Sel", "Yaourt"]);
  });

  test("a full edit changes the date, then clears it", async ({ page }) => {
    await registerAndLogin(page, "e2e-stexpedit", "Expiry Editor");
    await createGroup(page, "Famille Dates");
    await createItem(page, { name: "Crème", quantity: "1", unit: "pot", expiresOn: parisDay(20) });

    await openItemDetail(page, "Crème");
    await expect(page.getByText(`Péremption : ${frDate(parisDay(20))}`)).toBeVisible();
    await expect(page.getByText("À consommer bientôt")).toHaveCount(0);

    await page.getByRole("link", { name: "Modifier l'article" }).click();
    await expect(page.getByLabel(/^Date de péremption/)).toHaveValue(parisDay(20));
    await page.getByLabel(/^Date de péremption/).fill(parisDay(0));
    await page.getByRole("button", { name: "Enregistrer" }).click();
    await expect(page.getByText("Article mis à jour.")).toBeVisible();
    await expect(page.getByText(`Péremption : ${frDate(parisDay(0))}`)).toBeVisible();
    await expect(page.getByText("À consommer bientôt")).toBeVisible();

    await page.getByRole("link", { name: "Modifier l'article" }).click();
    await page.getByLabel(/^Date de péremption/).fill("");
    await page.getByRole("button", { name: "Enregistrer" }).click();
    await expect(page.getByText("Article mis à jour.")).toBeVisible();
    await expect(page.getByText("Aucune date de péremption.")).toBeVisible();
  });

  // #804: the box empties and disables the field and its shortcuts, gives
  // the date back when unchecked, and comes checked on an article without.
  test("« Pas de date de péremption » empties the field and comes back checked", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-stnoexp", "No Expiry User");
    await createGroup(page, "Famille Sans Péremption");
    await page.goto("/stocks/new");
    await page.getByLabel("Nom").fill("Sel fin");
    const date = page.getByLabel(/^Date de péremption/);
    const box = page.getByRole("checkbox", { name: "Pas de date de péremption" });
    const shortcut = page.getByRole("button", { name: "+3 j" });
    await expect(box).not.toBeChecked();
    await date.fill(parisDay(10));

    await box.check();
    await expect(date).toHaveValue("");
    await expect(date).toBeDisabled();
    await expect(shortcut).toBeDisabled();
    await box.uncheck();
    await expect(date).toHaveValue(parisDay(10));
    await expect(date).toBeEnabled();
    await expect(shortcut).toBeEnabled();

    await box.check();
    await page.getByRole("button", { name: "Ajouter l'article" }).click();
    await expect(page).toHaveURL(/\/stocks\?notice=item_created$/);
    await openItemDetail(page, "Sel fin");
    await expect(page.getByText("Aucune date de péremption.")).toBeVisible();

    await page.getByRole("link", { name: "Modifier l'article" }).click();
    await expect(box).toBeChecked();
    await expect(date).toBeDisabled();
    await box.uncheck();
    await date.fill(parisDay(20));
    await page.getByRole("button", { name: "Enregistrer" }).click();
    await expect(page.getByText("Article mis à jour.")).toBeVisible();
    await expect(page.getByText(`Péremption : ${frDate(parisDay(20))}`)).toBeVisible();
  });

  // #564: the Stocks entry counts what is past or close to its date, on
  // the PC's sidebar and on the phone's Cuisine tab — the same link.
  test("an article due tomorrow puts « 1 » on the Stocks tab", async ({ page }) => {
    await registerAndLogin(page, "e2e-stbadge", "Badge Stocks");
    await createGroup(page, "Famille Pastille Stocks");
    const tab = page.locator('.tabs a[href="/stocks"].pc');

    await page.goto("/agenda");
    await expect(tab).toHaveAccessibleName("Stocks");
    await expect(page.locator(".tabs .badge")).toHaveCount(0);

    await createItem(page, { name: "Crème", quantity: "1", unit: "pot", expiresOn: parisDay(1) });
    await createItem(page, { name: "Riz", quantity: "1", unit: "kg", expiresOn: parisDay(30) });
    await page.goto("/agenda");
    await expect(tab.locator(".badge")).toHaveText("1");
    await expect(tab).toHaveAccessibleName("Stocks (1 bientôt périmé)");

    await page.setViewportSize({ width: 390, height: 844 });
    const cuisine = page.locator('.tabs a[href="/stocks"].phone');
    await expect(cuisine.locator(".badge")).toHaveText("1");
    await expect(cuisine).toHaveAccessibleName("Cuisine (1 bientôt périmé)");
    await expect(cuisine.locator(".badge")).toBeInViewport({ ratio: 1 });
  });
});

test.describe("Stocks — edit, adjust & delete", () => {
  test("full edit updates the item's fields", async ({ page }) => {
    await registerAndLogin(page, "e2e-stedit", "Edit User");
    await createGroup(page, "Famille Édition");
    await createItem(page, { name: "Café", quantity: "1", unit: "paquet" });

    await openItemDetail(page, "Café");
    await page.getByRole("link", { name: "Modifier l'article" }).click();
    await page.getByLabel("Nom").fill("Café moulu");
    await page.getByLabel("Seuil de réappro").fill("2");
    await page.getByRole("button", { name: "Enregistrer" }).click();
    await expect(page.getByText("Article mis à jour.")).toBeVisible();
    await expect(page.getByRole("heading", { name: "Café moulu" })).toBeVisible();
    // Quantity 1 <= new threshold 2 → now flagged low.
    await expect(page.getByText("Stock bas")).toBeVisible();
  });

  test("delete removes the item from the list", async ({ page }) => {
    await registerAndLogin(page, "e2e-stdel", "Delete User");
    await createGroup(page, "Famille Suppression");
    await createItem(page, { name: "À jeter", quantity: "1", unit: "unité" });

    await openItemDetail(page, "À jeter");
    await page.getByRole("button", { name: "Supprimer" }).click();
    await expect(page).toHaveURL(/\/stocks\?notice=item_deleted$/);
    await expect(page.getByText("Article supprimé.")).toBeVisible();
    await page.goto("/stocks");
    await expect(page.getByRole("link", { name: "À jeter", exact: true })).toHaveCount(0);
  });
});

test.describe("Stocks — permission bar", () => {
  test("a standard member can adjust the quantity of an item they created", async ({
    page,
    browser,
  }) => {
    // Owner sets up the family and invites a second user.
    await registerAndLogin(page, "e2e-stpermowner", "Perm Owner");
    await createGroup(page, "Famille Droits Stock");
    const href = await createInvitationLink(page, "Famille Droits Stock");

    const context = await browser.newContext();
    const member = await context.newPage();
    await registerAndLogin(member, "e2e-stmember", "Perm Member");
    await member.goto(href);
    await member.getByRole("button", { name: "Rejoindre le groupe" }).click();

    // The member (standard role) creates their own item, then adjusts it —
    // creator ⇒ can_modify, so this is allowed.
    await createItem(member, { name: "Thé", quantity: "3", unit: "boîte" });
    await openItemDetail(member, "Thé");
    await member.getByLabel("Ajuster la quantité").fill("1");
    await member.getByRole("button", { name: "Mettre à jour la quantité" }).click();
    await expect(member.getByText("Quantité mise à jour.")).toBeVisible();
    await expect(member.getByText("1 boîte")).toBeVisible();
    await context.close();
  });

  test("a standard member can adjust another member's item but cannot edit or delete it", async ({
    page,
    browser,
  }) => {
    await registerAndLogin(page, "e2e-stpermowner2", "Perm Owner 2");
    await createGroup(page, "Famille Droits Stock 2");
    const href = await createInvitationLink(page, "Famille Droits Stock 2");

    // Owner creates the item.
    await createItem(page, { name: "Beurre du proprio", quantity: "2", unit: "plaquette" });

    const context = await browser.newContext();
    const member = await context.newPage();
    await registerAndLogin(member, "e2e-stmember2", "Perm Member 2");
    await member.goto(href);
    await member.getByRole("button", { name: "Rejoindre le groupe" }).click();

    // The member sees the adjust form (shared inventory) but no edit/delete.
    await openItemDetail(member, "Beurre du proprio");
    await expect(
      member.getByText("Seuls le créateur, les administrateurs et le propriétaire peuvent modifier ou supprimer"),
    ).toBeVisible();
    await expect(member.getByRole("link", { name: "Modifier l'article" })).toHaveCount(0);
    await expect(member.getByRole("button", { name: "Supprimer" })).toHaveCount(0);

    // ...and can actually adjust the quantity of the owner's item → 200.
    await member.getByLabel("Ajuster la quantité").fill("5");
    await member.getByRole("button", { name: "Mettre à jour la quantité" }).click();
    await expect(member.getByText("Quantité mise à jour.")).toBeVisible();
    await expect(member.getByText("5 plaquettes")).toBeVisible();
    await context.close();
  });

  // #800: adjusting another member's article to 0 empties it when it has no
  // threshold — the member lands on the list, never on a gone page — and
  // leaves it « à racheter » when it has one.
  test("a standard member who adjusts an article to 0 removes it unless it has a threshold", async ({
    page,
    browser,
  }) => {
    await registerAndLogin(page, "e2e-stzeroowner", "Zero Owner");
    await createGroup(page, "Famille Épuisé");
    const href = await createInvitationLink(page, "Famille Épuisé");
    await createItem(page, { name: "Moutarde", quantity: "1", unit: "pot" });
    await createItem(page, { name: "Café", quantity: "2", unit: "paquet", threshold: "1" });

    const context = await browser.newContext();
    const member = await context.newPage();
    await registerAndLogin(member, "e2e-stzeromember", "Zero Member");
    await member.goto(href);
    await member.getByRole("button", { name: "Rejoindre le groupe" }).click();

    await openItemDetail(member, "Moutarde");
    await member.getByLabel("Ajuster la quantité").fill("0");
    await member.getByRole("button", { name: "Mettre à jour la quantité" }).click();
    await expect(member).toHaveURL(/\/stocks\?notice=item_depleted$/);
    await expect(member.getByText("Article épuisé, retiré du stock.")).toBeVisible();
    await expect(member.getByRole("link", { name: "Moutarde", exact: true })).toHaveCount(0);

    await openItemDetail(member, "Café");
    await member.getByLabel("Ajuster la quantité").fill("0");
    await member.getByRole("button", { name: "Mettre à jour la quantité" }).click();
    await expect(member).toHaveURL(/\/stocks\/[0-9a-f-]+\?notice=quantity_adjusted$/);
    await expect(member.getByText("Quantité mise à jour.")).toBeVisible();
    await member.goto("/stocks");
    await expect(member.locator("li", { hasText: "Café" }).getByText("Stock bas")).toBeVisible();
    await expect(member.getByRole("button", { name: "Retirer 1 à Café" })).toBeDisabled();
    await context.close();
  });
});

// #904: an article no category recognizes counts for no recipe; its page
// asks which ingredient it is, and once linked, the recipe that needs that
// ingredient becomes possible.
test.describe("Stocks — rattacher un article à un ingrédient (#904)", () => {
  const ARTICLE = "Mon p'tit plaisir";
  const CREAMS = "Crèmes épaisses";

  // The recipe list would open the first questions about meals (#820).
  test.beforeEach(async ({ context }) => {
    await skipMealStart(context);
  });

  /** A recipe « Tarte » needing « Crème fraîche », and the article in stock. */
  async function tartAndArticle(page: Page): Promise<void> {
    await page.goto("/recipes/new");
    await page.getByLabel("Nom").fill("Tarte");
    await fillIngredients(page, "Crème fraîche");
    await page.getByRole("button", { name: "Créer la recette" }).click();
    await expect(page).toHaveURL(/\/recipes\/[0-9a-f-]+\?notice=recipe_created$/);
    // Without a type: the article's page offers to link it.
    await createItem(page, { name: ARTICLE, quantity: "1", unit: "pot", untyped: true });
  }

  async function possibles(page: Page, count: number): Promise<void> {
    await page.goto("/recipes?vue=possibles");
    const tabs = page.getByRole("navigation", { name: "Groupes de recettes" });
    await expect(tabs.getByRole("link", { name: `Possibles · ${count}` })).toBeVisible();
  }

  test("link an article from its suggestions, then see the recipe become possible", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-stlink", "Link User");
    await createGroup(page, "Famille Rattachement");
    await tartAndArticle(page);
    await possibles(page, 0);

    await openItemDetail(page, ARTICLE);
    const card = page.getByRole("region", { name: "Rattacher à un ingrédient" });
    await expect(card.getByText("Cet article ne compte pour aucune recette.")).toBeVisible();
    const field = card.getByRole("combobox", { name: "Ingrédient" });
    await field.fill("crèmes épaisses");
    await expect(card.getByRole("status")).toContainText("trouvé");
    await expect(field).toHaveAttribute("aria-expanded", "true");
    await card.getByRole("option", { name: CREAMS, exact: true }).click();

    await expect(page).toHaveURL(/\?notice=ingredient_linked$/);
    await expect(page.getByText(`Article rattaché à « ${CREAMS} ».`)).toBeVisible();
    await expect(page.getByText(`Ingrédient : ${CREAMS}`)).toBeVisible();
    await expect(page.getByRole("region", { name: "Rattacher à un ingrédient" })).toHaveCount(0);
    await possibles(page, 1);

    // « Changer » shows the card again; « Annuler » comes back unchanged.
    await openItemDetail(page, ARTICLE);
    await page.getByRole("link", { name: `Changer l'ingrédient de ${ARTICLE}` }).click();
    await expect(page.getByText(`Actuellement : ${CREAMS}.`)).toBeVisible();
    await page.getByRole("link", { name: "Annuler" }).click();
    await expect(page.getByText(`Ingrédient : ${CREAMS}`)).toBeVisible();

    // « Retirer »: the invitation comes back, the recipe is no longer possible.
    await page
      .getByRole("button", { name: `Retirer le rattachement de ${ARTICLE} à l'ingrédient ${CREAMS}` })
      .click();
    await expect(page).toHaveURL(/\?notice=ingredient_unlinked$/);
    await expect(
      page.getByText("Rattachement retiré. Cet article ne compte plus pour aucune recette."),
    ).toBeVisible();
    await expect(
      page.getByRole("region", { name: "Rattacher à un ingrédient" }).getByText(
        "Cet article ne compte pour aucune recette.",
      ),
    ).toBeVisible();
    await possibles(page, 0);
  });

  test("without JavaScript, the search comes back as radios, and nothing found is said", async ({
    browser,
  }) => {
    const context = await browser.newContext({ javaScriptEnabled: false });
    const page = await context.newPage();
    await registerAndLogin(page, "e2e-stlinknojs", "Link Without Script");
    await createGroup(page, "Famille Rattachement Sans Script");
    await tartAndArticle(page);
    await openItemDetail(page, ARTICLE);

    const field = page.getByRole("searchbox", { name: "Ingrédient" });
    await field.fill("xyzzy");
    await page.getByRole("button", { name: "Rattacher" }).click();
    await expect(
      page.getByRole("status").filter({ hasText: "Aucun ingrédient ne correspond à « xyzzy »." }),
    ).toBeVisible();
    await expect(field).toHaveValue("xyzzy");

    await field.fill("crèmes épaisses");
    await page.getByRole("button", { name: "Rattacher" }).click();
    const picks = page.getByRole("group", { name: /correspond/ });
    await expect(picks).toBeVisible();
    await picks.getByRole("radio", { name: CREAMS, exact: true }).check();
    await page.getByRole("button", { name: "Rattacher" }).click();
    await expect(page).toHaveURL(/\?notice=ingredient_linked$/);
    await expect(page.getByText(`Ingrédient : ${CREAMS}`)).toBeVisible();
    await possibles(page, 1);
    await context.close();
  });
});

// #1135: the article's type, a field of its own beside the name, on the
// add and edit forms: one choice among the taxonomy and « Non alimentaire »,
// written as the link of the article's name (#903) along with the article.
test.describe("Stocks — type d'article (#1135)", () => {
  const CREAMS = "Crèmes épaisses";

  test("choose « Non alimentaire » or a category, save, read it back, then empty it", async ({ page }) => {
    await registerAndLogin(page, "e2e-sttype", "Type User");
    await createGroup(page, "Famille Types");

    // « Non alimentaire », first in the list, by the keyboard.
    await page.goto("/stocks/new");
    await page.getByLabel("Nom").fill("Lessive");
    const field = page.getByRole("combobox", { name: "Type d'article" });
    const list = page.getByRole("listbox", { name: "Types d'article" });
    await expect(field).toHaveAttribute("aria-expanded", "false");
    await expect(field).not.toHaveAttribute("list", /.*/);
    // #1138: the name typed proposes « Non alimentaire », nothing being
    // recognised in it; ✕ declines it, and no other is proposed.
    await page.getByLabel("Nom").blur();
    await expect(field).toHaveValue("Non alimentaire");
    await expect(page.locator("#item-type-note")).toHaveText(/^Aucun type reconnu d'après le nom/);
    await page.getByRole("button", { name: "Effacer le type d'article" }).click();
    await expect(field).toHaveValue("");
    await field.focus();
    await page.keyboard.press("ArrowDown");
    await expect(list).toBeVisible();
    await expect(list.getByRole("option").first()).toHaveText(/^Non alimentaire/);
    await expect(field).toHaveAttribute("aria-activedescendant", "types-list-o0");
    // Échap closes the list and gives back the value of before.
    await page.keyboard.press("Escape");
    await expect(list).toBeHidden();
    await expect(field).toHaveValue("");
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");
    await expect(list).toBeHidden();
    await expect(field).toHaveValue("Non alimentaire");
    await expect(page.locator("#item-type-live")).toHaveText("Type choisi : Non alimentaire");
    await page.getByRole("button", { name: "Ajouter l'article" }).click();
    await expect(page).toHaveURL(/\/stocks\?notice=item_created$/);
    await openItemDetail(page, "Lessive");
    await expect(page.getByText("Ingrédient : Non alimentaire")).toBeVisible();

    // A category, searched as one types, by the pointer.
    await page.goto("/stocks/new");
    await page.getByLabel("Nom").fill("Mon p'tit plaisir");
    await field.fill("crèmes épai");
    await expect(page.locator("#item-type-live")).toHaveText(/résultats?$/);
    await expect(list.getByRole("option").first()).toHaveText(/^Non alimentaire/);
    await list.getByRole("option", { name: CREAMS, exact: true }).click();
    await expect(field).toHaveValue(CREAMS);
    await expect(field).toHaveClass(/picked/);
    await page.getByRole("button", { name: "Ajouter l'article" }).click();
    await expect(page).toHaveURL(/\/stocks\?notice=item_created$/);
    await openItemDetail(page, "Mon p'tit plaisir");
    await expect(page.getByText(`Ingrédient : ${CREAMS}`)).toBeVisible();

    // The edit form opens with it; ✕ empties it, and saving removes the link.
    await page.getByRole("link", { name: "Modifier l'article" }).click();
    await expect(field).toHaveValue(CREAMS);
    await page.getByRole("button", { name: "Effacer le type d'article" }).click();
    await expect(field).toHaveValue("");
    await expect(field).toBeFocused();
    await page.getByRole("button", { name: "Enregistrer" }).click();
    await expect(page).toHaveURL(/\?notice=item_updated$/);
    await expect(
      page.getByRole("region", { name: "Rattacher à un ingrédient" }).getByText(
        "Cet article ne compte pour aucune recette.",
      ),
    ).toBeVisible();

    // Typed text: Entrée takes the first type found, not « Non alimentaire »,
    // which the arrows still reach.
    await page.goto("/stocks/new");
    await field.fill("crèmes épai");
    await expect(page.locator("#item-type-live")).toHaveText(/résultats?$/);
    await expect(field).toHaveAttribute("aria-activedescendant", "types-list-o1");
    const first = (await list.getByRole("option").nth(1).innerText()).trim();
    await page.keyboard.press("Enter");
    await expect(list).toBeHidden();
    await expect(field).toHaveValue(first);
    await expect(field).toHaveClass(/picked/);
    await field.fill("crèmes épai");
    await expect(page.locator("#item-type-live")).toHaveText(/résultats?$/);
    await page.keyboard.press("ArrowUp");
    await expect(field).toHaveAttribute("aria-activedescendant", "types-list-o0");
    await page.keyboard.press("Enter");
    await expect(field).toHaveValue("Non alimentaire");

    // Nothing found is said, Entrée sends nothing, and the form stays
    // sendable without a type.
    await page.goto("/stocks/new");
    await field.fill("xyzzy");
    await expect(list.getByText("Aucun type pour « xyzzy »")).toBeVisible();
    await expect(page.locator("#item-type-live")).toHaveText("Aucun résultat pour « xyzzy »");
    await expect(field).not.toHaveAttribute("aria-activedescendant", /.*/);
    const posted = page
      .waitForRequest((r) => r.method() === "POST" && new URL(r.url()).pathname === "/stocks/new", {
        timeout: 1000,
      })
      .then(
        () => true,
        () => false,
      );
    await page.keyboard.press("Enter");
    expect(await posted).toBe(false);
    await expect(field).toHaveValue("xyzzy");
  });

  // #1138: the type proposed once the name is typed — its category, a
  // suggestion, or « Non alimentaire » —, said to be confirmed, never put
  // in place of a type chosen.
  test("the name typed proposes a type to confirm, never replacing one chosen", async ({ page }) => {
    await registerAndLogin(page, "e2e-sttypeguess", "Type Guess User");
    await createGroup(page, "Famille Suggestions");
    await page.goto("/stocks/new");
    const name = page.getByLabel("Nom");
    const field = page.getByRole("combobox", { name: "Type d'article" });
    const note = page.locator("#item-type-note");

    await name.fill("Lait demi-écrémé Lactel");
    await name.blur();
    await expect(field).toHaveValue("Laits demi-écrémés");
    await expect(note).toHaveText("Reconnu d'après le nom : vérifiez-le, vous pouvez le modifier.");
    await expect(page.locator("#item-type-live")).toHaveText(/^Type proposé : Laits demi-écrémés/);

    // The name changed, the proposal follows while the field holds it.
    await name.fill("Car olives vertes");
    await name.blur();
    await expect(field).toHaveValue("Olives vertes");
    await expect(note).toHaveText(
      "Suggéré d'après une partie du nom : à confirmer, vous pouvez le modifier.",
    );

    // A type chosen stays, whatever the name becomes.
    await field.fill("crèmes épai");
    await page
      .getByRole("listbox", { name: "Types d'article" })
      .getByRole("option", { name: "Crèmes épaisses", exact: true })
      .click();
    await name.fill("Lessive");
    await name.blur();
    await expect(page.locator("#item-type-live")).toHaveText("Type choisi : Crèmes épaisses");
    await expect(field).toHaveValue("Crèmes épaisses");

    // Saved as proposed, it is the name's link.
    await page.goto("/stocks/new");
    await name.fill("Car olives vertes");
    await name.blur();
    await expect(field).toHaveValue("Olives vertes");
    await page.getByRole("button", { name: "Ajouter l'article" }).click();
    await expect(page).toHaveURL(/\/stocks\?notice=item_created$/);
    await openItemDetail(page, "Car olives vertes");
    await expect(page.getByText("Ingrédient : Olives vertes")).toBeVisible();
  });

  test("without JavaScript, the datalist suggests and a name no type bears is refused", async ({
    browser,
  }) => {
    const context = await browser.newContext({ javaScriptEnabled: false });
    const page = await context.newPage();
    await registerAndLogin(page, "e2e-sttypenojs", "Type Without Script");
    await createGroup(page, "Famille Types Sans Script");
    await page.goto("/stocks/new");
    const field = page.getByLabel("Type d'article", { exact: true });
    await expect(field).toHaveAttribute("list", "types");
    await expect(page.locator("#types option").first()).toHaveAttribute("value", "Non alimentaire");

    // A name no type bears: nothing is written, the field says why.
    await page.getByLabel("Nom").fill("Piles AA");
    await field.fill("Pâtes aliment");
    await page.getByRole("button", { name: "Ajouter l'article" }).click();
    await expect(page.getByText("Ce type n'existe pas.")).toBeVisible();
    await expect(field).toHaveAttribute("aria-invalid", "true");
    await expect(field).toHaveValue("Pâtes aliment");

    await field.fill("non alimentaire");
    await page.getByRole("button", { name: "Ajouter l'article" }).click();
    await expect(page).toHaveURL(/\/stocks\?notice=item_created$/);
    await openItemDetail(page, "Piles AA");
    await expect(page.getByText("Ingrédient : Non alimentaire")).toBeVisible();
    await context.close();
  });
});
