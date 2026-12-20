import { expect, Page, test } from "@playwright/test";
import { readFileSync } from "node:fs";
import { fetchVerificationToken } from "../lib/db";

// Issue #1043 — « Importer un ticket » from the stocks: a till receipt
// chosen as a file or taken as a photo, read by apps/api (#1040) with the
// readers its image carries (Tesseract, poppler: the CI job installs them
// on the runner). The tickets are apps/api's own fixtures, a made-up store
// and five articles. Issue #1044 — the lines read, reviewed one by one,
// then imported into the stock and, on request, the budget.

function uniqueEmail(prefix: string): string {
  return `${prefix}-${Date.now()}-${Math.floor(Math.random() * 1e6)}@example.test`;
}

const PASSWORD = "e2e-receipt-password-1";

const fixture = (name: string): Buffer =>
  readFileSync(new URL(`../../apps/api/tests/fixtures/receipts/${name}`, import.meta.url));

// The reading runs within apps/api's 20 s budget.
const READ = { timeout: 30_000 };

async function registerAndLogin(page: Page, prefix: string): Promise<void> {
  const email = uniqueEmail(prefix);
  await page.goto("/register");
  await page.getByLabel("Email").fill(email);
  await page.getByLabel("Nom affiché").fill("Receipt User");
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
}

async function createGroup(page: Page, name: string): Promise<void> {
  await page.goto("/groups/new");
  await page.getByLabel("Nom du groupe").fill(name);
  await page.getByRole("button", { name: "Créer le groupe" }).click();
  await expect(page).toHaveURL(/\/groups\?notice=group_created$/);
}

/** The lines read: the review's heading, the ticket's store and date, its
 *  five articles. */
async function expectLinesRead(page: Page): Promise<void> {
  await expect(page.getByRole("heading", { name: "Vérifier le ticket" })).toBeVisible(READ);
  await expect(page.getByText("Ticket du 28/11/2026 · SUPERMARCHE DU CENTRE")).toBeVisible();
  await expect(page.getByText("5 lignes lues.", { exact: false })).toBeVisible();
  await expect(page.locator("ul.list > li")).toHaveCount(5);
  await expect(page.locator("ul.list > li").first()).toContainText("Lait demi ecreme");
}

/** Reads `fixture` from /stocks/receipt, the budget's box ticked or not,
 *  up to the review. */
async function readTicket(page: Page, file: string, toBudget: boolean): Promise<void> {
  await page.goto("/stocks/receipt");
  const box = page.getByLabel("Importer aussi dans le budget");
  if (toBudget) await box.check();
  const mimeType = file.endsWith(".pdf") ? "application/pdf" : "image/png";
  await page.getByLabel("Choisir un fichier").setInputFiles({
    name: file,
    mimeType,
    buffer: fixture(file),
  });
  await page.getByRole("button", { name: "Lire le ticket" }).click();
  await expectLinesRead(page);
}

/** The line of the review named `name`. */
const reviewLine = (page: Page, name: string) =>
  page.locator("li.rl").filter({ has: page.locator("summary", { hasText: name }) });

test.describe("Stocks — importer un ticket (#1043)", () => {
  test("from the stocks list, a picture chosen, previewed and read", async ({ page }) => {
    await registerAndLogin(page, "e2e-receipt");
    await createGroup(page, "Foyer Caisse");

    await page.goto("/stocks");
    await page.getByRole("link", { name: "Importer un ticket" }).click();
    await expect(page).toHaveURL(/\/stocks\/receipt$/);
    await expect(page.getByRole("heading", { name: "Importer un ticket" })).toBeVisible();

    // The budget's defaults show once the box is ticked.
    const defaults = page.getByRole("group", { name: "Catégorie du budget par défaut" });
    await expect(defaults).toBeHidden();
    await page.getByLabel("Importer aussi dans le budget").check();
    await expect(defaults).toBeVisible();
    await expect(page.getByRole("group", { name: "Payé par" })).toBeVisible();

    await page.getByLabel("Choisir un fichier").setInputFiles({
      name: "ticket.png",
      mimeType: "image/png",
      buffer: fixture("receipt.png"),
    });
    await expect(page.getByRole("list", { name: "Fichier choisi" })).toBeVisible();
    await expect(page.locator("[data-receipt-file]")).toContainText("ticket.png · PNG");
    await expect(page.locator(".thumb canvas")).toHaveCount(1);
    // The name and what follows it in one piece of text, not spaced apart:
    // `.status` is a flex row with a gap, and a bare text node beside the
    // name would be a flex item of its own.
    expect(
      await page.locator("[data-receipt-file]").evaluate((line) => line.childNodes.length),
    ).toBe(1);

    // « Retirer le fichier » spans the scan's frame, as in the mock-up.
    const clear = page.getByRole("button", { name: "Retirer le fichier" });
    const [clearBox, lineBox] = await Promise.all([
      clear.boundingBox(),
      page.locator("[data-receipt-file]").boundingBox(),
    ]);
    expect(Math.round(clearBox!.width)).toBe(Math.round(lineBox!.width));

    // « Retirer le fichier » empties the field.
    await clear.click();
    await expect(page.getByRole("list", { name: "Fichier choisi" })).toBeHidden();
    await expect(clear).toBeHidden();
    await expect(page.getByLabel("Choisir un fichier")).toHaveValue("");

    await page.getByLabel("Photographier le ticket").setInputFiles({
      name: "photo.png",
      mimeType: "image/png",
      buffer: fixture("receipt.png"),
    });
    // The status the script fills on sending, before the page goes.
    await expect(page.locator("[data-receipt-status]")).toHaveAttribute("aria-live", "polite");
    await page.getByRole("button", { name: "Lire le ticket" }).click();
    await expectLinesRead(page);
  });

  test("a file of another type is refused on the page, before and after sending", async ({
    page,
    browser,
  }) => {
    await registerAndLogin(page, "e2e-receipt-refused");
    await createGroup(page, "Foyer Refus");
    const message =
      "Ce type de fichier n'est pas pris en charge. Choisissez un PDF, un PNG, un JPEG ou un WebP.";
    const text = { name: "notes.txt", mimeType: "text/plain", buffer: Buffer.from("pas un ticket") };

    // With JavaScript: refused on the device, nothing sent.
    await page.goto("/stocks/receipt");
    await page.getByLabel("Choisir un fichier").setInputFiles(text);
    await expect(page.getByRole("alert")).toHaveText(message);
    await expect(page.getByLabel("Choisir un fichier")).toHaveValue("");
    await expect(page.getByRole("list", { name: "Fichier choisi" })).toBeHidden();

    // Without: sent, refused by the server, the page says it.
    const context = await browser.newContext({
      javaScriptEnabled: false,
      storageState: await page.context().storageState(),
    });
    const noJs = await context.newPage();
    await noJs.goto("/stocks/receipt");
    await noJs.getByLabel("Choisir un fichier").setInputFiles(text);
    await noJs.getByRole("button", { name: "Lire le ticket" }).click();
    await expect(noJs.getByRole("alert")).toHaveText(message);
    await expect(noJs.getByRole("heading", { name: "Importer un ticket" })).toBeVisible();

    // No file at all.
    await noJs.getByRole("button", { name: "Lire le ticket" }).click();
    await expect(noJs.getByRole("alert")).toHaveText(
      "Choisissez un fichier, ou photographiez le ticket, avant de le lire.",
    );
    await context.close();
  });

  test("without JavaScript, a file over the cap is refused for its size, the box kept", async ({
    page,
    browser,
  }) => {
    await registerAndLogin(page, "e2e-receipt-large");
    await createGroup(page, "Foyer Gros Fichier");
    const context = await browser.newContext({
      javaScriptEnabled: false,
      storageState: await page.context().storageState(),
    });
    const noJs = await context.newPage();
    await noJs.goto("/stocks/receipt");
    await noJs.getByLabel("Importer aussi dans le budget").check();
    // One byte over the 20 Mio cap, under the route's body limit (20 Mio
    // + 64 Kio): the whole form is read, the fields after the file too.
    // Past that limit the page cuts the body short, and Chromium shows its
    // own connection error rather than the page.
    const large = Buffer.alloc(20 * 1024 * 1024 + 1, 0x20);
    large.write("%PDF-1.4\n");
    await noJs.getByLabel("Choisir un fichier").setInputFiles({
      name: "gros.pdf",
      mimeType: "application/pdf",
      buffer: large,
    });
    await noJs.getByRole("button", { name: "Lire le ticket" }).click();
    await expect(noJs.getByRole("alert")).toHaveText(
      "Ce fichier fait 21 Mo : au-delà de 20 Mo, il est refusé. " +
        "Choisissez-en un plus léger, ou photographiez le ticket.",
    );
    await expect(noJs.getByLabel("Importer aussi dans le budget")).toBeChecked();
    await context.close();
  });

  test("without JavaScript, a PDF is read the same way", async ({ page, browser }) => {
    await registerAndLogin(page, "e2e-receipt-nojs");
    await createGroup(page, "Foyer Sans Script");
    const context = await browser.newContext({
      javaScriptEnabled: false,
      storageState: await page.context().storageState(),
    });
    const noJs = await context.newPage();
    await noJs.goto("/stocks/receipt");
    // Without the script, the budget's defaults are always shown.
    await expect(noJs.getByRole("group", { name: "Catégorie du budget par défaut" })).toBeVisible();
    await noJs.getByLabel("Choisir un fichier").setInputFiles({
      name: "ticket.pdf",
      mimeType: "application/pdf",
      buffer: fixture("receipt-text.pdf"),
    });
    await noJs.getByRole("button", { name: "Lire le ticket" }).click();
    await expectLinesRead(noJs);
    await context.close();
  });
});

test.describe("Stocks — vérifier et importer un ticket (#1044)", () => {
  test("a line corrected by a click, another left out, imported with the budget", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-review-budget");
    await createGroup(page, "Foyer Revue");
    await readTicket(page, "receipt.png", true);

    const summary = page.locator("[data-review-summary]");
    await expect(summary).toHaveText(
      "5 articles au stock (0 ajouté à une ligne existante, 5 nouvelles) · 5 dépenses, 10,86 €",
    );

    // Closed, the line says what it is; a click opens it in place.
    const lait = reviewLine(page, "Lait demi ecreme");
    await expect(lait.locator("summary")).toContainText("1,15 €");
    // A place proposed, not Open Food Facts' category, kept as a hint.
    await expect(lait.locator("summary")).toContainText("Frigo");
    // The quantity on the right, after the price (#1103).
    await expect(lait.locator("summary .qty")).toHaveText("1 L");
    const name = lait.getByRole("textbox", { name: "Nom" });
    await expect(name).toBeHidden();
    await lait.locator("summary").click();
    await expect(name).toBeVisible();
    await expect(lait.getByText("Lu sur le ticket : LAIT DEMI ECREME 1L")).toBeVisible();
    await name.fill("Lait demi-écrémé");
    await lait.getByRole("spinbutton", { name: "Quantité" }).fill("2");
    await lait.getByRole("textbox", { name: "Prix (€)" }).fill("2,30");

    // From one line to the next by the keyboard: its box, then its summary.
    await page.getByRole("checkbox", { name: "Importer Pain de mie complet" }).focus();
    await page.keyboard.press("Tab");
    await expect(reviewLine(page, "Pain de mie complet").locator("summary")).toBeFocused();

    // Every line left out: told, and « Valider » waits.
    const boxes = page.locator('input[name^="include."]');
    const none = page.getByText("Toutes les lignes sont exclues : il n'y a rien à importer.");
    const importer = page.getByRole("button", { name: "Valider", exact: true });
    await expect(none).toBeHidden();
    for (const box of await boxes.all()) await box.uncheck();
    await expect(none).toBeVisible();
    await expect(importer).toBeDisabled();
    await expect(summary).toHaveText("Rien à importer.");
    for (const box of await boxes.all()) await box.check();
    await expect(none).toBeHidden();
    await expect(importer).toBeEnabled();

    // Left out: struck through, counted out.
    await page.getByRole("checkbox", { name: "Importer Cafe moulu" }).uncheck();
    await expect(summary).toHaveText(
      "4 articles au stock (0 ajouté à une ligne existante, 4 nouvelles) · 4 dépenses, 8,52 €",
    );

    await page.getByRole("button", { name: "Valider", exact: true }).click();
    await expect(page).toHaveURL(
      /\/stocks\?notice=receipt_imported&added=4&merged=0&expenses=4$/,
    );
    await expect(page.locator(".notice.success")).toHaveText(
      "Ticket importé : 4 articles ajoutés au stock (0 à une ligne existante, 4 nouvelles) et 4 dépenses créées au budget.",
    );
    const stock = page.locator("ul.stock");
    await expect(stock.locator("li", { hasText: "Lait demi-écrémé" })).toContainText("2 L");
    await expect(stock).toContainText("Pain de mie complet");
    await expect(stock).not.toContainText("Cafe moulu");

    // One expense per line imported, dated the ticket's day.
    await page.goto("/budget?month=2026-11");
    const expenses = page.locator("main");
    await expect(expenses).toContainText("Lait demi-écrémé");
    await expect(expenses).toContainText("2,30 €");
    await expect(expenses).toContainText("Pain de mie complet");
    await expect(expenses).toContainText("Pommes golden");
    await expect(expenses).not.toContainText("Cafe moulu");
  });

  test("without JavaScript, a line in error comes back open, then the stock alone is imported", async ({
    page,
    browser,
  }) => {
    await registerAndLogin(page, "e2e-review-stock");
    await createGroup(page, "Foyer Revue Stock");
    const context = await browser.newContext({
      javaScriptEnabled: false,
      storageState: await page.context().storageState(),
    });
    const noJs = await context.newPage();
    await readTicket(noJs, "receipt-text.pdf", false);

    // Opened by its summary, without a script: a <details>.
    const pommes = reviewLine(noJs, "Pommes golden");
    await pommes.locator("summary").click();
    await pommes.getByRole("spinbutton", { name: "Quantité" }).fill("0");
    await noJs.getByRole("button", { name: "Valider", exact: true }).click();

    await expect(noJs.getByRole("alert")).toContainText("corrigez les lignes signalées");
    const again = reviewLine(noJs, "Pommes golden");
    await expect(again.locator("summary")).toContainText("À corriger");
    await expect(again.getByText("La quantité doit être supérieure à zéro.")).toBeVisible();
    await again.getByRole("spinbutton", { name: "Quantité" }).fill("1");
    await noJs.getByRole("button", { name: "Valider", exact: true }).click();

    await expect(noJs).toHaveURL(/\/stocks\?notice=receipt_imported&added=5&merged=0$/);
    await expect(noJs.locator(".notice.success")).toHaveText(
      "Ticket importé : 5 articles ajoutés au stock (0 à une ligne existante, 5 nouvelles).",
    );
    await expect(noJs.locator("ul.stock li", { hasText: "Pommes golden" })).toContainText("1 kg");

    // Nothing went to the budget.
    await noJs.goto("/budget?month=2026-11");
    await expect(noJs.getByText("Pain de mie complet")).toHaveCount(0);
    await context.close();
  });
});

/** Reads the ticket with two lines not read (apps/api's fixture, #1121),
 *  the budget's box ticked or not, up to the review. */
async function readUnreadable(page: Page, toBudget: boolean): Promise<void> {
  await page.goto("/stocks/receipt");
  if (toBudget) await page.getByLabel("Importer aussi dans le budget").check();
  await page.getByLabel("Choisir un fichier").setInputFiles({
    name: "ticket.pdf",
    mimeType: "application/pdf",
    buffer: fixture("receipt-unreadable.pdf"),
  });
  await page.getByRole("button", { name: "Lire le ticket" }).click();
  await expect(page.getByRole("heading", { name: "Vérifier le ticket" })).toBeVisible(READ);
  await expect(page.getByText("2 lignes lues, 2 non reconnues.", { exact: false })).toBeVisible();
}

test.describe("Stocks — les lignes non reconnues du ticket (#1122)", () => {
  test("a line not read, touched, fills the line to add, then is imported", async ({ page }) => {
    await registerAndLogin(page, "e2e-unread");
    await createGroup(page, "Foyer Lignes Illisibles");
    await page.setViewportSize({ width: 390, height: 844 });
    await readUnreadable(page, true);

    const block = page.getByRole("region", { name: /Lignes non reconnues/ });
    await expect(block.locator(".badge.soon").first()).toHaveText("2");
    // On a phone, the block holds within the page.
    expect(
      await block.evaluate((el) => el.scrollWidth <= el.clientWidth),
    ).toBe(true);

    // From the page, not the block: a `has` filter reads them inside a row.
    const salade = page.getByRole("button", { name: "Ajouter la ligne SALADE BATAVIA" });
    const fromage = page.getByRole("button", { name: "Ajouter la ligne FROMAGE RAPE" });
    const name = page.locator('input[name="name.new"]');
    const price = page.locator('input[name="price.new"]');
    const status = block.locator("[data-ur-status]");
    const add = page.locator("details[data-review-add]");

    // Touched: the line to add opens, filled, its name focused. The price
    // misread (`1,1O`) is no price: the text whole, no price.
    await expect(add).not.toHaveAttribute("open", "");
    await salade.click();
    await expect(add).toHaveAttribute("open", "");
    await expect(name).toHaveValue("SALADE BATAVIA 1,1O");
    await expect(name).toBeFocused();
    await expect(price).toHaveValue("");
    const saladeRow = block.locator("li", { has: salade });
    await expect(saladeRow.getByText("En cours d'ajout")).toBeVisible();
    await expect(status).toHaveText(
      "Ligne SALADE BATAVIA 1,1O en cours d'ajout : complétez l'article puis validez.",
    );

    // « − » takes it back: the form emptied and closed, the focus on the line.
    const undo = block.getByRole("button", { name: "Annuler l'ajout de SALADE BATAVIA" });
    await undo.click();
    await expect(name).toHaveValue("");
    await expect(add).not.toHaveAttribute("open", "");
    await expect(saladeRow.getByText("En cours d'ajout")).toBeHidden();
    await expect(undo).toBeHidden();
    await expect(salade).toBeFocused();
    await expect(status).toHaveText("Ajout annulé.");

    // One at a time: touching another replaces the first.
    await salade.click();
    await fromage.click();
    await expect(name).toHaveValue("FROMAGE RAPE");
    await expect(saladeRow.getByText("En cours d'ajout")).toBeHidden();
    const fromageRow = block.locator("li", { has: fromage });
    await expect(fromageRow.getByText("En cours d'ajout")).toBeVisible();

    // Completed, a quantity of 0 sent: the page comes back in error, the
    // line not read « Traitée », the article a line of its own.
    await name.fill("Fromage râpé");
    await page.locator('input[name="quantity.new"]').fill("0");
    await price.fill("1,80");
    await expect(page.locator("[data-review-summary]")).toHaveText(
      "3 articles au stock (0 ajouté à une ligne existante, 3 nouvelles) · 3 dépenses, 4,84 €",
    );
    await page.getByRole("button", { name: "Valider", exact: true }).click();
    await expect(page.getByRole("alert")).toContainText("corrigez les lignes signalées");
    const done = page.locator(".unread-lines li.ur-done");
    await expect(done).toHaveCount(1);
    await expect(done).toContainText("FROMAGE RAPE");
    await expect(done.getByText("Traitée")).toBeVisible();
    await expect(page.getByRole("button", { name: "Ajouter la ligne FROMAGE RAPE" })).toHaveCount(0);
    const added = reviewLine(page, "Fromage râpé");
    await expect(added.getByText("La quantité doit être supérieure à zéro.")).toBeVisible();
    await added.getByRole("spinbutton", { name: "Quantité" }).fill("1");
    await page.getByRole("button", { name: "Valider", exact: true }).click();

    await expect(page).toHaveURL(
      /\/stocks\?notice=receipt_imported&added=3&merged=0&expenses=3$/,
    );
    await expect(page.locator("ul.stock li", { hasText: "Fromage râpé" })).toBeVisible();
  });

  test("without JavaScript, the lines not read are listed as text", async ({ page, browser }) => {
    await registerAndLogin(page, "e2e-unread-nojs");
    await createGroup(page, "Foyer Illisible Sans Script");
    const context = await browser.newContext({
      javaScriptEnabled: false,
      storageState: await page.context().storageState(),
    });
    const noJs = await context.newPage();
    await readUnreadable(noJs, false);
    const block = noJs.getByRole("region", { name: /Lignes non reconnues/ });
    await expect(block.locator(".ur-text", { hasText: "FROMAGE RAPE" })).toBeVisible();
    await expect(block.getByRole("button")).toHaveCount(0);
    await expect(block.getByText("ajoutez celles que vous voulez ci-dessous")).toBeVisible();
    // The line to add, by hand.
    await noJs.getByText("Ajouter une ligne manquante").click();
    await noJs.locator('input[name="name.new"]').fill("Fromage râpé");
    await noJs.getByRole("button", { name: "Valider", exact: true }).click();
    await expect(noJs).toHaveURL(/\/stocks\?notice=receipt_imported&added=3&merged=0$/);
    await context.close();
  });
});

test.describe("Stocks — le type d'article des lignes du ticket (#1136)", () => {
  /** The article named `name` on its page: « Ingrédient : … ». */
  async function expectIngredient(page: Page, name: string, label: string): Promise<void> {
    await page.goto("/stocks");
    await page.getByRole("link", { name, exact: true }).click();
    await expect(page.getByRole("heading", { name })).toBeVisible();
    await expect(page.getByText(`Ingrédient : ${label}`)).toBeVisible();
  }

  test("a type proposed, another chosen, « Non alimentaire » on the line added, imported", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-receipt-type");
    await createGroup(page, "Foyer Types Ticket");
    await readTicket(page, "receipt.png", false);

    // Closed, the type follows the place; open, the field holds it and
    // says where it comes from.
    const lait = reviewLine(page, "Lait demi ecreme");
    await expect(lait.locator("summary")).toContainText("Frigo · Laits demi-écrémés");
    await lait.locator("summary").click();
    const laitType = lait.getByRole("combobox", { name: "Type d'article", exact: true });
    await expect(laitType).toHaveValue("Laits demi-écrémés");
    await expect(
      lait.getByText(
        "Proposé d'après la reconnaissance du ticket (« Laits demi-écrémés ») : vérifiez-le, vous pouvez le modifier.",
      ),
    ).toBeVisible();
    await expect(lait.getByText("Lu sur le ticket : LAIT DEMI ECREME 1L", { exact: true })).toBeVisible();

    // Another line's type changed, searched as one types.
    const yaourt = reviewLine(page, "Yaourt nature");
    await yaourt.locator("summary").click();
    const yaourtType = yaourt.getByRole("combobox", { name: "Type d'article", exact: true });
    await yaourtType.fill("crèmes épai");
    const list = yaourt.getByRole("listbox", { name: "Types d'article" });
    await list.getByRole("option", { name: "Crèmes épaisses", exact: true }).click();
    await expect(yaourtType).toHaveValue("Crèmes épaisses");
    await expect(yaourtType).toHaveClass(/picked/);
    // The note no longer holds once the type is changed.
    await expect(yaourt.locator("[data-type-note]")).toBeHidden();

    // The line added by hand: no type to begin with; its name typed
    // proposes « Non alimentaire », nothing being recognised in it (#1138),
    // to be confirmed.
    await page.getByText("Ajouter une ligne manquante").click();
    const addName = page.locator('input[name="name.new"]');
    await addName.fill("Lessive");
    const add = page.locator("details[data-review-add]");
    const addType = add.getByRole("combobox", { name: "Type d'article", exact: true });
    await expect(addType).toHaveValue("");
    await addName.blur();
    await expect(addType).toHaveValue("Non alimentaire");
    await expect(add.locator("[data-type-note]")).toHaveText(/^Aucun type reconnu d'après le nom/);

    await page.getByRole("button", { name: "Valider", exact: true }).click();
    await expect(page).toHaveURL(/\/stocks\?notice=receipt_imported&added=6&merged=0$/);
    await expectIngredient(page, "Lait demi ecreme", "Laits demi-écrémés");
    await expectIngredient(page, "Yaourt nature", "Crèmes épaisses");
    await expectIngredient(page, "Lessive", "Non alimentaire");
  });

  test("« − » on a line not read empties the type of the line added", async ({ page }) => {
    await registerAndLogin(page, "e2e-receipt-type-reset");
    await createGroup(page, "Foyer Type Annule");
    await readUnreadable(page, false);

    const add = page.locator("details[data-review-add]");
    const addType = add.getByRole("combobox", { name: "Type d'article", exact: true });
    const addTag = page.locator('input[name="item_type_tag.new"]');
    await page.getByRole("button", { name: "Ajouter la ligne SALADE BATAVIA" }).click();
    await expect(add).toHaveAttribute("open", "");
    await addType.focus();
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");
    await expect(addType).toHaveValue("Non alimentaire");
    await expect(addTag).toHaveValue("non-food");

    // « − » takes the line back: its type goes with it. Closed, the field
    // leaves the accessibility tree: read by its name.
    await page.getByRole("button", { name: "Annuler l'ajout de SALADE BATAVIA" }).click();
    await expect(add).not.toHaveAttribute("open", "");
    await expect(page.locator('input[name="item_type.new"]')).toHaveValue("");
    await expect(addTag).toHaveValue("");
  });

  test("without JavaScript, a type no type bears comes back in error, then « non alimentaire » is honoured", async ({
    page,
    browser,
  }) => {
    await registerAndLogin(page, "e2e-receipt-type-nojs");
    await createGroup(page, "Foyer Types Sans Script");
    const context = await browser.newContext({
      javaScriptEnabled: false,
      storageState: await page.context().storageState(),
    });
    const noJs = await context.newPage();
    await readTicket(noJs, "receipt-text.pdf", false);

    const cafe = reviewLine(noJs, "Cafe moulu");
    await cafe.locator("summary").click();
    const field = cafe.getByRole("combobox", { name: "Type d'article", exact: true });
    await field.fill("xyzzy");
    await noJs.getByRole("button", { name: "Valider", exact: true }).click();

    await expect(noJs.getByRole("alert")).toContainText("corrigez les lignes signalées");
    const again = reviewLine(noJs, "Cafe moulu");
    await expect(again.locator("summary")).toContainText("À corriger");
    await expect(
      again.getByText("Ce type n'existe pas. Choisissez-en un dans la liste, ou videz le champ."),
    ).toBeVisible();
    const fieldAgain = again.getByRole("combobox", { name: "Type d'article", exact: true });
    await expect(fieldAgain).toHaveValue("xyzzy");
    await fieldAgain.fill("non alimentaire");
    await noJs.getByRole("button", { name: "Valider", exact: true }).click();

    await expect(noJs).toHaveURL(/\/stocks\?notice=receipt_imported&added=5&merged=0$/);
    await expectIngredient(noJs, "Cafe moulu", "Non alimentaire");
    await context.close();
  });
});

test.describe("Budget — le ticket comme justificatif (#1045)", () => {
  test("an expense imported from a ticket opens the ticket's file", async ({ page }) => {
    await registerAndLogin(page, "e2e-receipt-proof");
    await createGroup(page, "Foyer Justificatif");
    await readTicket(page, "receipt.png", true);
    await page.getByRole("button", { name: "Valider", exact: true }).click();
    await expect(page).toHaveURL(/\/stocks\?notice=receipt_imported/);

    // In the budget, each expense of the ticket says so.
    await page.goto("/budget?month=2026-11");
    const lait = page.locator("li.list-row", { hasText: "Lait demi ecreme" });
    await expect(lait.locator(".badge", { hasText: "Ticket" })).toBeVisible();
    await lait.getByRole("link", { name: "Modifier" }).click();

    const card = page.getByRole("region", { name: "Justificatif" });
    await expect(card).toBeVisible();
    await expect(card.getByText("Ticket du 28/11/2026 · SUPERMARCHE DU CENTRE")).toBeVisible();
    // The ticket's other expenses, each a way to its own screen.
    await card.getByText("Les 4 autres dépenses de ce ticket").click();
    await expect(card.getByRole("link", { name: "Pommes golden" })).toBeVisible();
    // Not its last expense: no word of the file going with it.
    await expect(page.getByText("C'est la dernière dépense liée à ce ticket")).toHaveCount(0);

    // « Ouvrir le ticket » opens the file in a tab of its own, from this
    // origin, of the type it was stored under.
    const open = card.getByRole("link", { name: "Ouvrir le ticket", exact: true });
    const [tab] = await Promise.all([page.waitForEvent("popup"), open.click()]);
    await tab.waitForLoadState();
    expect(tab.url()).toMatch(/\/budget\/[0-9a-f-]{36}\/receipt$/);
    const file = await page.request.get((await open.getAttribute("href"))!);
    expect(file.status()).toBe(200);
    expect(file.headers()["content-type"]).toBe("image/png");
    expect((await file.body()).equals(fixture("receipt.png"))).toBe(true);
    // The picture shown on the card is the same file.
    await expect(card.locator(".thumb img")).toHaveJSProperty("complete", true);
    expect(await card.locator(".thumb img").evaluate((img: HTMLImageElement) => img.naturalWidth)).toBeGreaterThan(0);
  });
});
