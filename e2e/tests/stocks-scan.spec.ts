import { chromium, expect, Page, test } from "@playwright/test";
import { writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { crc32, deflateSync } from "node:zlib";
import { parisDay } from "../lib/dates";
import { fetchVerificationToken } from "../lib/db";

// Issue #402 — scanning an article's barcode on /stocks/new. The photo is a
// plain multipart form, decoded by apps/web; the code goes to apps/api,
// which asks Open Food Facts — here the stack's stand-in
// (e2e/scripts/off-stub.ts, `OPENFOODFACTS_BASE_URL`), which knows KNOWN
// and answers 404 for anything else. No test reaches the real service.
//
// The camera itself is the browser's: what is tested is the photo it would
// hand over, drawn here as a PNG. Issue #403 adds the GS1 2D codes, whose
// decoding apps/web's unit tests cover: here, the string one decodes to.
// Issue #404 adds the date a known product's category proposes, and the
// "+3 j / +1 sem. / +1 mois" shortcuts the script puts next to the field.
// Issue #782: the lookup writes in apps/api (the Open Food Facts cache, the
// throttle's counters), so it runs on a POST only; `?scan=` on a GET only
// puts the code back in the field.
// Issue #807: « Scanner en direct » reads the camera's preview in the page.
// Chromium's fake camera plays a video of a code drawn here; the headless
// Linux build has no `BarcodeDetector`, so the vendored zxing-wasm reads it.
// Issue #1135: a known product pre-fills the article's type.

function uniqueEmail(prefix: string): string {
  return `${prefix}-${Date.now()}-${Math.floor(Math.random() * 1e6)}@example.test`;
}

const PASSWORD = "e2e-scan-password-1";

/** In the stand-in, as "Pâte à tartiner", 400 g. */
const KNOWN = "3017620422003";
/** Unknown to the stand-in. */
const UNKNOWN = "4006381333931";
const WEIGHED = "2123456012347";
/** In the stand-in, as "Yaourt nature", category `en:yogurts` (21 days). */
const YOGURT = "3033490001063";

/** An 8-bit greyscale PNG of `rows` (0 = black, 255 = white). */
function png(width: number, height: number, pixel: (x: number, y: number) => number): Buffer {
  const raw = Buffer.alloc((width + 1) * height);
  for (let y = 0; y < height; y++) {
    raw[y * (width + 1)] = 0; // filter: none
    for (let x = 0; x < width; x++) raw[y * (width + 1) + 1 + x] = pixel(x, y);
  }
  const chunk = (type: string, data: Buffer): Buffer => {
    const length = Buffer.alloc(4);
    length.writeUInt32BE(data.length);
    const body = Buffer.concat([Buffer.from(type, "ascii"), data]);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(crc32(body));
    return Buffer.concat([length, body, crc]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 0; // greyscale
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(raw)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

/** The modules of an EAN-13: start guard, six digits in the L/G parity the
 *  first digit sets, centre guard, six in R, end guard ("1" = a bar). */
function ean13Bits(digits: string): string {
  const L = ["0001101", "0011001", "0010011", "0111101", "0100011", "0110001", "0101111", "0111011", "0110111", "0001011"];
  const G = ["0100111", "0110011", "0011011", "0100001", "0011101", "0111001", "0000101", "0010001", "0001001", "0010111"];
  const R = ["1110010", "1100110", "1101100", "1000010", "1011100", "1001110", "1010000", "1000100", "1001000", "1110100"];
  const PARITY = ["LLLLLL", "LLGLGG", "LLGGLG", "LLGGGL", "LGLLGG", "LGGLLG", "LGGGLL", "LGLGLG", "LGLGGL", "LGGLGL"];
  const d = digits.split("").map(Number);
  let bits = "101";
  for (let i = 1; i <= 6; i++) bits += (PARITY[d[0]][i - 1] === "L" ? L : G)[d[i]];
  bits += "01010";
  for (let i = 7; i <= 12; i++) bits += R[d[i]];
  bits += "101";
  return bits;
}

/** A photo of an EAN-13, with its quiet zones. */
function ean13Photo(digits: string): Buffer {
  const bits = ean13Bits(digits);
  const module = 4;
  const quiet = 15 * module;
  return png(bits.length * module + 2 * quiet, 240, (x, y) => {
    const bar = Math.floor((x - quiet) / module);
    const dark = y >= 20 && y < 220 && x >= quiet && bar < bits.length && bits[bar] === "1";
    return dark ? 0 : 255;
  });
}

const BLANK_PHOTO = png(640, 480, () => 255);

/** A Y4M video (4:2:0, one frame, which Chromium loops) of an EAN-13 in
 *  the middle of a white 640 × 480 picture: the fake camera's file. */
function ean13Video(digits: string): string {
  const bits = ean13Bits(digits);
  const [width, height, module] = [640, 480, 4];
  const left = (width - bits.length * module) / 2;
  const luma = Buffer.alloc(width * height);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const bar = Math.floor((x - left) / module);
      const dark = y >= 140 && y < 340 && x >= left && bar < bits.length && bits[bar] === "1";
      luma[y * width + x] = dark ? 16 : 235;
    }
  }
  const chroma = Buffer.alloc((width / 2) * (height / 2) * 2, 128);
  const file = join(tmpdir(), `e2e-ean13-${digits}.y4m`);
  writeFileSync(
    file,
    Buffer.concat([
      Buffer.from(`YUV4MPEG2 W${width} H${height} F10:1 Ip A1:1 C420jpeg\nFRAME\n`, "ascii"),
      luma,
      chroma,
    ]),
  );
  return file;
}

async function registerAndLogin(page: Page, prefix: string): Promise<void> {
  const email = uniqueEmail(prefix);
  await page.goto("/register");
  await page.getByLabel("Email").fill(email);
  await page.getByLabel("Nom affiché").fill("Scan User");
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

/** Looks `raw` up as the "Code-barres" field does: the page's GET puts it
 *  in the field, "Chercher le produit" sends it by POST. */
async function scan(page: Page, raw: string): Promise<void> {
  await page.goto(`/stocks/new?scan=${encodeURIComponent(raw)}`);
  await expect(page.getByLabel("Code-barres")).toHaveValue(raw);
  await page.getByRole("button", { name: "Chercher le produit" }).click();
  await expect(page).toHaveURL(/\/stocks\/new\/scan$/);
}

test.describe("Stocks — barcode scan", () => {
  test("a photo of a known code pre-fills the form, and scanning it again adds one", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-scan-known");
    await createGroup(page, "Famille Scan");

    // With JavaScript, choosing the photo sends it (`data-submit-on-change`).
    await page.goto("/stocks/new");
    await page.getByLabel("Photographier le code").setInputFiles({
      name: "code.png",
      mimeType: "image/png",
      buffer: ean13Photo(KNOWN),
    });
    await expect(page).toHaveURL(/\/stocks\/new\/photo$/);
    await expect(page.getByText("Produit trouvé")).toBeVisible();
    await expect(page.getByLabel("Nom")).toHaveValue("Pâte à tartiner");
    // The pack size, « 400 g », read as the quantity and the unit (#805).
    await expect(page.getByLabel("Quantité")).toHaveValue("400");
    await expect(page.getByLabel("Unité", { exact: true })).toHaveValue("g");
    await expect(page.getByText(`Code-barres associé : ${KNOWN}`)).toBeVisible();
    await expect(page.getByText("Données produits : Open Food Facts, ODbL.")).toBeVisible();
    await page.getByRole("button", { name: "Ajouter l'article" }).click();
    await expect(page).toHaveURL(/\/stocks\?notice=item_created$/);

    // The same code again: the article already in stock, and one more
    // pack, « +400 g » — the size Open Food Facts gave, from the cache the
    // first scan filled (#807), not one gram.
    await scan(page, KNOWN);
    await expect(page.getByRole("heading", { name: "Déjà en stock" })).toBeVisible();
    await expect(page.getByText("Déjà en stock : Pâte à tartiner (400 g)")).toBeVisible();
    await page.getByRole("button", { name: "+400 g" }).click();
    await expect(page).toHaveURL(/\/stocks\/[0-9a-f-]+\?notice=quantity_adjusted$/);
    await expect(page.getByText("Quantité : 800 g", { exact: true })).toBeVisible();

    // "Créer quand même un autre article": the form, without the code.
    await scan(page, KNOWN);
    await page.getByRole("button", { name: "Créer quand même un autre article" }).click();
    await expect(page.getByLabel("Nom")).toHaveValue("Pâte à tartiner");
    await expect(page.getByText("Cet article ne portera pas le code-barres")).toBeVisible();
    await expect(page.getByText("Code-barres associé")).toHaveCount(0);
  });

  test("a photo with no readable code offers to scan again, not the article form", async ({
    page,
  }) => {
    await registerAndLogin(page, "e2e-scan-blurred");
    await createGroup(page, "Famille Floue");

    await page.goto("/stocks/new");
    await page.getByLabel("Photographier le code").setInputFiles({
      name: "flou.png",
      mimeType: "image/png",
      buffer: BLANK_PHOTO,
    });
    await expect(page).toHaveURL(/\/stocks\/new\?photo=unreadable$/);
    await expect(page.getByText("Aucun code-barres n'a pu être lu sur la photo")).toBeVisible();
    await expect(page.getByLabel("Nom")).toHaveCount(0);
    await expect(page.getByRole("link", { name: "Saisir l'article sans code-barres" })).toBeVisible();

    // Taking the photo again, readable this time, relaunches the scan.
    await page.getByLabel("Photographier le code").setInputFiles({
      name: "net.png",
      mimeType: "image/png",
      buffer: ean13Photo(KNOWN),
    });
    await expect(page).toHaveURL(/\/stocks\/new\/photo$/);
    await expect(page.getByLabel("Nom")).toHaveValue("Pâte à tartiner");

    // Or the digits, typed: the scan runs on them.
    await page.goto("/stocks/new?photo=unreadable");
    await page.getByLabel("Code-barres").fill(UNKNOWN);
    await page.getByRole("button", { name: "Chercher le produit" }).click();
    await expect(page.getByText("Aucune fiche produit pour ce code")).toBeVisible();
    await expect(page.getByText(`Code-barres associé : ${UNKNOWN}`)).toBeVisible();
  });

  test("a store's weighing label gets the manual form with its code", async ({ page }) => {
    await registerAndLogin(page, "e2e-scan-weighed");
    await createGroup(page, "Famille Pesée");

    await scan(page, WEIGHED);
    await expect(page.getByText("Étiquette de pesée du magasin")).toBeVisible();
    await expect(page.getByLabel("Nom")).toHaveValue("");
    await expect(page.getByText(`Code-barres associé : ${WEIGHED}`)).toBeVisible();
    await expect(page.getByText("Données produits")).toHaveCount(0);
  });

  test("a GS1 code's date pre-fills the form, then a sooner one is proposed", async ({ page }) => {
    await registerAndLogin(page, "e2e-scan-gs1");
    await createGroup(page, "Famille Datamatrix");

    // (01) KNOWN as a GTIN-14, (10) a lot ended by FNC1 (ASCII 29), (17)
    // 2027-01-31: what a GS1 DataMatrix decodes to (#403).
    const gs1 = (yymmdd: string) => `010301762042200310LOT-42\u001d17${yymmdd}`;
    await scan(page, gs1("270131"));
    await expect(page.getByText("Produit trouvé")).toBeVisible();
    await expect(page.getByLabel("Nom")).toHaveValue("Pâte à tartiner");
    await expect(page.getByText(`Code-barres associé : ${KNOWN}`)).toBeVisible();
    await expect(page.getByLabel(/^Date de péremption/)).toHaveValue("2027-01-31");
    await expect(page.getByText("Lue sur le code")).toBeVisible();
    // The member may correct it before saving.
    await page.getByLabel(/^Date de péremption/).fill("2027-01-30");
    await page.getByRole("button", { name: "Ajouter l'article" }).click();
    await expect(page).toHaveURL(/\/stocks\?notice=item_created$/);

    // The same product, a sooner date: proposed, not written.
    await scan(page, gs1("270115"));
    await expect(page.getByRole("heading", { name: "Déjà en stock" })).toBeVisible();
    await expect(
      page.getByText(
        "Date de péremption lue sur le code : 15/01/2027, plus proche que celle de l'article (30/01/2027).",
      ),
    ).toBeVisible();
    await page.getByRole("link", { name: "Mettre cette date sur l'article" }).click();
    await expect(page).toHaveURL(/\/stocks\/[0-9a-f-]+\/edit\?expires_on=2027-01-15$/);
    await expect(page.getByLabel(/^Date de péremption/)).toHaveValue("2027-01-15");
    await expect(page.getByText("Lue sur le code")).toBeVisible();
    await page.getByRole("button", { name: "Enregistrer" }).click();
    await expect(page.getByText("Article mis à jour.")).toBeVisible();
    await expect(page.getByText("Péremption : 15/01/2027")).toBeVisible();
  });

  test("a known category proposes a date, and a shortcut replaces it", async ({ page }) => {
    await registerAndLogin(page, "e2e-scan-category");
    await createGroup(page, "Famille Yaourt");

    // apps/api counts from the Paris day of the scan.
    await scan(page, YOGURT);
    await expect(page.getByText("Produit trouvé")).toBeVisible();
    await expect(page.getByLabel("Nom")).toHaveValue("Yaourt nature");
    await expect(page.getByLabel(/^Date de péremption/)).toHaveValue(parisDay(21));
    await expect(page.getByText("Proposée d'après la catégorie « Yaourts »")).toBeVisible();
    // #1135: the type, pre-filled with the category recognized.
    await expect(page.getByRole("combobox", { name: "Type d'article" })).toHaveValue("Yaourts");
    await expect(page.getByText("Reconnu d'après le code-barres")).toBeVisible();

    // "+1 sem." counts from the browser's own day.
    const inAWeek = await page.evaluate(() => {
      const d = new Date();
      const later = new Date(d.getFullYear(), d.getMonth(), d.getDate() + 7);
      const pad = (n: number) => String(n).padStart(2, "0");
      return `${later.getFullYear()}-${pad(later.getMonth() + 1)}-${pad(later.getDate())}`;
    });
    await page.getByRole("button", { name: "+1 sem." }).click();
    await expect(page.getByLabel(/^Date de péremption/)).toHaveValue(inAWeek);
    // Nothing is written until the form is sent.
    await page.getByRole("button", { name: "Ajouter l'article" }).click();
    await expect(page).toHaveURL(/\/stocks\?notice=item_created$/);
    await page.getByRole("link", { name: /Yaourt nature/ }).click();
    const [y, m, d] = inAWeek.split("-");
    await expect(page.getByText(`Péremption : ${d}/${m}/${y}`)).toBeVisible();
  });

  test("a string that is not a barcode gets the manual form and a message", async ({ page }) => {
    await registerAndLogin(page, "e2e-scan-invalid");
    await createGroup(page, "Famille Invalide");

    await scan(page, "12345");
    await expect(page.getByText("Ce code-barres n'est pas reconnu")).toBeVisible();
    await expect(page.getByLabel("Code-barres")).toHaveValue("12345");
    await expect(page.getByText("Code-barres associé")).toHaveCount(0);
  });

  test("a GET with a code only puts it in the field", async ({ page }) => {
    await registerAndLogin(page, "e2e-scan-get");
    await createGroup(page, "Famille Lecture");

    // No lookup on a GET (#782): no product, no notice, the manual form.
    await page.goto(`/stocks/new?scan=${KNOWN}`);
    await expect(page.getByLabel("Code-barres")).toHaveValue(KNOWN);
    await expect(page.getByText("Produit trouvé")).toHaveCount(0);
    await expect(page.getByLabel("Nom")).toHaveValue("");
    await expect(page.getByText("Code-barres associé")).toHaveCount(0);
  });
});

test.describe("Stocks — barcode scan without JavaScript", () => {
  test.use({ javaScriptEnabled: false });

  test("the photo form and the Code-barres field both work, up to the +1", async ({ page }) => {
    await registerAndLogin(page, "e2e-scan-nojs");
    await createGroup(page, "Famille Sans JS");

    // No live scan without its script (#807): the block stays `hidden`.
    await page.goto("/stocks/new");
    await expect(page.getByRole("button", { name: "Scanner en direct" })).toBeHidden();

    // The photo, sent by its button.
    await page.goto("/stocks/new");
    await page.getByLabel("Photographier le code").setInputFiles({
      name: "code.png",
      mimeType: "image/png",
      buffer: ean13Photo(KNOWN),
    });
    await page.getByRole("button", { name: "Scanner" }).click();
    await expect(page.getByLabel("Nom")).toHaveValue("Pâte à tartiner");

    // The digits, typed, for a product the stand-in does not know.
    await page.goto("/stocks/new");
    await page.getByLabel("Code-barres").fill(UNKNOWN);
    await page.getByRole("button", { name: "Chercher le produit" }).click();
    await expect(page).toHaveURL(/\/stocks\/new\/scan$/);
    await expect(page.getByText("Aucune fiche produit pour ce code")).toBeVisible();
    await page.getByLabel("Nom").fill("Surligneurs");
    await page.getByRole("button", { name: "Ajouter l'article" }).click();
    // No category for a scanned article (#904): its page asks which
    // ingredient it is, instead of the list.
    await expect(page).toHaveURL(/\/stocks\/[0-9a-f-]+\?notice=item_created$/);
    await expect(page.getByText("Article ajouté au stock.")).toBeVisible();
    await expect(page.getByText("Cet article ne compte pour aucune recette.")).toBeVisible();

    await page.goto("/stocks/new");
    await page.getByLabel("Code-barres").fill(UNKNOWN);
    await page.getByRole("button", { name: "Chercher le produit" }).click();
    await expect(page.getByText("Déjà en stock : Surligneurs (1)")).toBeVisible();
    await page.getByRole("button", { name: "+1" }).click();
    await expect(page.getByText("Quantité : 2", { exact: true })).toBeVisible();
  });

  test("a proposed date has no shortcut, nothing is written before sending, a typed date is saved", async ({ page }) => {
    await registerAndLogin(page, "e2e-scan-nojs-date");
    await createGroup(page, "Famille Sans Raccourci");

    // A known category: the date is proposed, with its mention, and no
    // shortcut is put next to it.
    await scan(page, YOGURT);
    await expect(page.getByLabel(/^Date de péremption/)).toHaveValue(parisDay(21));
    await expect(page.getByText("Proposée d'après la catégorie « Yaourts »")).toBeVisible();
    await expect(page.getByRole("button", { name: "+1 sem." })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "+3 j" })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "+1 mois" })).toHaveCount(0);

    // Nothing is in stock until the form is sent: the scan wrote nothing.
    const stock = await page.context().newPage();
    await stock.goto("/stocks");
    await expect(stock.getByText("Yaourt nature")).toHaveCount(0);
    await stock.close();

    // The member types another date by hand; it is the one saved.
    await page.getByLabel(/^Date de péremption/).fill("2027-02-01");
    await page.getByRole("button", { name: "Ajouter l'article" }).click();
    await expect(page).toHaveURL(/\/stocks\?notice=item_created$/);
    await page.getByRole("link", { name: /Yaourt nature/ }).click();
    await expect(page.getByText("Péremption : 01/02/2027")).toBeVisible();
  });
});

test.describe("Stocks — live scan with a camera showing a code", () => {
  // Chromium's fake camera is a launch argument: a browser of this test's
  // own, rather than `test.use({ launchOptions })`, which would need a
  // worker of its own.
  test("a code in front of the camera fills the form with no other press, and the camera stops", async ({
    browserName,
  }, testInfo) => {
    test.skip(browserName !== "chromium", "Chromium's fake camera");
    const browser = await chromium.launch({
      channel: testInfo.project.use.channel,
      args: [
        "--use-fake-ui-for-media-stream",
        "--use-fake-device-for-media-stream",
        `--use-file-for-fake-video-capture=${ean13Video(KNOWN)}`,
      ],
    });
    const { baseURL, contextOptions, ignoreHTTPSErrors } = testInfo.project.use;
    const context = await browser.newContext({
      ...contextOptions,
      baseURL,
      ignoreHTTPSErrors,
      permissions: ["camera"],
    });
    const page = await context.newPage();
    try {
      await liveScanOfAKnownCode(page);
    } finally {
      await browser.close();
    }
  });
});

async function liveScanOfAKnownCode(page: Page): Promise<void> {
  await registerAndLogin(page, "e2e-live-scan");
  await createGroup(page, "Famille Direct");

  // Every track stopped leaves a mark that outlives the page.
  await page.addInitScript(() => {
    const stop = MediaStreamTrack.prototype.stop;
    MediaStreamTrack.prototype.stop = function () {
      sessionStorage.setItem("tracks-stopped", String(Number(sessionStorage.getItem("tracks-stopped") ?? 0) + 1));
      return stop.call(this);
    };
  });
  await page.goto("/stocks/new");
  // The decoder, instantiated from its fingerprinted address (#806).
  const wasm = page.waitForResponse((r) => /\/assets\/zxing-reader-[0-9a-f]{16}\.wasm$/.test(r.url()));
  await page.getByRole("button", { name: "Scanner en direct" }).click();
  const decoder = await wasm;
  expect(decoder.status()).toBe(200);
  expect(decoder.headers()["content-type"]).toBe("application/wasm");

  await expect(page).toHaveURL(/\/stocks\/new\/scan$/, { timeout: 15_000 });
  await expect(page.getByText("Produit trouvé")).toBeVisible();
  await expect(page.getByLabel("Nom")).toHaveValue("Pâte à tartiner");
  await expect(page.getByText(`Code-barres associé : ${KNOWN}`)).toBeVisible();
  expect(Number(await page.evaluate(() => sessionStorage.getItem("tracks-stopped")))).toBeGreaterThan(0);
}

test.describe("Stocks — live scan, refused or stopped", () => {
  test("a refused camera says so, and the photo and the typed code stay", async ({ page }) => {
    await registerAndLogin(page, "e2e-live-refused");
    await createGroup(page, "Famille Refus");

    await page.addInitScript(() => {
      navigator.mediaDevices.getUserMedia = () =>
        Promise.reject(new DOMException("refused", "NotAllowedError"));
    });
    await page.goto("/stocks/new");
    // The empty status region leaves no band under the button.
    const status = page.locator("[data-live-status]");
    const height = async () => (await status.boundingBox())?.height ?? 0;
    await expect(page.getByRole("button", { name: "Scanner en direct" })).toBeVisible();
    expect(await height()).toBe(0);
    await page.getByRole("button", { name: "Scanner en direct" }).click();
    const alert = page.getByRole("alert").filter({ hasText: "Caméra bloquée." });
    await expect(alert).toBeVisible({ timeout: 15_000 });
    // The button pressed is gone: the focus goes to the one that tries again.
    await expect(alert.getByRole("button", { name: "Réessayer" })).toBeFocused();
    expect(await height()).toBe(0);
    await expect(page.getByRole("button", { name: "Scanner en direct" })).toBeHidden();
    await expect(page.getByLabel("Photographier le code")).toBeVisible();
    await expect(page.getByLabel("Code-barres")).toBeVisible();
    await expect(page).toHaveURL(/\/stocks\/new$/);
  });

  test("Arrêter or Escape stops the camera and gives the focus back", async ({ page }) => {
    await registerAndLogin(page, "e2e-live-stop");
    await createGroup(page, "Famille Arrêt");

    // A camera that shows a white page: nothing to read.
    await page.addInitScript(() => {
      navigator.mediaDevices.getUserMedia = () => {
        const canvas = document.createElement("canvas");
        canvas.width = 320;
        canvas.height = 240;
        const context = canvas.getContext("2d")!;
        context.fillStyle = "white";
        context.fillRect(0, 0, 320, 240);
        const stream = canvas.captureStream(5);
        (window as unknown as { lastStream: MediaStream }).lastStream = stream;
        return Promise.resolve(stream);
      };
    });
    await page.goto("/stocks/new");
    const start = page.getByRole("button", { name: "Scanner en direct" });
    const stop = page.getByRole("button", { name: "Arrêter" });
    const ended = () =>
      page.evaluate(() =>
        (window as unknown as { lastStream: MediaStream }).lastStream
          .getTracks()
          .every((t) => t.readyState === "ended"),
      );

    // While the reader loads, the button says so and keeps the focus.
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    await page.route(/\/assets\/zxing-reader-[0-9a-f]{16}\.wasm$/, async (route) => {
      await held;
      await route.continue();
    });
    await start.click();
    const loading = page.locator(".live-btn");
    await expect(loading).toHaveAttribute("aria-busy", "true");
    await expect(loading).toHaveText("Préparation du lecteur…");
    await expect(loading).toBeFocused();
    expect((await page.locator("[data-live-status]").boundingBox())?.height ?? 0).toBe(0);
    release();
    await expect(page.locator("[data-live-status]")).toHaveText("Placez le code-barres dans le cadre.", { timeout: 15_000 });
    await expect(page.getByLabel("Aperçu de la caméra")).toBeVisible();
    await expect(stop).toBeFocused();
    await stop.click();
    await expect(start).toBeFocused();
    await expect(page.getByLabel("Aperçu de la caméra")).toBeHidden();
    expect(await ended()).toBe(true);

    await start.click();
    await expect(stop).toBeFocused();
    await expect(page.locator("[data-live-status]")).toHaveText("Placez le code-barres dans le cadre.");
    await page.keyboard.press("Escape");
    await expect(start).toBeFocused();
    await expect(page.getByLabel("Aperçu de la caméra")).toBeHidden();
    expect(await ended()).toBe(true);
  });
});
