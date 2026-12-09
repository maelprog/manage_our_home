// La surveillance des minuteurs de cuisine hors de la page Cuisiner (#1018) :
// apps/web/src/cook-watch.js, chargé par toutes les pages. Ses fonctions
// pures (ce que garde la page Cuisiner, la carte de l'accueil, le minuteur
// échu, celui où rediriger, les libellés) tournent ici dans un contexte `vm`
// nu, sans `window` ni `document` : rien ne démarre seul.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const SOURCE = readFileSync(new URL("../../apps/web/src/cook-watch.js", import.meta.url), "utf8");

function load() {
  const context = vm.createContext({});
  vm.runInContext(SOURCE, context, { filename: "cook-watch.js" });
  const api = vm.runInContext("MHomeCookWatch", context);
  assert.ok(api, "the script defines MHomeCookWatch");
  return api;
}

const W = load();

// Ce qui sort du contexte `vm` a les prototypes d'un autre royaume.
function plain(value: unknown): unknown {
  return JSON.parse(JSON.stringify(value));
}

const A = "7b1c2d44-5a0e-4f1b-9c3a-0d6e8f21a977";
const B = "ef5a0c8e-b6d9-4c62-9051-0ebbcd646b24";
const NOW = 1_800_000_000_000;
const MIN = 60_000;
const H = 3_600_000;

function kept(fields: Record<string, unknown>): string {
  return JSON.stringify({ at: NOW - MIN, step: 1, ...fields });
}

// -- ce que garde la page Cuisiner ------------------------------------------

test("une clé de cuisine porte l'identifiant de sa recette, et rien d'autre ne l'est", () => {
  assert.equal(W.recipeOf("mhome.cuisine." + A), A);
  assert.equal(W.recipeOf("mhome.depart-repas." + A), null);
  assert.equal(W.recipeOf("mhome.cuisine.pas-un-id"), null);
  assert.equal(W.recipeOf("mhome.cuisine." + A + "/x"), null);
});

test("l'entrée lue garde le titre, l'adresse et les minuteurs valides", () => {
  const raw = kept({
    title: "Gratin dauphinois",
    url: `/recipes/${A}/cook`,
    timers: [
      { id: "t1", what: "Étape 4 · 1 h", end: NOW + H, left: 0, done: false },
      { id: 2, what: "pas d'id texte", end: NOW + H, left: 0, done: false },
      null,
      { id: "t3", what: "Étape 2 · 8 min", end: 0, left: 0, done: false },
    ],
  });
  assert.deepEqual(plain(W.entry("mhome.cuisine." + A, raw, NOW)), {
    id: A,
    title: "Gratin dauphinois",
    url: `/recipes/${A}/cook`,
    timers: [{ id: "t1", what: "Étape 4 · 1 h", end: NOW + H, left: 0, done: false }],
  });
});

test("une entrée sans titre (écrite avant #1018) prend « Recette », et l'adresse se déduit de la clé", () => {
  const e = W.entry("mhome.cuisine." + A, kept({ timers: [] }), NOW);
  assert.equal(e.title, "Recette");
  assert.equal(e.url, `/recipes/${A}/cook`);
});

test("une adresse gardée qui n'est pas la page Cuisiner de la recette est ignorée", () => {
  for (const url of ["https://ailleurs.example/", "//ailleurs.example/x", `/recipes/${B}/cook`, "javascript:alert(1)"]) {
    const e = W.entry("mhome.cuisine." + A, kept({ url, timers: [] }), NOW);
    assert.equal(e.url, `/recipes/${A}/cook`, url);
  }
});

test("illisible, ou d'une autre clé : pas d'entrée", () => {
  assert.equal(W.entry("mhome.cuisine." + A, "{pas du json", NOW), null);
  assert.equal(W.entry("mhome.cuisine." + A, "null", NOW), null);
  assert.equal(W.entry("autre." + A, kept({ timers: [] }), NOW), null);
});

test("la demi-journée de la page Cuisiner vaut ici : une cuisine oubliée n'a plus de minuteur", () => {
  // Laissée il y a 13 h, son dernier minuteur fini depuis autant.
  const old = JSON.stringify({
    at: NOW - 13 * H,
    timers: [{ id: "t", what: "Étape 1 · 8 min", end: NOW - 13 * H, left: 0, done: true }],
  });
  assert.equal(W.entry("mhome.cuisine." + A, old, NOW), null);
  // Un minuteur en pause depuis un mois n'est jamais oublié.
  const paused = JSON.stringify({
    at: NOW - 720 * H,
    timers: [{ id: "t", what: "Étape 1 · 1 h", end: 0, left: H, done: false }],
  });
  assert.equal(W.entry("mhome.cuisine." + A, paused, NOW).timers.length, 1);
});

test("la demi-journée se compte comme sur la page Cuisiner : 12 h pile, c'est oublié", () => {
  // enhance.js garde ce qui a moins de `COOK_KEPT` : une milliseconde
  // avant les 12 h, c'est encore là ; à 12 h pile, non.
  const at = (age: number) => JSON.stringify({ at: NOW - age, timers: [] });
  assert.notEqual(W.entry("mhome.cuisine." + A, at(12 * H - 1), NOW), null);
  assert.equal(W.entry("mhome.cuisine." + A, at(12 * H), NOW), null);
});

// -- la carte « Minuteurs en cours » ----------------------------------------

function entryOf(id: string, title: string, timers: unknown[]) {
  return { id, title, url: `/recipes/${id}/cook`, timers };
}

test("la carte montre les minuteurs en marche et en pause, le plus proche de la fin d'abord", () => {
  const entries = [
    entryOf(A, "Ratatouille", [
      { id: "a1", what: "Étape 3 · 45 min", end: NOW + 12 * MIN, left: 0, done: false },
      { id: "a2", what: "Étape 1 · 5 min", end: NOW - 1000, left: 0, done: true },
    ]),
    entryOf(B, "Gratin dauphinois", [
      { id: "b1", what: "Étape 4 · 1 h", end: 0, left: 41 * MIN, done: false },
      { id: "b2", what: "Étape 2 · 8 min", end: NOW + 2 * MIN, left: 0, done: false },
    ]),
  ];
  assert.deepEqual(plain(W.live(entries, NOW)), [
    { key: `${B}:b2`, title: "Gratin dauphinois", url: `/recipes/${B}/cook`, what: "Étape 2 · 8 min", left: 2 * MIN, paused: false },
    { key: `${A}:a1`, title: "Ratatouille", url: `/recipes/${A}/cook`, what: "Étape 3 · 45 min", left: 12 * MIN, paused: false },
    { key: `${B}:b1`, title: "Gratin dauphinois", url: `/recipes/${B}/cook`, what: "Étape 4 · 1 h", left: 41 * MIN, paused: true },
  ]);
});

test("un minuteur échu mais pas encore marqué fini n'est plus « en cours »", () => {
  const entries = [entryOf(A, "Ratatouille", [{ id: "a1", what: "Étape 3 · 45 min", end: NOW, left: 0, done: false }])];
  assert.deepEqual(plain(W.live(entries, NOW)), []);
});

test("le libellé d'un rang dit l'étape et la recette", () => {
  assert.equal(W.rowLabel({ what: "Étape 4 · 1 h", title: "Gratin dauphinois" }), "Étape 4 · 1 h, Gratin dauphinois");
});

// -- le minuteur échu -------------------------------------------------------

test("un minuteur est échu quand sa fin est passée, en marche et pas encore fini", () => {
  assert.equal(W.isDue({ end: NOW, left: 0, done: false }, NOW), true);
  assert.equal(W.isDue({ end: NOW - H, left: 0, done: false }, NOW), true);
  assert.equal(W.isDue({ end: NOW + 1, left: 0, done: false }, NOW), false);
  assert.equal(W.isDue({ end: 0, left: MIN, done: false }, NOW), false);
  assert.equal(W.isDue({ end: NOW - H, left: 0, done: true }, NOW), false);
});

test("réclamer un minuteur échu le marque fini, au nom de l'onglet", () => {
  const timers = [
    { id: "a1", what: "x", end: NOW - 1, left: 0, done: false },
    { id: "a2", what: "y", end: NOW + MIN, left: 0, done: false },
  ];
  const out = W.claim(timers, NOW, "onglet-1");
  assert.equal(out.claimed, true);
  assert.deepEqual(plain(out.timers), [
    { id: "a1", what: "x", end: NOW - 1, left: 0, done: true, owner: "onglet-1" },
    { id: "a2", what: "y", end: NOW + MIN, left: 0, done: false },
  ]);
  assert.equal(W.claim(out.timers, NOW, "onglet-2").claimed, false);
});

test("réclamer nomme les seuls minuteurs qu'il vient de marquer, pas ceux déjà finis à l'onglet", () => {
  // Un second minuteur de la même recette finit, fenêtre ouverte sur le
  // premier : le premier n'est pas « réclamé à ce passage », il reste montré.
  const timers = [
    { id: "a1", what: "x", end: NOW - MIN, left: 0, done: true, owner: "onglet-1" },
    { id: "a2", what: "y", end: NOW - 1, left: 0, done: false },
    { id: "a3", what: "z", end: NOW + MIN, left: 0, done: false },
  ];
  assert.deepEqual(plain(W.claim(timers, NOW, "onglet-1").ids), ["a2"]);
  assert.deepEqual(plain(W.claim([timers[0]], NOW, "onglet-1").ids), []);
});

test("« Arrêter » ne vise que les minuteurs que la fenêtre montrait", () => {
  // Un minuteur réclamé dans la demi-seconde n'a été ni montré ni sonné :
  // il reste, et ouvrira la fenêtre au passage suivant.
  const finished = [
    { key: `${A}:a1`, recipe: A, id: "a1" },
    { key: `${A}:a2`, recipe: A, id: "a2" },
    { key: `${B}:b1`, recipe: B, id: "b1" },
  ];
  assert.deepEqual(plain(W.toStop(finished, [`${A}:a1`, `${B}:b1`])), { [A]: ["a1"], [B]: ["b1"] });
  assert.deepEqual(plain(W.toStop(finished, [])), {});
});

// -- une page Cuisiner ouverte ailleurs --------------------------------------

test("une page Cuisiner ouverte se signale sous sa propre clé, hors des clés de cuisine", () => {
  assert.equal(W.openKey(A), `mhome.cuisine-ouverte.${A}`);
  assert.equal(W.recipeOf(W.openKey(A)), null);
});

test("une page Cuisiner est ouverte tant que son signal a moins de 90 s, même ralentie en arrière-plan", () => {
  // Un onglet caché ne passe plus qu'une fois par minute : 60 s de silence
  // ne disent pas qu'il est fermé.
  assert.equal(W.cookOpen(String(NOW - 60_000), NOW), true);
  assert.equal(W.cookOpen(String(NOW - 89_999), NOW), true);
  assert.equal(W.cookOpen(String(NOW - 90_000), NOW), false);
  // Pas de signal, ou illisible : personne ne la tient.
  assert.equal(W.cookOpen(null, NOW), false);
  assert.equal(W.cookOpen("", NOW), false);
  assert.equal(W.cookOpen("pas un nombre", NOW), false);
});

test("un minuteur réclamé à ce passage n'est montré qu'au suivant, s'il est encore à l'onglet", () => {
  // Deux onglets qui réclament au même passage : le dernier écrit
  // l'emporte, et seul celui-là sonne et notifie, au passage d'après.
  const list = [{ key: `${A}:a1` }, { key: `${B}:b1` }, { key: `${B}:b2` }];
  const claimedOn = { [`${A}:a1`]: 7, [`${B}:b1`]: 6 };
  assert.deepEqual(
    (plain(W.settled(list, claimedOn, 7)) as { key: string }[]).map((i) => i.key),
    [`${B}:b1`, `${B}:b2`]
  );
  assert.equal(W.settled(list, claimedOn, 8).length, 3);
});

// -- les minuteurs finis, et où rediriger -----------------------------------

test("la fenêtre liste les minuteurs finis de l'onglet, le plus ancien d'abord, hors de la recette ouverte", () => {
  const entries = [
    entryOf(A, "Ratatouille", [
      { id: "a1", what: "Étape 3 · 45 min", end: NOW - 1000, left: 0, done: true, owner: "moi" },
      { id: "a2", what: "Étape 1 · 5 min", end: NOW - 5 * MIN, left: 0, done: true, owner: "autre" },
    ]),
    entryOf(B, "Gratin dauphinois", [
      { id: "b1", what: "Étape 4 · 1 h", end: NOW - 2 * MIN, left: 0, done: true, owner: "moi" },
      { id: "b2", what: "Étape 2 · 8 min", end: NOW - 3 * MIN, left: 0, done: true },
    ]),
  ];
  const all = plain(W.finished(entries, "moi", null)) as { key: string }[];
  assert.deepEqual(all.map((f) => f.key), [`${B}:b1`, `${A}:a1`]);
  assert.deepEqual(plain(W.finished(entries, "moi", null)[0]), {
    key: `${B}:b1`,
    recipe: B,
    id: "b1",
    title: "Gratin dauphinois",
    url: `/recipes/${B}/cook`,
    what: "Étape 4 · 1 h",
    end: NOW - 2 * MIN,
  });
  // Sur la page Cuisiner de B, ses minuteurs sont les siens.
  const onB = plain(W.finished(entries, "moi", B)) as { key: string }[];
  assert.deepEqual(onB.map((f) => f.key), [`${A}:a1`]);
});

test("on redirige vers la recette du plus ancien minuteur fini, et nulle part sans minuteur", () => {
  const finished = W.finished(
    [
      entryOf(A, "Ratatouille", [{ id: "a1", what: "x", end: NOW - 1000, left: 0, done: true, owner: "moi" }]),
      entryOf(B, "Gratin", [{ id: "b1", what: "y", end: NOW - 2 * MIN, left: 0, done: true, owner: "moi" }]),
    ],
    "moi",
    null
  );
  assert.equal(W.redirectTo(finished), `/recipes/${B}/cook`);
  assert.equal(W.redirectTo([]), null);
});

test("« Arrêter » retire de ce qui est gardé les minuteurs nommés, et eux seuls", () => {
  const timers = [
    { id: "a1", what: "x", end: NOW - 1, left: 0, done: true },
    { id: "a2", what: "y", end: NOW + MIN, left: 0, done: false },
  ];
  assert.deepEqual(plain(W.without(timers, ["a1", "zz"])), [{ id: "a2", what: "y", end: NOW + MIN, left: 0, done: false }]);
});

// -- les libellés -----------------------------------------------------------

test("le temps restant s'écrit comme sur la page Cuisiner", () => {
  assert.equal(W.clock(12 * MIN + 8000), "12:08");
  assert.equal(W.clock(41 * MIN + 20_000), "41:20");
  assert.equal(W.clock(H + 29 * MIN + 5000), "1:29:05");
  assert.equal(W.clock(1), "00:01");
  assert.equal(W.clock(-5000), "00:00");
});

test("depuis quand un minuteur est fini", () => {
  assert.equal(W.ago(0), "à l'instant");
  assert.equal(W.ago(59_000), "à l'instant");
  assert.equal(W.ago(2 * MIN + 5000), "il y a 2 min");
  assert.equal(W.ago(59 * MIN), "il y a 59 min");
  assert.equal(W.ago(H + 10 * MIN), "il y a 1 h");
});

test("le titre de la fenêtre compte les minuteurs finis", () => {
  assert.equal(W.headline(1), "Minuteur terminé");
  assert.equal(W.headline(2), "2 minuteurs terminés");
});

test("le décompte nomme la recette quand il y en a plusieurs", () => {
  const one = [{ title: "Gratin dauphinois" }];
  const two = [{ title: "Gratin dauphinois" }, { title: "Ratatouille" }];
  assert.equal(W.countdown(one, 20), "Ouverture de la recette dans 20 s…");
  assert.equal(W.countdown(two, 5), "Ouverture de Gratin dauphinois, le plus ancien, dans 5 s…");
});

test("la notification dit « Minuteur terminé », la recette et l'étape", () => {
  assert.deepEqual(plain(W.notice({ title: "Gratin dauphinois", what: "Étape 4 · 1 h" })), {
    title: "Minuteur terminé",
    body: "Gratin dauphinois · Étape 4 · 1 h",
  });
});

// -- « Prévenir à la fin » --------------------------------------------------

test("le bouton n'est offert que tant que la permission n'a pas été demandée", () => {
  assert.equal(W.notifyState(true, "default"), "ask");
  assert.equal(W.notifyState(true, "granted"), "on");
  assert.equal(W.notifyState(true, "denied"), "blocked");
  assert.equal(W.notifyState(false, "default"), "none");
});

// -- l'onglet Cuisine ramène à la recette en cours (#1085) -----------------

// Ce que `resume` lit : les paires clé / valeur du stockage, telles quelles.
function item(id: string, fields: Record<string, unknown>) {
  return { key: "mhome.cuisine." + id, raw: kept(fields) };
}

test("une recette en cours : l'onglet ramène à sa page Cuisiner", () => {
  assert.deepEqual(plain(W.resume([item(A, { title: "Ratatouille", step: 2, timers: [] })], NOW)), {
    id: A,
    title: "Ratatouille",
    url: `/recipes/${A}/cook`,
  });
});

test("rien de gardé : pas de recette en cours", () => {
  assert.equal(W.resume([], NOW), null);
});

test("terminée ou quittée : plus en cours, même avec un minuteur qui court", () => {
  const quit = item(A, { ended: NOW - MIN, timers: [{ id: "t1", what: "Étape 1 · 8 min", end: NOW + 8 * MIN, left: 0, done: false }] });
  assert.equal(W.resume([quit], NOW), null);
});

test("la demi-journée vaut ici aussi : 12 h pile, plus en cours", () => {
  const at = (age: number) => ({ key: "mhome.cuisine." + A, raw: JSON.stringify({ at: NOW - age, step: 2, timers: [] }) });
  assert.notEqual(W.resume([at(12 * H - 1)], NOW), null);
  assert.equal(W.resume([at(12 * H)], NOW), null);
  // Un minuteur en pause garde la recette en cours, comme ses minuteurs.
  const paused = {
    key: "mhome.cuisine." + A,
    raw: JSON.stringify({ at: NOW - 720 * H, step: 2, timers: [{ id: "t", what: "Étape 1 · 1 h", end: 0, left: H, done: false }] }),
  };
  assert.equal(W.resume([paused], NOW).id, A);
});

test("plusieurs recettes en cours : la plus récemment active", () => {
  const older = { key: "mhome.cuisine." + A, raw: JSON.stringify({ at: NOW - 2 * H, step: 1, title: "Gratin", timers: [] }) };
  const newer = { key: "mhome.cuisine." + B, raw: JSON.stringify({ at: NOW - MIN, step: 3, title: "Ratatouille", timers: [] }) };
  assert.equal(W.resume([older, newer], NOW).id, B);
  assert.equal(W.resume([newer, older], NOW).id, B);
  // La plus récente quittée, l'autre reste en cours.
  const newerQuit = { key: newer.key, raw: JSON.stringify({ at: NOW - MIN, step: 3, ended: NOW, timers: [] }) };
  assert.equal(W.resume([newerQuit, older], NOW).id, A);
});

test("un stockage corrompu ou étranger ne mène nulle part, et n'empêche pas une recette lisible", () => {
  const bad = [
    { key: "mhome.cuisine." + A, raw: "{pas du json" },
    { key: "mhome.cuisine." + A, raw: "null" },
    { key: "mhome.cuisine." + A, raw: "42" },
    { key: "mhome.cuisine." + A, raw: null },
    { key: "mhome.cuisine.pas-un-id", raw: kept({ timers: [] }) },
    { key: "mhome.cuisine-ouverte." + A, raw: String(NOW) },
    { key: "mhome.minuteurs-natifs", raw: "{}" },
    null,
  ];
  assert.equal(W.resume(bad, NOW), null);
  assert.equal(W.resume([...bad, item(B, { timers: [] })], NOW).id, B);
});

test("l'adresse gardée n'est jamais suivie : elle se déduit de la clé", () => {
  const e = W.resume([item(A, { url: "https://ailleurs.example/", timers: [] })], NOW);
  assert.equal(e.url, `/recipes/${A}/cook`);
});

// -- l'app d'avant le plugin (#1087) ----------------------------------------

test("l'avis « mettez l'app à jour » : dans l'app sans le plugin CookTimers seulement", () => {
  // Un navigateur : ni `Capacitor`, ni avis.
  assert.equal(W.appOutdated({}), false);
  assert.equal(W.appOutdated(null), false);
  assert.equal(W.appOutdated(undefined), false);
  // L'app avec le plugin : il sonne, pas d'avis.
  assert.equal(W.appOutdated({ Capacitor: { Plugins: { CookTimers: {} } } }), false);
  // L'app d'avant le plugin : l'avis, que `Plugins` manque ou non.
  assert.equal(W.appOutdated({ Capacitor: { Plugins: {} } }), true);
  assert.equal(W.appOutdated({ Capacitor: { Plugins: { LocalNotifications: {} } } }), true);
  assert.equal(W.appOutdated({ Capacitor: {} }), true);
  // Un `Capacitor` qui lève à la lecture : pas d'avis, rien ne casse.
  const hostile = {};
  Object.defineProperty(hostile, "Capacitor", {
    get() {
      throw new Error("non");
    },
  });
  assert.equal(W.appOutdated(hostile), false);
});
