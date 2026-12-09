import { expect, Page, test } from "@playwright/test";
import { fetchVerificationToken } from "../lib/db";
import { skipMealStart } from "../lib/meal-start";

// Issue #1086: a link touched — a link-button (`a.btn`, the « Ouvrir la
// recette » of the window at a timer's end among them), a tab of the
// navigation, a half of a segment — waits for the next page (`enhance.js`):
// `aria-busy`, the wheel of #778, « Chargement en cours » in a live region,
// no second navigation. The back button (`pageshow`) gives it back, and so
// does the end of a wait that led nowhere (`GIVE_BACK`). Downloads, links to
// another window, anchors and modified clicks never wait.
//
// Each navigation under test is held by `page.route` for a while, then let
// through. While it is held Playwright answers nothing about the page (see
// busy-submit.spec.ts), so the page notes itself (`watch`): 300 ms after
// the click, what its link looks like, then it clicks the link again; the
// next page reads the note from sessionStorage.
//
// The back button has to restore a page from the back/forward cache for
// `pageshow` to have anything to do: as in busy-submit.spec.ts, the full
// Chromium build, without `--disable-back-forward-cache`.
test.use({
  channel: "chromium",
  launchOptions: { ignoreDefaultArgs: ["--disable-back-forward-cache"] },
});

test.beforeEach(async ({ context }) => {
  await skipMealStart(context);
});

const PASSWORD = "e2e-link-busy-password-1";
const PHONE = { width: 390, height: 844 };
const LIVE = "body > [data-link-status]";

async function registerAndLogin(page: Page): Promise<void> {
  const email = `e2e-link-busy-${Date.now()}-${Math.floor(Math.random() * 1e6)}@example.test`;
  await page.goto("/register");
  await page.getByLabel("Email").fill(email);
  await page.getByLabel("Nom affiché").fill("Lien Occupé");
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
  await page.goto("/groups/new");
  await page.getByLabel("Nom du groupe").fill("Famille Liens");
  await page.getByRole("button", { name: "Créer le groupe" }).click();
  await expect(page).toHaveURL(/\/groups\?notice=group_created$/);
}

/**
 * Holds every navigation to a URL that matches until `release` is called,
 * and lets the later ones through; `requests` counts them.
 */
async function holdNavigation(
  page: Page,
  url: RegExp,
): Promise<{ requests: () => number; release: () => Promise<void> }> {
  let count = 0;
  let open!: () => void;
  const gate = new Promise<void>((resolve) => (open = resolve));
  await page.route(url, async (route, request) => {
    if (!request.isNavigationRequest()) return route.fallback();
    count += 1;
    await gate;
    await route.continue();
  });
  return { requests: () => count, release: async () => open() };
}

interface Seen {
  busy: string | null;
  said: string | null;
  label: string;
  pointer: string;
  wheel: string;
}

/**
 * From the next page on: once a link matching `selector` is clicked, the
 * page notes it 300 ms later, then clicks it again.
 */
async function watch(page: Page, selector: string, key: string): Promise<void> {
  await page.addInitScript(
    ([sel, note, live]) => {
      addEventListener(
        "click",
        (event) => {
          const link = (event.target as Element).closest?.(sel) as HTMLAnchorElement | null;
          if (!link || sessionStorage.getItem(note)) return;
          setTimeout(() => {
            sessionStorage.setItem(
              note,
              JSON.stringify({
                busy: link.getAttribute("aria-busy"),
                // The page's live region, or the modal dialog's own.
                said: (link.closest("dialog[open]") ?? document.body).querySelector(live)?.textContent ?? null,
                label: link.textContent,
                pointer: getComputedStyle(link).pointerEvents,
                wheel: getComputedStyle(link, "::before").content,
              }),
            );
            link.click();
          }, 300);
        },
        true,
      );
    },
    [selector, key, ":scope > [data-link-status]"],
  );
}

async function seen(page: Page, key: string): Promise<Seen | null> {
  return page.evaluate((note) => JSON.parse(sessionStorage.getItem(note) ?? "null"), key);
}

/** Whether the page in view came out of the back/forward cache. */
async function noteRestored(page: Page): Promise<void> {
  await page.addInitScript(() => {
    addEventListener("pageshow", (event) => {
      (window as unknown as { restored: boolean }).restored = event.persisted;
    });
  });
}

function restored(page: Page) {
  return page.evaluate(() => (window as unknown as { restored?: boolean }).restored);
}

/** WCAG contrast ratio of two computed `rgb(…)` colours. */
function contrast(a: string, b: string): number {
  const luminance = (css: string) => {
    const [r, g, bl] = (css.match(/[\d.]+/g) ?? []).slice(0, 3).map(Number);
    const lin = (c: number) => {
      const s = c / 255;
      return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
    };
    return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(bl);
  };
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

test("a tab: it waits for its page, is not followed twice, and the back button gives it back", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await registerAndLogin(page);
  const nav = page.getByRole("navigation", { name: "Navigation principale" });
  await noteRestored(page);
  await watch(page, 'nav.tabs a[href="/agenda"]', "link-busy-tab");
  await page.goto("/");
  const tab = nav.getByRole("link", { name: "Agenda", exact: true });
  await expect(tab).not.toHaveAttribute("aria-busy");
  await expect(page.locator(LIVE)).toHaveText("");

  const held = await holdNavigation(page, /\/agenda$/);
  // Not awaited: the click waits for the navigation, which waits for us.
  const click = tab.click();
  await expect.poll(() => held.requests()).toBe(1);
  await page.waitForTimeout(1000);
  await held.release();
  await click;
  await expect(page).toHaveURL(/\/agenda$/);

  // Waiting, said, its label kept, the wheel drawn, out of the pointer's
  // way; and the second click did not navigate again.
  expect(await seen(page, "link-busy-tab")).toEqual({
    busy: "true",
    said: "Chargement en cours",
    label: "Agenda",
    pointer: "none",
    wheel: '""',
  });
  expect(held.requests()).toBe(1);

  // Back: the home comes out of the cache as it was left, and `pageshow`
  // gives the tab back.
  // `commit`: a page restored from the cache fires no `load` again.
  await page.goBack({ waitUntil: "commit" });
  await expect(page).toHaveURL(/\/$/);
  await expect.poll(() => restored(page)).toBe(true);
  await expect(tab).not.toHaveAttribute("aria-busy");
  await expect(page.locator(LIVE)).toHaveText("");
});

// Issue #1100: the page's region, a `<p>` the script appends to `<body>`,
// sits out of the flow, but at its static place under the content: the
// `<p>`'s margin and its own box made the page 17 px taller at 1280 px.
// A viewport lower than the page, so that the page scrolls and its height
// is the content's.
test("the page's live region adds nothing to the height of the page", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 400 });
  await registerAndLogin(page);
  for (const path of ["/", "/stocks"]) {
    await page.goto(path);
    const heights = await page.evaluate((live) => {
      const region = document.querySelector(live)!;
      const height = () => document.documentElement.scrollHeight;
      region.remove();
      const without = height();
      document.body.appendChild(region);
      return { without, with: height() };
    }, LIVE);
    expect(heights.without, path).toBeGreaterThan(400);
    expect(heights.with, path).toBe(heights.without);
  }
});

const GRATIN = "ef5a0c8e-b6d9-4c62-9051-0ebbcd646b24";

/** A timer ended a second ago, kept as the Cuisiner page keeps it. */
async function endedTimer(page: Page): Promise<void> {
  await page.evaluate((recipe) => {
    localStorage.setItem(
      `mhome.cuisine.${recipe}`,
      JSON.stringify({
        at: Date.now() - 1_000,
        step: 0,
        title: "Gratin dauphinois",
        url: `/recipes/${recipe}/cook`,
        timers: [{ id: "t1", what: "Étape 4 · 1 h", end: Date.now() - 1_000, left: 0, done: false }],
      }),
    );
  }, GRATIN);
}

test("« Ouvrir la recette » of a timer's end: it waits, then the back button gives it back", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await registerAndLogin(page);
  await endedTimer(page);
  await noteRestored(page);
  await watch(page, "dialog.fin a.btn", "link-busy-fin");
  await page.goto("/");
  const done = page.getByRole("dialog", { name: "Gratin dauphinois" });
  await expect(done).toBeVisible();
  const open = done.getByRole("link", { name: "Ouvrir la recette" });
  await expect(open).not.toHaveAttribute("aria-busy");

  const held = await holdNavigation(page, /\/cook$/);
  const click = open.click();
  await expect.poll(() => held.requests()).toBe(1);
  await page.waitForTimeout(1000);
  await held.release();
  await click;
  await expect(page).toHaveURL(new RegExp(`/recipes/${GRATIN}/cook$`));
  expect(await seen(page, "link-busy-fin")).toEqual({
    busy: "true",
    said: "Chargement en cours",
    label: "Ouvrir la recette",
    pointer: "none",
    wheel: '""',
  });
  expect(held.requests()).toBe(1);

  await page.goBack({ waitUntil: "commit" });
  await expect(page).toHaveURL(/\/$/);
  await expect.poll(() => restored(page)).toBe(true);
  await expect(page.locator("dialog.fin a.btn")).not.toHaveAttribute("aria-busy");
  await expect(page.locator("dialog.fin > [data-link-status]")).toHaveText("");
});

test("« Ouvrir la recette »: « Chargement en cours » reaches the accessibility tree past the modal", async ({
  page,
}) => {
  await page.setViewportSize(PHONE);
  await registerAndLogin(page);
  await endedTimer(page);
  await page.goto("/");
  const done = page.getByRole("dialog", { name: "Gratin dauphinois" });
  await expect(done).toBeVisible();
  // Every click from here on is decided by `enhance.js`, then stopped: the
  // page stays, the link waits.
  await page.evaluate(() => addEventListener("click", (event) => event.preventDefault()));
  const open = done.getByRole("link", { name: "Ouvrir la recette" });
  await open.click();
  await expect(open).toHaveAttribute("aria-busy", "true");
  await expect(done.locator("> [data-link-status]")).toHaveText("Chargement en cours");

  // What a screen reader is given: `showModal` leaves only the dialog in
  // the tree. The page's own region is out of it, the dialog's is a
  // status that says it.
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Accessibility.enable");
  const exposed = async (selector: string) => {
    const { root } = await cdp.send("DOM.getDocument", { depth: 0 });
    const { nodeId } = await cdp.send("DOM.querySelector", { nodeId: root.nodeId, selector });
    const { node } = await cdp.send("DOM.describeNode", { nodeId });
    const { nodes } = await cdp.send("Accessibility.getPartialAXTree", { nodeId, fetchRelatives: true });
    const own = nodes.find((ax) => ax.backendDOMNodeId === node.backendNodeId)!;
    const said = nodes
      .filter((ax) => ax.parentId === own.nodeId && !ax.ignored)
      .map((ax) => ax.name?.value)
      .join("");
    return { ignored: own.ignored, role: own.ignored ? null : own.role?.value, said };
  };
  expect((await exposed(LIVE)).ignored).toBe(true);
  expect(await exposed("dialog.fin > [data-link-status]")).toEqual({
    ignored: false,
    role: "status",
    said: "Chargement en cours",
  });
});

test("the Cuisine tab back to the recipe in progress waits as a link does", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await registerAndLogin(page);
  // A recipe being cooked, no timer: the Cuisine tab leads back to it, by
  // script (`cook-watch.js`), which says so with a `leaving` event.
  await page.evaluate((recipe) => {
    localStorage.setItem(
      `mhome.cuisine.${recipe}`,
      JSON.stringify({
        at: Date.now() - 60_000,
        step: 2,
        title: "Gratin dauphinois",
        url: `/recipes/${recipe}/cook`,
        timers: [],
      }),
    );
  }, GRATIN);
  await watch(page, 'nav.tabs a[href="/stocks"]', "link-busy-resume");
  await page.goto("/");
  const tab = page
    .getByRole("navigation", { name: "Navigation principale" })
    .getByRole("link", { name: "Cuisine", exact: true });
  await expect(tab).not.toHaveAttribute("aria-busy");

  const held = await holdNavigation(page, /\/cook$/);
  const click = tab.click();
  await expect.poll(() => held.requests()).toBe(1);
  await page.waitForTimeout(1000);
  await held.release();
  await click;
  await expect(page).toHaveURL(new RegExp(`/recipes/${GRATIN}/cook$`));
  expect(await seen(page, "link-busy-resume")).toEqual({
    busy: "true",
    said: "Chargement en cours",
    label: "Cuisine",
    pointer: "none",
    wheel: '""',
  });
  expect(held.requests()).toBe(1);
});

test("downloads, other windows, anchors, modified clicks and the page itself never wait", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await registerAndLogin(page);
  await page.goto("/account/export");
  // Every click from here on is decided by `enhance.js`, whose listener
  // comes first, then stopped: nothing leaves the page.
  await page.evaluate(() => {
    document.querySelector("main")!.insertAdjacentHTML(
      "beforeend",
      '<p><a class="btn" href="/agenda" download>Fichier</a> <a class="btn" href="/agenda" target="_blank">Ailleurs</a> ' +
        '<a class="btn" href="#main">Ancre</a> <a class="btn" href="/agenda">Agenda ici</a></p>',
    );
    addEventListener("click", (event) => event.preventDefault());
  });
  const main = page.locator("main");
  for (const name of ["Fichier", "Ailleurs", "Ancre", "Télécharger mes données (JSON)"]) {
    const link = main.getByRole("link", { name });
    await link.click();
    await expect(link, name).not.toHaveAttribute("aria-busy");
  }
  const plain = main.getByRole("link", { name: "Agenda ici" });
  for (const modifiers of [["Control"], ["Meta"], ["Shift"], ["Alt"]] as const) {
    await plain.click({ modifiers: [...modifiers] });
    await expect(plain, modifiers[0]).not.toHaveAttribute("aria-busy");
  }
  await expect(page.locator(LIVE)).toHaveText("");

  // The control: the same link, a plain click, waits.
  await plain.click();
  await expect(plain).toHaveAttribute("aria-busy", "true");
  await expect(page.locator(LIVE)).toHaveText("Chargement en cours");

  // The current tab on its own page: nothing else loads, no wheel; the
  // other half of the kitchen segment waits.
  await page.goto("/stocks");
  await page.evaluate(() => addEventListener("click", (event) => event.preventDefault()));
  const nav = page.getByRole("navigation", { name: "Navigation principale" });
  const cuisine = nav.getByRole("link", { name: "Cuisine", exact: true });
  await expect(cuisine).toHaveAttribute("aria-current", "page");
  await cuisine.click();
  await expect(cuisine).not.toHaveAttribute("aria-busy");
  const recipes = page.getByRole("navigation", { name: "Cuisine" }).getByRole("link", { name: "Recettes" });
  await recipes.click();
  await expect(recipes).toHaveAttribute("aria-busy", "true");
});

test("a navigation that does not happen gives the link back", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await registerAndLogin(page);
  await page.goto("/");
  // A « 204 No Content »: the browser stays on the page, and says nothing
  // of it. The link waits, then is given back (`GIVE_BACK`, 10 s).
  await page.route(/\/agenda$/, (route) => route.fulfill({ status: 204 }));
  const tab = page.getByRole("navigation", { name: "Navigation principale" }).getByRole("link", { name: "Agenda" });
  await tab.click();
  await expect(page).toHaveURL(/\/$/);
  await expect(tab).toHaveAttribute("aria-busy", "true");
  await expect(page.locator(LIVE)).toHaveText("Chargement en cours");
  await expect(tab).not.toHaveAttribute("aria-busy", { timeout: 15_000 });
  await expect(page.locator(LIVE)).toHaveText("");
});

test("the wheel: the link's own colour, in place of a tab's icon, both themes, frozen under reduced motion", async ({
  page,
}) => {
  await page.setViewportSize(PHONE);
  await registerAndLogin(page);
  await page.goto("/stocks");
  const nav = page.getByRole("navigation", { name: "Navigation principale" });
  const tab = nav.getByRole("link", { name: "Agenda", exact: true });
  const half = page.getByRole("navigation", { name: "Cuisine" }).getByRole("link", { name: "Recettes" });
  const idle = await tab.boundingBox();
  for (const link of [tab, half]) await link.evaluate((node) => node.setAttribute("aria-busy", "true"));
  const look = (link: typeof tab) =>
    link.evaluate((node) => {
      const before = getComputedStyle(node, "::before");
      const own = getComputedStyle(node);
      let ground = "rgba(0, 0, 0, 0)";
      for (let at: Element | null = node; at && ground === "rgba(0, 0, 0, 0)"; at = at.parentElement) {
        ground = getComputedStyle(at).backgroundColor;
      }
      const first = node.firstElementChild;
      return {
        content: before.content,
        animation: before.animationName,
        size: [before.width, before.height],
        ring: before.borderTopColor,
        text: own.color,
        ground,
        icon: first && first.tagName === "svg" ? getComputedStyle(first).display : null,
        label: node.textContent,
      };
    });
  const grounds = new Set<string>();
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
    const wheel = await look(tab);
    expect(wheel.content).toBe('""');
    expect(wheel.animation).toBe("none");
    // In place of the icon, at its size; the label stays.
    expect(wheel.size).toEqual(["24px", "24px"]);
    expect(wheel.icon).toBe("none");
    expect(wheel.label).toBe("Agenda");
    expect(wheel.ring).toBe(wheel.text);
    expect(contrast(wheel.ring, wheel.ground)).toBeGreaterThanOrEqual(4.5);
    grounds.add(wheel.ground);
    const segment = await look(half);
    expect(segment.content).toBe('""');
    expect(segment.label).toBe("Recettes");
    expect(segment.ring).toBe(segment.text);
    expect(contrast(segment.ring, segment.ground)).toBeGreaterThanOrEqual(4.5);
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: "no-preference" });
    expect((await look(tab)).animation).toBe("busy-spin");
    expect((await look(half)).animation).toBe("busy-spin");
  }
  // Both themes were painted, and the tab kept its box.
  expect(grounds.size).toBe(2);
  expect(await tab.boundingBox()).toEqual(idle);

  // A link-button that leads with an icon: the wheel takes the icon's place
  // and size, so neither the button nor what follows it moves (at 390px,
  // « Ajouter un produit » with one more glyph used to wrap its header).
  const add = page.getByRole("link", { name: "Ajouter un produit" });
  const header = page.locator("main .page-header");
  const glyph = await add.evaluate((node) => {
    const icon = getComputedStyle(node.querySelector(".icon")!);
    return [icon.width, icon.height];
  });
  const at = [await add.boundingBox(), await header.boundingBox()];
  await add.evaluate((node) => node.setAttribute("aria-busy", "true"));
  const busy = await add.evaluate((node) => {
    const before = getComputedStyle(node, "::before");
    return {
      content: before.content,
      size: [before.width, before.height],
      icon: getComputedStyle(node.querySelector(".icon")!).display,
      label: node.textContent,
    };
  });
  expect(busy).toEqual({ content: '""', size: glyph, icon: "none", label: "Ajouter un produit" });
  expect([await add.boundingBox(), await header.boundingBox()]).toEqual(at);
});
