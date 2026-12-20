// L'état occupé d'un lien (#1086) : apps/web/src/enhance.js, chargé par
// toutes les pages. Sa seule décision — ce clic mène-t-il cet onglet à une
// autre page ? — tourne ici dans un contexte `vm` nu, sans `document` :
// rien d'autre du script ne démarre.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const SOURCE = readFileSync(new URL("../../apps/web/src/enhance.js", import.meta.url), "utf8");

function load() {
  const context = vm.createContext({});
  vm.runInContext(SOURCE, context, { filename: "enhance.js" });
  const api = vm.runInContext("MHomeLinkBusy", context);
  assert.ok(api, "the script defines MHomeLinkBusy");
  return api;
}

const L = load();

const HERE = "https://mhome.example/stocks";
const PLAIN = { button: 0, modified: false };

function link(href: string, extra: { target?: string; download?: boolean } = {}) {
  return { href, target: extra.target ?? "", download: extra.download ?? false };
}

test("un lien vers une autre page de cet onglet attend", () => {
  assert.equal(L.waits(link("https://mhome.example/agenda"), PLAIN, HERE), true);
  assert.equal(L.waits(link("https://mhome.example/recipes?tab=mine"), PLAIN, HERE), true);
  // Une ancre d'une autre page : la page change.
  assert.equal(L.waits(link("https://mhome.example/groups/settings#acces"), PLAIN, HERE), true);
  assert.equal(L.waits(link("https://mhome.example/agenda", { target: "_self" }), PLAIN, HERE), true);
  // Un nom de cible se lit sans la casse : `_SELF` est cet onglet.
  assert.equal(L.waits(link("https://mhome.example/agenda", { target: "_SELF" }), PLAIN, HERE), true);
  assert.equal(L.waits(link("https://mhome.example/agenda", { target: "_Self" }), PLAIN, HERE), true);
  // La même adresse, une autre requête : une autre page.
  assert.equal(L.waits(link("https://mhome.example/stocks?filter=low"), PLAIN, HERE), true);
});

test("une ancre de la page, ou la page elle-même, n'attend pas", () => {
  assert.equal(L.waits(link("https://mhome.example/stocks#main"), PLAIN, HERE), false);
  assert.equal(L.waits(link("https://mhome.example/stocks#"), PLAIN, HERE), false);
  assert.equal(L.waits(link("https://mhome.example/stocks#main"), PLAIN, HERE + "#ailleurs"), false);
  // L'onglet courant, sur sa propre page : rien ne se charge d'autre.
  assert.equal(L.waits(link("https://mhome.example/stocks"), PLAIN, HERE), false);
  assert.equal(L.waits(link("https://mhome.example/stocks"), PLAIN, HERE + "#x"), false);
});

test("un téléchargement n'attend pas", () => {
  assert.equal(L.waits(link("https://mhome.example/agenda", { download: true }), PLAIN, HERE), false);
  // Ceux de l'application, qui n'ont pas l'attribut : l'export du compte et
  // la pièce jointe d'un événement.
  assert.equal(L.waits(link("https://mhome.example/account/export/download"), PLAIN, HERE), false);
  assert.equal(
    L.waits(link("https://mhome.example/agenda/e1/attachments/a1?download=1"), PLAIN, HERE),
    false,
  );
  assert.equal(L.waits(link("https://mhome.example/x?a=1&download=1"), PLAIN, HERE), false);
  // Le mot ailleurs que comme segment ou paramètre ne compte pas.
  assert.equal(L.waits(link("https://mhome.example/recipes/downloads-free"), PLAIN, HERE), true);
  assert.equal(L.waits(link("https://mhome.example/account/export"), PLAIN, HERE), true);
  assert.equal(L.waits(link("https://mhome.example/x?downloaded=1"), PLAIN, HERE), true);
});

// `_top` et `_parent` (#1159) : la page n'est jamais encadrée — Caddy envoie
// `frame-ancestors 'none'` et `X-Frame-Options DENY` —, donc ces cibles
// désignent cet onglet, comme `_self`.
test("un lien vers _top ou _parent attend, comme _self", () => {
  assert.equal(L.waits(link("https://mhome.example/agenda", { target: "_top" }), PLAIN, HERE), true);
  assert.equal(L.waits(link("https://mhome.example/agenda", { target: "_parent" }), PLAIN, HERE), true);
  assert.equal(L.waits(link("https://mhome.example/agenda", { target: "_TOP" }), PLAIN, HERE), true);
  assert.equal(L.waits(link("https://mhome.example/agenda", { target: "_Parent" }), PLAIN, HERE), true);
  // Le reste des règles tient : la page elle-même, un téléchargement.
  assert.equal(L.waits(link("https://mhome.example/stocks", { target: "_top" }), PLAIN, HERE), false);
  assert.equal(L.waits(link("https://mhome.example/agenda", { target: "_parent", download: true }), PLAIN, HERE), false);
});

test("un lien vers une autre fenêtre n'attend pas", () => {
  assert.equal(L.waits(link("https://mhome.example/agenda", { target: "_blank" }), PLAIN, HERE), false);
  assert.equal(L.waits(link("https://mhome.example/agenda", { target: "viewer" }), PLAIN, HERE), false);
});

test("un clic modifié, ou d'un autre bouton que le principal, n'attend pas", () => {
  const away = link("https://mhome.example/agenda");
  assert.equal(L.waits(away, { button: 0, modified: true }, HERE), false);
  assert.equal(L.waits(away, { button: 1, modified: false }, HERE), false);
  assert.equal(L.waits(away, { button: 2, modified: false }, HERE), false);
});

test("un lien qui n'est pas une page web n'attend pas", () => {
  assert.equal(L.waits(link("mailto:a@example.test"), PLAIN, HERE), false);
  assert.equal(L.waits(link("tel:+33100000000"), PLAIN, HERE), false);
  assert.equal(L.waits(link("javascript:void(0)"), PLAIN, HERE), false);
  // Un `<a>` sans `href` : `link.href` est vide.
  assert.equal(L.waits(link(""), PLAIN, HERE), false);
});
