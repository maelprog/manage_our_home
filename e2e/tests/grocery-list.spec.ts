import { expect, Page, test } from "@playwright/test";
import { parisDay } from "../lib/dates";
import { fetchMealTastes, fetchVerificationToken } from "../lib/db";
import { fillIngredients } from "../lib/recipe-form";
import { skipMealStart } from "../lib/meal-start";

// The first questions about meals (#820) would open from the recipe list
// for every member registered here: tests/meal-start.spec.ts walks them.
test.beforeEach(async ({ context }) => {
  await skipMealStart(context);
});

// Front epic F6 — Grocery list (issue #21): every user journey the epic
// introduces, happy paths plus the documented error states from
// apps/api/src/grocery_list/'s error tables (see
// docs/front-epic-6-grocery-list.md). One shared list per family; any member
// may add/read/check off, so every member sees the check control; the per-row
// "Modifier" link and the edit/delete screen stay behind can_modify
// (the creator, or a role meeting the family's `grocery_edit` threshold, #866 —
// admin/owner by default). Generate is idempotent — a re-run adds nothing.
// It takes the recipes « À réaliser » only (#470), scaled to their number of
// people.

function uniqueEmail(prefix: string): string {
  return `${prefix}-${Date.now()}-${Math.floor(Math.random() * 1e6)}@example.test`;
}

const PASSWORD = "e2e-grocery-password-1";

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

/** Adds a stock item; a non-empty threshold makes it low-stock at/below it. */
async function createStockItem(
  page: Page,
  name: string,
  quantity: string,
  unit: string,
  threshold?: string,
): Promise<void> {
  await page.goto("/stocks/new");
  await page.getByLabel("Nom").fill(name);
  await page.getByLabel("Quantité").fill(quantity);
  await page.getByLabel("Unité", { exact: true }).fill(unit);
  if (threshold !== undefined) await page.getByLabel("Seuil de réappro").fill(threshold);
  await page.getByRole("button", { name: "Ajouter l'article" }).click();
  await expect(page).toHaveURL(/\/stocks\?notice=item_created$/);
}

/** Creates a recipe with a single required ingredient line. */
async function createRecipe(
  page: Page,
  name: string,
  ingredients: string,
  servings?: string,
): Promise<void> {
  await page.goto("/recipes/new");
  await page.getByLabel("Nom").fill(name);
  await fillIngredients(page, ingredients);
  if (servings !== undefined) await page.getByLabel("Personnes").fill(servings);
  await page.getByRole("button", { name: "Créer la recette" }).click();
  await expect(page).toHaveURL(/\/recipes\/[0-9a-f-]+\?notice=recipe_created$/);
}

/** Plans a recipe from its row on /recipes (#470), for `servings` people. */
async function planRecipe(page: Page, name: string, servings?: string): Promise<void> {
  await page.goto("/recipes");
  const row = page.locator("li", { hasText: name }).filter({
    has: page.getByRole("button", { name: "À réaliser" }),
  });
  if (servings !== undefined) await row.getByLabel("Personnes").fill(servings);
  await row.getByRole("button", { name: "À réaliser" }).click();
  await expect(page).toHaveURL(/\/recipes\?notice=recipe_selected$/);
}

/** Adds a manual item via the inline form on /grocery-list. */
async function addItem(page: Page, name: string, quantity?: string, unit?: string): Promise<void> {
  await page.goto("/grocery-list");
  await page.getByLabel("Article").fill(name);
  if (quantity !== undefined) await page.getByLabel("Quantité").fill(quantity);
  if (unit !== undefined) await page.getByLabel("Unité").fill(unit);
  await page.getByRole("button", { name: "Ajouter" }).click();
  await expect(page).toHaveURL(/\/grocery-list\?notice=item_added$/);
}

test.describe("Grocery list — manual add", () => {
  test("adds an item inline and it appears on the shared list", async ({ page }) => {
    await registerAndLogin(page, "e2e-glnew", "Grocery Adder");
    await createGroup(page, "Famille Courses");

    await addItem(page, "Lait", "2", "L");
    await expect(page.getByText("Article ajouté.")).toBeVisible();

    const row = page.locator("li", { hasText: "Lait" });
    await expect(row.getByText("Lait")).toBeVisible();
    await expect(row.getByText("2 L")).toBeVisible();
  });

  test("server-side empty-name rejection shows the error banner", async ({ page }) => {
    await registerAndLogin(page, "e2e-glvalid", "Grocery Validation");
    await createGroup(page, "Famille Courses Validation");
    await page.goto("/grocery-list");
    // Bypass the browser's `required` so the shared server-side validation is
    // what rejects it.
    await page.getByLabel("Article").evaluate((el) => el.removeAttribute("required"));
    await page.getByRole("button", { name: "Ajouter" }).click();
    await expect(page).toHaveURL(/\/grocery-list\?error=name_required$/);
    await expect(page.getByText("Le nom est obligatoire.")).toBeVisible();
  });

  test("unknown item id shows the not-found page", async ({ page }) => {
    await registerAndLogin(page, "e2e-gl404", "Grocery 404");
    await createGroup(page, "Famille Courses 404");
    await page.goto("/grocery-list/00000000-0000-4000-8000-000000000000");
    await expect(page.getByRole("heading", { name: "Article introuvable" })).toBeVisible();
  });
});

test.describe("Grocery list — generate", () => {
  test("pulls missing recipe ingredients + low-stock items, and is idempotent on re-run", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-glgen", "Grocery Generator");
    await createGroup(page, "Famille Génération");

    // A low-stock item (qty 0, threshold 1) → 'low_stock' source.
    await createStockItem(page, "Beurre", "0", "kg", "1");
    // A planned recipe whose required ingredient isn't in stock → 'recipe'
    // source.
    await createRecipe(page, "Gâteau", "Chocolat | 200 | g");
    await planRecipe(page, "Gâteau");

    await page.goto("/grocery-list");
    await page.getByRole("button", { name: "Générer depuis 1 recette et les stocks" }).click();
    await expect(page).toHaveURL(/\/grocery-list\?notice=generated&added=2$/);
    await expect(page.getByText("2 articles ajoutés depuis les recettes et les stocks.")).toBeVisible();

    // Both sources present with their provenance badge.
    const chocolat = page.locator("li", { hasText: "Chocolat" });
    await expect(chocolat.getByText("Recette")).toBeVisible();
    const beurre = page.locator("li", { hasText: "Beurre" });
    await expect(beurre.getByText("Stock bas")).toBeVisible();

    // Re-run: nothing new qualifies (idempotent).
    await page.getByRole("button", { name: "Générer depuis 1 recette et les stocks" }).click();
    await expect(page).toHaveURL(/\/grocery-list\?notice=generated&added=0$/);
    await expect(page.getByText("Aucun nouvel article à ajouter.")).toBeVisible();
    await expect(page.locator("li", { hasText: "Chocolat" })).toHaveCount(1);
  });
});

test.describe("Grocery list — recipes to cook (#470)", () => {
  test("only the recipes « À réaliser » count, scaled to their number of people", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-glplan", "Grocery Planner");
    await createGroup(page, "Famille Menus");

    // Nothing planned yet: the button says so and leads to the recipes.
    await page.goto("/grocery-list");
    await expect(page.getByRole("button", { name: "Générer depuis les stocks" })).toBeVisible();
    await page.getByRole("link", { name: "Choisir les recettes à réaliser" }).click();
    await expect(page).toHaveURL(/\/recipes#a-realiser$/);
    await expect(page.getByText("Aucune recette à réaliser.")).toBeVisible();

    // Written for 4, planned for 6, then changed to 8 in its field (#846):
    // 200 g × 8 / 4 = 400 g.
    await createRecipe(page, "Crêpes", "Farine | 200 | g", "4");
    await createRecipe(page, "Soupe", "Poireau | 2 | pièce");
    await planRecipe(page, "Crêpes", "6");
    await expect(page.getByText("Recette à réaliser pour les prochaines courses.")).toBeVisible();
    await expect(page.getByText("1 recette prévue pour la liste de courses")).toBeVisible();
    const people = page.getByRole("spinbutton", { name: "Personnes, Crêpes" });
    await expect(people).toHaveValue("6");
    await people.fill("8");
    await people.press("Tab");
    await expect(page).toHaveURL(/\/recipes\?notice=servings_updated&servings=8$/);
    await expect(people).toHaveValue("8");

    await page.goto("/grocery-list");
    await page.getByRole("button", { name: "Générer depuis 1 recette et les stocks" }).click();
    await expect(page).toHaveURL(/\/grocery-list\?notice=generated&added=1$/);
    const farine = page.locator("li", { hasText: "Farine" });
    await expect(farine.getByText("400 g")).toBeVisible();
    await expect(farine.getByText("Recette")).toBeVisible();
    await expect(page.locator("li", { hasText: "Poireau" })).toHaveCount(0);

    // Taken out again: the next generation is back to the stocks alone.
    await page.goto("/recipes");
    await page
      .locator("li", { hasText: "Crêpes" })
      .getByRole("button", { name: "Retirer" })
      .click();
    await expect(page).toHaveURL(/\/recipes\?notice=recipe_deselected$/);
    await page.goto("/grocery-list");
    await expect(page.getByRole("button", { name: "Générer depuis les stocks" })).toBeVisible();
  });
});

test.describe("Grocery list — check off", () => {
  test("checking an item marks it done; unchecking restores it", async ({ page }) => {
    await registerAndLogin(page, "e2e-glcheck", "Grocery Checker");
    await createGroup(page, "Famille Cases");
    await addItem(page, "Pain");

    await page.locator("li", { hasText: "Pain" }).getByRole("button", { name: "Cocher" }).click();
    await expect(page).toHaveURL(/\/grocery-list\?notice=item_checked$/);
    await expect(page.getByText("Article coché.")).toBeVisible();
    // Now checked: the toggle reads "Décocher".
    await expect(
      page.locator("li", { hasText: "Pain" }).getByRole("button", { name: "Décocher" }),
    ).toBeVisible();

    await page.locator("li", { hasText: "Pain" }).getByRole("button", { name: "Décocher" }).click();
    await expect(page).toHaveURL(/\/grocery-list\?notice=item_unchecked$/);
    await expect(
      page.locator("li", { hasText: "Pain" }).getByRole("button", { name: "Cocher" }),
    ).toBeVisible();
  });
});

// Issue #526: the page of the mock-ups « Mobile — Courses » and « PC —
// Courses ». The tick box is the row form's submit button, so it works
// without JavaScript; with it, the same button posts (keep-scroll.spec.ts
// ticks it with JavaScript on).
test.describe("Grocery list — the mock-ups' page (#526)", () => {
  const section = (page: Page, title: string) => page.locator(`h3:text-is("${title}") + ul`);

  test("checks and unchecks without JavaScript, between the two sections", async ({
    page,
    browser,
  }) => {
    await registerAndLogin(page, "e2e-glnojs", "Grocery No Script");
    await createGroup(page, "Famille Sans Script");
    await addItem(page, "Pain");
    await addItem(page, "Lait", "2", "L");

    const context = await browser.newContext({
      javaScriptEnabled: false,
      storageState: await page.context().storageState(),
    });
    const noJs = await context.newPage();
    await noJs.goto("/grocery-list");
    await expect(noJs.getByRole("heading", { name: "0 sur 2 dans le panier" })).toBeVisible();
    await expect(noJs.getByText("2 restants")).toBeVisible();
    await expect(section(noJs, "À acheter").locator("li")).toHaveCount(2);
    await expect(noJs.getByRole("heading", { name: "Dans le panier", exact: true })).toHaveCount(0);

    // The box itself, at least 44px each way (DESIGN.md → Espacement).
    const tick = noJs.getByRole("button", { name: "Cocher Pain", exact: true });
    const box = await tick.boundingBox();
    expect(box?.width ?? 0).toBeGreaterThanOrEqual(44);
    expect(box?.height ?? 0).toBeGreaterThanOrEqual(44);

    await tick.click();
    await expect(noJs).toHaveURL(/\/grocery-list\?notice=item_checked$/);
    await expect(noJs.getByRole("heading", { name: "1 sur 2 dans le panier" })).toBeVisible();
    await expect(noJs.getByText("1 restant", { exact: true })).toBeVisible();
    const basket = section(noJs, "Dans le panier");
    await expect(basket.locator("li")).toHaveCount(1);
    await expect(basket.locator("strong.done")).toHaveText("Pain");
    await expect(basket.getByRole("button", { name: "Décocher Pain", exact: true })).toBeVisible();
    await expect(section(noJs, "À acheter").locator("li")).toHaveCount(1);

    await basket.getByRole("button", { name: "Décocher Pain", exact: true }).click();
    await expect(noJs).toHaveURL(/\/grocery-list\?notice=item_unchecked$/);
    await expect(noJs.getByRole("heading", { name: "0 sur 2 dans le panier" })).toBeVisible();
    await expect(noJs.getByRole("heading", { name: "Dans le panier", exact: true })).toHaveCount(0);
    await expect(section(noJs, "À acheter").locator("li")).toHaveCount(2);
    await context.close();
  });

  test("on a PC, low-stock suggestions go on the list in one press, beside the recipes to cook", async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await registerAndLogin(page, "e2e-glsuggest", "Grocery Suggester");
    await createGroup(page, "Famille Suggestions");
    await createStockItem(page, "Beurre", "0", "kg", "1");
    await createStockItem(page, "Café", "1", "paquet", "2");
    await createStockItem(page, "Riz", "5", "kg");
    await createRecipe(page, "Soupe", "Poireau | 2 | pièce");
    await planRecipe(page, "Soupe");
    // Already on the list, whatever its case: not suggested.
    await addItem(page, "café");

    const suggestions = page.locator("aside section", {
      has: page.getByRole("heading", { name: "Suggestions" }),
    });
    await expect(suggestions.locator("li")).toHaveCount(1);
    await expect(suggestions.locator("li")).toContainText("Beurre");
    await expect(suggestions.locator("li")).toContainText("Stock bas : 0 kg");

    const recipes = page.locator("aside section", {
      has: page.getByRole("heading", { name: "Recettes prévues" }),
    });
    await expect(recipes).toContainText("Soupe");
    await expect(recipes.getByRole("link", { name: "Voir les recettes" })).toHaveAttribute(
      "href",
      "/recipes#a-realiser",
    );

    await suggestions.getByRole("button", { name: "Mettre Beurre sur la liste" }).click();
    await expect(page).toHaveURL(/\/grocery-list\?notice=item_added$/);
    await expect(section(page, "À acheter").locator("li", { hasText: "Beurre" })).toHaveCount(1);
    await expect(suggestions).toContainText("Rien ne manque au stock que la liste n'ait déjà.");

    // The list's card and the side cards sit side by side.
    const list = await page.locator(".groceries > .card").boundingBox();
    const side = await page.locator(".groceries > aside").boundingBox();
    expect(side?.x ?? 0).toBeGreaterThan((list?.x ?? 0) + (list?.width ?? 0) - 1);

    // A phone draws neither.
    await page.setViewportSize({ width: 390, height: 844 });
    await expect(page.getByRole("heading", { name: "Suggestions" })).toBeHidden();
    await expect(page.getByRole("heading", { name: "Recettes prévues" })).toBeHidden();
    await expect(page.getByRole("heading", { name: "0 sur 2 dans le panier" })).toBeVisible();
  });
});

test.describe("Grocery list — edit & delete", () => {
  test("edit round-trips through the item form", async ({ page }) => {
    await registerAndLogin(page, "e2e-gledit", "Grocery Editor");
    await createGroup(page, "Famille Édition Courses");
    await addItem(page, "Pommes", "3", "kg");

    await page.goto("/grocery-list");
    await page.locator("li", { hasText: "Pommes" }).getByRole("link", { name: "Modifier" }).click();
    // Pre-filled from the stored item.
    await expect(page.getByLabel("Nom")).toHaveValue("Pommes");
    await expect(page.getByLabel("Quantité")).toHaveValue("3");
    await expect(page.getByLabel("Unité")).toHaveValue("kg");

    await page.getByLabel("Nom").fill("Pommes rouges");
    await page.getByLabel("Quantité").fill("5");
    await page.getByRole("button", { name: "Enregistrer" }).click();
    await expect(page).toHaveURL(/\/grocery-list\?notice=item_updated$/);
    await expect(page.getByText("Article mis à jour.")).toBeVisible();
    await expect(page.locator("li", { hasText: "Pommes rouges" }).getByText("5 kg")).toBeVisible();
  });

  test("delete removes the item from the list", async ({ page }) => {
    await registerAndLogin(page, "e2e-gldel", "Grocery Deleter");
    await createGroup(page, "Famille Suppression Courses");
    await addItem(page, "À supprimer");

    await page.goto("/grocery-list");
    await page.locator("li", { hasText: "À supprimer" }).getByRole("link", { name: "Modifier" }).click();
    await page.getByRole("button", { name: "Supprimer" }).click();
    await expect(page).toHaveURL(/\/grocery-list\?notice=item_deleted$/);
    await expect(page.getByText("Article supprimé.")).toBeVisible();
    await expect(page.locator("li", { hasText: "À supprimer" })).toHaveCount(0);
  });
});

test.describe("Grocery list — permission bar", () => {
  test("a standard member can check but not edit/delete another member's item", async ({
    page,
    browser,
  }) => {
    await registerAndLogin(page, "e2e-glpermowner", "Perm Owner");
    await createGroup(page, "Famille Droits Courses");
    const href = await createInvitationLink(page, "Famille Droits Courses");

    // Owner adds the item and captures its edit URL.
    await addItem(page, "Sel");
    await page.goto("/grocery-list");
    const editHref = await page
      .locator("li", { hasText: "Sel" })
      .getByRole("link", { name: "Modifier" })
      .getAttribute("href");
    if (!editHref) throw new Error("no edit link for the owner's item");

    const context = await browser.newContext();
    const member = await context.newPage();
    await registerAndLogin(member, "e2e-glmember", "Perm Member");
    await member.goto(href);
    await member.getByRole("button", { name: "Rejoindre le groupe" }).click();

    // The member sees no "Modifier" link on the owner's item...
    await member.goto("/grocery-list");
    await expect(
      member.locator("li", { hasText: "Sel" }).getByRole("link", { name: "Modifier" }),
    ).toHaveCount(0);
    // ...and GETting its edit screen directly is forbidden.
    await member.goto(editHref);
    await expect(member.getByRole("heading", { name: "Action non autorisée" })).toBeVisible();

    // ...but the member can still check the item off (any member may).
    await member.goto("/grocery-list");
    await member.locator("li", { hasText: "Sel" }).getByRole("button", { name: "Cocher" }).click();
    await expect(member.getByText("Article coché.")).toBeVisible();
    await context.close();
  });
});

test.describe("Grocery list — malformed URL parameters (#582)", () => {
  test("an unconvertible or repeated added reads as absent or first: the list renders", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-grocbadquery", "Grocery Query");
    await createGroup(page, "Famille Paramètres");

    for (const query of ["added=", "added=abc"]) {
      const response = await page.goto(`/grocery-list?${query}`);
      expect(response?.status(), query).toBe(200);
      await expect(page.getByRole("heading", { name: "Liste de courses" }), query).toBeVisible();
      await expect(page.locator(".notice.success"), query).toHaveCount(0);
    }

    // With the generate notice, an unconvertible count is a run that added nothing.
    let response = await page.goto("/grocery-list?notice=generated&added=abc");
    expect(response?.status()).toBe(200);
    await expect(page.getByText("Aucun nouvel article à ajouter.")).toBeVisible();

    // A valid count keeps its banner.
    await page.goto("/grocery-list?notice=generated&added=2");
    await expect(
      page.getByText("2 articles ajoutés depuis les recettes et les stocks."),
    ).toBeVisible();

    // A repeated parameter keeps its first occurrence.
    response = await page.goto("/grocery-list?notice=generated&added=1&added=5&added=x");
    expect(response?.status()).toBe(200);
    await expect(
      page.getByText("1 article ajouté depuis les recettes et les stocks."),
    ).toBeVisible();
  });
});

/** `09/10/2026` from `2026-10-09`, as the stocks pages write a date. */
function frDate(iso: string): string {
  const [y, m, d] = iso.split("-");
  return `${d}/${m}/${y}`;
}

/** The weekday of `2026-10-09`, as the stocks list names a date of the
 *  coming week (#527): « vendredi ». */
function frWeekday(iso: string): string {
  const days = ["dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"];
  return days[new Date(`${iso}T12:00:00Z`).getUTCDay()];
}

async function check(page: Page, name: string): Promise<void> {
  await page.locator("li", { hasText: name }).getByRole("button", { name: "Cocher" }).click();
  await expect(page).toHaveURL(/\/grocery-list\?notice=item_checked$/);
}

test.describe("Grocery list — reception (#472)", () => {
  test("the checked items enter the stock with their date and leave the list", async ({ page }) => {
    await registerAndLogin(page, "e2e-glrecv", "Grocery Receiver");
    await createGroup(page, "Famille Réception");
    await addItem(page, "Lait", "2", "L");
    await addItem(page, "Pain");
    await addItem(page, "Sel");
    await check(page, "Lait");
    await check(page, "Pain");

    await page.getByRole("link", { name: "Réceptionner les articles cochés" }).click();
    await expect(page).toHaveURL(/\/grocery-list\/reception$/);
    await expect(page.getByRole("heading", { name: "Réception des courses" })).toBeVisible();
    // One line per checked item, and only those.
    await expect(page.getByRole("group", { name: "Sel" })).toHaveCount(0);
    const lait = page.getByRole("group", { name: "Lait" });
    await expect(lait.getByLabel("Quantité")).toHaveValue("2");
    await expect(lait.getByLabel("Unité")).toHaveValue("L");
    // Nothing in stock: a new line is the only choice.
    await expect(lait.getByText("Nouvelle ligne de stock")).toBeVisible();
    await expect(lait.getByRole("radio")).toHaveCount(0);
    const date = parisDay(5);
    await lait.getByLabel("Date de péremption").fill(date);
    await page.getByRole("button", { name: "Réceptionner", exact: true }).click();

    await expect(page).toHaveURL(/\/grocery-list\?notice=received&received=2$/);
    await expect(page.getByText("2 articles entrés en stock.")).toBeVisible();
    await expect(page.locator("li", { hasText: "Lait" })).toHaveCount(0);
    await expect(page.locator("li", { hasText: "Pain" })).toHaveCount(0);
    await expect(page.locator("li", { hasText: "Sel" })).toHaveCount(1);
    // Nothing checked any more: no way to the reception.
    await expect(page.getByRole("link", { name: "Réceptionner les articles cochés" })).toHaveCount(0);

    // Five days out: the list names its weekday (#527), and a quantity in
    // the default unit reads as the bare number.
    await page.goto("/stocks");
    const laitRow = page.locator("li", { hasText: "Lait" });
    await expect(laitRow.locator(".stepper > span")).toHaveText("2 L");
    await expect(laitRow).toContainText(`périme ${frWeekday(date)}`);
    await expect(page.locator("li", { hasText: "Pain" }).locator(".stepper > span")).toHaveText("1");
  });

  test("a line in error is shown again with what was typed; a left-out item stays", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-glrecverr", "Grocery Receiver Error");
    await createGroup(page, "Famille Réception Erreur");
    const stockDate = parisDay(3);
    await page.goto("/stocks/new");
    await page.getByLabel("Nom").fill("Lait");
    await page.getByLabel("Quantité").fill("1");
    await page.getByLabel("Unité", { exact: true }).fill("L");
    await page.getByLabel(/^Date de péremption/).fill(stockDate);
    await page.getByRole("button", { name: "Ajouter l'article" }).click();
    await expect(page).toHaveURL(/\/stocks\?notice=item_created$/);

    await addItem(page, "Lait", "2", "L");
    await addItem(page, "Pain");
    await check(page, "Lait");
    await check(page, "Pain");
    await page.getByRole("link", { name: "Réceptionner les articles cochés" }).click();

    const lait = page.getByRole("group", { name: "Lait" });
    const pain = page.getByRole("group", { name: "Pain" });
    // Proposed: added to the stock line of the same name and unit.
    await expect(
      lait.getByRole("radio", {
        name: `Ajouter au stock existant (1 L, péremption le ${frDate(stockDate)})`,
      }),
    ).toBeChecked();
    // Another date than the line's: nothing to add to.
    const otherDate = parisDay(10);
    await lait.getByLabel("Quantité").fill("3");
    await lait.getByLabel("Date de péremption").fill(otherDate);
    await pain.getByLabel("Ne pas réceptionner").check();
    await page.getByRole("button", { name: "Réceptionner", exact: true }).click();

    await expect(page).toHaveURL(/\/grocery-list\/reception$/);
    await expect(page.locator(".notice.error")).toContainText("corrigez les lignes signalées");
    await expect(lait.locator(".field-error")).toContainText("Aucune ligne de stock");
    await expect(pain.locator(".field-error")).toHaveCount(0);
    await expect(lait.getByLabel("Quantité")).toHaveValue("3");
    await expect(lait.getByLabel("Date de péremption")).toHaveValue(otherDate);
    await expect(pain.getByLabel("Ne pas réceptionner")).toBeChecked();

    await lait.getByRole("radio", { name: "Nouvelle ligne de stock" }).check();
    await page.getByRole("button", { name: "Réceptionner", exact: true }).click();
    await expect(page).toHaveURL(/\/grocery-list\?notice=received&received=1$/);
    await expect(page.getByText("1 article entré en stock.")).toBeVisible();
    await expect(page.locator("li", { hasText: "Lait" })).toHaveCount(0);
    await expect(page.locator("li", { hasText: "Pain" })).toHaveCount(1);

    await page.goto("/stocks");
    const rows = page.locator("li", { hasText: "Lait" });
    await expect(rows).toHaveCount(2);
    await expect(rows.filter({ hasText: `périme ${frWeekday(stockDate)}` }).locator(".stepper > span")).toHaveText("1 L");
    await expect(rows.filter({ hasText: `jusqu'au ${frDate(otherDate)}` }).locator(".stepper > span")).toHaveText("3 L");
  });

  test("a checked item adds to the existing stock line; a left-out one with its quantity emptied does not block", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-glrecvmerge", "Grocery Receiver Merge");
    await createGroup(page, "Famille Réception Fusion");
    await createStockItem(page, "Lait", "1", "L");

    await addItem(page, "Lait", "2", "L");
    await addItem(page, "Pain");
    await check(page, "Lait");
    await check(page, "Pain");
    await page.getByRole("link", { name: "Réceptionner les articles cochés" }).click();

    const lait = page.getByRole("group", { name: "Lait" });
    const pain = page.getByRole("group", { name: "Pain" });
    await expect(lait.getByRole("radio", { name: "Ajouter au stock existant (1 L)" })).toBeChecked();
    // Left out, its quantity emptied: the browser still sends the form.
    await pain.getByLabel("Quantité").fill("");
    await pain.getByLabel("Ne pas réceptionner").check();
    await page.getByRole("button", { name: "Réceptionner", exact: true }).click();

    await expect(page).toHaveURL(/\/grocery-list\?notice=received&received=1$/);
    await expect(page.locator("li", { hasText: "Lait" })).toHaveCount(0);
    await expect(page.locator("li", { hasText: "Pain" })).toHaveCount(1);

    await page.goto("/stocks");
    const rows = page.locator("li", { hasText: "Lait" });
    await expect(rows).toHaveCount(1);
    await expect(rows).toContainText("3 L");
  });
});

// The article's type at the reception (#1137, maquette validée le
// 2026-12-16): pre-filled from the family's link for the name, changed in
// the picker of #1135, written as the name's link for a new line only — an
// article added to an existing line leaves it its type.
test.describe("Grocery list — reception, article type (#1137)", () => {
  const CREAMS = "Crèmes épaisses";

  async function openItemDetail(page: Page, name: string): Promise<void> {
    await page.goto("/stocks");
    await page.getByRole("link", { name, exact: true }).click();
    await expect(page.getByRole("heading", { name })).toBeVisible();
  }

  test("one article received « Non alimentaire », another typed by a search; a merge keeps its line's type", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-glrecvtype", "Grocery Receiver Type");
    await createGroup(page, "Famille Réception Types");
    // A stock line typed « Crèmes épaisses » (#1135).
    await page.goto("/stocks/new");
    await page.getByLabel("Nom").fill("Crème");
    await page.getByLabel("Quantité").fill("1");
    await page.getByLabel("Unité", { exact: true }).fill("pot");
    const stockType = page.getByRole("combobox", { name: "Type d'article" });
    await stockType.fill("crèmes épai");
    await page
      .getByRole("listbox", { name: "Types d'article" })
      .getByRole("option", { name: CREAMS, exact: true })
      .click();
    await expect(stockType).toHaveValue(CREAMS);
    await page.getByRole("button", { name: "Ajouter l'article" }).click();
    await expect(page).toHaveURL(/\/stocks\?notice=item_created$/);

    await addItem(page, "Crème", "1", "pot");
    await addItem(page, "Lessive");
    await addItem(page, "Mon p'tit plaisir");
    await check(page, "Crème");
    await check(page, "Lessive");
    await check(page, "Mon p'tit plaisir");
    await page.getByRole("link", { name: "Réceptionner les articles cochés" }).click();
    await expect(page).toHaveURL(/\/grocery-list\/reception$/);

    const creme = page.getByRole("group", { name: "Crème", exact: true });
    const lessive = page.getByRole("group", { name: "Lessive", exact: true });
    const plaisir = page.getByRole("group", { name: "Mon p'tit plaisir", exact: true });
    const field = (group: typeof creme) => group.getByRole("combobox", { name: "Type d'article" });

    // Proposed from the family's link, and said to be without effect on
    // the existing line.
    await expect(field(creme)).toHaveValue(CREAMS);
    await expect(creme.getByRole("radio", { name: /^Ajouter au stock existant/ })).toBeChecked();
    await expect(
      creme.getByText(
        "Le type que la famille a déjà donné à ce nom : sans effet si vous l'ajoutez à la ligne existante, qui garde le sien.",
      ),
    ).toBeVisible();
    // Changed anyway: the existing line keeps its own.
    await field(creme).focus();
    await page.keyboard.press("ArrowDown");
    await creme.getByRole("option", { name: /^Non alimentaire/ }).click();
    await expect(field(creme)).toHaveValue("Non alimentaire");

    // No type known: « Non alimentaire » proposed, nothing being recognised
    // in the name (#1138); taken by the keyboard all the same.
    await expect(field(lessive)).toHaveValue("Non alimentaire");
    await expect(
      lessive.getByText(
        "Aucun type reconnu d'après le nom : « Non alimentaire » par défaut. Changez-le s'il s'agit d'un aliment.",
      ),
    ).toBeVisible();
    await field(lessive).focus();
    await page.keyboard.press("ArrowDown");
    await expect(field(lessive)).toHaveAttribute("aria-activedescendant", "types-list-1-o0");
    await page.keyboard.press("Enter");
    await expect(field(lessive)).toHaveValue("Non alimentaire");

    // A category, searched as one types.
    await field(plaisir).fill("crèmes épai");
    await plaisir.getByRole("option", { name: CREAMS, exact: true }).click();
    await expect(field(plaisir)).toHaveValue(CREAMS);

    await page.getByRole("button", { name: "Réceptionner", exact: true }).click();
    await expect(page).toHaveURL(/\/grocery-list\?notice=received&received=3$/);

    await openItemDetail(page, "Lessive");
    await expect(page.getByText("Ingrédient : Non alimentaire")).toBeVisible();
    await openItemDetail(page, "Mon p'tit plaisir");
    await expect(page.getByText(`Ingrédient : ${CREAMS}`)).toBeVisible();
    await openItemDetail(page, "Crème");
    await expect(page.getByText(`Ingrédient : ${CREAMS}`)).toBeVisible();
  });

  test("without JavaScript, a name no type bears comes back on its line, the others kept", async ({
    browser,
  }) => {
    const context = await browser.newContext({ javaScriptEnabled: false });
    const page = await context.newPage();
    await registerAndLogin(page, "e2e-glrecvtypenojs", "Grocery Receiver Type No Script");
    await createGroup(page, "Famille Réception Types Sans Script");
    await addItem(page, "Lessive");
    await addItem(page, "Pain");
    await check(page, "Lessive");
    await check(page, "Pain");
    await page.getByRole("link", { name: "Réceptionner les articles cochés" }).click();
    await expect(page).toHaveURL(/\/grocery-list\/reception$/);

    const lessive = page.getByRole("group", { name: "Lessive", exact: true });
    const pain = page.getByRole("group", { name: "Pain", exact: true });
    const lessiveType = lessive.getByLabel("Type d'article", { exact: true });
    await expect(lessiveType).toHaveAttribute("list", "types-0");
    await lessiveType.fill("Pâtes aliment");
    await pain.getByLabel("Quantité").fill("3");
    await page.getByRole("button", { name: "Réceptionner", exact: true }).click();

    await expect(page).toHaveURL(/\/grocery-list\/reception$/);
    await expect(page.locator(".notice.error")).toContainText("corrigez les lignes signalées");
    await expect(lessive.locator("p.field-error")).toHaveText(
      "Le type choisi n'existe pas : choisissez-en un dans la liste, ou videz le champ.",
    );
    await expect(lessiveType).toHaveAttribute("aria-invalid", "true");
    await expect(lessiveType).toHaveValue("Pâtes aliment");
    await expect(pain.locator(".field-error")).toHaveCount(0);
    await expect(pain.getByLabel("Quantité")).toHaveValue("3");

    await lessiveType.fill("non alimentaire");
    await page.getByRole("button", { name: "Réceptionner", exact: true }).click();
    await expect(page).toHaveURL(/\/grocery-list\?notice=received&received=2$/);
    await openItemDetail(page, "Lessive");
    await expect(page.getByText("Ingrédient : Non alimentaire")).toBeVisible();
    await context.close();
  });
});

// A recipe « À réaliser » marked done or abandoned (#474), through the
// confirmation pages of apps/api's preview (#473).
test.describe("Recipes to cook — done or abandoned (#474)", () => {
  test("abandoning with one item unchecked removes only the other from the list", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-glabandon", "Grocery Abandoner");
    await createGroup(page, "Famille Abandon");
    await createRecipe(page, "Crêpes", "Farine | 400 | g\nLait | 1 | L");
    await planRecipe(page, "Crêpes");

    await page.goto("/grocery-list");
    await page.getByRole("button", { name: "Générer depuis 1 recette et les stocks" }).click();
    await expect(page).toHaveURL(/\/grocery-list\?notice=generated&added=2$/);

    await page.goto("/recipes");
    await page
      .locator("li", { hasText: "Crêpes" })
      .filter({ has: page.getByRole("link", { name: "Abandonner" }) })
      .getByRole("link", { name: "Abandonner" })
      .click();
    await expect(page.getByRole("heading", { name: "Abandonner : Crêpes" })).toBeVisible();
    // Both items are proposed, checked; Lait is kept.
    const farine = page.getByRole("checkbox", { name: "Retirer « Farine (400 g) » de la liste" });
    const lait = page.getByRole("checkbox", { name: "Retirer « Lait (1 L) » de la liste" });
    await expect(farine).toBeChecked();
    await expect(lait).toBeChecked();
    await lait.uncheck();
    await page.getByRole("button", { name: "Abandonner la recette" }).click();
    await expect(page).toHaveURL(/\/recipes\?notice=recipe_abandoned$/);
    await expect(page.getByText("Recette abandonnée : elle n'est plus à réaliser.")).toBeVisible();
    await expect(page.getByText("Aucune recette à réaliser.")).toBeVisible();

    await page.goto("/grocery-list");
    await expect(page.locator("li", { hasText: "Lait" })).toHaveCount(1);
    await expect(page.locator("li", { hasText: "Farine" })).toHaveCount(0);
  });

  test("marking done with an ingredient at 0 leaves its stock unchanged", async ({ page }) => {
    const email = await registerAndLogin(page, "e2e-gldone", "Grocery Cook");
    await createGroup(page, "Famille Cuisine");
    await createStockItem(page, "Farine", "1000", "g");
    await createStockItem(page, "Lait", "2", "L");
    await createRecipe(page, "Gâteau", "Farine | 400 | g\nLait | 1 | L");
    await planRecipe(page, "Gâteau");

    await page.goto("/recipes");
    await page
      .locator("li", { hasText: "Gâteau" })
      .filter({ has: page.getByRole("link", { name: "Faite" }) })
      .getByRole("link", { name: "Faite" })
      .click();
    await expect(page.getByRole("heading", { name: "Recette faite : Gâteau" })).toBeVisible();
    // Every ingredient is proposed for removal, at the recipe's quantity.
    const farine = page.getByLabel("Quantité de Farine à retirer");
    const lait = page.getByLabel("Quantité de Lait à retirer");
    await expect(farine).toHaveValue("400");
    await expect(lait).toHaveValue("1");
    await expect(page.getByRole("checkbox", { name: "Retirer Farine du stock" })).toBeChecked();
    await expect(page.getByRole("checkbox", { name: "Retirer Lait du stock" })).toBeChecked();
    await lait.fill("0");
    // The opinion (#822): « Neutre » unless chosen, a note if wanted.
    const opinion = page.getByRole("group", { name: "Avis sur le plat", exact: true });
    await expect(opinion.getByRole("radio", { name: "Neutre" })).toBeChecked();
    await opinion.getByRole("radio", { name: "Pas aimé" }).check();
    await page.getByRole("textbox", { name: "Autre avis (facultatif)" }).fill("Trop sec.");
    await expect(page.getByText("200 caractères au plus · 9 saisis")).toBeVisible();
    await page.getByRole("button", { name: "Marquer comme faite" }).click();
    // Its creator is asked whether the recipe changes (#558): not this time.
    const unused = page.getByRole("checkbox", {
      name: "Lait : 1 L dans la recette, rien d'utilisé",
    });
    await expect(unused).toBeChecked();
    await unused.uncheck();
    await page.getByRole("button", { name: "Marquer comme faite" }).click();
    await expect(page).toHaveURL(/\/recipes\?notice=recipe_done$/);
    await expect(
      page.getByText("Recette faite : le stock est mis à jour et le repas enregistré."),
    ).toBeVisible();
    // Carried through the update step, the opinion reached apps/api.
    expect(await fetchMealTastes(email)).toEqual([{ taste: "pas_aime", taste_note: "Trop sec." }]);

    await page.goto("/stocks");
    await expect(page.locator("li", { hasText: "Lait" })).toContainText("2 L");
    await expect(page.locator("li", { hasText: "Farine" })).toContainText("600 g");
  });

  test("a quantity above the stock comes back on its line, with what was typed", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-gldonebad", "Grocery Overcook");
    await createGroup(page, "Famille Excès");
    await createStockItem(page, "Lait", "2", "L");
    await createRecipe(page, "Flan", "Lait | 1 | L");
    await planRecipe(page, "Flan");

    await page.goto("/recipes");
    await page
      .locator("li", { hasText: "Flan" })
      .filter({ has: page.getByRole("link", { name: "Faite" }) })
      .getByRole("link", { name: "Faite" })
      .click();
    await page.getByLabel("Quantité de Lait à retirer").fill("3");
    await page.getByRole("button", { name: "Marquer comme faite" }).click();
    await expect(page.getByText("Le stock n'en contient que 2 L.")).toBeVisible();
    await expect(page.getByLabel("Quantité de Lait à retirer")).toHaveValue("3");

    await page.goto("/stocks");
    await expect(page.locator("li", { hasText: "Lait" })).toContainText("2 L");
  });

  test("another product found in the stock is taken and added to the recipe (#540)", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-gldoneother", "Grocery Improviser");
    await createGroup(page, "Famille Impro");
    await createStockItem(page, "Farine", "1000", "g");
    await createStockItem(page, "Crème", "50", "cL");
    await createRecipe(page, "Tarte", "Farine | 400 | g");
    await planRecipe(page, "Tarte");

    await page.goto("/recipes");
    await page
      .locator("li", { hasText: "Tarte" })
      .filter({ has: page.getByRole("link", { name: "Faite" }) })
      .getByRole("link", { name: "Faite" })
      .click();
    await expect(page.getByRole("heading", { name: "Recette faite : Tarte" })).toBeVisible();
    // Nothing chosen yet: no question.
    await expect(page.getByText("pour la prochaine fois")).toHaveCount(0);

    // The search lists Crème, unchecked; the recipe's line is kept as typed.
    await page.getByLabel("Quantité de Farine à retirer").fill("350");
    await page.getByLabel("Chercher dans le stock").fill("crè");
    await page.getByRole("button", { name: "Chercher", exact: true }).click();
    const creme = page.getByRole("checkbox", { name: "Retirer Crème du stock" });
    await expect(creme).not.toBeChecked();
    await expect(page.getByLabel("Quantité de Farine à retirer")).toHaveValue("350");
    await creme.check();
    await page.getByLabel("Quantité de Crème à retirer").fill("20");

    // Chosen, the product brings the question, to answer before sending.
    await page.getByRole("button", { name: "Marquer comme faite" }).click();
    const question = page.getByRole("group", {
      name: "Ajouter Crème à la recette pour la prochaine fois ?",
    });
    await expect(question).toBeVisible();
    await expect(
      page.getByText("Répondez à la question : ajouter ces produits à la recette ou non."),
    ).toBeVisible();
    await expect(page.getByLabel("Quantité de Crème à retirer")).toHaveValue("20");
    await question.getByRole("radio", { name: "Oui" }).check();
    await page.getByRole("button", { name: "Marquer comme faite" }).click();
    // 350 g of the recipe's 400 g: kept as written this time (#558).
    await page.getByRole("checkbox", { name: "Farine : 400 g → 350 g" }).uncheck();
    await page.getByRole("button", { name: "Marquer comme faite" }).click();
    await expect(page).toHaveURL(/\/recipes\?notice=recipe_done$/);

    await page.goto("/stocks");
    await expect(page.locator("li", { hasText: "Crème" })).toContainText("30 cL");
    await expect(page.locator("li", { hasText: "Farine" })).toContainText("650 g");

    // The recipe now has Crème, for next time.
    await page.goto("/recipes");
    await page.getByRole("link", { name: "Tarte", exact: true }).first().click();
    await expect(page.getByRole("heading", { name: "Tarte", level: 1 })).toBeVisible();
    await expect(page.locator("li", { hasText: "Crème" })).toContainText("20 cL");
    await expect(page.locator("li", { hasText: "Farine" })).toContainText("400 g");
  });

  test("the quantities used are carried over to the recipe for next time (#558)", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-gldoneupdate", "Grocery Learner");
    await createGroup(page, "Famille Ajustée");
    await createStockItem(page, "Farine", "1000", "g");
    await createStockItem(page, "Lait", "2", "L");
    // Written for 2, cooked for 4: the page scales, the recipe keeps its 2.
    await createRecipe(page, "Quiche", "Farine | 200 | g\nLait | 1 | L", "2");
    await planRecipe(page, "Quiche", "4");

    await page.goto("/recipes");
    await page
      .locator("li", { hasText: "Quiche" })
      .filter({ has: page.getByRole("link", { name: "Faite" }) })
      .getByRole("link", { name: "Faite" })
      .click();
    await expect(page.getByLabel("Quantité de Farine à retirer")).toHaveValue("400");
    await page.getByLabel("Quantité de Farine à retirer").fill("500");
    await page.getByRole("checkbox", { name: "Retirer Lait du stock" }).uncheck();
    await page.getByRole("button", { name: "Marquer comme faite" }).click();

    // Each change is proposed, checked; the milk not used asks what to do.
    await expect(
      page.getByRole("group", { name: "Mettre à jour la recette pour la prochaine fois ?" }),
    ).toBeVisible();
    await expect(page.getByRole("checkbox", { name: "Farine : 200 g → 250 g" })).toBeChecked();
    await expect(
      page.getByRole("checkbox", { name: "Lait : 1 L dans la recette, rien d'utilisé" }),
    ).toBeChecked();
    const lait = page.getByRole("radiogroup", { name: "Lait : que faire ?" });
    await expect(lait.getByRole("radio", { name: "Le retirer de la recette" })).not.toBeChecked();
    await expect(lait.getByRole("radio", { name: "Le passer facultatif" })).not.toBeChecked();
    // Checked without a choice: asked again.
    await page.getByRole("button", { name: "Marquer comme faite" }).click();
    await expect(
      page.getByText(
        "Choisissez de retirer Lait de la recette ou de le passer facultatif, ou décochez-le.",
      ),
    ).toBeVisible();
    await lait.getByRole("radio", { name: "Le passer facultatif" }).check();
    await page.getByRole("button", { name: "Marquer comme faite" }).click();
    await expect(page).toHaveURL(/\/recipes\?notice=recipe_done$/);

    await page.goto("/stocks");
    await expect(page.locator("li", { hasText: "Farine" })).toContainText("500 g");
    await expect(page.locator("li", { hasText: "Lait" })).toContainText("2 L");

    await page.goto("/recipes");
    await page.getByRole("link", { name: "Quiche", exact: true }).first().click();
    await expect(page.getByRole("heading", { name: "Quiche", level: 1 })).toBeVisible();
    await expect(page.locator("li", { hasText: "Farine" })).toContainText("250 g");
    await expect(page.locator("li", { hasText: "Lait" })).toContainText("1 L");
    await expect(page.locator("li", { hasText: "Lait" })).toContainText("optionnel");
  });
});
