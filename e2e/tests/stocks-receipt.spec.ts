import { expect, Page, test } from "@playwright/test";
import { readFileSync } from "node:fs";
import { fetchVerificationToken } from "../lib/db";

// Issue #1043 — « Importer un ticket » from the stocks: a till receipt
// chosen as a file or taken as a photo, read by apps/api (#1040) with the
// readers its image carries (Tesseract, poppler: the CI job installs them
// on the runner). The tickets are apps/api's own fixtures, a made-up store
// and five articles. The review of the lines read and their import are
// #1044's: here, reaching the lines read is the end of the road.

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
  await expect(page.getByText("5 lignes lues.")).toBeVisible();
  await expect(page.locator("ul.list > li")).toHaveCount(5);
  await expect(page.locator("ul.list > li").first()).toContainText("Lait demi ecreme");
}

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
    await expect(page.getByText("rien n'a été ajouté au stock ni au budget.")).toBeVisible();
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
    await expect(noJs.getByText("rien n'a été ajouté au stock.")).toBeVisible();
    await context.close();
  });
});
