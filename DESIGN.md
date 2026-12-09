# Design System — MHome

Source de vérité pour toute décision visuelle dans `apps/web`.
L'application s'appelle **MHome** (#521) : chaque page s'intitule
`{titre} — MHome` (`apps/web/src/app.rs`, `document`).
L'état des lieux qui a motivé ce système est dans
[`docs/design-audit.md`](docs/design-audit.md).

---

## Contexte produit

- **Ce que c'est :** une application de gestion familiale — agenda partagé,
  stocks, recettes, liste de courses, budget, messagerie. Auto-hébergée
  (docker-compose + Caddy), interface en français.
- **Pour qui :** les membres d'un foyer, tous âges, non techniques. Deux usages
  distincts : consultation rapide sur téléphone (« qu'est-ce qu'il y a
  aujourd'hui », « qu'est-ce qu'il manque »), et planification sur PC (budget,
  menus, calendrier).
- **Type :** application web de données, rendue côté serveur.
- **Ce qu'on veut qu'il en reste :** l'impression d'un outil de maison — calme,
  fiable, lisible en un coup d'œil — et non d'un panneau d'administration.

### Contraintes non négociables

1. **Rendu serveur pur, aucun JS de framework.** Pas d'hydratation, pas de
   bundle WASM. Toute solution est CSS-first. **Une exception, et une seule**
   (arbitrage du 2026-11-13, #806) : le lecteur de codes-barres du scan des
   stocks, un module WebAssembly servi par le binaire depuis la même origine
   (`apps/web/src/assets.rs`, `Vendored`), jamais par un tiers. La CSP
   l'admet par `'wasm-unsafe-eval'`, jamais `'unsafe-eval'` ; voir le
   [journal](#journal-des-décisions).
2. **Le CSS est servi sous une URL qui porte l'empreinte de son contenu**
   (`/assets/style-<empreinte>.css`, `apps/web/src/assets.rs`) — il était
   inliné dans chaque réponse jusqu'à #89, **et c'est le seul point de cette
   liste qui soit un arbitrage plutôt qu'une règle : il a tenu tant que le
   budget a tenu.** Ce qu'on garde de l'inlining : l'impossibilité
   structurelle qu'un HTML neuf soit servi avec un CSS périmé. L'empreinte,
   l'URL, les octets servis et le `<link>` de chaque page sortent tous de la
   **même constante `include_str!` du binaire** — jamais d'un fichier sur
   disque, jamais d'une étape de build — donc aucun déploiement ne peut les
   désaccorder. Ce qu'on regagne : la feuille est cachable (`immutable`, un
   an), payée une fois par visiteur et par déploiement au lieu d'une fois par
   page vue. Ce qu'on paie : un aller-retour bloquant au premier rendu sur un
   cache froid. Conséquence pratique, qui change : une règle n'est plus
   refacturée à chaque page, mais la feuille reste bornée par un budget — pas
   de framework utilitaire, pas de redondance. Le seuil, ses garde-fous et la
   commande qui imprime l'état du budget sont dans
   [Livraison du CSS](#livraison-du-css--budget-et-porte-de-sortie).
3. **Aucune dépendance CSS externe.** Un fichier, écrit à la main.
4. **Les polices sont auto-hébergées, jamais servies par un CDN tiers.**
   Le projet est RGPD-compliant et documente ses traitements
   (`docs/registre-traitements.md`) : appeler Google Fonts ou Bunny Fonts
   exposerait l'IP de chaque visiteur à un tiers, ce qui créerait un traitement
   à déclarer. Les fichiers `.woff2` sont servis par `apps/web` lui-même.
5. **Les rôles ARIA, les `name` de formulaire et les libellés visibles ne
   changent pas** — la suite Playwright (`e2e/tests/*.spec.ts`) s'appuie dessus.

---

## Direction esthétique

- **Direction (#521) :** chaleureux, aéré, tactile. Elle succède à
  « utilitaire chaleureux » — voir le journal, entrée du 2026-10-28.
  *Chaleureux* : les neutres chauds restent, et les titres en Fraunces.
  *Aéré* : le contenu se range dans des cartes blanches qui se détachent du
  fond par une ombre douce, avec des rayons francs (12 / 16 / 20 px).
  *Tactile* : toute cible fait au moins 44 px, et ce qui se touche se lit
  comme un objet — un bouton est un bloc, pas un mot souligné.
- **Niveau de décoration :** retenu. La typographie et l'espacement font
  l'essentiel ; la seule ombre est celle des cartes (`--shadow`). Aucune
  texture, aucun dégradé.
- **Ambiance :** des fiches posées sur un plan de travail. Neutres chauds
  plutôt que blanc clinique ou gris-bleu SaaS. Une seule couleur saturée dans
  toute l'interface, donc tout ce qui est teinté porte du sens.
- **Ce qu'on refuse :** les primaires saturées et le codage couleur bariolé de
  la catégorie (Cozi, FamilyWall), les sans géométriques arrondis qui font
  « application pour enfants », les ombres dures ou empilées et toute autre
  élévation que celle des cartes.
- **Maquettes :** le canevas de la demande du 2026-10-21, thème clair et
  thème sombre (rangée ajoutée le 2026-10-22). Les écrans y sont repris un
  par un (#524 à #530, #533, #539) ; ce document porte les jetons qu'ils
  partagent.

---

## Typographie

- **Titres (`h1`, `h2`, `h3`) :** **Fraunces** (variable, OFL), graisse 600 —
  un serif chaud et légèrement excentrique. C'est le choix qui empêche
  l'application de ressembler à un back-office : toute la catégorie utilise des
  sans arrondis. Réservé aux titres, jamais au corps.
- **Corps, UI, libellés, données :** **Source Sans 3** (variable, OFL) —
  humaniste, dessinée pour la lisibilité en petit corps, couverture complète des
  diacritiques françaises (é è à ç ù â ê î ô û ë ï ü œ), et **chiffres
  tabulaires intégrés**. Une seule famille couvre le corps, l'UI et les
  montants : pas de troisième fichier à charger.
- **Données chiffrées :** Source Sans 3 avec `font-variant-numeric: tabular-nums`
  sur les montants du budget, les quantités de stock et les heures de l'agenda.
- **Code / identifiants techniques :** `ui-monospace, SFMono-Regular, Menlo,
  monospace` (pile système — usage marginal, ne justifie pas un fichier).

**Chargement.** Deux `.woff2` variables, sous-ensemble latin + latin-ext,
servis par `apps/web` via un `ServeDir` avec `Cache-Control: immutable`,
et `font-display: swap`. `apps/web` ne sert aucun fichier statique aujourd'hui :
ajouter `tower-http` et la route est un prérequis, pas un détail.

**Échelle** — base 16 px :

| Jeton | Valeur | Usage |
|---|---|---|
| `--t-2xl` | 1.75rem | titre de page (`h1`) |
| `--t-xl` | 1.375rem | titre de section (`h2`) |
| `--t-lg` | 1.125rem | sous-titre (`h3`), montants mis en avant |
| `--t-base` | 1rem | corps — **base, jamais en dessous pour du texte lu** |
| `--t-sm` | 0.875rem | libellés de champ, actions, tableaux |
| `--t-xs` | 0.8125rem | métadonnées, badges, en-têtes de colonne |

Les deux dernières valeurs sont celles d'un écran large : sous 861 px,
`--t-sm` monte à 0.9375rem et `--t-xs` à 0.875rem
(voir [Layout](#layout) → plancher typographique).

Interlignage : le corps n'en déclare aucun — `body` ne porte pas de
`line-height` — et garde donc `normal`, celui que fixent les métriques de
Source Sans 3 ; 1.25 pour les titres (`h1, h2, h3`) ; 1.55 pour `.prose`,
le texte des documents légaux.

Graisses : 600 pour les titres et, depuis #521, pour les boutons et les
badges ; 600 aussi pour les en-têtes de tableau, le jour d'une case de
l'agenda, l'initiale d'un avatar, le lien de navigation de la page
courante et, depuis #523, celui du segment de la cuisine ; depuis #752,
tout lien de texte (voir [Composants](#composants)). Le reste du
texte garde la graisse par défaut, 400, à une exception que la feuille ne
pose pas : `<strong>` et `<b>`, qu'aucune règle ne restyle, sont rendus
par le navigateur en `bolder`, soit 700 sur un corps à 400 (Chromium,
mesuré le 2026-10-28). Les sources Rust d'`apps/web/src` en écrivent 61
et 24, tests compris (comptés le même jour). `<dt>` n'en est pas : 400
dans Chromium, et la feuille le met en `--muted` et `--t-xs`.
`letter-spacing: -0.01em` sur les titres, `0.04em` sur les micro-libellés
capitalisés.

---

## Couleur

**Approche : restreinte.** Un accent — celui que la famille choisit parmi huit depuis #538 —, des neutres chauds, un jeu sémantique
complet, plus une rampe catégorielle réservée à l'identification des membres
— dont trois teintes peignent aussi des catégories du budget, toujours à côté
de leur nom (#533).

### Neutres et accent

| Jeton | Clair | Sombre | Usage |
|---|---|---|---|
| `--bg` | `#FBFAF7` | `#1A1917` | fond de page |
| `--surface` | `#FFFFFF` | `#242320` | cartes, sidebar, champs, bouton secondaire — jamais `#FFFFFF` écrit en dur |
| `--fg` | `#1C1A17` | `#EDEAE4` | texte principal |
| `--muted` | `#6B655C` | `#A19A8F` | texte secondaire — contraste AA vérifié sur `--bg` **et** `--surface` |
| `--border` | `#E3DFD7` | `#38352F` | bordure d'un contrôle, filet qui doit se voir |
| `--line` | `#EFEBE4` | `#322F2A` | ligne fine : séparateur entre deux lignes de liste, piste d'une jauge (#521) |
| `--hover` | `#F2EFE9` | `#2E2C28` | fond au survol |
| `--accent` | `#14706E` | `#4FB3AF` | actions primaires, liens, état actif |
| `--accent-fg` | `#FFFFFF` | `#10201F` | texte sur `--accent` |
| `--accent-soft` | `#E1F0EF` | `#1C3635` | fonds teintés (jour courant, nav active) |
| `--accent-hover` | `#105855` | `#6EC7C3` | aplat plein survolé (#69) |

`--shadow`, l'ombre des cartes (#521), est un jeton de couleur à deux valeurs
comme les autres : en clair, deux couches douces,
`0 1px 2px rgba(28,26,23,.06), 0 8px 24px rgba(28,26,23,.06)` ; en sombre,
où une ombre ne se voit pas, un liseré `--hover` puis l'ombre portée,
`0 0 0 1px var(--hover), 0 8px 24px rgba(0,0,0,.28)`. Le garde-fou qui exige
qu'un jeton de couleur soit redéclaré en sombre le voit : il lit la couleur
n'importe où dans la valeur, pas seulement en tête.

Le pétrole remplace le `#2952cc` actuel : il évite le bleu SaaS générique et,
surtout, il ne rentre pas en collision avec le rouge d'erreur ni avec le vert
de succès.

### Sémantiques

| Jeton | Clair | Sombre |
|---|---|---|
| `--success` / `--success-soft` | `#3E7733` / `#E6F0E2` | `#7CB86C` / `#22301E` |
| `--warning` / `--warning-soft` | `#8E630F` / `#F7EEDA` | `#D9A441` / `#332813` |
| `--error` / `--error-soft` | `#A8342A` / `#F7E5E2` | `#E88075` / `#3A211E` |
| `--error-hover` | `#8C2A22` | `#F09A90` |

Les deux moitiés `-hover` sont la couleur creusée (clair) ou éclaircie
(sombre) de l'aplat qu'elles survolent, réglées pour que `--accent-fg` y reste
au-dessus de AA dans les deux thèmes — ce que calcule le garde-fou de
contraste décrit sous [Règles](#règles).

Succès et avertissement **n'existent pas dans la feuille actuelle** :
`.notice.success` emprunte aujourd'hui le bleu d'accent, ce qui rend une
confirmation visuellement identique à une information neutre.

### Couleurs par membre

Rampe de 8 teintes sourdes (`--m1` … `--m8`), attribuée par hachage stable du
`user_id` — **aucune migration de base de données**, le modèle `GroupMember`
n'a pas de champ couleur et n'en a pas besoin.

| | Clair | Sombre | | Clair | Sombre |
|---|---|---|---|---|---|
| `--m1` | `#7A5EA8` | `#A48BD0` | `--m5` | `#A8555C` | `#D08A90` |
| `--m2` | `#2F7A9E` | `#64A8C8` | `--m6` | `#55707E` | `#8AA3B0` |
| `--m3` | `#457F44` | `#7DB77B` | `--m7` | `#8A6D3B` | `#B99B68` |
| `--m4` | `#976928` | `#D2A059` | `--m8` | `#6A6AA8` | `#9494CE` |

**La couleur n'est jamais le seul porteur d'information** (WCAG 1.4.1) :
elle accompagne toujours une initiale ou un nom.

### Couleurs des catégories du budget

Une catégorie de dépense (#532) prend une de cinq clés nommées, jamais une
valeur hexadécimale ; `apps/web` pose chaque clé sur un jeton (#533). Les
clés, leur ordre et la teinte claire de chacune viennent de
`CATEGORY_COLORS` (`apps/shared/src/validation/budget.rs`, #532). Quatre sont
des jetons existants ; l'orange n'avait pas de voisin dans la rampe et
devient `--orange`, éclairci en sombre comme la rampe l'est.

| Clé | Classe | Jeton | Clair | Sombre |
|---|---|---|---|---|
| `blue` | `.cat-blue` | `--m2` | `#2F7A9E` | `#64A8C8` |
| `violet` | `.cat-violet` | `--m1` | `#7A5EA8` | `#A48BD0` |
| `green` | `.cat-green` | `--m3` | `#457F44` | `#7DB77B` |
| `orange` | `.cat-orange` | `--orange` | `#B35C2E` | `#DD8F5E` |
| `ochre` | `.cat-ochre` | `--warning` | `#8E630F` | `#D9A441` |

Elles ne peignent que des surfaces — le remplissage d'une barre, une
pastille `.swatch` —, jamais un texte : le nom de la catégorie est toujours
à côté, et la légende d'une barre dit sa part en mots. `--orange` sur
`--surface` : 4,68:1 en clair, 6,11:1 en sombre (WCAG 2.x, calculé sur ces
valeurs le 2026-10-30), au-dessus des 3:1 d'un élément graphique.

### Ce que les écrans repris peindront en sombre

Les maquettes ajoutent trois motifs qu'aucun composant de la feuille ne porte
encore. Leurs valeurs sombres sont fixées ici, pour que chaque écran repris
(#524 et suivantes) les prenne telles quelles et ajoute alors ses paires au
garde-fou de contraste :

- **Avatar plein** (initiale sur la teinte du membre) : en clair, initiale
  `--accent-fg` blanche sur `--m1`…`--m8` (4,77:1 au pire, `--m2`) ; en
  sombre, initiale `#10201F` — la valeur sombre de `--accent-fg` — sur la
  rampe éclaircie (5,75:1 au pire, `--m1`). Du blanc sur la rampe sombre
  tomberait entre 2,35 et 2,92:1.
- **Fond d'événement par membre** :
  `color-mix(in srgb, var(--surface), var(--mN) 16%)`, texte `--fg` —
  9,70:1 au pire en sombre (`--m3`), 14,03:1 en clair.
- **Voile d'une fenêtre** : `rgba(28,26,23,.32)` en clair,
  `rgba(0,0,0,.6)` en sombre.

Ratios WCAG 2.x calculés sur les valeurs de la feuille au 2026-10-28. Ceux
du fond d'événement le sont sur le mélange arrondi à 8 bits par canal, la
couleur qu'un écran affiche ; sur le mélange exact, ils valent 14,01:1 en
clair et 9,74:1 en sombre.

### Thème choisi : Automatique, Clair ou Sombre (#585)

La page « Apparence » du compte (`/account/appearance`) offre trois boutons
radio dans un formulaire POST. Depuis #844, le choix s'applique au clic :
`enhance.js` envoie le formulaire dès qu'un radio change
(`data-submit-on-change`), la page revient avec « Apparence enregistrée. »
(`role="status"`) et le focus sur le radio choisi (`data-keep-scroll`) ;
« Le choix s'applique dès que vous le touchez. » le dit au-dessus des
choix (WCAG 3.2.2), rendu `hidden` et montré par le script
(`data-shown-with-js`). « Enregistrer » est le repli sans script : le
script le cache avec sa phrase (`data-hidden-with-js`), et sans lui le
bouton envoie le choix comme avant. **Automatique** (par défaut)
suit l'appareil ; **Clair** et **Sombre** posent un cookie de préférence
`__Host-theme` (`HttpOnly; Secure; SameSite=Lax; Path=/`, un an) ;
revenir à Automatique le supprime. Le choix vaut pour un navigateur, pas
pour le compte.

- **Le balisage.** Chaque page rend `<html lang="fr" data-theme="light">`
  ou `data-theme="dark"` quand le cookie porte l'une de ces deux valeurs ;
  sans cookie, ou avec une autre valeur, l'attribut est absent. Le cookie
  est lu par un middleware (`apps/web/src/theme.rs`), une fois par requête,
  et `app::document` relit son résultat : aucune route ne le transmet.
- **La feuille.** Les jetons sombres s'appliquent dans deux cas :
  `:root[data-theme="dark"]`, et `prefers-color-scheme: dark` sur
  `:root:not([data-theme="light"])`. `color-scheme` suit le choix
  (`dark` dans les deux blocs, `light` sous `[data-theme="light"]`), pour
  que les contrôles natifs — barres de défilement, sélecteurs de date —
  basculent avec la page.
- **Les valeurs sombres sont écrites une seule fois**, dans `style.css`,
  sous `:root[data-theme="dark"]`. Le bloc `prefers-color-scheme` n'est
  pas dans la source : la feuille servie le dérive au démarrage du
  processus (`theme::with_device_theme`, appelé par `assets::STYLESHEET`),
  en recopiant les déclarations du premier bloc sans ses commentaires. La
  feuille reste immuable et nommée par son empreinte : sa source est
  compilée dans le binaire, la dérivation ne dépend que d'elle, et rien
  n'est produit par requête. Ne jamais écrire ce
  second bloc à la main.
- **Les garde-fous lisent les deux déclencheurs.** Le test des jetons
  redéclarés et celui du contraste AA (`app.rs`) mesurent chacun des deux
  blocs de la feuille servie : un jeton absent de l'un des deux fait
  échouer le test sous ce déclencheur-là.
- **`light-dark()`** aurait évité la copie, mais `--shadow` change de forme
  et pas seulement de couleur d'un thème à l'autre, ce que cette fonction,
  réservée aux couleurs, ne sait pas porter.

### Couleur de la famille (#538)

Une famille choisit sa couleur parmi huit (#537, liste fermée,
`validation::groups::Accent`), et c'est elle que prend l'accent de chaque
page de cette famille. Les propriétaires et les admins la choisissent dans
« Paramètres de la famille », carte « Couleur de la famille » : huit
pastilles (`.picks`, radios natifs d'un formulaire POST), un aperçu (une
teinte, un bouton, un lien) et « Enregistrer la couleur ». Depuis #844, une
pastille s'applique au clic, comme le thème (§ Thème choisi) : le bouton
n'est plus que le repli sans script. Un
membre standard y voit la couleur et « Réservé aux propriétaires et
admins. », sans contrôle.

| Teinte | `data-accent` | Clair : accent / soft / hover | Sombre : accent / soft / hover |
|---|---|---|---|
| Sarcelle (défaut) | `sarcelle` | `#14706E` / `#E1F0EF` / `#105855` | `#4FB3AF` / `#1C3635` / `#6EC7C3` |
| Océan | `ocean` | `#1F5F99` / `#E6EDF4` / `#184A77` | `#67A6E0` / `#2B3135` / `#85B8E6` |
| Prune | `prune` | `#6B4A9B` / `#EFEBF4` / `#533A79` | `#AD97CD` / `#333033` / `#BDACD7` |
| Forêt | `foret` | `#3D6B35` / `#EAEFE9` / `#305329` | `#6DB162` / `#2C3327` / `#8AC181` |
| Terracotta | `terracotta` | `#A64B25` / `#F5EBE7` / `#813A1D` | `#DE8C6A` / `#382F28` / `#E5A388` |
| Framboise | `framboise` | `#A3305A` / `#F5E8ED` / `#7F2546` | `#DC88A7` / `#382E2F` / `#E3A0B9` |
| Ardoise | `ardoise` | `#475569` / `#EBECEF` / `#374252` | `#95A3B7` / `#303131` / `#AAB5C5` |
| Miel | `miel` | `#875800` / `#F2EDE3` / `#694500` | `#DE9100` / `#382F1C` / `#E5A733` |

Les accents clairs et les accents et teintes sombres sont ceux de la
demande du 2026-10-21 et de ses maquettes. Sarcelle reprend les valeurs de
`--accent`. Pour les sept autres : le soft clair est 11 % de la teinte sur
blanc, le hover clair la teinte mêlée de 22 % de noir, le hover sombre la
teinte mêlée de 20 % de blanc. `--accent-fg` ne change pas d'une teinte à
l'autre : blanc en clair, `#10201F` en sombre.

- **Le balisage.** Chaque page qui a une famille active rend
  `<html data-accent="ocean">` (sarcelle comprise) ; une page sans famille
  — connexion, documents publics — n'a pas l'attribut. L'en-tête commun
  (`routes::groups::header_parts`), seul endroit où chaque page résout sa
  famille active, l'inscrit dans un emplacement propre à la requête, que
  `app::document` relit (`family::record_active_accent`, middleware
  `family::accent_scope`) : aucune route ne le transmet.
- **La feuille reste immuable.** Chaque teinte est trois jetons littéraux,
  `--<teinte>`, `--<teinte>-soft`, `--<teinte>-hover`, déclarés dans
  `:root` et redéclarés sous `:root[data-theme="dark"]`, donc aussi dans le
  bloc `prefers-color-scheme` qui en est dérivé. Une règle par teinte,
  `:root[data-accent="ocean"], [data-accent="ocean"]`, pointe `--accent`,
  `--accent-soft` et `--accent-hover` sur ces jetons. Elle n'a pas de thème :
  le jeton qu'elle nomme a déjà la valeur du thème en vigueur.
  `:root[data-accent]` pèse autant que les deux sélecteurs sombres et vient
  après eux, donc il l'emporte sur `<html>`. Le sélecteur nu sert aux
  pastilles et à l'aperçu, qui portent leur propre `data-accent`.
- **Mesuré par un test.** `every_family_accent_meets_aa_in_both_themes`
  (`app.rs`) remesure chaque paire de `TEXT_PAIRS` qui nomme un jeton
  d'accent, avec les jetons de chaque teinte à la place de ceux par défaut,
  en clair et sous les deux déclencheurs du sombre : 4,5:1 partout. Au
  2026-10-30, le plus bas en clair est `--muted` sur le soft de Framboise
  (4,85:1), et en sombre `--muted` sur `--accent-soft` de Sarcelle (4,63:1).

### Règles

- **Aucune valeur codée en dur dans les routes.** Toute couleur passe par un
  jeton. Les replis `var(--x, #hex)` sont interdits : ils masquent les jetons
  manquants et c'est exactement ce qui a cassé le thème sombre de l'agenda
  (`--accent-bg` et `--chip-bg`, utilisés mais jamais définis).
  Les deux moitiés de cette règle sont tenues par des tests dans
  `apps/web/src/app.rs` : tout jeton référencé doit exister dans `:root`,
  tout jeton peint derrière `--fg` doit être redéfini dans le bloc sombre,
  et aucun `var()` ne peut porter de repli.
- **Contraste AA minimum** (4.5:1 texte normal, 3:1 texte large et bordures
  porteuses de sens), vérifié dans **les deux thèmes**. Depuis #74, c'est un
  test et non une mesure à la main :
  `every_text_colour_the_sheet_paints_meets_aa_in_both_themes`
  (`apps/web/src/app.rs`) relit les valeurs des jetons dans la feuille,
  calcule le rapport WCAG 2.x des paires texte / fond listées dans
  `TEXT_PAIRS`, survols compris, et exige 4,5:1 dans les deux thèmes —
  rampe des membres comprise, sur le fond `--surface` que l'avatar se
  peint, seule et mélangée à deux ou trois comme `combined_member_colour`
  la mélange. La liste est écrite à la main : quel jeton se pose sur quel
  fond est un fait des règles, pas de `:root`, et **une paire que la liste
  oublie n'est pas mesurée** — c'est ainsi que l'initiale d'un membre sur
  une ligne survolée et une pastille faite survolée ont d'abord échappé au
  test. Les deux règles dont dépendent ces paires-là (le fond de `.avatar`,
  la couleur de `.chip:hover`) sont relues par le test lui-même.

---

## Espacement

- **Unité de base :** 4 px.
- **Densité :** confortable sur PC, tactile sur téléphone.
- **Échelle :** `--s2:2` `--s1:4` `--s2x:8` `--s3:12` `--s4:16` `--s6:24`
  `--s8:32` `--s12:48` `--s16:64`.
- **Cibles tactiles ≥ 44 px** sur tout élément interactif — boutons, liens de
  navigation, champs, bascule d'affichage du mot de passe, flèches du
  calendrier. Les boutons et les champs tiennent la hauteur par leur
  `padding: var(--s3)`, la largeur par `min-width: var(--s12)` ; les liens
  de navigation, une ligne de case à cocher (`.field.inline`) et le
  `.pw-toggle` — toute la hauteur du champ sur `--s12` de large — par
  `--s12`. Ce que la règle donne au rendu est vérifié dans un navigateur
  (`e2e/tests/touch-targets.spec.ts`, téléphone et PC), avec ses exceptions
  écrites dans le test : le lien texte nu, la pastille du calendrier sur PC,
  et la case sans libellé dont le formulaire porte un bouton équivalent,
  et trois cibles de la vue jour : un créneau (`.slots a`), une ligne du
  bandeau « Journée » (`.ad`) et un bloc de moins de 50 minutes (`.blk`),
  que le créneau passe avant (#838). Une cible atteint 44 px par ce
  qu'elle occupe — son padding, au besoin —, jamais par une boîte qui ne
  peint rien ni par sa boîte déplacée sur ses voisins : sur les vues jour
  et semaine, le test demande au navigateur quel lien est sous chaque point
  de chaque lien, et échoue si c'en est un autre — sauf deux recouvrements
  voulus, un bloc ou une ligne du bandeau sur un créneau et un lien d'une
  barre fixe sur la page, admis seulement là où l'élément touché, ou un
  de ses ancêtres jusqu'à ce bloc, cette ligne ou cette barre, peint : son
  fond, dans la boîte que nomme son `background-clip`, et une bordure
  d'une couleur non transparente — une bordure transparente ne compte
  pas, même quand le fond se voit dessous. Ne sont pas demandés les points
  qu'un coin arrondi laisse hors du lien, ni, à l'intérieur, ceux à moins
  de 1,5 px de la courbe (#838).

---

## Layout

- **Approche :** grid-disciplined. C'est une application de données, pas un
  objet éditorial : alignement prévisible, colonnes strictes.
- **Structure :** navigation latérale persistante à partir de 861 px
  (`--w-sidebar: 15rem`), qui devient une barre d'onglets basse en dessous.
- **Trois largeurs de contenu, choisies par la page** — `shell()` prend la
  largeur en paramètre au lieu d'imposer `.container` à tout le monde :

| Jeton | Valeur | Pages |
|---|---|---|
| `--w-form` | 28rem | authentification, création/édition, confirmations |
| `--w-read` | 65rem | détail d'événement, recettes, compte, politique de confidentialité |
| *(pleine)* | 100% | agenda, tables d'admin, messagerie, listes |

- **Rayons (#521) :** `--r-sm: 12px` (boutons, champs, badges, pastilles,
  avatars, liens de navigation, barre de la jauge de mot de passe) · `--r-md: 16px` (notices) · `--r-lg: 20px`
  (cartes). Pas de rayon uniforme partout, pas de `border-radius: 9999px` :
  à 12 px, un badge ou une pastille s'arrondit en gélule et un avatar de
  24 px en cercle sans autre règle.
- **Élévation (#521) :** une seule, celle de la carte — `--surface` posé sur
  `--bg` et soulevé par `--shadow`. Sa bordure reste, transparente :
  `.card.danger` la colore, et le mode contrastes forcés, qui retire toute
  ombre, la repeint, si bien que la carte garde un bord. Aucune autre
  `box-shadow` que celle-ci et l'anneau de focus des champs.

Livré par #70, et voici ce que la mise en œuvre a fixé que ce tableau ne
disait pas.

- **Un seul markup pour les deux dispositions.** Les mêmes liens sont la
  colonne latérale au-dessus de 861 px et la barre basse en dessous ; c'est
  le CSS qui les déplace. Deux navigations rendues côte à côte donneraient
  deux `aria-current="page"` sur la même page, ce qui est pire qu'aucun.
  Depuis #523, les deux dispositions ne montrent plus les mêmes liens, et
  c'est encore le CSS qui trie : un élément de classe `.pc` n'existe que
  dans la colonne latérale, un `.phone` que dans la barre basse, et
  `display: none` les sort aussi de l'arbre d'accessibilité. Un lien dont
  le libellé change porte les deux (`Messagerie` / `Messages`) et se lit
  par celui qui est dessiné. Cuisine, lui, est un lien à part (`.phone`)
  à côté de Stocks (`.pc`), vers la même page : il tient lieu des stocks
  et des recettes, donc porte `aria-current` sur les deux, là où le PC
  allume Stocks ou Recettes. Le balisage peut alors porter deux
  `aria-current` dans l'en-tête ; chaque disposition n'en dessine qu'un.
- **La feuille est écrite mobile first**, la barre d'onglets dans le corps du
  document et la sidebar dans un `@media (min-width: 861px)`. Une paire
  `min-width` / `max-width` laisserait un trou entre 860 et 861 px CSS, où
  atterrit un viewport zoomé.
- **`shell()` porte la navigation**, qui devient ainsi le frère de `<main>` et
  non son premier enfant : une colonne de grille ne peut pas se placer à côté
  d'un contenu qui la contient. C'est aussi ce qui sort `<header>` de
  `<main>`, où il n'avait jamais eu sa place.
- **Six onglets sur téléphone (#523)**, chacun son icône au-dessus de son
  libellé court : Accueil, Agenda, Courses, Cuisine, Messages, Profil. Ils
  se partagent la barre et tiennent sur 390 px ; les huit onglets d'avant
  (neuf pour le superadmin) n'y tenaient pas — 678 px de contenu à 390 px
  avec la pastille de Messagerie, 647 px sans, soit 288 px au-delà de
  l'écran (`scrollWidth` de la barre, mesuré le 2026-10-28 sur `main` à
  92accf4, compte membre, Chromium de l'image Playwright 1.61.1). L'icône est `aria-hidden` : l'onglet se lit
  toujours par son libellé. Recettes passe par le segment Stocks | Recettes en tête des deux
  pages (`.segment`, téléphone seulement), Budget par sa carte de
  l'accueil, les familles et le compte par Profil. L'onglet Cuisine est
  l'onglet courant sur les stocks comme sur les recettes, `aria-current`
  compris. Si les onglets ne tiennent
  plus — un écran plus étroit —, la barre défile latéralement, et
  `apps/web/src/enhance.js` amène l'onglet courant au milieu de la barre
  au chargement, sans animation (#456). Les onglets font au moins 48 px de
  haut (`--s12`), au-dessus des 44 px que demande
  [Espacement](#espacement).
- **La colonne latérale sur PC (#523)** : la marque « MHome », puis
  Accueil, Agenda, Courses, Stocks, Recettes, Budget, Messagerie,
  Notifications (#535) — Admin pour le seul superadmin technique —,
  chacun son icône devant son libellé ; Budget n'y est montré, quand
  une famille est active, qu'à ses propriétaires et à ses admins (#531) —
  sans famille, le lien reste et `/budget` mène à `/groups/new`.
  Notifications porte le nombre des non lues de l'appelant, toutes
  familles confondues, dans la même pastille `.badge.warn` que
  Messagerie, et se nomme « Notifications (3 non lues) ». Elle n'a pas
  d'onglet sur téléphone : la cloche de l'accueil (`.bell`) y mène.
  Au pied de la colonne, haute comme le viewport, le bloc du profil :
  l'initiale, le nom et la famille active, vers `/account`. C'est là que
  se choisit la famille active (un formulaire `POST /groups/switch` qui
  marche sans JavaScript, #529 ; avec JavaScript, cocher une famille
  l'applique et le script masque « Utiliser cette famille », qui reste si
  le script manque ; chaque flèche du clavier recharge donc la page, #751) et que l'on se déconnecte : l'en-tête ne
  porte plus aucun formulaire. Le profil est allumé aussi sur les pages
  des familles (`/groups/…`), qui n'ont pas d'entrée à elles.
- **Une page sans session ne rend aucune navigation** (authentification,
  politique de confidentialité vue déconnecté) : pas de grille, pas de
  colonne latérale de 15 rem tenant un seul lien.
- **Toute page se ferme sur le même pied de page** (#419), avec session ou
  sans : les trois documents légaux — politique de confidentialité, CGU,
  mentions légales. Ce n'est **pas une navigation**, et la règle précédente
  tient : ni `<nav>`, ni onglets, ni `aria-current` ; un `<footer>` hors de
  `<main>`, donc le repère `contentinfo`. Les deux coques le rendent ; sur
  une page connectée il suit la grille au lieu d'y entrer, et s'étend sous
  la colonne latérale comme sous le contenu.

### L'agenda sur téléphone : vue jour

Une grille de 7 colonnes sur un écran de 390 px donne ~50 px par jour, ce qui
reste illisible quoi qu'on fasse au CSS. La spécification d'origine voulait
donc, sous 861 px, une vue jour par défaut (bandeau de semaine, liste du
jour) ; #71 l'a remplacée par la relecture de la grille en liste décrite
ci-dessous. **#793 a livré la vue jour**, sur le modèle de Google Agenda, et
sur téléphone comme sur PC ; **le téléphone garde le mois par défaut**
(arbitrage du 2026-11-11) : on y entre par le numéro d'un jour.

`/agenda?view=day&date=AAAA-MM-JJ` — aujourd'hui sans date ou sur une date
illisible, comme les autres vues —, sans JS, chaque navigation un
rechargement (`routes/agenda/day.rs`) :

- **En-tête** : « jeudi 12 novembre 2026 », `‹` `›` d'un jour,
  « Aujourd'hui », la bascule Jour | Semaine | Mois (`.views`), les familles
  affichées gardées (#622).
- **Bandeau « Journée »** (`.allday`) : les jours nationaux et les vacances
  scolaires du jour (#565), puis les événements sur la journée entière et
  ceux d'un jour ou plus — un événement horaire de 24 h ou plus y va aussi,
  comme chez Google. Une ligne (`.ad`) par entrée, un lien vers la fiche :
  les initiales, le titre, puis « Journée entière », « jour 2 sur 3 » ou
  « mer. 11 à 18:00 → ven. 13 à 10:00 ». Un événement d'un jour porte la
  teinte et le liseré de son membre ; de plusieurs jours, l'ocre des jours
  générés (`.gen`, liseré `--warning` sur `--warning-soft`), initiales
  gardées ; un jour national, l'ocre aussi. Depuis #794, le bandeau est
  dessiné même sans entrée, son titre seul : un clic sur lui, hors de ses
  entrées, ouvre la création d'un événement sur la journée entière de ce
  jour (`/agenda/new?jour=AAAA-MM-JJ`, la case cochée, Début = Fin = ce
  jour).
- **Les heures** (`.hours`) : une table d'une ligne par heure écoulée —
  23, 24 ou 25 lignes, un jour de changement d'heure durant 23 ou 25
  heures —, chaque heure nommée par l'horloge (« 02:00 » deux fois le
  dernier dimanche d'octobre), 56 px l'heure (`--s12` + `--s2x`). Chaque
  événement horaire est un bloc (`.blk`) dans la cellule de l'heure où il
  commence, placé à la minute par un `style` inline (`day::inset` : haut,
  bas, gauche et droite en centièmes de l'heure et de la largeur), au-dessus
  des cellules des heures qu'il traverse — comme la maquette, arbitrage du
  2026-11-13 (voir le journal). Il fait une demi-heure au moins (26 px de
  haut, un filet de 1 px au-dessus et au-dessous). Sous trois quarts
  d'heure, comme la maquette, une ligne (`.short`) : « 12:15 Pharmacie »,
  puis les initiales et, dans une vue de plusieurs, la famille. Sous
  l'heure (`.mid`), deux lignes : le titre, puis les heures, les initiales
  et la famille, qui prend le reste de la ligne (4em au moins) ; à partir
  d'une heure, la famille a sa ligne, la troisième. Sur PC (861 px et
  plus), un bloc d'une heure la montre ; en deçà, où le texte est plus
  grand, il faut 62 minutes, quelle que soit la largeur de la colonne. Le
  titre tient une ligne, coupé par des points de suspension. Chaque ligne, et chaque élément d'une ligne —
  titre, cadenas, heures, initiales, pastille et nom de la famille —,
  s'affiche entier ou pas du tout : ce qui ne tient pas, dans un bloc trop
  bas ou dans une colonne trop étroite, est retiré plutôt que coupé par le
  bord du bloc, en partant de la fin — la dernière ligne d'abord, et sur
  une ligne la famille, puis les initiales ; sur un bloc court, le titre
  garde au moins la place de son cadenas et de points de suspension
  (2,5em). Les heures restent, réduites au besoin à leur début
  (« 13:00–… »), sauf sur un bloc court trop étroit pour elles et ce titre
  (ci-dessous). Dans une colonne étroite (à 390 px, trois ou quatre blocs
  côte à côte), un bloc de moins d'une heure peut ne garder que son titre
  et ses heures, voire que son titre, quand un bloc de 62 minutes ou plus
  garde sa famille sur la troisième ligne, abrégée au besoin. Un bloc court
(`.short`) trop étroit pour son titre et ses heures — moins de 9em, à 390 px
quand trois ou quatre se chevauchent — garde son titre et laisse ses heures
(#836) : sa place dans les heures dit quand, rien d'autre ne dit quoi ; il ne
montrait que ses heures avant. Le lien garde le tout dans son nom. Des
  blocs qui se chevauchent se rangent côte à côte, chacun dans la première colonne libre
  puis étendu à droite sur les colonnes que rien ne lui dispute ; un bloc
  seul prend toute la largeur. Un événement commencé la veille ou fini le
  lendemain est coupé au bord du jour, bord plat et tireté (`.cut-s`,
  `.cut-e`), ses heures réelles écrites (« 23:00–01:00 »).
- **Chaque bloc** : le titre (le cadenas d'un événement privé, #621), les
  heures, les initiales ; la teinte de son premier membre et son liseré, les
  initiales nommant le membre (WCAG 1.4.1) ; dans une vue de plusieurs
  familles, la pastille et le nom de la famille (`.fam`), quand la place
  le permet (ci-dessus) ; le lien
  porte `?famille=` hors de la famille active.
- **8 h en haut au chargement.** La ligne de 08:00 porte `id="h8"`, cible
  initiale de son défileur (`scroll-initial-target`) : sans script là où le
  navigateur la connaît (Chromium), par `enhance.js` ailleurs. Le défileur
  (`.hours-scroll`) fait au plus 70 % de la hauteur de la fenêtre ; la nuit
  reste à un défilement.
- **L'heure courante**, le jour même : un trait `--accent` sur son heure, au
  quart près, posé au rendu (`.now`), au-dessus des blocs, « Il est 14:20 »
  en `.sr-only` ; en tête du trait, la pastille de la maquette, `--s2x` de
  diamètre, centrée sur lui (#836). Le trait laisse passer le pointeur
  (`pointer-events: none`) : un clic dessus va au bloc ou à la demi-heure
  qu'il couvre (#963).
- Aucun événement horaire : « Rien de prévu à l'heure ce jour-là. » à 8 h —
  pas quand les événements n'ont pas pu être lus.
- **Accès** : chaque jour de la grille du mois, toute sa case (#836), le
  numéro de chaque jour de la semaine (donc aussi la liste du téléphone qui
  la relit), chaque jour de la mini-grille de la semaine, et « +N » mènent à
  la vue jour de ce jour.
- **Créer à une heure (#794)** : chaque demi-heure, libre ou occupée
  (arbitrage du 2026-11-11 : des créneaux de 30 min, une heure par défaut,
  comme Google), est un lien (`.slots`) vers
  `/agenda/new?debut=AAAA-MM-JJTHH:MM` — Début à ce créneau, Fin une heure
  plus tard en temps écoulé (01:30 finit à 03:30 la nuit où l'on avance
  l'heure). La nuit où on la recule, une heure plus tard se lirait la même
  heure à l'horloge : 02:00 finit à 03:00 et 02:30 à 03:30, soit deux heures
  écoulées, Début étant le premier 02:00 ou 02:30. Les liens couvrent toute la largeur, la
  colonne des heures comprise, sous les blocs : une demi-heure occupée
  reste cliquable par son heure. La sélection des familles de la vue
  (`?familles=`) suit, donc la famille où l'on crée et le choix « Famille »
  de la feuille sont ceux de la vue ; ce choix garde le créneau. Un
  paramètre illisible, ou une heure que l'horloge saute, ouvre la feuille
  comme avant. Créé depuis là, l'événement ramène à la vue jour du jour où
  il commence (`?view=day&date=…&notice=event_created`) au lieu du mois.
  **Le clavier** : les créneaux viennent après la table, dans le document,
  et le lien du bandeau après ses entrées ; la tabulation atteint donc
  chaque événement du jour avant le premier créneau, au lieu de traverser
  48 liens pour arriver au premier événement — et sans `tabindex` ni
  script. Le lecteur d'écran les trouve nommés, après les événements, dans
  l'ordre des heures. Le jour où l'on recule l'heure, les deux 02:00 et les
  deux 02:30 portent chacun le même nom et ouvrent la même heure, la
  première : un champ `datetime-local` ne dit pas de quel 02:00 ou 02:30 il
  s'agit. La croix « Fermer » de la feuille ouverte depuis un créneau ou le
  bandeau ramène à la vue jour de ce jour (#836), et à `/agenda` sinon.
- **Choisir depuis le formulaire (#795)** : à côté de « Journée entière »,
  dans la création comme dans la modification, un bouton icône
  « Choisir dans le calendrier » (`routes/agenda/pick.rs`). Il montre la
  famille du formulaire (`.pick-fam` : sa pastille et son nom ; seuls ses
  événements sont lus), le mois du jour de Début (`.mm`, les jours du mois
  précédent écrits en `--muted`) puis ce jour : son bandeau « Journée »,
  chaque entrée un bouton « Choisir ce jour entier : … » qui coche
  « Journée entière » sur ce jour — sans entrée, un seul bouton
  « Journée entière ce jour » —, et ses heures. En modification,
  l'événement en cours est cerné d'un tireté `--accent` (`.self`) et dit
  « Cet événement » ; il n'entre pas dans le compte « N au programme » du
  jour ni dans les chevauchements. Un créneau remplit Début, et Fin aussi
  longtemps après que le formulaire le disait (une heure s'il ne disait
  rien d'utilisable). **Avec JavaScript**, c'est un `dialog`
  (`enhance.js`, `data-pick`) qui lit la page de choix en `GET`
  (`dialogue=1`) : en-tête (titre, famille, croix) et pied (« Échap :
  fermer sans rien changer », « Fermer ») fixes, le corps défile. Les
  heures y sont celles de la vue jour (`day::Use::Pick`), chaque
  demi-heure un bouton « Début à 14:00 », ses blocs des lignes et non des
  liens. Focus sur la croix à l'ouverture ; Échap, la croix et « Fermer »
  ferment sans rien changer, le focus revient au bouton ; dans le mois,
  ← → un jour, ↑ ↓ une semaine, Début et Fin les bords de la semaine, Page
  précédente et suivante un mois. Sous les heures, une ligne dit au repos
  « Survolez ou parcourez un créneau : il devient le Début, la Fin suit la
  durée saisie (1 h). » ; au survol ou au focus d'un créneau, « Début
  14:00 · Fin 15:00 » puis « libre » ou « Chevauche : … » en `--warning`
  (`.clash`), et un cadre `--accent` (`.ghost`) sur la colonne des heures
  montre la durée posée, « Nouvel événement 14:00–15:00 ». Les deux champs
  remplis portent `.picked` jusqu'à leur prochaine saisie. La durée s'y
  compte à l'horloge. **Sans JavaScript**, le bouton est un bouton d'envoi
  (`formaction`, `formnovalidate`, le motif « Ajouter des lignes » des
  recettes) vers `/agenda/choisir`, une page qui porte tout ce que le
  formulaire a envoyé en champs cachés. Ses jours et ses mois sont des
  liens, qui portent ces valeurs dans leur adresse ; ses demi-heures, une
  liste de boutons de 44 px « Début 14:00 », la Fin qu'ils donneraient à
  droite en `--muted`, les événements du jour en lignes à leur heure ; puis
  « Retour au formulaire sans changer ». Un créneau renvoie au formulaire
  avec ses valeurs, Début et Fin remplacés (la durée en temps écoulé,
  comme #794) et une `.notice` qui le dit ; une pièce jointe déjà choisie
  ne survit pas, une `.notice.warning` le dit. Le formulaire porte en tête
  un bouton d'envoi `hidden` qui enregistre : la touche Entrée d'un champ
  presse le premier bouton d'envoi d'un formulaire, qui serait sinon celui
  du calendrier.

Ce qu'elle concède :

- **un `style` inline par bloc**, le seul site de plus dans le résiduel
  d'[Composants](#composants) : aucune classe ne porte une minute ;
- **le trait de l'heure courante reste au quart d'heure** : il est posé
  par une classe (`.q1`…`.q3`), pas par un `style` ;
- **trois cibles sous les 44 px d'[Espacement](#espacement), le créneau
  d'abord** (arbitrage du 2026-11-14, « Créneau d'abord », #838) : un
  créneau de #794, 28 px de haut, la moitié d'une ligne de 56 px — les
  créneaux de 30 min de l'arbitrage du 2026-11-11 l'imposent à la hauteur
  d'une heure ; une ligne du bandeau (`.ad`), 32 px ; un bloc de moins de
  50 minutes, 26 px pour une demi-heure. Une boîte qui ne peint rien
  porterait la ligne ou le bloc à 44 px sans changer le rendu, mais elle
  se poserait sur un créneau : le `.slot` du bandeau est sous toute sa
  surface, les `.slots a` des heures sous chaque bloc. Un tap à côté d'un
  événement crée, il n'ouvre pas l'événement ; ligne et bloc restent à la
  taille de la maquette. `touch-targets.spec.ts` vérifie qu'un bloc ou une
  ligne ne prend un point d'un créneau que là où il peint — son fond, une
  bordure non transparente ;
- **la table est `role="presentation"`** : ses liens se lisent dans l'ordre
  des heures, sans parcourir deux douzaines de cellules vides ;
- **la lecture commence 7 jours avant le jour** : apps/api ne liste une
  occurrence de série que si elle *commence* dans la fenêtre, et une série
  commencée la veille au soir couvre le matin.

#### Ce que #71 a livré, et ce qu'il concède

Cette spécification décrit **deux rendus** : une grille pour le PC, des lignes
construites pour le téléphone. Le coût de les rendre tous les deux ne tombe
pas sur la feuille, il tombe sur le **document** — donc payé à chaque page
vue, proportionnel aux données du foyer, sur `/agenda`, déjà la plus lourde
des sept routes qui tiennent dans le budget de réponse. L'arbitrage rendu
avant l'implémentation est donc : **un seul rendu, relu par le CSS.**

Le serveur émet la grille, une fois. Sous 861 px, un bloc
`@media not all and (min-width: 861px)` relit ces mêmes cellules en liste des
jours qui portent quelque chose (les vides tombent par `:has()`, sans que le
serveur les marque). Ce que ça concède, écrit ici pour que personne ne le
redécouvre :

- **la liste est une projection de cellules de grille**, pas des lignes
  dessinées pour un téléphone : un jour s'affichait par son numéro, pas
  « lundi 15 » — le jour de la semaine vit dans l'en-tête de table, que la
  liste masque, et le remettre dans chaque cellule coûterait du document.
  **Repris par #792**, à ce prix : un jour que la liste montre porte son
  nom dans un `<span class="phone">` devant son numéro (« jeudi 15 ») ; sur
  PC la cellule reste le numéro seul, le `display: none` de `.phone` sortant
  le nom du dessin et de l'arbre d'accessibilité. Seuls les jours listés le
  paient — quelques dizaines d'octets chacun, sur PC aussi ; coût mesuré à
  l'entrée du 2026-11-12 du [journal](#journal-des-décisions) ;
- **pas de barre ni de pastille colorée par membre** : WCAG 1.4.1 interdit
  que la teinte porte seule l'information, il lui faut donc le *nom* du
  membre à côté — un second appel API et un coût par pastille sur le
  document, c'est-à-dire exactement ce que l'arbitrage évite. À reprendre
  quand le budget de réponse le permettra. **Repris par #525**, au prix
  dit ici : `/agenda` lit la liste des membres à côté des événements, et
  chaque pastille porte la teinte de son premier membre (`.m1`…`.m8`) et
  l'initiale de chacun de ses membres (`.avatar`) ;
- **le titre d'événement atterrit sur `--t-base` (1rem)** et non sur les
  1.0625rem ci-dessus : aucun jeton ne porte cette valeur et en ajouter un
  coûte plus qu'il ne rapporte.

Ce qui est livré côté PC, en revanche, l'est en entier : la vue mois utilise
la largeur (`Width::Full` depuis #70) et sa hauteur de cellule est un minimum
porté par le `<tr>` — déclaré dans la requête 861 px, parce que sur une ligne
de tableau `height` est un plancher et sur le bloc que la liste téléphone en
fait, un plafond ; la vue semaine est **la même table sur une seule ligne**,
donc sept vraies colonnes au lieu du `flex: 1; min-width: 8rem` qui réclamait
56 rem dans un conteneur de 28 et retombait en liste verticale ; et une
journée qui déborde s'arrête à trois lignes, la dernière comptant le reste
(« +N autres ») et menant à la vue jour de ce jour (#793 ; à la vue
semaine avant), qui ne plafonne rien.

**Le mois n'est plus relu en liste depuis #836** (voir
[la grille du mois en barres](#la-grille-du-mois-en-barres-836-après-la-mini-grille-675)) :
sur téléphone comme sur PC, il est une grille de barres de titres, un second
balisage à lui que la vue semaine ne partage pas. La table de #71, sa relecture
en liste sous 861 px et son plafond de trois lignes (« +N autres ») restent
ceux de la vue semaine, qui ne plafonne rien ; la première concession
ci-dessus — la liste en projection de cellules de grille — ne vaut donc plus
que pour la semaine.

Une conséquence de cette table unique, qui n'allait pas de soi : `outside` —
le gris des jours affichés seulement parce que la grille du mois est faite de
semaines entières — **n'existe pas en vue semaine**. Les sept jours y sont
ceux qu'on a demandés, y compris quand la semaine chevauche deux mois ; les
griser dirait d'eux quelque chose de faux.

<!-- L'ancre du titre de #675, que cite l'entrée du journal du 2026-11-02 :
     une entrée atterrie ne se réécrit pas, l'ancre reste. -->
<a id="la-mini-grille-au-dessus-de-la-liste-675"></a>

#### La grille du mois en barres (#836), après la mini-grille (#675)

La liste de #71 ne montrait que les jours qui portaient quelque chose : un mois
sans événement n'affichait donc, sur téléphone, aucun repère de date.
L'arbitrage du 2026-11-02 avait mis **une mini-grille au-dessus de la liste**
(#675) : les numéros de la période, un point sous ceux qui portaient quelque
chose. Elle ne disait ni le type d'un événement ni s'il concernait le
visiteur, et la grille du PC tronquait vite à « +N autres ».

**Depuis #836 (demande du 2026-11-13, maquette validée le même jour), le
mois est une grille de barres de titres, sur téléphone comme sur PC**, sur le
modèle des agendas de téléphone (`routes/agenda/month.rs`) :

- **Six semaines de sept jours**, en cases hautes : 6,75rem au moins sur
  téléphone, 9,25rem (148 px) sur PC. En tête, les jours en initiales sur
  téléphone et abrégés sur PC, « lun. » (`aria-hidden` : chaque jour se
  nomme en entier) ; sur PC, le numéro de chaque semaine (« S46 ») sur son
  lundi, en pastille `--bg`.
- **Chaque jour est un lien vers sa vue jour, toute sa case** (`.day`) : son
  numéro en tête, aujourd'hui en pastille `--accent` (`aria-current="date"`),
  un jour d'un autre mois en `--muted`, le samedi et le dimanche sur
  `--hover`, atténué à 60 % hors du mois (le fond seul, pas le numéro). Son nom dit ce qu'il porte : « jeudi 12 novembre, 7 événements,
  3 qui te concernent », « …, aucun ne te concerne », « …, rien de prévu ».
- **Une barre par événement**, une ligne de titre coupée par des points de
  suspension, la vue jour le lisant en entier ; « ↻ » devant un événement
  récurrent, « ☐ » / « ☑ » devant une tâche. Un événement d'un jour porte la
  teinte et le liseré de son premier membre : **pleine** s'il concerne le
  visiteur (il en est assigné, ou il l'a créé sans assigné), **à contour**
  s'il concerne d'autres membres (`.oth`, contour dans la teinte, fond de la
  case) — la forme porte la différence, pas la teinte seule (WCAG 1.4.1).
- **Un événement de plusieurs jours** — sur la journée entière, ou de 24 h ou
  plus, la règle du bandeau de la vue jour — est une barre sur toutes ses
  colonnes, coupée aux bords de la semaine et reprise la semaine suivante,
  dans l'ocre des jours générés (`.gen`). Un jour national et des vacances
  scolaires (#565) y sont aussi des barres ocre, du texte et pas des liens,
  sans membre ; les vacances couvrent leurs jours comme un événement de
  plusieurs jours.
- **Trois barres par jour sur téléphone, quatre sur PC**, puis « +N » (« +N
  autres » au lecteur d'écran) vers la vue jour. Les barres de plusieurs jours
  prennent leurs lignes d'abord, les plus anciennes puis les plus longues ;
  puis, jour par jour, les jours nationaux, les événements de la journée, les
  autres dans l'ordre des heures, chacun à la première ligne libre de sa
  colonne. Les barres de la quatrième ligne sont `.pc`, et un jour qui en
  cache a deux « +N », chacun émis dès qu'il compte quelque chose : un
  `.phone`, ce que cachent les trois premières lignes, et un `.pc`, ce que
  cachent les quatre — même quand les deux comptes sont égaux.

**Un seul balisage pour les deux largeurs** : la mini-grille et la liste du
mois disparaissent, et `/agenda` s'allège (voir le journal, entrée du
2026-11-14). Le placement passe par des classes (`.c1`…`.c7`, `.s2`…`.s7`,
`.l0`…`.l4`), aucune par un `style=` : le résiduel de
[Composants](#composants) ne bouge pas.

**Concession, arbitrée le 2026-11-14 (« Garder 12 px, consigner »)** : sur
téléphone, le titre d'une barre est en 12 px (0,75rem), sous le
[plancher typographique](#plancher-typographique-sur-téléphone) de 14 px. Sept
colonnes sur 390 px laissent une cinquantaine de pixels par jour, et la
maquette validée dessine ces 12 px ; un titre lu en entier est à une touche
de là, dans la vue jour. Sur PC, le titre est en `--t-sm`, au-dessus du
plancher. Une barre fait 19 px de haut sur téléphone ; 24 px sur PC, 26 à
contour, et toute barre d'une ligne qui en porte une à contour. « +N » fait
20 px sur téléphone et 24 sur PC (mesurés à 390 et 1280 px), sous les 44 px
d'[Espacement](#espacement), comme la maquette les dessine ; le
jour qui les porte, lien vers la vue jour, fait toute la case.

**Ce qui reste de #675** : la vue semaine garde sa mini-grille au-dessus de la
liste sous 861 px — sept jours, chaque jour un lien de `--s12` vers sa vue
jour, un point et « 15 juillet, 2 événements » sur un jour qui porte quelque
chose — et « Rien de prévu cette semaine » quand la liste est vide.

#### Plusieurs familles à la fois (#622)

Arbitrage du 2026-10-28 : l'agenda montre une famille, plusieurs ou toutes.
Un membre de plus d'une famille a, sous l'en-tête de la page, un formulaire
`GET` sans script : une pastille `.pick` par famille, cochée si elle est
affichée, dans la couleur de sa famille (`data-accent` sur la pastille, sa
`.swatch` peinte par `[data-accent] > .swatch`), puis « Toutes » et
« Afficher ». La sélection va dans l'URL (`?familles=<id>`, répété, ou
`?familles=toutes`) et dans un cookie distinct de la famille active, qui ne
change pas. Sans l'un ni l'autre : la famille active seule, l'agenda d'avant.
Avec une seule famille, pas de formulaire.

Depuis #750, avec JavaScript (`data-families` sur le formulaire, qui nomme
la famille active), chaque case envoie le formulaire et « Afficher » est
masqué. « Toutes » est cochée dès que toutes les familles sont affichées ;
la cocher coche toutes les familles, la décocher ne laisse que la famille
active. La dernière famille cochée ne se décoche pas : un `dialog` dit
« Au moins une famille doit rester affichée. », la case reste cochée et
rien n'est envoyé. Sans JavaScript, « Afficher » reste (repli décidé dans
l'issue).

Dans une vue de plusieurs familles, chaque pastille d'événement porte **sa
famille** : sa couleur en liseré gauche (`.chip[data-accent]`, `--s1` en
`--accent`, la règle `[data-accent]` de #538 pointant `--accent` sur la
teinte) et son nom en `.sr-only` à la fin du nom du lien, le formulaire
au-dessus disant quelle couleur est à qui. À l'écran, le liseré est donc une
couleur sans nom à côté : **exception** à la règle « la couleur n'est jamais
le seul porteur d'information » (WCAG 1.4.1, voir les teintes des membres),
arbitrée dans #622, et non conformité à cette règle.
Le panneau du jour d'un PC écrit le nom en clair avant les personnes. La
teinte du membre reste le fond de la pastille. Une famille dont les
événements n'ont pas pu être lus est nommée dans une notice d'erreur ; les
autres s'affichent. Une famille qui n'est pas l'active, même seule à
l'écran, est portée dans le lien de ses pastilles (`famille=<id>`) : sans
lui, la page de l'événement, lue dans la famille active, ne le trouve pas.
Seule, elle ne porte ni liseré ni nom.

La feuille gagne une règle. Le document, lui, gagne le formulaire et, par
pastille d'une vue de plusieurs, l'attribut, le nom et — pour une famille
qui n'est pas l'active — `famille=<id>` dans son lien. Mesuré le 2026-11-06
sur `/agenda` avec `npm run seed` (40 événements) puis deux familles de plus
portant chacune une copie de ce mois, gzip de Node (`node:zlib`, niveau par
défaut) : une famille, 21 912 o bruts / 5 151 o compressés ; les trois
familles semées, vue par défaut (l'active seule, le formulaire affiché),
22 891 / 5 424 ; `?familles=toutes`, 38 884 / 6 489, pour 84 éléments
`.chip` (les « +N autres » compris) au lieu de 40.

### Plancher typographique sur téléphone

`--t-xs` (0.8125rem / 13 px) est trop petit pour un écran consulté à bout de
bras dans une cuisine. **Sous 861 px**, remonter le plancher :
`--t-xs` → 0.875rem et `--t-sm` → 0.9375rem. Le corps reste à 1rem, les titres
d'événement passent à 1.0625rem.

Livré par **#70**, et par l'autre bout : `:root` porte les valeurs téléphone
et c'est le `@media (min-width: 861px)` qui rend à l'échelle ses propres
chiffres — la feuille est écrite mobile first. #71 n'y touche pas ; le titre
d'événement, lui, s'arrête à `--t-base` (voir ci-dessus).

**Une exception, arbitrée le 2026-11-14 (#836)** : le titre d'une barre de la
grille du mois est en 12 px sur téléphone, sous ce plancher — voir
[la grille du mois en barres](#la-grille-du-mois-en-barres-836-après-la-mini-grille-675).

---

## Composants

Classes à définir dans `style.css`, en remplacement des 173 attributs
`style="..."` recensés dans les routes :

| Classe | Remplace |
|---|---|
| `.page-header` | le motif titre + actions, dupliqué dans 6 fichiers |
| `.list-row` | la ligne de liste, dupliquée dans 9 endroits |
| `.card` | l'encadré `padding:1rem;border:1px solid…`, dupliqué 3 fois |
| `.badge` / `.badge.warn` | les pastilles, dupliquées 4 fois |
| `.avatar` | l'initiale colorée d'un membre (nouveau) |
| `.chip` | la pastille d'événement du calendrier |
| `.field` | le bloc `<label>` + champ, avec `input`, `select` **et `textarea`** |
| `.btn` (+ `.secondary`, `.danger`, `.sm`) | `button, .button` et ses variantes |
| `.notice` (+ `.success`, `.warning`, `.error`) | la classe actuelle, complétée |
| `.navlink` | les liens de navigation, avec état `aria-current="page"` |

**Le bouton primaire ne porte pas de bordure grise.** Aujourd'hui
`button, .button` cumule `background: var(--accent)` et
`border: 1px solid var(--border)`, ce qui cercle chaque bouton bleu d'un gris
sans signification.

### Classes de soutien

L'extraction (#68) a eu besoin de quelques classes que le tableau ci-dessus ne
nommait pas — chacune remplace un motif recopié dans plusieurs routes, et
aucune n'introduit de valeur hors des échelles, `.switch` excepté, dont la
ligne dit lesquelles et d'où elles viennent :

| Classe | Rôle |
|---|---|
| `.split` | la primitive de `.page-header` et `.list-row` : une ligne dont les extrémités s'écartent, portée aussi par un `.notice` qui contient une action |
| `.actions` | un groupe de contrôles côte à côte (boutons, formulaire de filtre, cellule d'actions) |
| `.list` | un `<ul>` de `.list-row` : les séparateurs viennent des lignes, donc ni puces ni retrait |
| `.list-row.stacked` | une ligne dont le contenu s'empile (une recette et son résumé) |
| `.card.inline` | la même carte disposée en une seule ligne de champs (formulaires « ajouter un article ») |
| `.field.inline` | l'étiquette d'une case à cocher, à côté de son texte |
| `.switch` | un réglage activé ou désactivé (#853), sur `/account/notifications` : un `<input type="checkbox" role="switch">` natif dessiné en piste de 52 × 32 px et bouton rond de 24 px (`--r-sm`, la moitié de son diamètre), à gauche de son libellé sur une ligne de 48 px — la ligne entière est le `<label>`, donc la cible ; aucun texte d'état, `role="switch"` et `checked` le disent, et le bouton change de côté, donc la couleur ne le dit jamais seule (WCAG 1.4.1). Désactivé : piste `--hover`, liseré et bouton `--muted` ; activé : piste `--accent`, bouton `--accent-fg`. Focus : anneau `--accent` de 2 px, décalé de 2 px. Aucun mouvement du bouton, donc aucune règle `prefers-reduced-motion` ; en couleurs forcées, le bouton prend `CanvasText`. Le formulaire porte `data-lock-on-change` : le temps de l'envoi, ses champs sont `disabled`, chaque ligne entière à l'opacité 0,6 — le libellé avec le contrôle, comme la maquette le dessine —, et lui `aria-busy`. Trois valeurs sortent des échelles, reprises de la maquette v7 validée de #853 : la largeur de la piste, 52 px ; le retrait du bouton dans la piste, 3 px ; sa position allumée, 23 px du bord gauche (52 − 24 − 3 − 2 × 1 px de liseré) |
| `.done` | ce qui est déjà traité : tâche complétée, article coché |
| `.pack` | dans `.what` d'une ligne de courses (#824), les paquets à acheter après la quantité exacte, en `--fg` et en 600 sur le `--muted` de la ligne |
| `.multiline` | un texte dont les retours à la ligne sont ceux de l'auteur (message, méthode d'une recette) |
| `.current` | la cellule d'aujourd'hui, l'occurrence sur laquelle une fiche est ouverte |
| `.cal`, `.cal-cell`, `.cal-day` | l'agenda : une seule grille, que la vue mois affiche sur six semaines et la vue semaine sur une — la vue semaine seule depuis #836, le mois étant `.month`. `.cal-week`/`.cal-col` ont disparu avec #71 — la bande de semaine était un `flex` séparé, elle est aujourd'hui la même table. Depuis #793, le numéro de chaque jour est un lien vers sa vue jour, souligné en `--accent` dans la couleur du numéro (`.cal-day a`) — la pastille d'aujourd'hui est elle-même en `--accent`. Depuis #838, ce lien est une cible de 44 × 44 px sur PC (le numéro dessiné en 28 × 28, un padding de `--s2x` autour, décalé de `--s1` à gauche pour s'aligner sur le bord de la case) et de 48 px de haut dans la liste du téléphone (un padding vertical qui prend celui du haut du jour) ; la pastille d'aujourd'hui est le fond du lien rogné à son contenu (`background: … content-box`), son rayon `--r-sm` + `--s2x` : sur PC, où le padding fait le tour, la pastille garde `--r-sm` ; sur téléphone, sans padding sur les côtés, ses coins sont elliptiques, 20 × 8,5 px, comme dans la maquette validée. Le rayon de 20 px arrondit aussi la cible du lien d'aujourd'hui, le navigateur ne la touchant que dans sa forme : ses quatre coins, hors de la courbe, ne réagissent pas au clic (en (1, 1) ou (3, 3) px de l'angle de sa boîte, par exemple) |
| `.composer`, `.live-status` | la zone de saisie de la messagerie et sa ligne d'état. Depuis #528, le champ et « Envoyer » (l'icône d'envoi devant le mot, à `--s1` de lui) sur une ligne, un `.notice` éventuel (erreur, message auquel on répond) sur la sienne au-dessus — son lien « Annuler » en `--accent`, 600 ; le champ part d'une ligne et grandit avec son texte jusqu'à `--s16` × 2 là où `field-sizing` existe, défile ailleurs. `.content > .composer` colle au bas du viewport sur PC (#72) **et**, depuis #528, sur téléphone, au-dessus de la barre d'onglets : son pied y vaut `--s16`, la hauteur réservée à la barre. Le sélecteur descendant *direct* est le point — la même classe habille le formulaire d'édition d'un message, qui ne doit pas coller |
| lien de texte | un lien sans classe — dans une phrase, une colonne `.links`, le pied de page, une `.notice`, un document `.prose` — et `.more`, `.replies` (#752), `.more-recipes` (#814), `.change` (#816), `.quit` (#823) : `--accent`, 600, **sans soulignement au repos**, pour une « meilleure lecture » que le soulignement du navigateur (demande du 2026-11-08). Le soulignement revient au survol et au focus clavier : la couleur n'est jamais le seul indice (WCAG 1.4.1), la graisse en est un autre. La règle est dans `:where()` et ne pèse rien : un lien qui a sa boîte (`.btn`, `.tile`, `.chip`, `.navlink`, `a.list-row`, `.filters a`, `.mini a`) garde son rendu, et les deux moitiés du `.segment` sont exclues, sans quoi la non-courante passerait en 600. `.member` et `.quote`, dans la couleur de leur ligne, restent soulignés. `--accent` est mesuré sur `--bg`, `--surface`, `--hover`, `--warning-soft` et `--success-soft`, les fonds où un tel lien se pose |
| `.quote` | la citation du message auquel une réponse répond (#465), au-dessus de son contenu : un lien vers la ligne citée, filet gauche en `--border`, portée avec `.muted` qui lui donne couleur et taille. Le composeur qui répond nomme son message dans un `.notice` nu |
| `.member` | le nom d'un membre, avec ou sans son `.avatar`, en lien vers sa fiche (#466) : liste des membres, auteur d'un message, assignés d'un événement. Le lien porte le nom accessible, l'avatar qu'il contient reste `aria-hidden`. `--s12` dans les deux sens pour la cible de 44 px ; la couleur est celle de la ligne (`inherit`), le nom se lit comme avant d'être un lien. Construit par une seule fonction, `app::member_link` |
| `.msgs`, `.msg` (+ `.mine`) | la conversation de la messagerie (#528), remplaçant les `.list-row` du fil : une colonne par message — l'auteur et l'heure (`message_meta`), la `.quote`, la bulle, « n réponses », les actions. La bulle est le `.multiline` du contenu, **et lui seul** : ni lien ni contrôle, dont les couleurs ne sont pas faites pour `--accent`. Celles des autres à gauche, `--fg` sur `--surface` cerclé de `--line` ; les vôtres (`.mine`, #72 : fondé sur l'écriture, jamais sur la permission) à droite, `--accent-fg` sur `--accent`. Le coin du côté de l'émetteur reste presque carré (`--s1`), la bulle s'arrête à 80 % de la ligne. Les actions gardent la largeur de la ligne, pour le formulaire d'édition ouvert |
| `.replies` | « n réponses » sous un message auquel on a répondu (#528) : un lien vers la première réponse, `--accent`, 600, `--t-sm`, `--s12` de haut. Compté sur les messages de la page (`replies_in_window`, `apps/shared`) : l'API ne donne pas le nombre, et une réponse sur une autre page n'est pas vue |
| `summary` | le déclencheur d'une disclosure (#72) — élément, pas classe. Il portait `btn secondary sm` : une disclosure déguisée en bouton, dont la boîte masquait la pastille native qui est son affordance |
| `.actions > details[open]` | une disclosure ouverte prend la largeur de sa ligne (#72), ce que le `min-width: 16rem` inline du champ d'édition demandait à sa place |
| `.app`, `.content`, `.w-form`, `.w-read`, `.tabs` | la coque responsive de #70 : la grille sidebar + contenu, la colonne de contenu et ses deux largeurs bornées, la barre d'onglets qui devient la sidebar |
| `.pc`, `.phone` | ce qu'une seule des deux dispositions de la navigation dessine (#523) : `.pc` disparaît sous 861 px, `.phone` au-dessus. `display: none`, donc hors de l'arbre d'accessibilité aussi — c'est ce qui donne à un même lien deux libellés et un seul nom à la fois |
| `.brand` | la marque « MHome » en tête de la colonne latérale (#523) : le symbole du logo (`.logo`, #542 ; l'icône de l'accueil avant lui), le mot dans la police et la graisse des titres. Un paragraphe, pas un lien : Accueil est juste en dessous |
| `.logo` | le symbole du logo, inline (#542, voir [Logo](#logo)) : la tuile en `--accent`, le dessin en `--accent-fg`, `1.5em` de côté. Le balisage ne porte que la géométrie ; les couleurs viennent de la feuille, donc du thème et de la couleur de la famille |
| `.profile` | le dernier lien de la navigation (#523), vers `/account` : l'initiale et « Profil » sur téléphone ; sur PC, au pied de la colonne, l'initiale, le nom et la famille active en `.muted` |
| `.segment` | Stocks \| Recettes en tête de ces deux pages, sur téléphone seulement (#523) : deux liens qui se partagent la ligne, celui de la page courante sur `--surface` et en 600, le tout sur `--border`. Une `<nav aria-label="Cuisine">` |
| `.skip-link` | le lien d'évitement (#144, WCAG 2.4.1) : premier élément de `<body>` sur les deux coques, vers `<main id="main">`. Rogné par `clip-path` tant qu'il n'a pas le focus — ni `display: none` ni `visibility`, qui le sortiraient de l'ordre de tabulation — puis posé au-dessus de la sidebar collante avec l'anneau de focus des liens |
| `footer.links.centered` | le pied de page de toute page (#419) : les trois documents légaux, en une ligne centrée qui revient à la ligne quand elle est pleine, en `--t-sm` et en `--accent` comme tout lien `.links`. Ni fond ni filet. Il ne porte aucune règle propre : c'est `.links.centered`, la même ligne que les liens de compte sous le formulaire de connexion |
| `.actions.stacked` | un groupe de contrôles empilés, chacun étiré sur toute la largeur (#419) : « Continuer avec Google » sous les formulaires de connexion et d'inscription, à la largeur du bouton du formulaire et non à celle de son libellé. Même sélecteur que `.list-row.stacked` |
| `.sr-only` | un texte dit aux technologies d'assistance et dessiné pour personne (#463) : le « (3 non lus) » qui suit la pastille `.badge.warn` de l'onglet Messagerie, elle-même `aria-hidden`. Hors du flux, une boîte de 1 px rognée : le motif habituel de texte masqué visuellement |
| `.pw-meter`, `.pw-bar` | la jauge de robustesse sous un mot de passe qu'on choisit (#461), construite par `enhance.js` sur `data-pw-meter` : sans JavaScript elle n'existe pas. Le libellé (« trop court », « faible », « correct », « solide ») porte le niveau dans une région `aria-live="polite"` ; la barre, en `currentColor`, le répète dans le jeton sémantique du niveau (`--error`, `--warning`, `--success`), que le libellé porte aussi — trois paires sur `--bg` que mesure le garde-fou de contraste |
| `.icon` | une icône du jeu (#522), voir [Icônes](#icônes) : la taille, et le trait que le balisage ne porte pas |
| `a.list-row`, `label.list-row` | une ligne qui est elle-même la commande (#529) : un réglage du profil (le lien prend toute la largeur de la carte), ou le `<label>` d'un bouton radio — une famille à rendre active, un thème de l'apparence. Toute la ligne est la cible, `--s12` de haut, dans la couleur et la taille du corps ; le bouton radio, sur la ligne de son texte et centré sur lui, prend `--accent`. Clé sur l'élément depuis #674 : la classe `.family` ne couvrait que les familles, et les choix du thème empilaient leur bouton au-dessus de leur nom |
| `.profile-head` | l'en-tête du profil (#529) : l'icône du compte, le nom en `<h1>` et l'e-mail. L'icône est le même `.avatar`, à `--s16` ; la photo le remplit comme elle remplit le petit |
| `.eyebrow` | un micro-libellé en capitales (#524) : la date au-dessus de « Bonjour » sur l'accueil, le jour d'une colonne de la semaine. `--t-sm`, 600, `--muted`, `0.04em` d'approche ; les capitales viennent de la feuille, le balisage écrit « mercredi 28 octobre ». Avec lui, `hgroup > h1` perd sa marge : le titre et sa date se suivent |
| `.dash` | la grille des cartes de l'accueil (#524) : deux colonnes sur téléphone, où les deux tuiles se partagent une ligne et chaque carte (`section`) prend la ligne entière ; sur PC, autant de colonnes de 16 rem qu'il en tient, chaque carte à sa propre hauteur. L'écart de la grille fait l'espacement des cartes, qui perdent leur marge |
| `.tonight`, `.also`, `.more-recipes` | la carte « Ce soir » de l'accueil (#814), « Ce midi » avant 15 h à Paris, en tête de `.dash`, derrière la seule carte « Minuteurs en cours » (`.timers-live`, #1018) quand celle-ci est montrée ; elle n'est dessinée que si une recette est planifiée aujourd'hui pour ce repas — une recette du jour sans repas n'en est pas. Le titre, un `<h2>` sans lien ; le nom de la recette en lien vers sa fiche, en `--t-lg` (`.dish`) ; puis sa durée et « Tout est en stock » en `.badge.ok` ou « Il vous manque n ingrédients », un lien en `.badge.soon` qui ouvre la `dialog` des éléments manquants (#560), en `.meta` comme sur le planning. Une seconde recette du même repas suit en `.also`, nom en lien et durée, tout en `--muted` ; au-delà de deux, « … » (`.more-recipes`, 48 × 48 px, un lien de texte) mène à `/recipes/week`, nommé « 2 autres recettes ce soir, voir le planning ». Les recettes vont par heure de planification, puis par nom. « Mode cuisine » (#823) y viendra en seul bouton |
| `.tile` (+ `.warn`) | une carte qui est elle-même le lien (#524) : une icône sur `--accent-soft`, un nombre en `--t-2xl`, ce qu'il compte. Les articles à acheter, avec une jauge `<progress>` des articles cochés — `aria-hidden`, la ligne « 2 sur 5 cochés » le dit en mots ; les produits qui périment dans les sept jours, en `.warn` : `--warning` sur `--warning-soft`, sans ombre. Au survol, la bordure transparente de la carte prend `--border` |
| `progress` | la jauge d'une tuile (#524) — élément, pas classe : la forme de `.pw-bar`, piste `--line` et remplissage `currentColor` (`--accent`), en trois règles parce que chaque moteur nomme ses deux parties à sa façon |
| `.more` | le lien d'une carte vers sa page, dans l'en-tête de la carte à côté du titre (#524) : `--accent`, 600, `--s12` de haut ; un lien de texte depuis #752, sans soulignement au repos. Plus utilisé sur l'accueil depuis #749 : le titre de chaque carte y est le seul lien vers sa page (#584), dans le `<h2>`, souligné, dans la couleur du titre (`.dash h2 > a`, `inherit`) et non en `--accent`, `--s12` de haut pour la cible de 44 px ; souligné au repos même après #752, faute de l'accent pour le dire lien. Reste sur `/notifications`, dans la carte « Recettes prévues » de `/grocery-list` et dans l'aperçu de couleur des réglages de famille (`groups/settings.rs`, un `<span class="more">Voir tout</span>` décoratif) |
| `.when`, `.what` | une ligne de la carte « Aujourd'hui » (#524) : l'heure dans une pastille `--accent-soft` (« Journée », « En cours », ou le jour abrégé et la date d'un jour suivant, « jeu. 12/11 » depuis #792), puis le titre sur le nom des assignés ; l'avatar au bout de la ligne, centré sur elle |
| `.days` | la semaine de l'accueil sur PC (#524) : sept colonnes, aujourd'hui et les six jours suivants, chaque occurrence une `.chip` de l'agenda ; la colonne du jour porte `.current` et dit « aujourd'hui » en toutes lettres |
| `.fab` | le « + » flottant de l'accueil sur téléphone (#524), un `.btn` vers `/agenda/new` nommé « Ajouter un événement » : fixé au-dessus de la barre d'onglets, sans ombre — celle des cartes reste la seule élévation. La page s'allonge de sa hauteur (`body:has(.fab)`), pour qu'en bas de page il ne couvre rien. L'agenda le porte aussi depuis #525 |
| `.m1` … `.m8` | la teinte d'une pastille de l'agenda (#525) : 16 % de la couleur du membre dans `--surface`, le fond d'événement de [Couleur](#ce-que-les-écrans-repris-peindront-en-sombre), texte `--fg` — une classe et non un `style=`, choisie par `agenda::calendar::member_tint` sur le même hachage que la couleur du membre. La pastille porte aussi l'initiale de chacun de ses membres, et une pastille qui ne nomme personne reste neutre. Une tâche faite n'est pas teintée : `--muted` tombe sous AA sur les teintes sombres. Sur PC, une pastille tient une ligne, coupée par des points de suspension ; le lien garde le titre entier pour nom |
| `.agenda` | la grille de l'agenda et, sur PC, le panneau du jour à côté d'elle (#525) — en dessous quand la colonne est trop étroite pour les deux. Le panneau est une `.card.pc` : le jour de `?date=` (aujourd'hui sans paramètre), une ligne par occurrence avec l'heure en `.when`, le titre sur les noms, les initiales au bout. Ses lignes ne sont pas des liens : la pastille de la grille en est un. Sur PC, chaque jour de la grille est une case à lui (`border-spacing`), aujourd'hui cerclé en `--accent` et son numéro en pastille pleine |
| `.views` | Jour \| Semaine \| Mois en tête de l'agenda (#525, Jour depuis #793), sur téléphone comme sur PC : un `.segment` (`<nav aria-label="Affichage">`), la vue affichée en `aria-current="true"`. À côté, `‹` · « Aujourd'hui » · `›`, qui avancent d'un jour, d'une semaine ou d'un mois selon la vue ; « Nouvel événement » sur PC, le `.fab` de l'accueil sur téléphone |
| `.mini` | la période de l'agenda d'un coup d'œil sur téléphone (#675), au-dessus de la liste des jours — la vue semaine seule depuis #836 : un `<table>` `.phone` de sept colonnes, les initiales des jours en en-tête (le nom entier en `aria-label`), le numéro de chaque jour, ceux d'un autre mois en `--muted`, aujourd'hui en aplat `--accent` avec `aria-current="date"`. Chaque jour est un lien de `--s12` vers sa vue jour (#793 ; un jour qui portait quelque chose menait avant à son entrée dans la liste, `#jAAAA-MM-JJ`) ; un jour qui porte quelque chose est en 600 avec un point `currentColor` sous son numéro et « 15 juillet, 2 événements » pour nom (`.mini a:has(.sr-only)`), les autres en 400 avec leur seul numéro. Quand la liste est vide, « Rien de prévu cette semaine » la remplace, `.phone` aussi. Voir [La mini-grille](#la-grille-du-mois-en-barres-836-après-la-mini-grille-675) |
| `.month`, `.dh`, `.wk`, `.day`, `.wn` | la grille du mois (#836), sur téléphone comme sur PC : `.month`, une carte à plat (`--surface`, filet `--line`) ; `.dh`, les jours de la semaine en tête, `--muted` sur `--bg`, `aria-hidden` ; `.wk`, une semaine, une grille de sept colonnes dont la première ligne porte les numéros et les suivantes les barres ; `.day`, un jour, lien vers sa vue jour haut de toute sa semaine sous ses barres, nommé par ce qu'il porte, son numéro en tête (`--t-sm`, 600), aujourd'hui en pastille `--accent`, un jour d'un autre mois en `--muted` et 400, samedi et dimanche sur `--hover`, à 60 % hors du mois ; `.wn`, le numéro de la semaine sur son lundi, en pastille `--bg`, PC seulement. Voir [la grille du mois en barres](#la-grille-du-mois-en-barres-836-après-la-mini-grille-675) |
| `.bar` (+ `.oth`, `.gen`), `.plus`, `.c1`…`.c7`, `.s2`…`.s7`, `.l0`…`.l4` | une barre de la grille du mois (#836) : une ligne de titre coupée par des points de suspension, 12 px sur téléphone (concession arbitrée le 2026-11-14) et `--t-sm` sur PC, le fond et le liseré `--s1` d'une pastille — la teinte du membre (`.m1`…`.m8`) ; `.oth`, à contour dans cette teinte sur le fond de la case, pour un événement d'autres membres ; `.gen`, l'ocre d'un événement de plusieurs jours, d'un jour national ou de vacances scolaires ; `.done`, une tâche faite, sans teinte. Un événement est un lien vers sa fiche, un jour national un `<span>`. `.plus`, le « +N » d'un jour vers sa vue jour, souligné en `--accent`, 600. Placées par leur première colonne (`.c1`…), les colonnes qu'elles couvrent (`.s2`…) et leur ligne (`.l0`…, `.l4` portant le « +N » d'un PC) |
| `.nat`, `.hol` | les jours nationaux de l'agenda (#565), dans la vue semaine depuis #836 (le mois les dessine en barres `.gen`), lus par un appel de plus à côté des événements (`GET /groups/:id/national-days`) et absents si cet appel échoue. `.nat` : la ligne d'en-tête d'un jour, sous son numéro et avant ses pastilles — férié, changement d'heure, fête —, un `<p>` en `--muted` à la taille d'une pastille, ni lien ni `.chip`, qui passe à la ligne au lieu d'être coupé. `.hol` : une période de vacances scolaires de la zone de la famille, une bande `--accent` de `--s1` en haut de chaque jour couvert (en couleurs forcées, qui suppriment `box-shadow`, une bordure haute de même largeur) ; son nom est écrit en `.nat` le premier jour, le premier jour de la grille et chaque lundi, et en `.sr-only` les autres jours — jamais la couleur seule. Sur téléphone, un jour dont un nom est écrit entre dans la liste (`:has(.chip, .nat)`) et la `.mini` en fait un lien nommé « 25 octobre, Passage à l'heure d'hiver » |
| `.allday`, `.ad` (+ `.gen`) | le bandeau « Journée » de la vue jour (#793) : une carte à plat (`--surface`, filet `--line`) titrée `h2.eyebrow`, une ligne `.ad` par jour national, vacances scolaires ou événement d'un jour ou plus — le fond et le liseré `--s1` d'une pastille, la teinte du membre (`.m1`…`.m8`, et son liseré) sur un événement d'un jour, l'ocre des jours générés (`.gen` : liseré `--warning` sur `--warning-soft`, texte `--fg`) sur un jour national et un événement de plusieurs jours, initiales gardées. Un événement est un lien vers sa fiche, un jour national un `<p>` ; le lien garde sa ligne de 32 px, sous les 44 px, pour ne pas couvrir le `.slot` du bandeau (#838). Voir [vue jour](#lagenda-sur-téléphone--vue-jour) |
| `.hours-scroll`, `.hours` | les heures de la vue jour (#793) : un défileur d'au plus 70 % de la fenêtre, ouvert sur 08:00 (`#h8`, `scroll-initial-target`), qui tient une table `role="presentation"` d'une ligne par heure écoulée (23, 24 ou 25), 56 px chacune, chaque heure nommée dans sa première colonne en `--muted` à `--t-xs`, un filet `--line` par heure tiré du fond de la table |
| `.blk` (+ `.short`, `.mid`, `.cut-s`, `.cut-e`), `.sub`, `.fam` | un événement horaire de la vue jour (#793) : un lien en `position: absolute` dans la cellule de l'heure où il commence, placé à la minute par son `style` inline (`top`, `bottom`, `left`, `right` en % de l'heure et de la largeur, `day::inset`), aussi haut qu'il dure (30 min au moins) et débordant sur les heures suivantes ; les blocs qui se chevauchent se partagent la largeur en colonnes (`day::lanes`). Fond et liseré `--s1` de son membre (la teinte d'une pastille). Ses lignes : le titre, coupé par des points de suspension ; les heures (« 10:00–11:30 ») et les initiales (`.sub`) ; `.fam` — pastille et nom de la famille — dans une vue de plusieurs familles. Une ligne qui ne tient pas sous les autres passe dans une colonne hors de vue (`flex-flow: column wrap`, un écart de la largeur du bloc), un élément de `.sub` qui ne tient pas à une ligne hors de vue : rien n'est coupé par le bord, ce qui ne tient pas est retiré. `.short` : sous trois quarts d'heure, une ligne, l'heure d'abord ; sous 9em de large, le titre seul, sans les heures (#836). `.mid` : sous l'heure, la famille dans `.sub`, à côté des heures, 4em au moins. `.cut-s`/`.cut-e` : coupé au bord du jour, ce bord plat et tireté. Une tâche faite est `.done`, sans teinte. Sous 50 minutes, une cible de moins de 44 px de haut, sans boîte qui l'étende sur les créneaux (#838) |
| `.now` (+ `.q1`…`.q3`) | l'heure courante dans la vue jour d'aujourd'hui (#793) : un trait `--accent` de `--s2` sur son heure, au quart près, posé au rendu, « Il est 14:20 » en `.sr-only` ; en tête, une pastille `--accent` de `--s2x` centrée sur le trait (#836), une bordure, que les couleurs forcées repeignent ; il laisse passer le pointeur aux blocs et aux demi-heures dessous (`pointer-events: none`, #963) |
| `.slots`, `.slot` | créer depuis la vue jour (#794) : `.slots`, après la table des heures, un lien par demi-heure (28 px, la moitié d'une ligne) sur toute la largeur des heures, leurs noms compris, sous les blocs ; `.slot`, un lien sous les entrées du bandeau « Journée », sur toute sa surface. Rien n'est dessiné au repos ; au survol, un filet `--border` intérieur ; au focus clavier, l'anneau des liens, ramené dans la boîte (le défileur rognerait son débord). Le nom est en `.sr-only` : « Créer un événement le jeudi 12 novembre à 09:30 », « Créer un événement sur la journée du jeudi 12 novembre » |
| `.sheet` | le formulaire d'un nouvel événement en feuille (#525) : la famille en `.eyebrow` au-dessus du titre, une croix « Fermer » vers l'agenda, puis les champs dans l'ordre de la maquette — titre, horaires, récurrence, rappel, membres —, ce qu'elle ne dessine pas ensuite. Une `.card` ; sur téléphone, bord à bord et arrondie en haut. Les fieldsets qu'elle contient y perdent leur carte. Depuis #527, la même feuille porte l'ajout d'un article du stock — la famille en `.eyebrow` (« Dans le stock de … »), la croix vers `/stocks` — et la reprise d'une photo de code illisible. Depuis #1044, son `.page-header` ne passe plus à la ligne (`flex-wrap: nowrap`) et aligne ses deux bouts en haut (`align-items: flex-start`) : « Fermer » reste à côté du titre, en haut à droite, quelle que soit la longueur de l'`.eyebrow` (l'enseigne d'un ticket), et c'est le `hgroup` qui se coupe (`min-width: 0`, `overflow-wrap: anywhere`). Vaut pour les cinq feuilles : nouvel événement, ajout d'un article, reprise d'une photo de code, import d'un ticket, vérification d'un ticket. Sur celles qui portent une `.eyebrow`, la croix remonte de quelques pixels par rapport au centrage d'avant ; sur la reprise d'une photo de code, sans `.eyebrow`, c'est le titre qui remonte, la croix ne bouge pas |
| `.picks`, `.pick` | « Assigné à » en pastilles (#525) : la case, l'initiale du membre, son nom ; une case cochée prend `--accent-soft` et une bordure `--accent`. La case reste dessinée et reste le contrôle, le nom reste son libellé |
| `.groceries` | la liste de courses (#526) : une carte — « x sur y dans le panier » et sa jauge `<progress>`, l'ajout rapide, puis les sections « À acheter » et « Dans le panier », tirées de l'état coché seul, en `h3.eyebrow` dans la police du corps — et, sur PC, une colonne `.pc` à côté d'elle, en dessous quand la largeur manque : les suggestions (le stock bas absent de la liste, chacun mis sur la liste d'un seul bouton) et les recettes « À réaliser », avec un lien vers les recettes |
| `.quick-add` | l'ajout rapide de la liste de courses (#526) : article, quantité, unité et « Ajouter » sur une ligne quand ils y tiennent ; chaque champ prend la largeur de son libellé. Depuis #530, la même ligne porte l'invitation par e-mail des paramètres de la famille : « E-mail à inviter » et « Inviter » |
| `.tick` | la case d'une ligne de la liste de courses (#526) : le bouton d'envoi de son formulaire, dessiné en carré de `--s12` (48 px, au-dessus des 44 px de la maquette), donc sans JavaScript. Cochée, le bouton primaire et sa coche ; pas encore, le bouton secondaire bordé de `--muted` — `--border` y ferait 1,3:1 sur `--surface`, sous les 3:1 du bord d'un contrôle. Son nom dit l'action, « Cocher Pain » / « Décocher Pain » |
| `.search` | la recherche des stocks (#527) : un formulaire GET d'un seul champ `type="search"`, nommé « Chercher un produit » par un texte `.sr-only` ; la loupe se dessine dans la boîte, donc la boîte est le `<label>` et le champ y perd sa bordure. Elle garde le lieu et les deux autres filtres par des champs cachés |
| `.filters` | la rangée de filtres des stocks (#527), une `<nav aria-label="Filtres">` de liens en pastilles de `--s12` de haut : « Tout », chaque lieu que tient la liste (la catégorie, texte libre, comparée sans casse), « Stock bas », puis l'ordre. Le filtre affiché porte `aria-current="true"` et l'aplat `--accent` d'un onglet courant, et ne répond plus au pointeur (#674) sauf « Stock bas », une bascule (`.toggle`) qui s'éteint au clic ; chaque lien garde les autres paramètres. Les onglets « Toutes », « Prévues · n », « Possibles · n » des recettes (#539) la reprennent, sans règle de plus (`<nav aria-label="Groupes de recettes">`, `?vue=`) |
| `.stock` | les articles du stock (#527) : une `.card` par article, en ligne sur téléphone — le nom et sa ligne, le `.stepper` au bout — et en grille de cartes sur PC, le `.stepper` sur sa propre ligne. La ligne dit le lieu, la pastille de péremption, « Stock bas » en `.badge.warn`, et depuis #712 « Prévu : n recettes » quand des recettes prévues prennent sur l'article ; la fiche de l'article les liste sous « Utilisé dans » — une `.list` de `.list-row`, la recette en lien et ce qu'elle prendrait —, puis « Total prévu : … pour … en stock », et « Il manque … » en `.badge.warn` quand le stock ne couvre pas le total : les mots portent l'alerte, la teinte la répète. L'API plafonne la part de chaque recette au stock du lot : une recette seule ne la déclenche jamais, et avec plusieurs le manque dit est une borne basse (2 × 600 g sur 500 g : « Il manque 500 g », il en manque 700) |
| `.stepper` | − quantité + d'une carte du stock (#527) : deux formulaires d'un bouton qui postent la quantité suivante à la route d'ajustement, ouverte à tout membre (#39), avec l'adresse de la liste pour retour. Des boutons secondaires qui ne tiennent que leur icône, nommés « Retirer 1 à Pâtes » / « Ajouter 1 à Pâtes ». « − » est désactivé à 0, en `--muted`. La quantité est écrite avec son unité par `format_quantity` (`apps/shared`), en chiffres tabulaires |
| `.badge.late`, `.badge.soon` | la pastille de péremption d'un article (#527) : `.late`, `--error` sur `--error-soft`, pour une date passée, aujourd'hui ou demain (« périmé », « périme aujourd'hui », « périme demain ») ; `.soon`, `--warning` sur `--warning-soft`, pour le reste de la semaine, nommé par son jour (« périme samedi ») ; plus tard, le `.badge` neutre « jusqu'au 05/11/2026 ». Les mots portent l'état, la teinte le répète |
| `.badge.ok` | « Tout est en stock » (#814) : `--success` sur `--success-soft`, la paire de `.notice.success`, déjà mesurée par `TEXT_PAIRS`. Les mots portent l'état, la teinte le répète |
| `.pair` | deux champs qui se partagent une ligne (#527) : la quantité et l'unité du formulaire d'un article, chacun la moitié ; les personnes et le temps du formulaire de recette (#539) |
| `.combo`, `.combo-list` (+ `.two`, `.cur`) | un champ libre et le bouton ▾ qui déplie ses suggestions (#803) : l'unité et la catégorie du formulaire d'un article, création et modification (`stocks::new::combo_field`). Le bouton, secondaire, prolonge le champ à droite — `--s12` de large, la hauteur du champ, le chevron en `--muted` —, sa bordure passe en `--accent` avec le focus du champ ; ouvert, `--accent-soft`, `--accent` et le chevron retourné, sans transition (seules les couleurs en ont une). La liste s'ouvre sous les deux, par-dessus la suite du formulaire : la boîte et l'ombre d'une carte, rayon `--r-sm`, des options de 44 px (`--s12` − `--s1`), deux colonnes pour les dix unités (`.two`), une pour les trois lieux ; la valeur que tient le champ en `--accent` sur `--accent-soft`, 600 ; l'option où est le clavier cerclée de l'anneau `--accent` (`.cur`) ; « défaut » en `.muted` à droite d'« unité ». Le `<datalist>` reste la seule source des valeurs : `enhance.js` en remplit la liste et montre le bouton, tous deux rendus `hidden` — sans JavaScript, le champ et sa datalist, comme avant. `type="button"`, `aria-label` (« Voir les unités », « Voir les catégories »), `aria-expanded`, `aria-controls` vers la `listbox` ; ouverte, le focus est sur elle (`aria-activedescendant`) : ↓ ↑ Début Fin, Entrée ou Espace choisit et rend le focus au champ, Échap ferme et le rend à ▾ |
| `.ing`, `.ing-field`, `.ing-box`, `.ing-picks`, `.ing-row` | l'ingrédient d'un article, sur sa fiche (#904, maquette validée le 2026-11-19), entre sa péremption et « Utilisé dans ». Un article qu'aucune catégorie ne reconnaît reçoit une `.card` titrée en `.sr-only` : « Cet article ne compte pour aucune recette. Lequel est-ce ? » en `--t-sm`, le champ « Ingrédient » (`.ing-field` : son libellé visible, puis la boîte de `.search`, loupe comprise, `.ing-box`), le bouton, l'aide en `--t-xs` et `--muted`, puis une ligne `.status` en `--muted` (`role="status"`), sans hauteur tant qu'elle est vide. **Écart accepté** (maquette validée le 2026-11-19) : la carte porte un filet gauche `--accent` de 4 px, que n'a aucune autre `.card` — son seul repère, ni fond plein ni couleur d'alerte, pour que l'invite reste discrète. Sans JavaScript, le formulaire poste le terme et la fiche revient avec les résultats en `label.list-row.pick` à bouton radio dans un `fieldset.plain` (`.ing-picks`), la légende disant leur nombre ; avec, `enhance.js` (`data-ing-search`) lit ces mêmes résultats à la frappe et les propose dans une `.combo-list` sous le champ — vingt au plus, cinq et demie visibles (`5.5 × --s12`), la suite en défilant dans la liste —, qui devient un `combobox` dont le focus reste dans le champ. Aucun résultat se dit dans la ligne d'état, pas en erreur ; une erreur, en `.notice.error` en tête de fiche, le terme gardé et le bouton devenu « Réessayer ». Un article rattaché a une ligne `.split` parmi ses informations (`.ing-row`) : « Ingrédient : … », « Changer » (`.more`, la carte de nouveau, « Annuler » pour revenir) et, pour l'auteur du lien, un admin ou le propriétaire, « Retirer », un `button.secondary.danger` sans cadre ni fond |
| `.when-form` | le jour et le repas d'une recette planifiée (#812), sur sa fiche : une `.card.inline` qui poste vers `/recipes/:id/planning`. Sa première ligne (`.when-state`) prend toute la largeur et dit « Pas encore de jour choisi. » ou « Prévue le **jeudi 19 novembre, au dîner**. » ; puis « Jour (facultatif) », un `<input type="date">` borné aux 366 jours que l'API accepte de part et d'autre d'aujourd'hui, et « Repas (facultatif) », un `fieldset` sans boîte dont la `legend` a la taille d'un libellé de champ et dont les trois radios (Non précisé, Midi, Soir) sont des `.pick` — une radio ne se décoche pas sans JavaScript, d'où « Non précisé ». Sans jour, le bloc est dans un `<details>` « Choisir un jour » fermé, rouvert après une erreur de son formulaire ; daté, il est visible et porte « Retirer la date », second bouton d'envoi (`formaction`, `formnovalidate`). Dans la liste, le jour et le repas d'une recette datée sont une `.badge.accent` (« jeu. 19/11 · midi ») ; sans jour, rien |
| `.servings-form` | le nombre de personnes d'une recette planifiée (#846), au bout de ses actions sur la fiche, dans « Toutes » et dans « Prévues » : « Personnes » à gauche d'un `<input type="number">` (1 à 50, 5 rem ; 7 rem vide, avec « Optionnel »), sur une ligne qui ne se coupe pas entre les deux. Le nom accessible commence par le libellé visible et nomme la recette (« Personnes, Gratin dauphinois », WCAG 2.5.3). Le champ part au changement (`data-submit-on-change`), verrouillé (`disabled`, `aria-busy`) le temps de l'envoi ; la page revient avec « Nombre de personnes mis à jour : N. » (`role="status"`) et le focus sur le champ (`data-keep-scroll`). « Appliquer » (`.secondary`, `data-hidden-with-js`) est le repli sans script. Vidé, le champ retire le nombre. Le badge « À réaliser » ne dit plus le nombre |
| `.week-nav`, `.summary`, `.meals` | le planning des repas (#813), `/recipes/week`, titré « Planning des repas » sous les `.filters` des recettes (« Planning », le quatrième filtre, y est allumé) : `.week-nav`, `‹` · « Aujourd'hui » · `›` en `.btn.secondary` — les flèches nommées « 7 jours précédents » / « 7 jours suivants » —, puis la fenêtre en toutes lettres (`.range`, 600, « ven. 13 au sam. 21 novembre 2026 »), sur sa propre ligne au téléphone, à côté des flèches sur PC. `.summary`, une `.card` (la seule élévation) au rayon `--r-md` : « **7** repas planifiés », « **6** ingrédients à acheter », les nombres en Fraunces `--t-xl`, chiffres tabulaires ; « Aucun repas planifié cette semaine. » sans repas. `.meals`, une `<ol>` d'un jour par ligne : un `h2` — le jour de la semaine, la date entière en `.sr-only` et courte à l'œil (« 14 nov. », `.muted`, `aria-hidden`), « Aujourd'hui » en `.badge.accent` sur le jour, qui porte aussi `.current` —, puis midi et soir, chacun le `.when` de l'accueil (`--surface` sur la teinte d'aujourd'hui) et ses recettes (`.what` : le nom en lien, la durée et « Il manque n éléments » en `.meta`, `--muted`, `--t-sm`), ou « Ajouter » (`.empty`), un lien de `--s12` vers `/recipes?date=…&repas=midi|soir`, nommé « Ajouter un repas, samedi 14 novembre, soir ». Une recette datée sans repas suit, « Non précisé ». Sur PC, chaque jour est une grille de trois colonnes (11 rem, midi, soir), chaque repas une boîte à plat (`--surface`, filet `--line`, `--r-sm`), le `.when` réduit à son mot en `--muted`. « À placer » suit, en `.list-row.stacked`, avec le « Choisir un jour » de `.when-form` |
| `.change`, `.ctx`, `.ctx-name`, `.props`, `.prop` | « Changer ce plat » (#816) : `.change`, un lien de texte (`--accent`, 600, `--t-sm`, sans soulignement au repos, avec `.more-recipes` dans la règle des liens de texte) de `--s12` de haut, décalé de `--s2x` à gauche pour que son texte s'aligne sur le nom au-dessus — sous chaque recette du planning, nommé « Changer ce plat : Gratin, vendredi 13 novembre, soir », et à côté de « Choisir un jour » sous « À placer » ; sur la fiche d'une recette planifiée, un `.btn.secondary` entre « Abandonner » et « Retirer ». Il mène à `/recipes/:id/replace?back=…`, une page sans JavaScript : `.ctx`, une `.card` « Vous remplacez » (`.eyebrow`), le nom en Fraunces `--t-xl` (`.ctx-name`), le jour, le repas et les personnes en `.muted`, puis ce qui est conservé ; puis « Propositions » (« Proposition » s'il n'y en a qu'une), une `<ol class="props">` d'au plus trois `.card.prop`, une colonne sur téléphone et trois sur PC, chacune son formulaire : le nom en Fraunces `--t-lg`, la durée et « Il manque n éléments » (`.badge.soon`) ou « Tout est en stock » (`.badge.ok`, arbitrage de la maquette) en `.meta`, rien du stock pour une recette sans ingrédient requis, et « Choisir » au pied, pleine largeur sur téléphone. Aucune proposition : une `.card` qui le dit, rien à choisir ; propositions illisibles ou choix refusé : un `.notice.error` `role="alert"` qui dit que rien n'a été modifié. « Annuler » revient à l'origine ; un choix fait y revient avec « X remplacé par Y. » en `.notice.success` |
| `.allergy` (+ `.sm`), `.allergy-aim`, `.avoid` | l'avertissement d'allergie d'une recette (#825), calculé par l'API pour le lecteur (#818) : un bandeau non bloquant, `role="status"` (jamais `alert`), l'icône avertissement (`Icon::Warning`, `--s6`, en `--warning`) puis les mots, précédés d'« Avertissement d'allergie. » en `.sr-only` — jamais la teinte seule. Bordure `--warning` sur `--warning-soft`, texte `--fg` : la paire de `.ad.gen`, déjà mesurée par `TEXT_PAIRS`, aucune couleur ni paire nouvelle. Une ligne par type, dans cet ordre : les allergies du lecteur (« Contient lait et arachides : vous y êtes allergique. », le nom INCO de chaque allergène, sinon celui de la taxonomie), une par membre qui partage les siennes en public (« Léa est allergique à : œufs. »), l'anonyme (« Un membre de la famille est allergique à un ingrédient de cette recette. », ni lequel ni qui), les ingrédients non vérifiés, nommés (« Certains ingrédients n'ont pas pu être vérifiés pour les allergies : sauce soja. »). Plein (`--t-sm`) sur la fiche, entre la durée et « À réaliser », la mention « Aide uniquement : ne remplace pas la lecture des étiquettes. » (`.aim`, `--t-xs`) dedans ; dense (`.sm`, `--t-xs`) sous chaque recette du planning et d'« À placer », sur chaque proposition de « Changer ce plat » et dans la carte « Ce soir » (mention comprise, seule bannière de l'accueil) ; ailleurs la mention est dite une fois par page (`.allergy-aim`). Rien à dire : rien d'affiché, jamais de « sans allergène ». `.avoid` : la case « Éviter les recettes contenant les allergènes de la famille » (`.field.inline`, 48 px), précochée, dans un formulaire `GET` à elle sur l'onglet « Possibles » (« Appliquer ») et sur « Changer ce plat » (« Actualiser ») ; `enhance.js` l'envoie au changement (`data-submit-on-change`). Décochée, `avoid_allergens=false` part pour cette demande seulement et ces deux pages n'affichent **aucun** bandeau ; la fiche, le planning et « Ce soir » affichent toujours le leur |
| `.cook-head`, `.cook-title`, `.cook-layout`, `.cook-nav`, `.cook-link`, `.cook-ing`, `.quit`, `.step` (+ `.big`, `.none`), `.dur`, `.timers`, `.timers-start`, `.trow` (+ `.ended`, `.paused`, `.left`, `.tbtns`), `.wake`, `.ing-btn`, `.nojs-list` | le mode cuisine (#823), `/recipes/:id/cook`, ouvert depuis « Mode cuisine » (`.cook-link`, un `.btn` primaire avec l'icône de la toque, sur la fiche de toute recette, après l'avertissement d'allergie). `.quit`, « Quitter le mode cuisine », un lien de texte de `--s12` de haut précédé du chevron. `.cook-head` : le nom en `.cook-title` (`--t-lg`), « Étape 3 sur 6 » en `.eyebrow` ramené à `--fg`, `--t-lg`, sans capitales (région `aria-live="polite"`), une jauge `<progress>` `aria-hidden`, et `.wake`, « Écran maintenu allumé » en `--muted` `--t-sm`, montré seulement quand le Wake Lock est tenu. `.step` : une `.card` par étape, une seule visible, posée à `--s4` sous « Ingrédients » (sans la marge haute d'une `.card`), son texte en `.big` (`--t-2xl`, interligne 1,35) ; chaque durée lue dans le texte en `.dur` (`--fg` 600 sur `--accent-soft`, la paire de `.current`) ; un bouton secondaire « Minuteur 8 min » par durée dans `.timers-start`, ou « Pas de durée dans cette étape. » en `.none`. `.timers` : « Minuteurs », une `.trow` par minuteur — ce qu'il compte en `--muted` `--t-sm` sur toute la largeur, le reste en `.left` (`--t-xl`, 600, chiffres tabulaires), Pause/Reprendre et la croix dans `.tbtns` ; `.paused`, le reste en `--muted` et « · en pause » ; `.ended`, la paire de `.notice.warning`, sans ombre, « Terminé ! » en Fraunces et « Arrêter » en bouton primaire, `role="alert"`. `.cook-nav` : Précédent (secondaire, `--muted` sur `--surface` quand il est désactivé) et Suivant, ou « Terminer » (primaire, vers la fiche) à la dernière étape, `--s12` + `--s2x` de haut en `--t-lg`, collés au bas de l'écran (`position: sticky`) au-dessus de la barre d'onglets sur téléphone. Sur PC (`.cook-layout`), les minuteurs dans une colonne de 20 rem à droite de l'étape, les deux boutons sous la colonne de l'étape. `.ing-btn` ouvre les ingrédients dans un `<dialog>` (`.cook-ing` : « Pour 6 personnes. » en `.muted`, sans le temps, puis la liste en `--t-lg`). Sans JavaScript, la page est `.nojs-list` : les ingrédients et les étapes numérotées en `--t-lg` ; le pas-à-pas est écrit `hidden` par le serveur et révélé par `enhance.js` |
| `.timers-live`, `.tl` (+ `.paused`), `.tl-what`, `.tl-time`, `.tl-state`, `.notify`, `.notify-wrap`, `.notify-state` (+ `.ok`), `dialog.fin`, `.fin-head`, `.fin-ic`, `.fin-what`, `.fin-list`, `.fin-btns` | les minuteurs du mode cuisine hors de la page Cuisiner (#1018), tenus par `cook-watch.js`, chargé après `enhance.js` sur toute page de l'application, celles qui ont la navigation — jamais la connexion ni une page publique, qui ne montrent aucun nom de recette. `.timers-live` : la carte « Minuteurs en cours » de l'accueil, en tête de `.dash`, écrite vide et `hidden` par le serveur, sans squelette ; le script la montre tant qu'un minuteur tourne ou attend en pause. Un `.list-row` `.tl` par minuteur, lien vers la page Cuisiner de sa recette, le plus proche de la fin d'abord : la recette en `strong` et l'étape en `--muted` `--t-sm` (`.tl-what`), le reste en `.left` (`role="timer"`) et « En pause » en `.tl-state` (`--muted`, `--t-xs`, 600) dans `.tl-time`, le chevron en `--muted` ; `.tl.paused .left` en `--muted`, comme `.trow.paused`. `.notify` : « Prévenir à la fin », un bouton secondaire avec la cloche, sur la carte et sous « Minuteurs » de la page Cuisiner (dans `.notify-wrap`) ; la permission n'est demandée qu'à son appui. La réponse donnée, une ligne `.notify-state` (`role="status"`, `--muted` `--t-sm`, icône en tête) prend sa place : « Vous serez prévenu à la fin, tant que cet onglet reste ouvert. » en `--success` (`.ok`, sur `--surface`), ou « Notifications bloquées par le navigateur. La fenêtre et le bip restent actifs. » ; sans API Notification, ni bouton ni ligne. `dialog.fin` : la fenêtre modale à la fin d'un minuteur, sur une seule page, d'un seul onglet, et jamais tant que la page Cuisiner de sa recette est ouverte, même dans un onglet caché : c'est elle qui sonne — la boîte de `dialog`, au plus `--w-form` de large, son fond (`::backdrop`) `--fg` à 55 % (`color-mix` avec `transparent`). `.fin-head` : l'horloge dans `.fin-ic` (`--warning` sur `--warning-soft`, `--r-sm`) et « Minuteur terminé » (« 2 minuteurs terminés ») en `.eyebrow` `--warning` ; la recette en `h2` `--t-2xl`, l'étape en `.fin-what` (`--t-lg`) ; plusieurs minuteurs finis : le `h2` passe en `.sr-only`, et `.fin-list`, des `.tl` du plus ancien au plus récent, « il y a 2 min » en `.muted`. Le décompte de 20 s avant la redirection vers la page Cuisiner du plus ancien, en `.muted` (`role="timer"`). `.fin-btns` : « Arrêter » (primaire, focalisé) et « Ouvrir la recette » (secondaire), de la taille de `.cook-nav`, l'un sous l'autre, côte à côte sur PC. Aucune animation. `.app-old` (#1087) : dans l'application Android d'avant le plugin CookTimers (`window.Capacitor` présent, `Capacitor.Plugins.CookTimers` absent), une `.notice.warning` `role="note"` sous les lignes de minuteurs de la page Cuisiner (cachée avec la section tant qu'aucun minuteur ne court) et dans `dialog.fin`, au-dessus du décompte : le triangle d'alerte en tête, « Cette version de l’app ne sonne qu’ouverte, sur le volume média. » puis le lien « Mettez l’app à jour. » vers les versions publiées du dépôt, dans la couleur de l'avis, en 600, **souligné** (la couleur n'en est pas le seul indice) et haut de `--s12` ; ni dans un navigateur, ni dans l'application avec le plugin |
| `.lines`, `.line` | le formulaire de recette (#539) : ses lignes d'ingrédients et ses étapes, l'une sous l'autre dans une `<ol>` sans numéro dessiné, chaque champ disant le sien. Une ligne d'ingrédient (`.line`) : quantité, unité, l'ingrédient (`.what`) qui prend le reste, la saison, puis « Facultatif » et « Retirer » en `.field.inline` ; elle passe à la ligne sur téléphone, un filet `--border` sous chacune. Le numéro de la ligne est dans chaque libellé, en `.sr-only` : « Quantité (ligne 2) » à l'oreille, « Quantité » à l'œil |
| `.badge.accent` | le rôle d'un membre en pastille (#530), construit par `groups::role_badge` : Propriétaire et Admin, les deux rôles qui gèrent la famille, en `--accent` sur `--accent-soft` ; Standard garde le `.badge` neutre. Le mot porte le rôle, la teinte le répète |
| `.settings` | les paramètres de la famille (#530) : la disposition de `.groceries`, une colonne de cartes de chaque côté — « Membres » (chacun avec son rôle en pastille, « Gérer » sur ceux que l'appelant peut modifier, puis l'invitation par e-mail pour les propriétaires et les admins) et « Nom et zone sensible » ; à côté sur PC, dessous quand la largeur manque, la colonne où viendra « Couleur de la famille » (#538), aujourd'hui les agendas Google. Depuis #565, « Calendrier » s'y place entre la couleur et les agendas Google : la zone de vacances scolaires en `.picks` (Zone A, B, C ou Aucune) et la case « Alsace-Moselle », un formulaire POST pour les propriétaires et les admins — depuis #844 une zone ou la case l'envoie au clic, les deux réglages toujours ensemble ; sans script, « Enregistrer le calendrier » l'envoie —, les réglages en toutes lettres pour les autres. Depuis #819, « Équipements de la cuisine » suit « Calendrier » : une case par équipement en `.pick` dans un `fieldset.plain` pour les propriétaires et les admins, la liste en `.badge` pour les autres. Le formulaire de recette porte « Équipements requis » entre les personnes et les ingrédients — les cases de la famille, plus celles que la recette demande déjà et que la famille n'a pas, dites « manquant dans cette famille » —, et sa fiche les mêmes `.badge`, un équipement manquant en `.badge.soon` qui le dit en mots. Depuis #867 (maquette validée le 2026-11-19), « Accès » (`.access`, ancre `#acces`) suit les équipements, pour le propriétaire seul — un admin ou un standard ne voit pas la carte : un `fieldset` par fonction restreinte, séparés d'un filet `--line`, la légende en gras, ce que la fonction recouvre en `.muted`, où le changement se voit en `.hint`, puis ses trois seuils en `.pick` (« Tous les membres », « Admins et propriétaire », « Propriétaire seul »). Un seuil envoie tout le formulaire au clic ; le temps de l'envoi, le formulaire est verrouillé (`data-lock-on-change`, pastilles à l'opacité 0,6) et le fieldset touché dit « Enregistrement… » derrière la roue de #778, dans sa ligne `.status` vide jusque-là ; le bandeau de réussite ou d'échec s'affiche dans la carte, où la page revient. Sans script, « Enregistrer l'accès » l'envoie |
| `fieldset.plain` | un `fieldset` qui ne dessine pas de boîte (#819), sa `legend` à la taille d'un libellé de champ : la même règle que celui de `.when-form`. Le type d'une allergie qu'on ajoute, les niveaux d'une allergie dans une famille, les équipements de la famille |
| `.share` (+ `.public`, `.anonymous`, `.private`) | les trois niveaux d'une allergie dans une famille (#819, `/account/allergies`) : trois `label.list-row.pick` à bouton radio — Public, Anonyme, Privé, chacun son nom en gras et sa ligne en `.muted`, encadré et teinté `--accent-soft` une fois coché, l'un sous l'autre à `--s2x` — puis une phrase par niveau qui dit son effet dans cette famille, dans un encart `--hover`. La feuille ne montre que celle du niveau coché (`:has()`) ; sans `:has()`, les trois restent lues, chacune commençant par le nom de la famille. Rien n'est enregistré avant « Enregistrer le partage ». Les allergies et les aversions sont une `.list` de `.list-row.stacked`, une allergie une disclosure (son nom, « Allergie » en `.muted`, puis une pastille par famille : « Famille : public » en `.badge.soon`, « anonyme » en `.badge.accent`, « privé » en `.badge` neutre — le mot porte le niveau, la teinte le répète). Avant la première allergie, la carte « Avant de commencer » porte la case de consentement (le même `label.list-row.pick`) et « Continuer », dans son propre formulaire ; « Ajouter » n'y propose qu'une aversion. Une fois donné, « Mon consentement » et sa date en toutes lettres (« 12 novembre 2026 ») ; « Tout effacer » est un `.btn.secondary.danger` dans cette carte, aussi présent que « Ajouter à ma liste », et mène à une page de confirmation, sans JavaScript |
| `.levels`, `.level`, `.key`, `.hint` | le partage des allergies à l'arrivée dans une famille (#827, `/groups/:id/allergies`), juste après l'avoir créée ou rejointe, et seulement pour qui a une allergie : une ligne par allergie dans une `.list` d'une carte, son nom en `legend` (jamais de gravité), puis Public, Anonyme, Privé en **contrôle segmenté** — trois `label.pick.level` d'une même ligne (`grid`, trois colonnes), de `--s12` de haut, le libellé en 600 au centre. Là où `:has()` est pris en charge, le bouton radio est posé invisible sur toute sa boîte et la case cochée le dit par la teinte `--accent-soft`, le texte `--accent` et un point `currentColor` dans son coin — jamais la couleur seule ; sans `:has()`, le sélecteur tombe et le bouton radio reste visible. « Privé » est coché par défaut. Au-dessus, `.key` (« Signification des niveaux ») dit ce que veut dire chaque niveau, son nom dans une colonne de 5,5 rem. Sous la carte, `.hint`, en `--t-xs` `--muted`, renvoie à « votre profil » pour changer ces choix plus tard. Le bouton « Valider mes choix » n'écrit que les niveaux qui changent ; « Plus tard, tout laisser privé » est un `.btn.secondary`, un lien qui n'écrit rien |
| `.list-row:target` | la ligne d'un membre sur la page des membres quand un « Gérer » des paramètres y mène (#530) : `--accent-soft`, la ligne que nomme le fragment `#member-…` |
| `.scan`, `.or` | la tête de la feuille « Ajouter un produit » (#527) : le scan, dans une boîte au tiret `--accent` — la photo du code et le champ « Code-barres », deux formulaires sans JavaScript — puis « ou saisir » entre deux filets `--line`, `aria-hidden` |
| `.live`, `.live-btn`, `.cam` (+ `.ok`), `.reticle`, `.overlay`, `.status` (+ `.ok`), `.stop`, `.spin` | « Scanner en direct » (#807), en tête de `.scan` : un bouton primaire pleine largeur et sa phrase `.muted`, `hidden` tant que `live-scan.js` ne les montre pas. À l'appui, l'aperçu prend leur place : `.cam`, 4:3, rayon `--r-md`, fond `--hover`, la vidéo en `object-fit: cover` ; le cadre de visée `.reticle`, quatre coins de 22 px en `--accent` et un trait médian immobile, cerclé de `--bg` ; en attente de la caméra, `.overlay` en `--surface` et la roue `.spin` ; « Arrêter » (`.secondary.stop`) sous l'état, puis posé sur le coin de l'aperçu pendant la lecture. Une seule région `role="status"` (`.status`, `--t-sm`) : icône de scan, puis coche et `--success` en 600 une fois le code lu (`.cam.ok` passe aussi les coins en `--success`). Refus de la caméra en `.notice.error`, autre échec en `.notice.warning`, chacun `role="alert"` avec « Réessayer » ; la photo et le code tapé restent dessous |
| `.crop`, `.crop-stage`, `.crop-box`, `.crop-preview`, `.crop-error`, `.keys`, `kbd` | recadrer la photo de profil avant l'envoi (#860), dans le formulaire de `/account`, `hidden` tant que `avatar-crop.js` ne le montre pas à la place du champ fichier et de son bouton. `.crop-stage` : la photo entière et fixe, aux proportions de la photo et à 70 % de la fenêtre de haut au plus, rayon `--r-md`, fond `--hover`, filet `--border`. `.crop-box` : le carré envoyé, bordure `--s2` en `--surface`, rayon `--r-md` (un carré arrondi comme l'icône, pas un disque) ; hors de lui la photo est voilée par son ombre, un noir à 55 % — la seule couleur hors jeton, qui assombrit dans les deux thèmes. Ses quatre coins sont des cibles de 48 px autour d'une pastille de 16 px (`--surface`, filet `--accent`). Les tiers s'affichent pendant le geste et au focus, sans fondu (seuls `background`, `border-color` et `box-shadow` transitent) ; l'anneau de focus y passe à 3 px. Au clavier (WCAG 2.5.7), sans bouton : flèches, Maj + flèches, `+`/`−`, Début, listés dans le repli `.keys` (`kbd` en `--t-xs` sur `--bg`) et annoncés par une région `role="status"`. `.crop-preview` : l'icône à `--s16`, rayon `--r-lg`. `.crop-error` : un fichier illisible, tiret `--error` sur `--error-soft`. La lecture du fichier prend `.overlay` et la roue `.spin`, sans le scintillement de la maquette (la roue reste la seule animation). En attente — la lecture, l'envoi — un bouton désactivé passe en `--muted` sur `--hover`, filet `--line`, et pendant l'envoi le carré, hors d'atteinte du pointeur, à 85 % d'opacité |
| `.cat-blue` … `.cat-ochre` | la couleur d'une catégorie du budget (#533), posée sur `color` : le remplissage de sa barre `<progress>` et de sa `.swatch`. Une classe par clé, choisie par `budget::category_class` ; voir [Couleurs des catégories du budget](#couleurs-des-catégories-du-budget) |
| `.swatch` | la pastille de couleur d'une catégorie (#533) : un carré de `--s3` arrondi en rond, en `currentColor`, `aria-hidden` à côté du nom — dans la barre d'une catégorie, le badge d'une dépense, les pastilles du formulaire, les réglages |
| `progress.over` | la barre du plafond de la famille une fois dépassé (#533), en `--error` ; « Dépassé » en `.badge.late` le dit en mots, comme pour une catégorie. La barre s'arrête pleine, la légende « 112 % de 100,00 € » dit de combien |
| `.figures` | Dépensé, Plafond, Reste (ou Dépassement) du mois sur `/budget` (#533) : un `<dl>` en grille de colonnes de 6 rem au moins, qui passe à la ligne plutôt que de serrer un montant ; la valeur en `--t-lg`, 600, chiffres tabulaires |
| `.notifs`, `.notif`, `.dot` | la liste de `/notifications` (#535), dans la disposition de `.settings` — la liste et ses `.filters` (« Toutes » puis un par type), à côté sur PC la carte « Réglages » vers `/account/notifications` — sous des `h2.eyebrow` « Aujourd’hui », « Cette semaine » (les six jours d'avant) et « Plus tôt ». Une entrée est le bouton secondaire de son propre formulaire, donc sans JavaScript : l'icône du type sur `--accent-soft`, le texte sur « Agenda · 18:30 » en `.muted`. Non lue, la carte du bouton, le texte en gras et un `.dot` `--accent` de `--s2x`, `aria-hidden`, que « Non lue » en `.sr-only` dit à l'oreille ; lue, à plat sur la page jusqu'au survol |
| `.bell` | la cloche de l'accueil sur téléphone (#535), en tête de page à côté de « Bonjour » : un lien vers `/notifications` nommé « Notifications (3 non lues) » par son `aria-label`, l'icône à `--s6` dans `--s12`, la pastille `.badge.warn` sur son coin comme sur un onglet. `.phone` : sur PC, l'entrée de la colonne latérale en tient lieu |
| `.budget` | la page du budget (#533) : le mois — `.figures`, barre du plafond, « Par catégorie » — et ses dépenses, deux colonnes égales quand elles tiennent à 20 rem, l'une sous l'autre sinon. Le sélecteur de mois (‹ mois ›) est un `.split` au-dessus. Les réglages du budget prennent la disposition de `.settings` |
| `dialog` | une fenêtre modale (#560) — élément, pas classe : la boîte d'une `.card` (`--surface`, bordure `--border`, `--r-lg`, `--s4`), texte `--fg`, au plus `--w-form` de large, centrée dans la fenêtre (`dialog:modal { margin: auto }` redit la marge du navigateur, qu'un conteneur comme `.list-row` retire à ses enfants). Ouverte par `enhance.js` sur le lien `data-dialog` qui la nomme : le navigateur y met le focus, l'y garde et la ferme sur Échap, le focus revient au lien ensuite ; « Fermer » est un `<form method="dialog">`. Sans JavaScript le lien mène à une page au même contenu. Aucune animation. Depuis #750, aussi l'avertissement du sélecteur de familles de l'agenda, fait par `enhance.js` à la première fois. Depuis #1018, aussi la fenêtre de fin d'un minuteur (`dialog.fin`), ouverte par `cook-watch.js` sans lien qui la nomme : Échap y vaut « Arrêter » (le bip s'arrête, la redirection est annulée), ce n'est pas une fermeture qui laisserait sonner. Aujourd'hui les éléments manquants d'une recette prévue, ouverts par son badge « Il manque n éléments » — un lien en `.badge.soon`, la priorité de péremption à côté en `.badge.late` ou `.badge.soon` selon l'échéance, comme la pastille d'un article |
| `.gallery`, `.thumb` | les pièces jointes d'un événement (#776) : une grille de tuiles carrées, trois par ligne sur téléphone, quatre sur PC. Une image montre sa miniature (`…/thumb`, `loading="lazy"`, `alt` = le nom du fichier), recadrée au carré ; une image sans miniature, une vidéo, un PDF, leur icône (image, lecture, document) en `--accent`, leur genre en `--muted` 600 et leur nom en `--fg`, coupé par des points de suspension, sur `--hover` — le genre est `aria-hidden`, le nom du lien est celui du fichier. Bordure `--border`, `--accent` au survol. Chaque tuile est un lien vers le fichier (`…/file`) : sans JavaScript, elle y mène ; avec, elle ouvre sa visionneuse. Pour qui peut modifier l'événement, la liste de #455 (nom, taille, « Supprimer ») suit la grille, `data-hidden-with-js` : `enhance.js` la cache, la visionneuse porte la suppression, et sans script elle reste le seul moyen de supprimer |
| `.chooser`, `.pick-fam`, `.mm` (+ `.we`, `.today`, `.start`, `.sel`, `.busy`), `.pick-list`, `.self`, `.ghost`, `.clash`, `input.picked` | choisir le jour et l'heure d'un événement depuis son formulaire (#795, voir [vue jour](#lagenda-sur-téléphone--vue-jour)) : la page de choix, ou le `dialog` qu'`enhance.js` en fait, au plus `--w-form` de large, sans marge intérieure : en-tête (`.pick-h`) et pied (`.pick-f`, filet `--line`) fixes, corps (`.pick-b`) qui défile. Le titre, puis la famille en pastille (`.pick-fam` : bordure `--border`, `--r-md`, sa `.swatch`, son nom en `--t-sm`). Le mois (`.mm`) : une case de 48 px par jour, lundi en premier, les jours du mois précédent en `--muted` (`aria-hidden`), le week-end sur `--hover`, aujourd'hui cerné d'un filet `--accent`, le jour de Début cerné de 2 px quand un autre est choisi, le jour choisi plein `--accent` sur `--accent-fg`, un point `--muted` de 5 px (`--accent-fg` sur le jour choisi) sous un jour qui a des événements et « , des événements » en `.sr-only` ; des boutons dans le `dialog`, des liens sur la page. Puis le bandeau, sur `--bg`, chaque entrée un bouton de 48 px (`--accent-soft` au survol), et les heures : dans le `dialog`, celles de la vue jour, 6 heures de haut, leurs créneaux en boutons nus que le survol et le focus teintent `--accent-soft`, « Choisir » et l'heure en `--accent` ; sur la page, une liste (`.pick-list`) de boutons secondaires, « Début » à gauche, « Fin » en `--muted` à droite, les événements en lignes `.ad`. L'événement modifié (`.self`) : sur `--surface`, cerné d'un tireté `--accent` de 2 px, son filet gauche plein, et « Cet événement » en `--accent` 600, `--t-xs`. Le cadre de l'aperçu (`.ghost`), un filet `--accent` de 2 px sur la colonne des heures, sur l'`--accent` à 14 % (`color-mix` avec `transparent`), son texte en `--accent` 600 ; la ligne d'état sous les heures ne raccourcit pas tant que le jour est montré ; un chevauchement en `--warning` (`.clash`). Début et Fin remplis : bordure `--accent` sur `--accent-soft` (`.picked`) |
| `.viewer` | la visionneuse d'une pièce jointe (#776) : un `dialog` par fichier, donc la boîte de carte de `dialog`, sur les jetons existants — aucune couleur de plus (arbitrage du 2026-11-12, voir le journal) — et la largeur de `--w-read`. Le nom en `h2`, « n sur N · taille » en `.muted`, puis le fichier entier : `<img>`, `<video controls preload="metadata">`, ou pour un PDF un bouton « Ouvrir le PDF » ; l'image ou la vidéo ne dépasse pas 60 % de la hauteur de la fenêtre. Leur adresse attend dans `data-src` que la visionneuse s'ouvre : une page de photos ne les charge pas toutes. Dessous, « Pièce précédente » et « Pièce suivante » (icônes, désactivées aux deux bouts, sans boucle), « Télécharger » (`?download=1`), « Ouvrir dans un onglet », et pour qui peut modifier l'événement « Supprimer », le formulaire POST de #455 avec `data-confirm`. ← et → passent d'un fichier à l'autre (pas sur une vidéo, dont les contrôles prennent les flèches), Échap ferme, le focus revient à la tuile du dernier fichier montré, et une vidéo fermée s'arrête. Aucune animation, donc rien à neutraliser sous `prefers-reduced-motion` |
| `caption` | le nom d'un tableau pour les technologies d'assistance (#145) — élément, pas classe : aujourd'hui le mois de la grille de l'agenda, que le `<h1>` voisin montre déjà. Partage les deux règles de `.skip-link` : hors du flux et rogné, jamais `display: none` |
| `.find`, `.lib`, `.void`, `.pager`, `.spaced` | la bibliothèque de recettes (#910, `/recipes/library`, maquette validée le 2026-11-20) : `.find`, la recherche, une `.card.inline` en `GET` dont le champ prend la ligne et dont « Rechercher », seul sur sa ligne quand elle passe à la ligne (téléphone), prend la largeur ; `.lib`, la liste, des `a.list-row` dont le nom (`--accent`, 600), le résumé `.muted` et « Issue de la bibliothèque » (`.badge.accent`, quand le foyer en a une copie) s'empilent à côté du chevron `--muted` ; `.void`, la carte centrée qui dit pourquoi il n'y a rien (bibliothèque vide, recherche sans résultat) ; `.pager`, « Précédent », « Page n sur m » et « Suivant », des liens `.btn.secondary` — à un bout, le lien sans `href` porte `aria-disabled` et prend `--hover` et `--muted` ; `.spaced`, les ingrédients et les étapes d'une publication (`ul.spaced`, `ol.spaced`), retrait `--s6` et `--s2x` entre deux lignes comme la maquette, la fiche d'une recette du foyer gardant ses listes nues. Aucun jeton nouveau |
| `.publish`, `.consent`, `.ticks`, `.crosses`, `.motifs`, `.pubs`, `.report-foot`, `.bib` | publier et signaler une recette (#911, maquette validée le 2026-11-20) : `.publish`, le formulaire de consentement de `/recipes/:id/publish`, à `--s6` sous sa carte ; `.consent`, la case de consentement encadrée (`--border`, `--r-md`, `--s3`), qui prend `--error` et `--error-soft` (`.consent.invalid`) envoyée décochée, son message sous la case — jamais la couleur seule ; `.ticks` et `.crosses`, ce qu'une publication montre et ce qu'elle ne montre pas, une icône avant chaque ligne (`--success`, `--muted`) ; `.motifs`, les motifs d'un signalement, une carte de lignes radio séparées par `--line` ; dans `.consent` comme dans `.motifs`, la case fait `--s6` et reste sur la première ligne quand le libellé passe à la ligne ; `.pubs`, « Mes publications », une carte par publication, `--s3` entre deux ; `.report-foot`, « Signaler cette recette » au pied d'une publication, sous un filet `--line` ; `.bib`, la carte « Bibliothèque » d'une recette du foyer, où « Mes publications » tient à `--s3` sous ses boutons — la marge du lien retirée, son padding (sa cible de 44 px) en tient lieu. Aucun jeton nouveau |
| `.done-foot` | « Faite » au pied de la fiche d'une recette planifiée (#1021, maquette validée le 2026-11-25), sous « Dernier repas cuisiné » et avant la carte « Bibliothèque » : une `.card` cerclée de `--accent` sur 2 px, la question « Vous avez cuisiné ce plat ? » en 600 à `--s3` au-dessus de ses `.actions` — « Faite » en `.btn` primaire, « Abandonner » en `.btn.secondary`, les mêmes pages que ceux du haut de la fiche. Sur téléphone, les deux boutons s'empilent à la largeur de la carte ; sur PC (861 px et plus), ils se partagent la ligne à parts égales. Rien pour une recette non planifiée. Aucun jeton nouveau |
| `.rl`, `.rl-body`, `.inc`, `.amt`, `[data-budget-only]` | une ligne d'un ticket de caisse à vérifier (#1044, `/stocks/receipt/{id}/import`, maquette validée) : `.rl`, un `.list-row` qui ne passe pas à la ligne, sa case `.inc` puis un `<details>` qui prend le reste. `.inc` : une cible de `--s12` de large et de haut, sa case native de 1,25 rem en `--accent` ; décochée, le nom de la ligne passe en `--muted`, barré. Le `summary` (au moins `--s12` de haut, sans marqueur natif) : le nom, ses badges (« À vérifier », `.badge.soon` ; « Non reconnu » et « À corriger », `.badge.late`), « lieu · quantité », « Fusionne avec le stock existant » ou « Nouvelle ligne » en `.muted`, le prix en `.amt` (600, chiffres tabulaires), puis le chevron `--muted`, retourné quand la ligne est ouverte. `.rl-body` : les champs de la ligne ouverte en colonne, `--s3` entre eux. `[data-budget-only]` : les prix et catégories du budget, cachés par la feuille seule (`:has`, sans script) tant que « Importer aussi dans le budget » est décochée. « Importer », bouton principal du formulaire, désactivé par `receipt-import.js` tant qu'aucune ligne n'est cochée, passe en `--muted` sur `--hover`, filet `--line` (le gris des boutons de `.crop`), hors attente d'envoi ; la notice « Toutes les lignes sont exclues » (`.notice.warning`) se montre alors au-dessus des lignes. Aucun jeton nouveau, aucune paire de contraste nouvelle |

Le résiduel de `style="…"` assumé après #68 : une couleur de membre calculée
(`.avatar`), la largeur d'un champ de prix, l'alignement d'une colonne
numérique, la largeur minimale du champ d'édition d'un message.

Ce que #72 laisse, et qui est la liste à jour de ce qu'aucune classe ne peut
porter : deux couleurs de membre calculées (`groups/members.rs`,
`messagerie/thread.rs`), la largeur du champ de prix, et deux alignements de
colonne numérique dans `admin/groups.rs`. La largeur minimale du champ
d'édition a disparu, et les deux teintes de membre de la messagerie n'en font
plus qu'une — les deux formes de ligne partagent une seule fonction d'identité
(`message_meta`). #793 y ajoute la place d'un bloc de la vue jour,
à la minute (`agenda/day.rs`, arbitrage du 2026-11-13). Le compte et son plafond sont tenus par
`inline_styles_are_bounded_to_a_justified_residue` et imprimés par
[la commande du budget](#où-lire-les-chiffres) ; ce document ne les recopie
pas.

Depuis #466, la couleur de membre calculée des deux routes n'a plus qu'un
site : `app::member_avatar`, par lequel passent la liste des membres, la
messagerie et la fiche d'un membre.

Depuis #468, la photo d'un membre, quand il en a une, prend la place de son
initiale dans ce même `.avatar` : la teinte reste sur la bordure
(`currentColor`), l'initiale reste le repli sans photo. L'image est
décorative (`alt=""`, le nom est à côté) et ses dimensions sont écrites dans
le balisage, la boîte de `--s6` moins sa bordure, pour que la ligne ne bouge
pas à son arrivée. La boîte la rogne à son arrondi (`overflow: clip`). Elle est servie par `apps/web` lui-même, comme tout ce que
charge une page. Une ligne de l'accueil assignée à plusieurs membres garde
l'initiale et la teinte mélangée : une photo n'en nommerait qu'un.

### Logo

Livré par #542 : `apps/web/src/brand.rs` et le dossier `apps/web/src/brand/`.

- **Le dessin est la piste A5**, arbitrée le 2026-10-26 : un double pignon
  d'un seul trait, qui se lit comme un M, une fenêtre allumée sous le pignon
  de gauche, une porte en arche sous celui de droite. Blanc sur une tuile de
  l'accent, sur une grille de 32 : tuile arrondie à 7,5, trait de 3 (de 2,2
  pour la porte). `brand/favicon.svg` est le SVG de référence de l'issue.
- **Deux versions.** En couleur, la tuile `#14706E` (l'accent clair, celui
  de la feuille sans famille) et le dessin blanc. En monochrome, le dessin
  seul, sans tuile, en `currentColor` (`brand/logo-mono.svg`) : pour un
  fond qu'on ne choisit pas.
- **Le logotype** « MHome » est en Fraunces 600, la police des titres, à
  `opsz` 24. Dans un fichier (`brand/logo.svg`, `logo-mono.svg`) il est
  vectorisé, jamais en `<text>` : un SVG affiché comme image ne charge pas
  de police web. Sa hauteur de capitale vaut 14/32 de la tuile, centrée
  sur elle. Ces deux fichiers ne sont pas servis : ils sont le logo pour
  qui en a besoin hors de l'application.
- **Dans l'application**, la tête de la colonne latérale (`.brand`) porte
  le symbole inline (`.logo`), dont la feuille donne les couleurs : la
  tuile en `--accent`, le dessin en `--accent-fg`, donc le thème et la
  couleur de la famille (#538). Le mot qui suit reste du texte, dans la
  Fraunces que la page a chargée de toute façon : le logotype vectorisé
  pèse 5,6 ko, que chaque page paierait.
- **Zone de protection : un quart du côté de la tuile**, libre de tout
  autre élément, tout autour du symbole. C'est l'écart que le logotype
  laisse entre la tuile et le mot (8 sur 32). Dans la colonne latérale,
  `--s2x` (8 px) pour une tuile de 33 px.
- **Tailles minimales.** Le symbole tient à 16 px (le favicon, vu à cette
  taille avant l'arbitrage) ; en dessous, rien. Le logotype complet pas
  sous 32 px de haut, où la capitale fait 14 px.
- **On ne fait pas** : recolorer la tuile hors de `--accent`, poser le
  dessin sur un autre fond que sa tuile ou que `currentColor`, contourer,
  ombrer, déformer, écrire « MHome » dans une autre police.

Ce qu'un navigateur ou un téléphone en prend, servi depuis le binaire comme
la feuille et les scripts (`include_bytes!`, `/assets/<nom>-<empreinte>.<ext>`,
`immutable` un an) — jamais depuis `apps/web/assets/`, dont les noms ne
portent pas d'empreinte :

| Fichier | Taille | Ce que c'est |
|---|---|---|
| `favicon.svg` | vectoriel | le favicon des navigateurs qui le prennent : la tuile arrondie |
| `favicon.ico` | 16 et 32 px | le favicon des autres ; aussi servi à `/favicon.ico`, que des clients demandent sans lire la page |
| `apple-touch-icon.png` | 180 px | l'écran d'accueil d'iOS : tuile à bords francs et opaque, iOS arrondit lui-même et peint la transparence en noir |
| `icon-192.png`, `icon-512.png` | 192, 512 px | les icônes du manifeste, la tuile arrondie |
| `icon-maskable-512.png` | 512 px | l'icône `maskable` du manifeste : la tuile jusqu'au bord, le symbole réduit à 80 % pour tenir dans le cercle de sécurité (40 % du côté de rayon) |

Le manifeste est servi à `/manifest.webmanifest`
(`application/manifest+json`) : `name` et `short_name` « MHome »,
`start_url` et `id` `/`, `display: standalone`, `theme_color` l'accent
clair, `background_color` le `--bg` clair. Une seule valeur par site : ni
le thème ni la couleur de la famille n'y entrent, et un test les tient
égaux aux jetons de `:root`. Lui et `/favicon.ico` n'ont pas d'empreinte
dans leur nom : ils sont servis en `no-cache`, pas `immutable`. La CSP n'a
pas bougé : `default-src 'self'` couvre `img-src` et `manifest-src`.

Les PNG et l'`.ico` sont produits par `brand/tools/` (Chromium sans tête
pour le rendu, la recette en tête de `draw.py`) ; les régénérer après toute
retouche du dessin.

### Icônes

Livré par #522 : un jeu d'icônes en SVG inline, `apps/web/src/icons.rs`.

- **Les tracés sont ceux de [Lucide](https://lucide.dev)** (ISC, et MIT
  pour ceux qu'il tient de Feather), recopiés dans le code : aucun fichier
  ni aucune requête de plus, rien qui sorte du site. Les licences sont dans
  [`docs/credits.md`](docs/credits.md).
- **Le jeu couvre les maquettes** : une variante de l'énumération `Icon` par
  rôle (accueil, agenda, courses, stocks, recettes, budget, messages,
  cloche, recherche, scan, précédent, suivant, plus, moins, envoyer,
  horloge, membres, lien, palette, coche, trombone, réglages, étincelles,
  fermer, appareil photo, corbeille, cadenas ; depuis #776, image, lecture
  et document pour les tuiles des pièces jointes ; depuis #825, avertissement
  pour le bandeau d'allergie d'une recette). Un nom de rôle et non de dessin :
  `Budget` reste `Budget` si son dessin change.
- **Le trait est celui du texte** (`currentColor`), dans les deux thèmes et
  en contrastes forcés. Il est écrit une fois, dans la règle `.icon`, et non
  sur chaque `<svg>` : la feuille se paie une fois par déploiement, le
  balisage à chaque page vue. Le `<svg>` ne porte que sa classe, son
  `viewBox` et `aria-hidden="true"` ; jamais d'attribut `style`.
- **Taille : `1.25em`,** ce que tient la ligne de Source Sans 3 à son
  interlignage `normal` : un lien `.btn` qui ne tient qu'une icône a la
  hauteur d'un lien `.btn` qui tient un mot (48 px l'un et l'autre dans
  Chromium, mesuré par #522 le 2026-10-28 sur les flèches de l'agenda et
  « Aujourd'hui »). Un `<button>` qui ne tient qu'une icône, les « − » et
  « + » du `.stepper` des stocks (#527), mesure aussi 48 × 48 px dans
  Chromium, sur téléphone comme sur PC (mesuré le 2026-10-29).
- **Une icône n'est jamais le nom accessible de ce qui la porte.** À côté
  d'un libellé visible, elle le répéterait ; seule dans une commande, le nom
  va sur la commande. `icon_link(class, href, label, icon)` est la façon
  prévue d'écrire un lien qui ne tient qu'une icône, et le libellé y est un
  paramètre. C'est une convention, tenue en revue : rien n'empêche
  d'entourer `icon()` d'un `<a>` à la main, et un libellé vide est accepté
  (le lien n'a alors pas de nom). Les flèches de l'agenda sont les
  premières à l'employer ; leurs `aria-label` n'ont pas changé.
- **#522 ne pose d'icône nulle part ailleurs.** Les onglets n'en portent
  toujours pas (journal, 2026-07-31, #70) ; les écrans repris (#524 et
  suivantes) posent chacun les leurs.
- **Depuis #523, chaque entrée de la navigation porte la sienne**, devant
  son libellé et `aria-hidden` comme toutes : l'objection du 2026-07-31
  portait sur une icône *à la place* du libellé, qui aurait changé le nom
  du lien. Le profil porte l'initiale du compte (`.avatar`), la marque
  « MHome » le symbole du logo depuis #542 (l'icône de l'accueil avant).
  Dans la barre basse, l'icône passe à `--s6`.
- **Depuis #621, le cadenas (`Icon::Lock`) marque un événement privé**,
  partout où il est listé : la `.chip` du mois, de la semaine et de la liste
  du téléphone, la ligne du panneau du jour, celles de l'accueil. Il n'y est
  jamais seul : « Privé » le suit en `.sr-only`, en tête du nom du lien, et
  l'icône reste `aria-hidden` (`agenda::private_mark`). La page de
  l'événement l'écrit en clair, cadenas devant. Aucune règle de plus : la
  taille de `.icon` suit la police de la pastille.
- **Depuis #825, l'avertissement (`Icon::Warning`, `triangle-alert` de
  Lucide) ouvre le bandeau d'allergie d'une recette** (`.allergy`), à
  `--s6`, en `--warning`. Il n'y est jamais seul : les mots du bandeau
  portent l'alerte, « Avertissement d'allergie. » en `.sr-only` devant eux.

---

## Interaction et motion

Livré par #69. Ce qui suit décrit la feuille telle qu'elle est, pas telle
qu'on l'espérait : avant #69 elle ne contenait **aucun** `:hover`, `:focus-visible`
ni `transition`, et `aria-current` n'apparaissait nulle part.

- **Approche :** minimal-fonctionnel. Aucune animation d'entrée : l'application
  fait un rechargement complet à chaque navigation, une animation au chargement
  deviendrait pénible dès la troisième page.
- **Un formulaire en cours d'envoi (#778) :** à la soumission, `enhance.js`
  met son bouton en attente — `aria-busy="true"`, le libellé de son
  `data-busy-label` (« Connexion en cours » sur `/login`) ou « Envoi en
  cours », puis `disabled` — et arrête tout second envoi du même formulaire.
  La feuille dessine devant le libellé une roue en `currentColor`
  (`button[aria-busy="true"]::before`, `@keyframes busy-spin`) : la couleur
  du texte du bouton, donc une paire déjà mesurée, dans chaque variante et
  les deux thèmes. Un bouton nommé par son `aria-label` (une icône, la case
  `.tick` de la liste de courses) ne reçoit aucun libellé : sa boîte ne le
  contiendrait pas, et un texte visible absent de son nom accessible
  manquerait WCAG 2.5.3. Il garde son contenu, invisible
  (`visibility: hidden`), sa taille et son nom ; la roue se pose seule au
  milieu de sa boîte. C'est la seule animation de la feuille, et ce n'est pas
  une animation d'entrée : elle ne tourne que pendant qu'un envoi est en
  route, jamais au chargement d'une page (journal, 2026-11-12). Sous
  `prefers-reduced-motion: reduce`, la roue reste, figée ; le libellé dit
  seul que l'envoi est parti. Une page que le retour arrière ressort du
  cache du navigateur (`pageshow`) rend au bouton son libellé et au
  formulaire son envoi. Pas un `<form method="dialog">`, ni un formulaire
  envoyé vers une autre fenêtre ; `data-submit-on-change` (`form.submit()`)
  ne déclenche aucun événement `submit`, donc aucune attente. Sans
  JavaScript, rien ne change. Tenu par `e2e/tests/busy-submit.spec.ts`
  (connexion, pièce jointe, retour arrière, bouton icône, roue dans les
  deux thèmes et sous les deux préférences de mouvement).
  Depuis #807, la même roue, sans autre `@keyframes`, dit aussi l'attente
  de la caméra du scan en direct (`.spin`), et le bouton « Scanner en
  direct » la prend par `aria-busy` pendant que le lecteur se charge ; la
  ligne de visée de sa maquette reste immobile (journal, 2026-11-15).
  Depuis #1086, un lien touché attend la page suivante de la même façon :
  un `a.btn` (dont « Ouvrir la recette » de la fenêtre de fin de minuteur),
  un onglet de la navigation ou une moitié de segment prend `aria-busy`, la
  même roue (`a[aria-busy="true"]::before`) et « Chargement en cours » dans
  une région `role="status"` que `enhance.js` ajoute à la page — ou à la
  fenêtre modale qui le porte, `showModal` retirant le reste de la page de
  l'arbre d'accessibilité ; il garde son libellé, donc son nom (WCAG
  2.5.3), et le pointeur le traverse. Dans la barre d'onglets ou latérale,
  la roue de 24 px prend la place de l'icône ; un lien-bouton qui commence
  par une icône lui cède la sienne, à sa taille (1,25em) : ni le bouton ni
  ce qui le suit ne bougent. Ni un téléchargement, ni un lien vers une
  autre fenêtre, ni une ancre, ni un clic modifié, ni le lien de la page
  ouverte ; le retour arrière (`pageshow`) rend le lien, une navigation qui
  n'aboutit pas aussi, au bout de 10 s. Tenu par
  `e2e/tests/link-busy.spec.ts` (journal, 2026-12-09).
- **Transition de page (#523) :** `@view-transition { navigation: auto; }`,
  le fondu enchaîné que le navigateur fait lui-même d'une page à la
  suivante — ce n'est pas une animation d'entrée, elle ne se rejoue pas sur
  la page qu'on recharge seule, et elle ne demande aucun JavaScript. Elle
  est demandée dans `@media (prefers-reduced-motion: no-preference)` et non
  annulée dans `reduce` : une seule règle, et rien pour qui a demandé moins
  de mouvement (`page_transitions_are_only_asked_for_without_a_reduced_motion_preference`).
  Un navigateur qui ne connaît pas les transitions entre documents charge
  la page comme avant. La suite Playwright, elle, navigue sous
  `reducedMotion: "reduce"` (`e2e/playwright.config.ts`) : Playwright
  lance Chromium avec `--disable-back-forward-cache`, et avec cet argument
  la page atteinte par une transition entre documents ne reçoit plus
  d'image — aucun `requestAnimationFrame`, chaque clic attend jusqu'à
  l'échec du test, sans affichage comme affiché sous Xvfb.
  `e2e/tests/page-transition.spec.ts` retire l'argument
  (`ignoreDefaultArgs`) sur le Chromium complet (`channel: "chromium"`) et
  suit des liens en mouvement complet : la transition a lieu et la page
  atteinte répond. Le headless shell, navigateur par défaut de la suite,
  reste figé même sans l'argument.
- **Durée :** `--dur: 150ms`, courbe `--ease: cubic-bezier(0.2, 0, 0.2, 1)`.
  Les deux moitiés sont des jetons parce que la neutralisation sous
  `prefers-reduced-motion` passe par eux (voir plus bas) : une durée écrite en
  dur continuerait de tourner pour qui a demandé l'inverse.
- **Transitions autorisées :** `background`, `border-color`, `box-shadow`
  au survol et au focus. Rien d'autre — donc rien ne bouge ni ne change de
  taille. La liste est tenue par un test
  (`only_the_three_allowed_properties_are_transitioned`).
- **`:hover` sur tout ce qui est interactif** — `button`/`.btn`, `.list-row`,
  `.chip`, `.navlink`, et le lien de texte, qui se souligne (#752) plutôt
  que de se peindre un fond au milieu d'un paragraphe ; il se souligne aussi
  au focus clavier. Un soulignement déjà posé (le titre d'une carte,
  `.member`) s'épaissit.
  Les aplats pleins prennent la moitié creusée de leur propre couleur
  (`--accent-hover`, `--error-hover`) : une simple teinte ferait passer
  `--accent-fg` sous AA sur le bouton survolé.
- **`:focus-visible`** : `outline: 2px solid var(--accent); outline-offset: 2px`
  sur les éléments cliquables, `box-shadow: 0 0 0 3px var(--accent-soft)` sur
  les champs. **Jamais `outline: none`.** Les champs neutralisent bien
  l'anneau du navigateur, mais avec un `outline: 2px solid transparent` et non
  `none` : en mode contrastes forcés, `box-shadow` est ignoré et les contours
  sont repeints par le système — c'est la seule écriture qui y survit.
- **`aria-current="page"`** sur le lien de navigation de la page courante.
  L'appartenance se décide sur le **premier segment de chemin**
  (`app::nav_link_is_current`), pas sur un préfixe : `/` préfixe toute
  l'application et allumerait « Accueil » partout, et le segment garde le lien
  Admin — qui pointe vers l'un des deux écrans — allumé sur l'autre.
  Depuis #523, le profil couvre deux segments, `account` et `groups`.
  Le segment de la cuisine (`.segment`) est une navigation à part, qui
  porte aussi `aria-current="page"` sur la page où il est : l'unicité se
  compte dans `<header>`, parmi les liens que la disposition dessine.
  Le traitement visuel est le fond `--accent-soft` (une des paires que
  calcule le garde-fou de contraste) **plus** la graisse 600, pour que la
  couleur ne soit pas le seul porteur d'information (WCAG 1.4.1).
- **L'élément courant d'un filtre est inerte au pointeur** (#674). Le filtre
  ou la vue affichés (`aria-current="true"`) et la moitié courante du
  segment de la cuisine mènent à la page déjà ouverte : `pointer-events:
  none`, ils gardent leur aspect et leur place dans l'arbre d'accessibilité.
  Restent actifs : un filtre bascule allumé (`.toggle`, « Stock bas »), qui
  s'éteint au clic et mène donc ailleurs, et les onglets de la navigation
  (`.navlink` en `aria-current="page"`), qui ramènent à la liste depuis une
  sous-page. Le segment de la cuisine porte lui aussi `aria-current="page"`
  et reste inerte : c'est la classe qui décide, pas la valeur de l'attribut.
  L'activation au clavier (Entrée) n'est pas concernée.
- **Pas de surbrillance native au toucher** (#674) :
  `html { -webkit-tap-highlight-color: transparent }`. La réponse à un
  toucher est celle du système — survol, anneau de focus, `aria-current`.
- **La navigation n'est pas du contenu secondaire.** Elle est sortie de
  `.muted` : taille de base et `--fg`, pas 0,875 rem en gris. Deux
  exceptions depuis #523 : le libellé d'un onglet de la barre basse, en
  `--t-xs` sous son icône, et la famille active sous le nom dans le bloc
  du profil, en `.muted`.
- **`prefers-reduced-motion: reduce`** neutralise toutes les transitions, en
  une déclaration : `:root { --dur: 0s; }`. Toutes les transitions étant
  minutées par ce jeton, il n'y a ni balayage `* { transition: none !important }`
  ni liste à tenir à jour.

**Vérification.** L'issue demandait un parcours clavier complet, focus visible
à chaque étape, dans les deux thèmes. C'est
`e2e/tests/interaction.spec.ts` : Tab sur quatre pages × deux thèmes en
vérifiant l'indicateur sur chaque arrêt, l'unicité de l'onglet actif sur les
huit routes de la nav, la réaction au pointeur, et `transition-duration: 0s`
sous `prefers-reduced-motion`. Depuis #523, `e2e/tests/navigation.spec.ts`
parcourt chaque destination depuis la navigation, à 390 px et à 1440 px.

---

## Livraison du CSS — budget et porte de sortie

### Où lire les chiffres

**Ce document ne porte plus de valeur de budget mesurée** (#95) : plus un poids
de feuille, plus un poids de déclarations, plus un plafond, plus une marge
d'inversion, plus un tarif de paragraphe, plus un ratio par lot, plus un poids
par route. Les garde-fous d'`apps/web/src/app.rs` calculent déjà le poids de la
feuille, celui des déclarations, les deux plafonds et la marge qui reste ; ils
en sont désormais la seule source, et une commande les imprime :

```
cargo test -p manage_our_home_web budget_report -- --nocapture
```

La sortie **nomme son encodeur**, et c'est la moitié du point. Trois constats
de vérification sont nés de la confusion entre flate2 niveau 6
(`Compression::default()`, l'encodeur de `gzipped` — le seul qui décide si un
garde-fou passe), le zlib système et celui de Node (`npm run measure`) : les
trois pèsent la même feuille à quelques octets près, et un chiffre de budget
sans le nom de son encodeur ne veut rien dire. Le rapport dit aussi ce qu'il
ne sait pas : le budget de réponse dépend du volume de données d'un foyer,
il se mesure sur une stack semée (`npm run seed` puis `npm run measure`) et
aucun test unitaire ne peut le connaître.

**Ce qui reste écrit ici** : les décisions, leurs motifs, les invariants, les
contraintes de forme, et les seules valeurs qui ne soient pas de notre fait —
la fenêtre de congestion initiale et ce qui s'en dérive. **Ce qui n'y est
plus** : tout nombre de budget qui décrit l'état courant du dépôt. Le motif est
mesuré : la vérification de #72 a compté cinq tours, et à chaque tour le défaut
était dans la prose chiffrée de ce document, jamais dans le code — `style.css`
est resté byte-identique du premier au dernier commit. Un chiffre qu'on ne
recopie pas ne peut pas périmer.

**Ce que #95 n'a pas fait**, écrit ici plutôt que laissé à découvrir : la passe
s'est arrêtée aux valeurs de budget, et **cinq passages chiffrés au présent,
sans date ni attribution, restaient dans ce document** à son atterrissage
— **deux depuis #74**, voir plus bas — quatre lui préexistent,
le cinquième est de son fait. Le crible a été refait sur le fichier entier, au
critère énoncé juste dessous, et non sur le seul chapitre budget : les cinq se
répartissent sur quatre chapitres.

**Les quatre préexistants.** Les quatre ratios de contraste des paires
`-hover` dans [Couleur](#couleur) ; celui d'`--accent-soft` sous
[Interaction et motion](#interaction-et-motion) ; la hauteur rendue du
`.pw-toggle` sous [Espacement](#espacement), écrite à côté de la règle des
44 px qu'elle enfreint ; et le poids brut qu'auraient dans chaque `<head>` les
deux `<link rel="preload">` qu'on n'a pas posés. **Les trois premiers
appartiennent à #74**, dont les cibles tactiles de 44 px et le contraste AA
dans les deux thèmes sont le sujet, et qui nomme déjà le `.pw-toggle` et sa
mesure : corriger le contrôle demande donc aussi de réécrire la ligne qui le
mesure, faute de quoi elle survit à son propre correctif. Le quatrième
n'appartient à aucune issue.

**#74 a sorti les trois siens.** Les ratios des paires `-hover` et celui
d'`--accent-soft` ne sont plus écrits : un garde-fou les calcule depuis la
feuille (voir [Couleur → Règles](#règles)), ce qui est la première des deux
sorties que le paragraphe suivant admet. La ligne du `.pw-toggle` dit
désormais la règle qui lui donne sa taille, et renvoie au test qui la mesure
au rendu. Restent le quatrième et le cinquième.

**Le cinquième n'est pas une survivante : #95 l'a écrit.** La fraction à
laquelle [Compression](#compression) dit qu'`encode` ramène la feuille brute
sur le fil remplace deux poids de feuille que ce lot devait sortir — et a bien
sortis — par une valeur de la troisième espèce, celle que le critère ci-dessous
appelle le cas le pire. Dit plutôt que contourné : ce lot a produit un défaut
de l'espèce qu'il existe pour retirer. C'est donc une dette de #95, pas de ce
qui l'a précédé, et elle n'appartient à aucune autre issue.

Aucun de ces cinq n'était un chiffre que la commande ci-dessus imprime, donc aucun
ne se remplace par un renvoi vers elle : les sortir demande soit un garde-fou
qui les calcule, soit l'issue à qui la valeur appartient. Ils périment
exactement comme les autres — c'est une dette assumée, pas une exception au
critère.

**Le critère exact, parce qu'il se lit mal sur les exemples.** Ce qui décide
n'est pas « mesuré ou pas », c'est **daté ou pas** :

- **daté** — une campagne (« Mesures du 2026-07-30 », « Mesuré le
  2026-08-03 ») ou une entrée du [journal](#journal-des-décisions) : **gardé**,
  chiffres compris. C'est un relevé de ce qui était vrai ce jour-là, il ne
  périme pas, et le vider effacerait la seule trace qu'on ait de ce que chaque
  lot a coûté.
- **attribué sans date** — « les chiffres de #89 », « après #72 il reste
  tant » : **retiré**. Un lecteur ne peut pas savoir de quel état du dépôt ces
  nombres parlent, ils ont cessé d'être vrais sans que rien le signale, et le
  journal daté les porte déjà.
- **au présent, sans attribution du tout** : **retiré**, c'est le cas le pire.

C'est ce critère qui explique pourquoi la campagne du 2026-08-03 garde ses
octets à quelques paragraphes d'un « Seuil 2 » où les mêmes valeurs, citées
comme « les chiffres de #89 », ont été retirées.

**État au 2026-08-03 (#89) : la feuille ne voyage plus dans le document.**
Elle est servie par `apps/web` sous `/assets/style-<empreinte>.css`, avec
`Cache-Control: public, max-age=31536000, immutable`. La porte de sortie
décrite plus bas a été prise ; ce qui suit garde le raisonnement complet,
parce que c'est lui qui fixe les seuils qui restent et qui explique pourquoi
la bascule devait se faire *ainsi* et pas autrement.

**Conséquence à dire explicitement, parce qu'elle change la façon d'écrire
dans `style.css` : un commentaire ne se paie plus à chaque page vue.** Il est
téléchargé une fois par visiteur et par déploiement, comme le reste de la
feuille. La « taxe sur la documentation » listée plus bas comme coût n°3 de
l'inlining n'existe plus. L'en-tête de `style.css` le dit désormais au seul
lecteur que ça concerne : celui qui s'apprête à écrire une règle.

*Le dispositif à deux plafonds dont parle ce paragraphe n'existe plus depuis
le 2026-10-20 : `DECLARATIONS_CEILING` a été remplacé par trois tests de
redondance (voir le journal). Le texte est gardé comme raisonnement d'époque.*

**Et donc le dispositif à deux plafonds n'a plus de prose à protéger** — ce
qui rétrécit l'ordre des deux garde-fous sans l'annuler. Il est tentant, en
lisant le reste de cette section, de croire que cet ordre garde toute sa
valeur *et* que la prose est devenue gratuite : les deux ne peuvent pas être
vrais ensemble. Ce qui reste à l'ordre est écrit une seule fois, là où il est
calibré (« Seuil 3 » plus bas) : il ne décide plus *qui* paie la prose, il
décide seulement **quelle question un test rouge pose en premier**. Ce qui
reste borné, c'est le volume total de la feuille, une fois, dans un
aller-retour.

La feuille voyageait à l'intérieur de chaque document. C'était un pari, pas
une propriété du monde : on payait une copie par page vue pour épargner un
aller-retour bloquant au premier rendu. Le pari n'était gagnant que tant que
le document **et** la feuille tenaient ensemble dans la première fenêtre de
congestion. Il avait donc une taille au-delà de laquelle il devenait faux —
c'est cette taille qui manquait, #83 l'a écrite, et #89 est le moment où elle
a été atteinte.

### Ce que l'inlining apportait

1. **Zéro aller-retour bloquant au premier rendu.** Une feuille externe est
   render-blocking : le navigateur parse le HTML, découvre le `<link>`, ouvre
   une requête, attend. **C'est le seul des quatre que #89 abandonne** —
   chiffré plus bas.
2. **Impossibilité structurelle du décalage CSS/markup.** `include_str!` scelle
   la feuille dans le binaire : il n'existe aucun état où du HTML neuf est
   servi avec du CSS périmé — pas de nom haché, pas d'invalidation, pas de
   fenêtre de déploiement où les deux divergent. C'est une propriété de
   **correction**, pas de performance, et c'est le meilleur argument du lot.
   **Conservé par #89**, et c'est ce qui a dicté la forme de la bascule : le
   nom du fichier est l'empreinte SHA-256 de cette même constante, calculée
   dans le binaire au démarrage. Deux contenus différents ne peuvent pas
   partager une URL, et une URL ne peut pas désigner autre chose que ce que
   ce binaire-là sert. Servir la feuille depuis un fichier de `assets/` via le
   `ServeDir` existant aurait rouvert la fenêtre exactement là où on la
   fermait : l'image Docker copie `apps/web/assets` à la construction, le
   binaire et le fichier peuvent être à un déploiement l'un de l'autre.
   *Conservé, mais pas gratuitement* : la fenêtre se ferme par un 404, donc
   par une page sans style plutôt que par une page mal stylée — voir le coût
   n°2 plus bas, qui est le prix de cette conservation.
3. **Aucun pipeline d'assets**, ce qui est la contrainte n°3 vue de l'autre
   côté : rien à installer, rien à builder. **Conservé par #89** : l'empreinte
   se calcule à l'exécution sur une constante compilée, il n'y a ni étape de
   build, ni fichier généré, ni manifeste.
4. **Une pression permanente vers la sobriété.** Le gaspillage est visible, ce
   qui interdit de fait un framework utilitaire. C'est ce bénéfice qui a rendu
   #66 et #68 nécessaires. **Conservé, atténué** : la feuille reste bornée par
   un plafond compressé, mais ce plafond ne se paie plus par page vue.

### Ce qu'il coûtait

Les quatre sont réglés par #89. Ils sont gardés parce que ce sont eux qui ont
motivé la bascule, et parce que le jour où quelqu'un voudra revenir à
l'inlining, c'est cette liste qu'il faudra réfuter.

1. **Incachable par construction.** Le HTML d'une application de données dépend
   de la session et des données, donc n'est pas cacheable ; ce qu'on inline
   dedans hérite de cette non-cacheabilité. Or c'est une application de foyer,
   consultée plusieurs fois par jour, avec beaucoup de navigations par
   session : le profil de trafic où le cache rapporterait le plus est
   précisément celui où on y renonçait.
2. **Le coût suivait le nombre de pages vues, pas la taille de la feuille.**
   Chaque règle ajoutée était multipliée par le volume de navigation. Il suit
   désormais le nombre de déploiements.
3. **Une taxe sur la documentation.** Les commentaires sont la plus grosse
   part de la feuille, brute **comme compressée** : gzip ne les rend pas
   gratuits. La part du jour est imprimée par
   [la commande du budget](#où-lire-les-chiffres) ; ce point-ci a porté deux
   pourcentages jusqu'à #95, et ils étaient périmés depuis six commits.
   L'inlining les facturait à l'utilisateur à chaque page vue, ce qui créait
   une incitation perverse à moins commenter. Le projet a choisi l'inverse, et
   il a bien choisi ; c'est la manière de livrer qui devait céder, pas la
   prose — et c'est elle qui a cédé. La prose est aujourd'hui payée une fois
   par déploiement, et le garde-fou construit pour rendre cet arbitrage
   impossible à trancher en douce n'a plus rien à empêcher.
4. **Conflit avec une CSP stricte.** Un `<style>` inline imposait
   `unsafe-inline`, ou un nonce/hash à générer par réponse. Une feuille
   externe est le cas trivial — c'est désormais le nôtre, et depuis #141
   `infra/Caddyfile` pose la CSP : `style-src 'self'`, aucun `<style>`
   admis. Les scripts ont suivi le même chemin avec #325 : le `<script>`
   inline de `messagerie/thread.rs` et les autres scripts et gestionnaires
   inline, jusque-là autorisés **par l'empreinte de leur texte** (une
   politique posée par Caddy est statique, donc sans nonce), sont servis
   depuis le binaire sous `/assets/<nom>-<empreinte>.js`
   (`apps/web/src/assets.rs`, `Script`), comme la feuille ; la CSP dit
   `script-src 'self'` et n'admet plus rien d'inline. Depuis #806 elle dit
   `script-src 'self' 'wasm-unsafe-eval'` : le module WebAssembly du scan
   (contrainte n°1) peut être compilé, `eval` reste refusé, et toujours
   rien d'inline. Les comportements
   portés par des attributs (`onclick`, `onsubmit`, `onchange`) passent par
   des attributs `data-*` lus par un script commun chargé dans le `<head>`
   de chaque page. `apps/web/src/csp.rs` refuse tout script inline qui
   reviendrait. #72 avait corrigé le constat qui accompagnait le script de
   la messagerie : il n'est **pas** émis inconditionnellement — voir
   [Le budget](#le-budget) ci-dessous.

### Le budget

Mesures du 2026-07-30 (commit `e5785ac`) sur une stack docker complète, les
huit routes que nomme la nav (`apps/web/src/app.rs`), **avec un mois ordinaire
de données de foyer** — 40 événements, 40 articles de stock, 30 courses, 30
dépenses, 25 recettes, 50 messages :

| | Brut | gzip | zstd |
|---|---|---|---|
| Feuille seule † | 18 855 o | 7 199 o | — |
| Déclarations seules, commentaires strippés † | 7 856 o | 2 298 o | — |
| Réponse complète, 7 des 8 routes ‡ | 20 082 – 30 016 o | 7 949 – 9 953 o | 8 159 – 10 142 o |
| Réponse complète, `/messagerie` ‡ | 80 933 o | 15 615 o | 15 739 o |

† compressé par le test lui-même (flate2, niveau 6) — ‡ compressé par Caddy,
octets réellement reçus par le client (`curl -w '%{size_download}'`). Les deux
niveaux ne sont pas les mêmes : Caddy gzippe au niveau 5, ce qui donne 7 211 o
pour la même feuille, et son zstd — réglé pour la vitesse — sort ~2,6 % plus
gros que son propre gzip.

**`/messagerie` est déjà hors budget**, et c'est le constat le plus important
de cette section. Elle sort à 15 739 o compressés là où le budget est de
14 336. Deux causes cumulées : `thread.rs` émet un `<script>` inline de 7 274
octets ~~inconditionnellement~~, et la page rend jusqu'à 50 messages (100 avec
`?limit=`) de 4 000 caractères chacun.

> **Corrigé par #72 :** « inconditionnellement » est faux et l'est depuis
> l'origine. `page()` ne rend le script que sur la vue live (`if live`), donc
> jamais sur une fenêtre d'historique (`?before_created_at`+`?before_id`).
> Vérifié empiriquement. Ce qui reste vrai, c'est qu'il part sur toute vue
> live, y compris pour un visiteur dont le navigateur n'a pas `WebSocket` —
> le script teste la disponibilité une fois arrivé.

Le document seul y pèse 8 416 o compressés, contre 750 à 2 754 sur les sept
autres. Mesurée à vide elle est à 11 188 o : ce n'est donc pas un cas extrême
construit pour l'occasion, c'est une conversation de famille ordinaire qui
l'y amène.

Ce que ça veut dire, écrit sans le contourner : **le seuil de 14 KiB n'est pas
tenable route par route en bornant la feuille**, parce que la moitié document
est fonction des données et non du CSS. Sur `/messagerie` le déclencheur de la
porte de sortie a donc **déjà été franchi** — sortir la feuille de l'inlining
y ramènerait la page autour de 8,4 Ko. Ce n'est pas corrigé ici (#72 tient
cette page, et l'issue #83 exclut explicitement la bascule) : c'est constaté,
daté, et c'est le premier argument que reprendra la PR qui fera la bascule.
*C'est ce qui s'est passé : #89 a fait la bascule pour ce motif, et la page
est ressortie à 8 126 o — l'estimation était juste (voir ci-dessous).*

Deux routes hors nav, mesurées au passage : `/account` sort à 8 501 o et
`/privacy-policy` à 10 432 o. Toutes deux dans le budget, mais la seconde est
publique et de taille fixe — c'est du texte réglementaire, il ne fera que
s'allonger. À surveiller au même titre que les huit.

#### Ce que la bascule a rendu (#89)

Mesuré le 2026-08-03 avec `npm run seed` puis `npm run measure` (#85), sur la
même stack et la même base semée avant et après, gzip calculé localement des
deux côtés — donc comparables entre eux :

| Route | Avant (gzip) | Après (gzip) | Gagné |
|---|---|---|---|
| `/` | 10 543 o | **684 o** | −9 859 |
| `/agenda` | 13 288 o | **3 274 o** | −10 014 |
| `/stocks` | 12 726 o | **2 696 o** | −10 030 |
| `/recipes` | 12 628 o | **2 676 o** | −9 952 |
| `/grocery-list` | 12 887 o | **2 902 o** | −9 985 |
| `/budget` | 12 475 o | **2 489 o** | −9 986 |
| `/messagerie` | **18 093 o** | **8 126 o** | −9 967 |
| `/groups` | 10 750 o | **900 o** | −9 850 |

Le bruit de mesure sur ces chiffres est de l'ordre de quelques octets : deux
semis successifs du même corpus ne produisent pas exactement le même texte, et
une relecture indépendante est tombée à 14 o (0,08 %) de cette campagne.

**`/messagerie` rentre dans le budget** pour la première fois depuis qu'il
existe : 8 126 o contre 14 336, soit 6 210 o de marge, sans qu'une ligne de
cette page ait changé. Le `<script>` inline y est toujours et reste le sujet
de #72 ; il ne la met simplement plus dehors.

La feuille, elle, devient une réponse à part, et cette campagne en a relevé
**trois poids compressés qu'il faut garder distincts parce qu'ils servent à
des choses différentes** : au 2026-08-03, 27 213 o bruts donnaient 10 131 o
avec flate2 niveau 6 (l'encodeur du garde-fou d'`app.rs`, donc le seul auquel
le plafond se compare), 10 093 o avec le zlib de `npm run measure`, et
10 398 o gzip / 10 631 o zstd réellement reçus à travers Caddy, qui compresse
bien le `text/css` et laisse passer le `Cache-Control: immutable` (vérifié).
**C'est l'écart entre ces trois lectures qui a valu trois constats de
vérification**, et c'est pour ça que [la commande du budget](#où-lire-les-chiffres)
nomme le sien. Payés **une fois par visiteur et par déploiement**, l'URL
portant l'empreinte du contenu.

#### Ce qu'on abandonne : deux coûts, pas un

**1. Un aller-retour bloquant au premier rendu.** C'est le bénéfice n°1
ci-dessus, et il est réel : sur un cache froid, le navigateur parse le
document, découvre le `<link>`, demande la feuille et attend avant de peindre.
**Coût : un aller-retour, une seule fois.**

En octets, la bascule est déjà rentable à la **première** page vue : sur
`/agenda`, avant, 13 288 o ; après, 3 274 + 10 093 = 13 367 o — à 79 octets
près, la même chose. À partir de la deuxième page de la session, le visiteur
économise ~10 000 o à chaque navigation. Le coût n'est donc pas un volume,
c'est une **sérialisation** : deux allers-retours avant le premier pixel au
lieu d'un, et seulement au tout premier chargement.

Ordre de grandeur : ~30 ms de plus sur une liaison grand public à 30 ms de RTT,
sous la milliseconde sur le LAN ou le VPN où cette application tourne
aujourd'hui (`infra/Caddyfile` repousse l'exposition publique après la v1).
Face à ~10 000 o épargnés par page vue ensuite — ~16 ms à 5 Mb/s —
l'aller-retour est remboursé par la deuxième navigation.

**2. Une page peut sortir sans style pendant un déploiement.** C'est la
contrepartie exacte de la manière dont l'avantage n°2 est préservé : la
fenêtre CSS/markup est fermée **par un 404**. Un HTML émis par l'ancien
binaire, encore en vol quand le nouveau prend la main, résout son `<link>`
sur un nom qui n'existe plus — et le navigateur rend la page avec les polices
de repli et aucune règle. L'inlining rendait ça impossible : la feuille était
déjà dans la réponse.

Ce que ça vaut en pratique, borné plutôt qu'agité : la fenêtre est celle des
requêtes **en vol**, pas celle des caches. Le HTML de cette application ne
porte ni `Cache-Control`, ni `ETag`, ni `Last-Modified` (vérifié) : aucun
navigateur ne conserve un vieux document pour le rejouer plus tard. Il faut
donc qu'un document parte de l'ancien binaire et que sa requête de feuille
arrive après la bascule — quelques centaines de millisecondes, une fois par
déploiement, sur une application de foyer. Et l'échec est *visible et
transitoire* : un rechargement le corrige, là où une feuille périmée servie
sous un nom stable serait invisible et durable. C'est le troc, il est assumé
dans ce sens-là.

**Les polices, et pourquoi rien n'a été posé.** `@font-face` vit dans la
feuille, donc la chaîne passe de `document → police` à
`document → feuille → police` : un aller-retour de plus avant que les deux
`.woff2` ne partent. Un `<link rel="preload" as="font" crossorigin>` par
famille le supprimerait. Il n'y en a pas, pour trois raisons :

1. **`font-display: swap` fait que la police ne bloque jamais le texte** — la
   pile de repli (`ui-sans-serif, system-ui` et `Georgia`) est déjà déclarée
   et rendue. L'aller-retour supplémentaire rallonge un FOUT, il ne retarde
   ni le premier rendu ni la lisibilité.
2. **Un preload se paie sur chaque page vue** (~2 × 95 o bruts dans chaque
   `<head>`), pour raccourcir un FOUT qui n'arrive **qu'une fois par visiteur
   et par an** : les polices sont servies `immutable` depuis #67. C'est
   exactement le troc que cette issue défait — payer à chaque page vue un
   bénéfice de premier chargement.
3. Un preload est une **obligation** de télécharger, pas une indication : les
   deux familles partiraient sur chaque page, y compris là où l'une n'est pas
   utilisée.

Si l'exposition publique change la donne (RTT plus longs, visiteurs de
passage qui ne reviennent pas), c'est la ligne à rouvrir en premier — et la
mesure à refaire, parce que le coût du preload, lui, se mesure avec
`npm run measure`.

#### Les trois seuils, statués après #89

Chacun est repris explicitement, parce que la bascule change le motif de
chacun et qu'un seuil dont le motif a disparu est pire qu'un seuil absent.

| Seuil | Ce qui le tient | Ce qu'on fait au dépassement |
|---|---|---|
| Réponse complète compressée, routes principales | rien — il dépend des données d'un foyer, il se mesure sur une stack semée | alléger le **document** — la feuille n'y est plus |
| Feuille compressée | `SHEET_CEILING`, `the_compressed_stylesheet_arrives_within_two_round_trips` | découper la feuille ; il n'y a plus de `/assets` où la déplacer |
| Redondance de la feuille (remplace `DECLARATIONS_CEILING` depuis le 2026-10-20) | `no_selector_is_declared_twice_in_the_same_context`, `no_block_sets_the_same_property_twice`, `every_class_the_stylesheet_styles_is_worn_by_something` | fusionner les deux blocs, retirer la déclaration morte ou la règle de la classe que plus rien ne porte — le test nomme la ligne |

Les valeurs des deux plafonds, le poids du jour et ce qui reste sous chacun
s'impriment avec [la commande du budget](#où-lire-les-chiffres). Leurs
dérivations complètes sont dans les doc-comments des deux constantes et au
[journal](#journal-des-décisions) — deux endroits, pas trois, et aucun d'eux
n'est cette phrase.

**Seuil 1 — la réponse : garde son sens, change de remède.** Le document reste
render-blocking et reste ce que la première fenêtre de congestion doit porter ;
14 KiB reste le seul chiffre de ce document qui ne soit pas de notre fait. Ce
qui change, c'est la réponse au dépassement : « passer la feuille sur
`/assets` » a été consommé, et le `<script>` inline de #72 l'a suivi sous
`/assets` avec #325 ; il ne reste que réduire le document lui-même
(pagination). Ce seuil n'est tenu par aucun test et
ne peut pas l'être — il dépend du volume de données d'un foyer.

**Seuil 2 — la feuille : sa dérivation tombe, le garde-fou reste.** C'est la
seule vraie concession de #89, et elle est écrite ici plutôt que subie.

Ce qui tombe. Le premier plafond n'était pas un jugement sur les feuilles de
style, c'était une soustraction : 14 336 − le document le plus lourd,
arrondi à la baisse. Cette soustraction n'a plus d'objet quand le document
voyage sans la feuille. Et l'ancienne consigne — « ce plafond ne se relève
pas, le dépassement veut dire qu'on prend la porte de sortie » — est
*épuisée*, pas contredite : la porte a été prise, il n'y a pas de troisième
endroit où mettre la feuille.

Ce qui le remplace. Le plafond est désormais **encadré par deux contraintes**,
pas une — c'est ce que la première rédaction de cette section ratait, en
présentant le choix comme binaire (supprimer le garde-fou, ou le porter à
14 336) :

- **Borne haute — deux allers-retours depuis le 2026-10-20, un seul
  avant.** Ce qui suit est la borne d'un aller-retour, base de la nouvelle :
  le relèvement et sa dérivation sont au [journal](#journal-des-décisions) et
  dans le doc-comment de `SHEET_CEILING`. La feuille est bloquante au premier
  rendu, elle devait donc arriver en un seul : IW10 ⇒ 14 336 o, moins les
  en-têtes de réponse et le cadrage TLS, dont la dérivation chiffrée est dans
  le doc-comment de `SHEET_CEILING`. La borne est conservatrice deux fois.
  D'abord parce que la feuille pèse nettement moins. Ensuite parce qu'elle
  **ne reçoit même pas une IW10 fraîche** : elle est demandée sur la
  connexion qui vient de porter le document, un RTT plus tard, avec une
  `cwnd` déjà crue par le slow start — la fenêtre réellement disponible est
  plus large que celle qu'on lui compte.
- **Borne basse — l'ordre des deux garde-fous** *(tombée le 2026-10-20 avec
  `DECLARATIONS_CEILING`)*. Le plafond des déclarations
  n'est atteint le premier que si celui de la feuille reste au-dessus de
  `DECLARATIONS_CEILING` divisé par la part que les déclarations occupent
  dans la feuille compressée. C'est cette borne, et non la précédente, qui a
  rendu 10 240 intenable : le plancher était passé *au-dessus* du plafond.
  Ce plancher, la part dont il se déduit et la marge qui l'en sépare sont
  imprimés par [la commande du budget](#où-lire-les-chiffres) — ils bougent à
  chaque règle écrite, ce qui est précisément pourquoi ils ne sont plus
  recopiés ici.

Ce plafond a été relevé trois fois, par #89, par #72 puis le 2026-10-20,
chaque fois sur un arbitrage de l'utilisateur et une dérivation refaite depuis
la borne physique. Les trois sont au [journal](#journal-des-décisions), aux
2026-08-04, 2026-08-06 et 2026-10-20, et dans le doc-comment de la constante.
Ce paragraphe-ci décrit les deux premiers. 14 336 aurait aussi été
défendable sur la seule borne haute — c'est même le nombre le plus permissif
qui le soit, et c'est pour ça qu'il n'est pas retenu : un plafond qui ne
sonnerait qu'après plusieurs lots n'est pas un garde-fou. Le test
`the_compressed_stylesheet_fits_its_share_of_the_first_round_trip` est renommé
`the_compressed_stylesheet_still_arrives_in_one_round_trip` — renommé, pas
supprimé.

**Seuil 3 — les déclarations : motif rétréci par #89, valeur relevée par #72,
supprimé le 2026-10-20.** Il comptait des octets et se lisait « aucune règle
n'en répète une autre » ; il ne parlait donc qu'une fois le total débordé, et
de la feuille entière plutôt que de la ligne fautive. Trois tests le
remplacent (tableau ci-dessus). Ce qui suit est l'état d'avant.
Ce que #89 en disait — même valeur, même remède, même test — a tenu jusqu'à
#72, qui a relevé le plafond (journal, 2026-08-05) ; le remède et le test, eux,
n'ont pas bougé. Ce qui suit est le raisonnement de #89 sur la *calibration*,
qui reste valable et que #72 n'a fait qu'appliquer. Sa calibration — se
déclencher avant le plafond de feuille — ne sert plus ce qu'elle servait, et
c'est le point où il serait facile de tricher :

- Ce qu'elle protégeait a disparu. Elle existait pour que la pression ne tombe
  jamais sur les commentaires, parce que l'inlining facturait chaque
  commentaire à chaque page vue. La feuille est cachée ; un commentaire coûte
  un téléchargement par déploiement. **Il n'y a plus de taxe sur la prose dont
  protéger qui que ce soit.**
- Ce qui reste est plus étroit, et réel : l'ordre décide **quelle question le
  premier test rouge pose**. Le plafond des déclarations demande « une règle
  en répète-t-elle une autre ? » — local, répondable, corrigeable dans le lot
  courant. Le plafond de feuille demande « la stratégie de livraison
  tient-elle encore ? », dont la seule réponse restante est de découper la
  feuille, c'est-à-dire une issue. Garder la question bon marché en premier
  vaut d'être gardé. Et supprimer des commentaires reste le raccourci tentant
  devant un test de taille rouge, même s'il ne rapporte presque plus rien :
  l'ordre le tient hors du premier chemin.

C'est donc **la borne basse qui justifie le relèvement**, avec ce motif-là et
pas l'ancien. #89 ne répare la marge d'inversion en dégraissant rien : il la
répare en donnant à la feuille une fenêtre à elle.

Un mot sur le « 0,34 octet » de marge d'inversion que rapporte l'entrée de
journal du 2026-08-04, parce que ce n'est pas une propriété du monde. Après
#71, avec flate2, le plancher valait 10 239,66 pour un plafond de 10 240 :
0,34 o de marge. Une relecture indépendante au zlib système mesure la même
paire à 9 978 / 2 992, soit un plancher de 10 244,8 — la paire y est **déjà
inversée de ~4,8 o**. Le signe dépend de l'implémentation de gzip ; ce sur
quoi les deux lectures s'accordent, c'est que la marge tenait dans 5 octets,
donc qu'elle n'existait plus. C'est le meilleur argument qu'ait ce document
pour la règle qui suit : **une marge sans le nom de son encodeur n'est pas
une mesure**, et c'est pourquoi la commande le nomme.

#### Où en est le budget aujourd'hui

Ici, nulle part. `SHEET_CEILING`, le poids du jour de la feuille et de ses
déclarations, et ce qui reste sous le plafond sont imprimés par
[la commande du budget](#où-lire-les-chiffres), qui les lit là où ils sont
tenus. Ce paragraphe portait un tableau de quatre colonnes ; il périmait à
chaque PR, et c'est ce que #95 retire.

**Les deux plafonds ont été relevés par #72, sur deux arbitrages distincts et
pour deux raisons sans rapport.** Les dérivations complètes — celles qui
disent d'où sort chaque valeur, et non ce qu'elle vaut aujourd'hui — sont dans
le doc-comment de `SHEET_CEILING` (celui de `DECLARATIONS_CEILING` est parti
avec la constante, il reste dans l'historique git) et aux entrées de journal
des 2026-08-05 et 2026-08-06. En deux mots, parce que le motif est
ce qui reste ici :

**Les déclarations :** le plafond se déclenchait sur un paragraphe. Appendre
un bloc de commentaire ordinaire de trois lignes atteignait pile le plafond,
et le suivant cassait le build — `css_without_comments` retire le texte du
commentaire mais garde son saut de ligne et son indentation. Un garde-fou dont
le remède est « supprimer une règle redondante » qui se déclenche sur de la
prose dit au prochain auteur exactement ce que #89 existe pour empêcher.

**La feuille :** l'écart entre le plafond d'alors et la borne physique était
de la pression disciplinaire, pas de la performance. La dérivation refaite
depuis IW10 ne retombe pas sur 14 336, et **ce n'est pas qu'un terme manquait
à celle de #89** : #89 partait déjà de 14 600 « less headers and TLS framing »
pour arriver à 14 336, et l'écrivait après la bascule vers `/assets`, donc en
sachant que la feuille est une réponse à elle seule. Ce qu'elle ne faisait
pas, c'est **chiffrer** ces deux termes ; ce que #72 change, c'est cette
allocation implicite, refaite en en-têtes de réponse mesurés plus cadrage TLS.
14 KiB ne tient plus ; **13 KiB est le plus grand palier de KiB qui tienne**.
Le relèvement **renforce** l'ordre des deux gardes au lieu de l'affaiblir — la
contrainte d'ordre est une borne *basse* sur ce plafond.

### Ce que coûte vraiment un paragraphe

Trois mesures antérieures de ce document étaient fausses : deux sur la
méthode, la troisième sur l'échantillon. La méthode est toute l'histoire.
**Appendre le *même* bloc en boucle** rend un premier coût puis presque rien
pour chaque répétition — mais c'est gzip qui retrouve un texte déjà vu, pas le
coût d'écrire quelque chose. C'est le piège que le briefing du projet signale
et que ce document dénonce déjà, plus bas, pour un chiffre antérieur :
*mesurer sur des données peu variées fausse le verdict*.

Le chiffre qui veut dire quelque chose se mesure **en supprimant de vrais
blocs de commentaire de cette feuille, un par un, et en pesant ce qui
revient**, pas en ajoutant du remplissage.

**Ce document ne recopie plus le résultat.** Il l'a fait, sous la forme d'une
plage lue sur un échantillon de dix blocs, et cette plage a été prise pour
celle de la feuille : l'étalement réel des blocs est assez large pour que la
borne haute d'un petit échantillon **sous-estime largement le pire cas** — ce
qui est exactement l'erreur que commet un lecteur budgétant « au pire tant
d'octets le paragraphe ». Un chiffre qu'on ne recopie pas ne peut pas
périmer (#95).

**Comment l'obtenir sur la feuille du jour.** Retirer un bloc de commentaire
de `apps/web/src/style.css` avec ses lignes entières, repeser, prendre la
différence, recommencer bloc par bloc. Repeser avec **l'encodeur du garde-fou
et lui seul** : flate2 niveau 6, `Compression::default()`, celui de `gzipped`
dans `apps/web/src/app.rs` — c'est lui qui décide si le test passe. Le zlib de
Node (`npm run measure`) répond quelques octets à côté sans que personne se
trompe ; c'est un autre encodeur, et **dire lequel on lit fait partie du
chiffre**. Combien de paragraphes il reste avant que `SHEET_CEILING` sonne se
lit dans la marge qu'imprime [la commande du budget](#où-lire-les-chiffres),
divisée par ce que la mesure ci-dessus vient de rendre.

**Et les déclarations ne plafonnent pas.** Une rédaction antérieure
l'affirmait, sur le même corpus dégénéré. Sur de la prose variée elles montent
lentement : les sauts de ligne et l'indentation que `css_without_comments`
conserve s'accumulent, il n'y a pas de palier, seulement une pente sans
commune mesure avec celle que la feuille prend sur le même bloc. La conclusion
pratique tient, mais elle tient **parce que le garde-fou de feuille sonne
d'abord**, pas parce que celui-ci serait immunisé. Ne pas écrire « jamais ».

*Ce qui suit vaut pour la borne d'un aller-retour ; depuis le 2026-10-20 la
borne est celle de deux, dérivée au journal et dans le doc-comment. Le
raisonnement est le même, une fenêtre plus loin.*

`SHEET_CEILING` n'est **pas la borne physique** : c'est le palier de KiB
immédiatement sous elle, et l'écart entre les deux n'est ni une marge calculée
ni une réserve dimensionnée — c'est le prix de l'arrondi. Le dire coûte moins
cher que de laisser un lecteur de #73/#74 se croire devant une issue de
découpage alors qu'il reste de la place sous la borne.

**Rester sous la borne ne rend pas l'écart libre-service.** Ce qui n'est pas
disponible, c'est tout ce qui passe **au-dessus de 14 254** ; en dessous, il
n'y a qu'un argument à faire sur les nombres ronds — mais *faire*
cet argument n'est pas une ligne qu'on modifie en passant. **Aucun relèvement
de `SHEET_CEILING` sans arbitrage** : les deux relèvements de #72 et celui
de #89 avant eux sont tous passés par un arbitrage de l'utilisateur avant que
la valeur bouge. La règle est celle qu'avait `DECLARATIONS_CEILING` — refaire
l'arithmétique contre la feuille du jour et le dire dans le corps de PR —
avec une marche de plus : demander d'abord.

Ce document a déjà écrit deux fois qu'un plafond de feuille ne se relevait pas,
et les deux ont été démenties : à 10 KiB (« on prend la porte de sortie » — #89
a pris la porte) puis à 11 KiB (« pas relevable ici » — relevé par #72, entrée
de journal du 2026-08-06). Une troisième ne vaudrait pas mieux. Ce qui tient
sans réserve, et c'est aussi tout ce qu'affirme `app.rs`, c'est le **remède** :
au-delà du plafond il n'y a plus d'échappatoire architecturale, il faut
découper la feuille, ce qui est une issue.

Aucun garde-fou n'est supprimé. Les deux tests de `apps/web/src/app.rs`
existent toujours, l'un renommé et redérivé, l'autre intact.

<details>
<summary>La dérivation d'origine des 10 KiB, gardée pour mémoire</summary>

La colonne « aujourd'hui » est **remesurée le 2026-08-03, après #71**, avec le
corpus reproductible de `npm run seed` (#85) et non le jeu de données ad hoc
de la campagne #83 — les deux ne sont pas comparables entre eux. Ce que #69
avait coûté, sur ce même corpus : la feuille de 7 192 à 8 633 o compressés,
les déclarations de 2 299 à 2 670 o, `/agenda` de 10 495 à 11 936 o.

Ce que **#70** coûte, mesuré des deux côtés sur ce corpus et sur la même base
semée : la feuille passe de 8 633 à **9 570 o** compressés, les déclarations
de 2 670 à **2 921 o**, et chaque route gagne **925 à 944 o** (`/agenda`, la
plus lourde des sept, de 11 932 à 12 876 o). La **moitié document ne bouge
pas** (±6 o sur les huit routes) : sortir la navigation du corps de chaque
page et la remettre dans `shell()` n'ajoute pas un octet au document, tout le
coût est la douzaine de règles de la coque responsive. Aucun des trois
plafonds n'est franchi ; `/messagerie` était au-dessus du premier avant #69 et
son dépassement passe de +2 411 à +3 338 o (c'est #72 qui tient cette page).

Ce que **#71** coûte, mesuré des deux côtés le 2026-08-03 sur ce même corpus
et sur la même base semée : la feuille passe de 9 570 à **9 983 o** compressés
et les déclarations de 2 921 à **2 995 o**, pour la table unique de l'agenda,
son plafond de trois lignes et la relecture en liste sous 861 px. Chaque route
gagne **409 à 421 o** — `/agenda`, la plus lourde des sept, de 12 871 à
**13 292 o**, soit 1 044 o encore libres sous le budget de réponse. Et **la
moitié document ne bouge pas d'un octet** (3 241 o avant comme après sur
`/agenda`, 10 555 o bruts de part et d'autre) : c'est la vérification de
l'arbitrage rendu au début du lot — un seul rendu relu par le CSS, plutôt
qu'une grille et une liste dont une moitié serait masquée. Le second aurait
mis son coût là, dans la part qui est payée à chaque page vue et qui grossit
avec les données du foyer. Aucun des trois plafonds n'est franchi et #71 n'en
relève aucun.

**Mais la marge d'inversion, elle, est épuisée.** Le plancher décrit plus bas
(le plafond de feuille sous lequel les deux garde-fous échangent leur ordre)
vaut `3 072 / (2 995 / 9 983)` = **10 239,66 o**, pour un plafond de feuille à
10 240 : le plafond des déclarations reste le premier à mordre, mais d'un
octet, contre 175 après #70. Écrit autrement : **la feuille ne peut plus
recevoir un seul octet de commentaire sans que la pression bascule sur la
prose**, et un octet de déclaration ne rachète que ~2,3 o de commentaire. #72,
#73 et #74 se partagent 77 o de déclarations et 257 o de feuille — mais toute
dépense de prose non compensée par des règles inverse le dispositif. C'est un
constat, pas une demande de relèvement : c'est l'utilisateur qui arbitre.

**14 KiB** est le seul chiffre qui ne soit pas de notre fait : c'est ce que la
fenêtre de congestion initiale (IW10 — dix segments d'un MSS de 1 460 octets,
soit ≈ 14 600 octets, moins les en-têtes de réponse et le cadrage TLS) fait
tenir dans le premier aller-retour.

**10 KiB** est la part de la feuille, et voici la dérivation en entier, y
compris ce qu'elle concède. Sur les sept routes où le budget est atteignable,
le document pèse au plus 2 754 o compressés (`/agenda`, données réelles) :
14 336 − 2 754 = 11 582 o disponibles pour la feuille. On arrondit **à la
baisse** à 10 240, ce qui laisse 1 342 o de marge réelle sur la route la plus
lourde des sept — et cette marge est là parce que la moitié document grossit
avec les données, ce que `/messagerie` démontre en passant de 3 666 à 8 416 o
entre une messagerie vide et une page de conversation ordinaire.

**La marge est donc de 1 342 octets, pas d'un facteur.** Une version
antérieure de ce document annonçait « trois fois et demie » : c'était mesuré
sur des pages vides, et c'était faux.

Remesurée le 2026-07-31 avec le corpus de `npm run seed`, la moitié document
d'`/agenda` sort à 3 248 o compressés au lieu des 2 754 ci-dessus : la
dérivation devient 14 336 − 3 248 = 11 088, et la marge réelle sous le
plafond de 10 240 tombe à **848 octets**. Le raisonnement ne bouge pas, le
chiffre si — et il dépend du jeu de données, ce qui est précisément pourquoi
ce seuil-là n'est tenu par aucun test.

Pourquoi ne pas resserrer davantage, puisque la moitié document s'est révélée
deux à trois fois plus lourde que prévu ? Parce que la structure à deux
plafonds impose un plancher : les déclarations font 30,0 % de la feuille
compressée (2 995 sur 9 983 après #71 ; c'était 2 921 sur 9 570 après #70),
donc le plafond des déclarations n'est atteint le premier que si celui de la
feuille reste **au-dessus de 10 240 o** — ~10 065 après #70, ~10 239,66
après #71, c'est-à-dire à un octet du plafond lui-même. Descendre sous ce
plancher inverserait l'ordre des deux garde-fous et ferait retomber la
pression sur les commentaires — exactement ce que le dispositif existe pour
empêcher. 10 KiB est la première valeur ronde au-dessus de ce plancher ; c'est
une contrainte, pas un confort.

**3 KiB** est la part du CSS seul, calibrée pour être atteinte *avant* les
10 KiB si la feuille continue de croître au rythme actuel de commentaires — de
sorte que la pression tombe toujours sur les règles avant de pouvoir tomber
sur la prose. C'est ce plafond-là qui porte le mordant du dispositif.

**Une seule formule pour toutes les marges de ce document :
`(plafond − actuel) / plafond`** — la place qui reste, en part du plafond.
Les deux chiffres comparés ici l'étaient auparavant avec deux formules
différentes (25 % rapporté au plafond contre 42 % rapporté à la valeur
courante), ce qui les rendait incomparables alors que la phrase les opposait ;
c'est le constat mineur laissé par #83, corrigé ici. Après #69 : 13 % de marge
sur les déclarations, 16 % sur la feuille. Après #70 : 4,9 % sur les
déclarations, 6,5 % sur la feuille — le plafond des déclarations restait le
plus mordant des deux, mais de 175 octets seulement. **Après #71 : 2,5 % sur
les déclarations, 2,5 % sur la feuille** — les deux marges se rejoignent,
et c'est exactement ce que dit le plancher passé de ~10 065 à ~10 239,66 o
pour un plafond de feuille à 10 240. Ce qu'il reste à se partager pour
#72–#74 est **77 octets de déclarations** et 257 de feuille, avec cette
contrainte de plus : une dépense de prose non compensée par des règles
inverse l'ordre des deux garde-fous. Ni #70 ni #71 n'a relevé de plafond ; le
lot qui en aura besoin doit le demander dans son corps de PR, pas l'écrire au
passage.

Le plafond des déclarations peut être relevé, avec un motif écrit dans la PR
— c'est la même convention que le plafond de styles inline. **Le plafond de la
feuille, lui, ne se relève pas :** le dépasser signifie que le pari est perdu,
et la réponse est la porte de sortie ci-dessous, pas un nombre plus grand.

</details>

Les deux derniers seuils sont tenus par des tests dans `apps/web/src/app.rs`
(`the_compressed_stylesheet_arrives_within_two_round_trips` et, depuis le
2026-10-20, les trois tests de redondance du tableau des seuils). Le
premier ne l'est pas, et ne peut pas l'être : il dépend du volume de données
d'un foyer. Il se vérifie en mesurant une stack qui tourne **avec des données
dedans** — une stack vide sous-estime le document d'un facteur deux à trois,
et c'est comme ça que `/messagerie` a failli n'être jamais mesurée.

### Compression

`infra/Caddyfile` fait `encode zstd gzip` sur le bloc `:80`, ce qui couvre le
HTML, le `text/css` de la feuille (vérifié après #89 : `Content-Encoding:
gzip`, et le `Cache-Control: immutable` passe intact) et le JSON de
`apps/api`. Sans compression, aucune des huit routes principales ne tenait
dans le premier aller-retour ; c'est `encode` qui rendait la prémisse de
l'inlining vraie, et c'est encore lui qui fait tenir la feuille brute dans un
peu plus du tiers de sa taille sur le fil. Son encodeur n'est pas celui du
garde-fou : Caddy gzippe au niveau 5, un cran sous le niveau 6 de
[la commande du budget](#où-lire-les-chiffres).

`apps/web` ne compresse **pas** de son côté. Caddy laisse intacte une réponse
qui porte déjà un `Content-Encoding` (vérifié), donc un `CompressionLayer`
dans `apps/web` remplacerait le choix de Caddy par le sien sur le chemin
déployé, pour le seul bénéfice des accès directs à `web:3000` (dev, tests e2e)
où personne ne compte les octets. Le budget est tenu par un test unitaire, pas
par le transport.

### Porte de sortie : servir la feuille depuis `/assets` (prise le 2026-08-03, #89)

Le déclencheur était le premier des deux ci-dessous : `/messagerie` à
18 093 o compressés contre un budget de 14 336. Voici ce que la bascule est,
en une page, pour qui la relit dans six mois.

- **`apps/web/src/assets.rs` porte la constante** `STYLESHEET =
  include_str!("style.css")`. C'est la seule copie de la feuille à
  l'exécution.
- **Le nom est son empreinte** : les 16 premiers caractères hexadécimaux de
  SHA-256 sur cette constante, calculés une fois au démarrage
  (`/assets/style-<empreinte>.css`). 64 bits suffisent — personne ne choisit
  les octets, ils sont compilés — et l'URL est écrite dans chaque page, donc
  chaque caractère de plus se paie.
- **La route sert la constante**, pas un fichier. Le `ServeDir` de #67 reste
  pour les polices ; la feuille passe devant lui sur ce seul chemin. Servir la
  feuille depuis `assets/` aurait rouvert la fenêtre qu'on ferme : l'image
  Docker copie ce répertoire à la construction, le binaire et le fichier
  peuvent diverger.
- **`shell()` émet un `<link rel="stylesheet">`** dont l'URL vient de la même
  fonction. Empreinte, URL, octets servis et `<link>` sortent donc tous de la
  même constante : ils ne peuvent pas se désaccorder.
- **`Cache-Control: public, max-age=31536000, immutable`**, réutilisé tel quel
  du `map_response` de #67 — qui ne le pose que sur ce qui a été servi, jamais
  sur un 404.
- **Aucune étape de build, aucun fichier généré, aucun manifeste** : la
  contrainte n°3 tient.

**Ce qu'elle fait perdre** est l'avantage n°1, chiffré plus haut ; ce qu'elle
préserve est l'avantage n°2, et c'est ce qui a dicté sa forme.

Les deux déclencheurs qui étaient écrits ici, pour mémoire — le premier a
suffi :

- dépassement d'un des deux plafonds compressés ci-dessus ;
- exposition publique de l'application — le commentaire en tête de
  `infra/Caddyfile` la repousse après la v1. Une feuille cachable a beaucoup
  plus de valeur dès que les visiteurs ne sont plus quelques personnes sur un
  LAN, et une CSP stricte devient à ce moment-là un sujet.

---

## Journal des décisions

**Convention d'écriture, posée par #72 parce qu'elle était suivie sans être
dite.** Une entrée **déjà atterrie sur `main`** n'est pas réécrite par un lot
ultérieur : ce qu'elle affirmait au jour où elle a été prise reste lisible tel
quel, et une décision qui la renverse s'ajoute à la fin. Ce qui *peut* lui être
ajouté est un **renvoi** vers l'entrée qui la corrige ou la complète — il ne
modifie aucune affirmation et évite au lecteur d'avoir à parcourir toute la
table pour savoir si ce qu'il lit tient encore. C'est la différence entre
l'entrée du 2026-07-30 sur `/messagerie` (fausse sur un point, laissée intacte,
corrigée par l'entrée du 2026-08-05) et celle du 2026-08-04 sur le plafond des
déclarations (exacte à sa date, augmentée d'un renvoi vers le relèvement de
#72).

**Tant qu'un lot n'a pas atterri, ses propres entrées sont du texte en cours de
rédaction : il les édite librement.** Ce dépôt fusionne en squash — après le
merge, les commits de la branche n'existent plus et le lot arrive sur `main`
d'un bloc. Éditer une entrée avant son atterrissage ne réécrit donc aucune
histoire, c'est rédiger ; la règle ci-dessus s'adresse au lot *suivant*, pas à
l'auteur de l'entrée. Ainsi bornée, la règle devient vérifiable par une
machine, là où elle ne pouvait pas l'être contre un historique de branche que
le squash fait disparaître.

**Et elle l'est** (#95). `apps/web/src/design_journal.rs` relit cette table,
empreinte chaque entrée et compare à `DESIGN.journal.lock`, un fichier
compagnon versionné qui enregistre l'état atterri. Toucher au texte d'une
entrée fait **échouer** la suite, pas seulement remarquer quelque chose.

**Ce fichier compagnon est une étape, et sa suite est déjà décidée** :
le point de comparaison doit devenir `main` lui-même
(`git show origin/main:DESIGN.md`), le seul montage qu'une PR ne puisse pas
éditer. Il ne l'est pas encore parce que ça touche la CI — qui fait un
checkout de profondeur 1, donc `main` n'y est même pas — et que ça doublait le
lot ; c'est une issue de suivi. Ce qui suit décrit donc un dispositif en
route, pas un choix arrêté sur un fichier.

Deux conséquences pour qui écrit ici :

- **Ajouter une entrée demande d'ajouter sa ligne au verrou.** La commande
  qui l'imprime est dans l'en-tête du fichier. Une ligne ajoutée à la fin est
  une entrée nouvelle ; une ligne modifiée au milieu est une entrée atterrie
  réécrite, et c'est visible dans le diff.
- **Un renvoi a une forme, et elle est stricte.** Le garde-fou le retire
  avant de comparer — c'est ce qui le laisse autorisé — et il ne reconnaît
  qu'un segment **entre parenthèses** qui fait les deux choses à la fois :
  se nommer (`Renvoi`, ou `voir l'entrée`) **et** désigner une autre entrée
  datée de ce journal (`l'entrée du AAAA-MM-JJ`). Les deux conditions
  comptent. Une parenthèse qui ne dit que le mot — `(le Renvoi de ce choix
  est resté sans suite)` — n'en est pas un et reste gelée avec le reste : à
  l'accepter, on ouvrirait au milieu d'une entrée figée une zone que plus
  rien ne tient, et dont le contenu se réécrirait ensuite librement.
  La date, elle, doit être une date que le calendrier a : `2026-13-45` en a
  la forme et n'en est pas une. **Et elle doit désigner une entrée qui
  existe** — vérifié à part, sur la table entière, et non par le retrait :
  faire dépendre le retrait des dates présentes ferait déplacer, en ajoutant
  une entrée, l'empreinte d'une entrée atterrie que personne n'a touchée.

Ce que le verrou ne fait pas, dit ici plutôt que découvert, **deux trous** :

1. Il n'empêche pas une réécriture **déclarée**, *tant que le point de
   comparaison est un fichier* — rien n'interdit d'éditer l'entrée et le
   verrou dans le même commit, et aucun contrôle fondé sur un fichier ne le
   peut, puisque la PR le transporte. C'est précisément le trou que le
   passage à `main` ferme, et la raison pour laquelle ce passage est décidé
   plutôt que laissé ouvert.
2. **Le corps d'un renvoi bien formé, lui, n'est pas gelé.** C'est le prix
   exact de le retirer avant de comparer, qui est ce qui rend son ajout
   possible. La forme stricte ci-dessus réduit beaucoup la surface, elle ne
   l'annule pas.

Ce qu'il supprime, c'est la réécriture *silencieuse* — celle qui a coûté
quatre tours de vérification à #72.

| Date | Décision | Motif |
|---|---|---|
| 2026-07-29 | Système de design initial | Créé par `/design-consultation` à partir de l'audit `docs/design-audit.md` |
| 2026-07-29 | Sidebar persistante desktop, onglets bas mobile | Le `max-width: 28rem` unique rendait l'agenda et les tables d'admin inutilisables sur PC |
| 2026-07-29 | Fraunces en titres (pari assumé) | Différencie d'une catégorie uniformément en sans arrondis ; coût : un second fichier de police |
| 2026-07-29 | Neutres chauds plutôt que blanc/gris-bleu | Écran consulté plusieurs fois par jour ; coût : les pièces jointes photo ressortent légèrement jaunies |
| 2026-07-29 | Couleurs membres dérivées du `user_id` | Évite une migration ; `GroupMember` reste inchangé |
| 2026-07-29 | Polices auto-hébergées, pas de CDN | Un CDN de polices exposerait l'IP des visiteurs à un tiers — traitement à déclarer au registre RGPD |
| 2026-07-29 | Replis `var(--x, #hex)` interdits | Ce motif a cassé le thème sombre de l'agenda sans que personne le voie |
| 2026-07-29 | Vue jour + bandeau de semaine sur téléphone, `view=day` | Une grille de 7 colonnes est illisible sous 861 px quelle que soit la mise en forme ; le bandeau garde l'orientation sans sacrifier la taille du texte |
| 2026-07-29 | Plancher typographique remonté sous 861 px | 13 px est trop petit sur un téléphone consulté à bout de bras |
| 2026-07-30 | Classes de soutien ajoutées au tableau des composants (#68) | Le tableau nommait les motifs, pas les primitives dont ils sont faits ; l'extraction des 181 styles inline en a réclamé neuf de plus, chacune remplaçant un motif recopié dans plusieurs routes |
| 2026-07-30 | `--accent-bg` et `--chip-bg` retirés (#68) | Le premier était l'aplat provisoire du jour courant, remplacé par `--accent-soft` comme #66 l'annonçait ; le second n'existait que pour la pastille du calendrier, qui prend `--hover`. Plus aucun jeton hors de ce document |
| 2026-07-30 | `.badge.warn` reste un `--error` plein (#68) | La paire `--warning` de ce document mesure 4,06:1 en clair, sous AA ; `--error` + `--accent-fg` tient 6,2:1 dans les deux thèmes. Le réglage des paires sémantiques appartient à #74 *(Renvoi : la paire `--warning` passe AA depuis #74 — voir l'entrée du 2026-10-01)* |
| 2026-07-30 | CSS inliné — décision datée, plus une propriété héritée (#83) | L'inlining n'avait jamais été argumenté : la contrainte n°2 décrivait ce que `shell()` fait. Il est conservé pour l'impossibilité structurelle du décalage CSS/markup (`include_str!`), pas pour la performance, et requalifié en arbitrage valable **sous condition de budget** |
| 2026-07-30 | Budget de livraison : 14 KiB compressés par réponse, 10 KiB pour la feuille, 3 KiB pour les déclarations (#83) | 14 KiB est la fenêtre de congestion initiale, seul chiffre non arbitraire ; les deux autres s'en déduisent. Deux plafonds plutôt qu'un parce que « taille de la feuille » a deux réponses et deux remèdes : le brut compressé se corrige en sortant de l'inlining, les déclarations en supprimant une règle. Le second est calibré pour être atteint le premier, donc la pression ne tombe jamais sur les commentaires |
| 2026-07-30 | `encode zstd gzip` dans `infra/Caddyfile` (#83) | Le seul écart réellement hors-norme n'était pas l'inlining mais l'absence totale de compression : 20 à 81 Ko de texte brut par navigation, aucune route ne tenant dans le premier aller-retour. Après, 7,9 à 10,1 Ko sur sept des huit routes de la nav, qui y tiennent |
| 2026-07-30 | `/messagerie` constatée hors du budget de 14 KiB (#83) | 15 739 o compressés avec 50 messages ordinaires, 11 188 o à vide : un `<script>` inline de 7 274 o émis inconditionnellement plus 50 messages rendus. Le déclencheur de la porte de sortie est donc déjà franchi sur cette route. Non corrigé par #83 (bascule hors périmètre, page tenue par #72) — constaté et daté. **« Inconditionnellement » est faux : voir l'entrée du 2026-08-05.** (Renvoi ajouté par #72 — c'est l'entrée fausse qui en a le plus besoin.) |
| 2026-07-30 | Pas de `CompressionLayer` dans `apps/web` (#83) | Caddy laisse intacte une réponse déjà encodée (mesuré) : compresser dans `apps/web` imposerait son gzip au chemin déployé à la place du choix de Caddy, au bénéfice des seuls accès directs à `web:3000` (dev, e2e) où aucun octet n'est compté — et ajouterait une dépendance à un graphe qui porte déjà deux tower-http |
| 2026-07-30 | BREACH : aucune route exclue de `encode` (#83) | Le seul secret rendu dans un corps compressible est le jeton de réinitialisation (`reset_password.rs:42`). L'attaque demande une seconde chaîne choisie par l'attaquant dans la même réponse ; cette page n'en a aucune (sa seule variable est le jeton, qui doit parser en UUID). Usage unique et péremption 24 h vérifiés dans `apps/api/src/auth/mod.rs` *(Renvoi : la péremption est de 1 h depuis #273, et le jeton est supprimé à l'usage — voir l'entrée du 2026-09-28. Depuis #335, le jeton est 32 octets aléatoires en base64url, 43 caractères, et c'est cette forme qu'il doit avoir.)* |
| 2026-07-31 | Jetons `--accent-hover` / `--error-hover` (#69) | Un aplat plein survolé ne peut pas se contenter d'une teinte : `--accent-fg` y passerait sous AA. La moitié creusée (clair) ou éclaircie (sombre) de chaque aplat tient 7,8:1 au pire dans les deux thèmes |
| 2026-07-31 | Le lien de nav courant se décide sur le premier segment de chemin (#69) | Un test par préfixe allume deux onglets à la fois : `/` préfixe toute l'application. Le segment garde aussi une section allumée sur ses sous-pages (`/agenda/new`) et le lien Admin — qui pointe vers l'un des deux écrans — allumé sur l'autre |
| 2026-07-31 | Les champs neutralisent l'anneau du navigateur avec `outline: 2px solid transparent`, jamais `none` (#69) | En mode contrastes forcés, `box-shadow` est ignoré et les contours sont repeints par le système : `outline: none` y laisserait un champ focalisé sans aucun indicateur |
| 2026-07-31 | `prefers-reduced-motion` neutralise en remettant `--dur` à 0s (#69) | Une déclaration au lieu d'un `* { transition: none !important }` : toutes les transitions étant minutées par le jeton, il n'y a aucune liste à tenir à jour et aucune règle à sur-spécifier |
| 2026-07-31 | Marges du budget : une seule formule, `(plafond − actuel) / plafond` (#69) | Deux marges étaient comparées dans la même phrase avec deux formules différentes (25 % rapporté au plafond contre 42 % rapporté à la valeur courante) — constat mineur laissé par #83, corrigé au passage |
| 2026-07-31 | `shell()` prend la largeur **et** la navigation (#70) | La sidebar est une colonne de grille : elle ne peut pas être le premier enfant du `<main>` qu'elle borde. Les 73 routes passaient `app_header` en tête de leur propre corps, ce qui plaçait aussi `<header>` dans `<main>`. La largeur est un paramètre plutôt qu'une table chemin → largeur : une route sait ce qu'elle rend, une table centrale serait une chose de plus à tenir en phase avec le routeur |
| 2026-07-31 | Un seul markup de navigation pour les deux dispositions (#70) | Rendre une sidebar *et* une barre d'onglets mettrait deux `aria-current="page"` sur la même page. Le CSS déplace les mêmes liens ; la barre basse est le cas de base, la sidebar l'override à partir de 861 px — une paire `min-width`/`max-width` laisserait un trou entre 860 et 861 px CSS |
| 2026-07-31 | Barre d'onglets à défilement latéral, sans icônes (#70) | Neuf onglets ne tiennent pas sur 390 px. L'icône que demandait l'issue n'est pas gratuite : dans le lien elle change le nom accessible et le `textContent` sur lesquels s'appuie `e2e/tests/interaction.spec.ts` (`toHaveText("Accueil")`, `getByRole("link", { name: "Admin" })`), y compris en `::before` CSS que Chromium intègre au nom accessible. Reporté plutôt que payé par un ajustement de la suite |
| 2026-07-31 | Plancher typographique écrit à l'envers (#70) | `:root` porte les valeurs *téléphone* de `--t-xs`/`--t-sm` et le `@media (min-width: 861px)` y rétablit celles de l'échelle. Mobile first, une media query de moins, et le trou entre 860 et 861 px disparaît |
| 2026-08-03 | **Fin de l'inlining : la feuille passe sur `/assets` (#89)** | Le déclencheur écrit par #83 était atteint — `/messagerie` à 18 093 o compressés contre 14 336. Mesuré avant/après sur la même base semée : les huit routes de la nav perdent 9 850 à 10 030 o gzip chacune, `/messagerie` rentre dans le budget (8 126 o, 6 210 de marge) sans qu'une ligne de cette page change |
| 2026-08-04 | Une page peut sortir sans style pendant un déploiement (#89) | Coût nommé plutôt que découvert : la fenêtre CSS/markup se ferme par un **404**, donc un HTML de l'ancien binaire encore en vol rend une page sans règles. Borné aux requêtes en vol — le HTML ne porte ni `Cache-Control`, ni `ETag`, ni `Last-Modified`, donc rien n'est rejoué depuis un cache — et l'échec est visible et corrigé par un rechargement, là où une feuille périmée sous nom stable serait invisible et durable |
| 2026-08-03 | L'URL de la feuille est l'empreinte SHA-256 de la constante du binaire (#89) | C'est ce qui préserve l'avantage n°2 de l'inlining, sa seule propriété de *correction* : empreinte, URL, octets servis et `<link>` sortent de la même constante `include_str!`, donc aucun déploiement ne peut servir du HTML neuf avec du CSS périmé. Servir un fichier de `assets/` via le `ServeDir` de #67 aurait rouvert cette fenêtre (l'image Docker copie le répertoire, le binaire et le fichier peuvent diverger). Calculée à l'exécution : pas d'étape de build, la contrainte n°3 tient |
| 2026-08-04 | Plafond de feuille : **10 KiB → 11 KiB** (11 264 o), dérivation refaite (#89) | La seule concession du lot, déclarée. Les 10 KiB étaient une soustraction (14 336 − le document le plus lourd) qui n'a plus d'objet quand la feuille ne voyage plus dans le document, et la consigne « ce plafond ne se relève pas, on prend la porte de sortie » est épuisée : la porte a été prise. Le plafond est **encadré par deux bornes** et non plus par une : un aller-retour au-dessus (IW10 = 14 336, borne conservatrice — la feuille pèse 10 131 o flate2 et ne reçoit même pas une IW10 fraîche, elle arrive un RTT après le document sur la même connexion), et le plancher d'inversion des deux garde-fous en dessous (`3 072 / (2 995 / 10 131)` = 10 391,5 o — c'est *lui* qui rend 10 240 intenable). 11 264 laisse 1 133 o de croissance et 872 o de marge d'inversion. Arbitrage utilisateur : 14 336 était défendable sur la seule borne haute mais c'est le nombre le plus permissif qui le soit, et un plafond qui ne sonne pas avant plusieurs lots n'est pas un garde-fou. Test renommé `the_compressed_stylesheet_still_arrives_in_one_round_trip` |
| 2026-08-04 | Plafond des déclarations : **inchangé à 3 KiB**, mais son motif rétrécit (#89) | Même valeur, même remède, même test. Ce que sa calibration protégeait — que la pression ne tombe jamais sur les commentaires — **n'existe plus** : la feuille étant cachée, un commentaire coûte un téléchargement par déploiement et non un par page vue. Ce qui reste à l'ordre des deux gardes est plus étroit et réel : il décide quelle question le premier test rouge pose (« une règle en répète-t-elle une autre ? », locale et corrigeable, plutôt que « la livraison tient-elle ? », qui est une issue). C'est cet ordre-là, et non l'ancien motif, qui justifie le relèvement du plafond de feuille. #89 n'ajoute aucune déclaration : les 77 octets restants pour #72–#74 sont intacts *(le plafond a été relevé depuis, par #72 — voir l'entrée du 2026-08-05)* |
| 2026-08-04 | Le « 0,34 octet » de marge d'inversion est une mesure, pas une propriété (#89) | Chiffre obtenu avec flate2 niveau 6, l'encodeur du garde-fou. Une relecture indépendante au zlib système mesure la même paire à 9 978 / 2 992, soit un plancher de 10 244,8 : **déjà inversée de ~4,8 o**. Le signe dépend de l'implémentation de gzip ; les deux lectures s'accordent sur le seul point qui compte, la marge tenait dans 5 octets |
| 2026-08-03 | Pas de `rel=preload` sur les polices (#89) | La chaîne passe bien de `document → police` à `document → feuille → police`, mais `font-display: swap` fait que la police ne bloque jamais le texte : l'aller-retour de plus rallonge un FOUT. Un preload se paierait sur **chaque** page vue (~2 × 95 o) pour raccourcir un FOUT qui n'arrive qu'une fois par visiteur et par an (polices `immutable` depuis #67) — exactement le troc que #89 défait. À rouvrir si l'application est exposée publiquement |
| 2026-08-03 | Seuil d'absurdité du mesureur : 2 048 → 1 024 o (#89) | Il ne mesurait plus rien : la feuille inlinée pesait à elle seule ~27 000 o, donc toute réponse passait. La réponse étant désormais le document, la plus légère des huit routes tombe à 1 430 o bruts et le seuil redevient ce qu'il prétend être — attraper une page d'erreur ou une coque vide |
| 2026-08-05 | `.list-row.mine` se décide sur l'écriture, jamais sur `can_modify` (#72) | Un owner peut modifier le message d'un autre membre : marquer cette ligne comme sienne serait un mensonge sur qui a parlé, sur la seule page où « qui a dit ça » est l'information principale. `message_row` prend donc `mine` **et** `can_edit`, deux booléens distincts, là où un seul aurait suffi à faire compiler |
| 2026-08-05 | Le message propre prend `--surface` + une barre `--accent`, pas `--accent-soft` (#72) | `--accent-soft` aurait crié plus fort, mais met `--muted` — la ligne d'identité de chaque message — à **4,382:1** en thème sombre, sous AA. `--muted` n'est garanti que sur `--bg` et `--surface` (voir [Couleur](#couleur)), et retoucher la paire appartient à #74. La barre de 4 px est celle que [Layout](#layout) décrit déjà pour identifier un membre sur une ligne ; elle porte ici `--accent` parce qu'elle dit *vous* et non *qui* — *qui* est l'initiale colorée à côté du nom (WCAG 1.4.1) *(Renvoi : `--accent-soft` sombre est assombri par #74, `--muted` y passe AA — voir l'entrée du 2026-10-01)* *(Renvoi : le message propre est une bulle `--accent` depuis #528 — voir l'entrée du 2026-10-29)* |
| 2026-08-05 | La zone de saisie ne colle qu'au-dessus de 861 px (#72) | Sous le point de bascule, la barre d'onglets fixe occupe déjà le bas du viewport : deux éléments collés l'un sur l'autre y mangeraient la moitié d'un écran de téléphone. Et le sélecteur est `.content > .composer`, descendant **direct** : la même classe habille le formulaire d'édition à l'intérieur d'une ligne de message, qui ne doit surtout pas se coller au viewport *(Renvoi : la zone colle aussi sous 861 px depuis #528 — voir l'entrée du 2026-10-29)* |
| 2026-08-05 | Plafond des déclarations : **3 072 → 3 136** (#72) | Premier relèvement, sur arbitrage utilisateur, et il corrige une pathologie et non une gêne. À 3 071 contre 3 072, appendre un bloc de commentaire ordinaire de trois lignes à `style.css` mesure **3 072** — pile le plafond — et le suivant casse le build : `css_without_comments` retire le texte entre `/*` et `*/` mais garde le saut de ligne et l'indentation. Un garde-fou dont le remède est « supprimer une règle redondante » qui se déclenche sur un paragraphe contredit frontalement le message du test, son propre doc-comment (« There is no per-page-view prose tax left to protect anyone from ») et l'en-tête de `style.css` depuis #89 (« Write the comment »). Valeur dérivée, pas choisie : la paire s'inverse à `SHEET_CEILING × déclarations / feuille` = 11 264 × 3 071 / 10 926 = **3 166,0**, et 3 136 est le palier de 64 o en dessous — les 30 o abandonnés paient la bande dont le ratio a besoin (l'écart entre flate2 et le zlib système, remesuré sur la feuille d'aujourd'hui et non repris de #89, vaut 35 o sur la feuille et 13 o sur les déclarations ; les 30 o couvrent les 13 observés, et la borne recalculée au zlib — 3 189,6 — reste au-dessus de 3 136). Reste **107 o** de marge d'inversion contre 334 : relever ce plafond dépense de la marge d'inversion, et c'est le troc déclaré. `SHEET_CEILING` n'était pas touché *à cette date* — il l'a été le lendemain, voir l'entrée du 2026-08-06, ce qui remonte la marge d'inversion à 2 154,7 o. **Deux chiffres de cette entrée ont été corrigés depuis** (entrée du 2026-08-06 sur le tarif de la prose) : un bloc de commentaire coûte 73 à 125 o et non « ~135 puis 5 à 20 », et les déclarations ne plafonnent pas — ce plafond-ci ne sonne pas sur un commentaire parce que celui de la feuille sonne d'abord, pas par immunité. *(Renvoi : « 73 à 125 » est la plage de l'échantillon de dix, pas celle de la feuille — voir l'entrée du 2026-08-29.)* |
| 2026-08-05 | Le `<script>` inline de la messagerie n'est **pas** émis inconditionnellement (#72) | Constat écrit par #83 dans **ce document** — `docs/design-audit.md` ne mentionne le `<script>` nulle part — et faux depuis l'origine : `page()` conditionne le script à `if live`, donc une fenêtre d'historique n'en reçoit aucun. Vérifié empiriquement. Corrigé ici plutôt que propagé une quatrième fois. Le script reste en place : `/messagerie` est à 8 204 o gzip contre 14 336 depuis #89, il n'est plus ce qui met la page dehors, et le sortir vers `/assets` sous son empreinte est la bascule de #89 rejouée sur un second actif — une issue, pas un passager d'une passe de design. |
| 2026-08-06 | Plafond de feuille : **11 KiB → 13 KiB** (13 312 o) (#72) | Arbitrage utilisateur, second relèvement du lot et sans rapport avec le premier. L'écart entre 11 264 et la borne physique était de la **pression disciplinaire, pas de la performance** — le doc-comment de #89 le concédait déjà sans en tirer la conséquence (« 14 336 would also have been defensible on the upper bound alone », et cette borne y est elle-même dite « conservative twice over »). La dérivation refaite depuis le côté physique **ne retombe pas sur 14 336**, et **pas parce qu'un terme manquait** à celle de #89 : #89 partait déjà de 14 600 o « less headers and TLS framing » pour arriver à 14 336, et l'écrivait après la bascule vers `/assets`, donc en sachant que la feuille était une réponse à elle seule. Ce qu'elle ne faisait pas, c'est chiffrer ces deux termes : 14 600 − 14 336 leur laissait **264 o** d'allocation implicite. La nouveauté de #72 est cette allocation portée de **264 à 346 o** — IW10 14 600 o − 280 o d'en-têtes (**170 mesurés** sur `apps/web`, plus `server`/`content-encoding`/`vary` à travers Caddy) − 66 o de cadrage TLS 1.3 = **14 254 o** de corps disponible — et les 82 o qui séparent 14 336 de 14 254 sont exactement ce dont elle a grossi. 14 KiB ne tient plus ; 13 KiB est le plus grand palier de KiB qui tienne, et arrondir à la baisse sur un palier de KiB est l'habitude de ce document — ce qui laisse **942 o** entre le plafond et la borne, prix de l'arrondi et non réserve dimensionnée : 13 312 est *sous* sa borne physique, il n'en est pas la valeur. **Ce que ça abandonne**, dit plutôt qu'escamoté : la « pression permanente vers la sobriété » que ce document crédite d'avoir fait advenir #66 et #68 — affirmation jamais confrontée à l'hypothèse concurrente, qu'un audit recensant 173 styles inline dupliqués aurait produit ces lots de toute façon. Ni rien, ni établi. Ce qui est certain, c'est qu'à l'arrivée de #72 cette pression se dépensait en paragraphes plutôt qu'en règles. **Ce que ça garde** : le garde-fou, son remède et son sens — la feuille reste bloquante au premier rendu et doit tenir dans un aller-retour. **Et ça renforce la paire** : la contrainte d'ordre est une borne *basse* sur ce plafond, donc le relever éloigne de l'inversion — marge 107 → **2 154,7 o**. `DECLARATIONS_CEILING` reste à 3 136. Reste 2 386 o de feuille pour #73–#74. *(Renvoi : l'allocation portée de 264 à 346 o est reprise par l'entrée du 2026-08-06 « #89 n'avait rien omis ».)* |
| 2026-08-06 | Le tarif d'un paragraphe se mesure en supprimant de vrais commentaires, pas en ajoutant du remplissage (#72) | Deux rédactions successives de ce document ont chiffré le coût d'un bloc de commentaire en **appendant le même bloc en boucle**, et ont lu ~135 o pour le premier puis 5 à 20 o par répétition. C'est gzip qui retrouve un texte déjà vu, pas le coût d'écrire. C'est exactement le piège que ce document dénonce déjà pour un chiffre antérieur — mesurer sur des données peu variées fausse le verdict — reproduit deux fois, dont une après avoir reçu la mesure correcte. La méthode qui vaut : **retirer un par un de vrais blocs de `style.css` et peser ce qui revient**, n = 10 → **73 à 125 o, moyenne 100,5**. Corollaire corrigé du même coup : les déclarations **ne plafonnent pas** (3 071 → 3 074 à 8 blocs → 3 075 à 50 sur de la prose variée) ; `DECLARATIONS_CEILING` ne sonne pas sur un commentaire parce que `SHEET_CEILING` sonne vers vingt paragraphes, pas parce qu'il serait immunisé. *(Renvoi : la plage « 73 à 125 » vaut pour l'échantillon de dix blocs que cette entrée relève, et pas pour les blocs de la feuille — voir l'entrée du 2026-08-29.)* |
| 2026-08-06 | #89 n'avait rien omis : ce que #72 relève, c'est une allocation (#72) | Correction du motif écrit à l'entrée du relèvement ci-dessus, qui attribuait à #89 une omission qui n'a pas eu lieu (« ce que l'ancienne soustraction n'avait jamais à compter »). Le texte de #89 — intact dans le même doc-comment de `SHEET_CEILING`, 36 lignes plus haut — part de 14 600 o « less headers and TLS framing » pour arriver à 14 336, et il a été écrit **après** la bascule vers `/assets` : il n'ignorait ni les en-têtes, ni le fait que la feuille soit une réponse à elle seule. Ce qu'il ne faisait pas, c'est chiffrer ces deux termes, à qui 14 600 − 14 336 laissait **264 o** d'allocation implicite. La nouveauté de #72 est cette allocation portée de **264 à 346 o** (280 + 66), soit les 82 o qui séparent 14 336 de 14 254. Le chiffre survivait, le récit non — et il se contredisait dans le même fichier. Aucune valeur ne change : 14 254, 13 312 et 3 136 sont ceux du relèvement *(Renvoi : le texte cité ici n'existe plus ailleurs dans le fichier ; il est restaté à l'entrée du 2026-08-30.)* |
| 2026-08-06 | 13 312 est un arrondi **sous** sa borne physique, pas cette borne (#72) | Ce document avait écrit « `SHEET_CEILING` n'est plus relevable : 13 312 est dérivé de sa borne physique ». La borne dérivée quarante lignes plus haut vaut **14 254 o** ; 13 312 est le palier de KiB en dessous, et les **942 o** d'écart n'étaient nommés nulle part — ni marge calculée, ni réserve dimensionnée, seulement le prix de l'arrondi. `apps/web/src/app.rs` n'affirmait, lui, que le remède : c'est la source de vérité qui sur-affirmait par rapport au code, au risque d'envoyer un lecteur de #73/#74 vers une issue de découpage alors qu'il reste de la place sous la borne. Troisième fois que ce document écrivait qu'un plafond de feuille ne se relève pas, après deux démentis (10 KiB par #89, 11 KiB par le commit suivant de cette PR même). Ce qui tient sans réserve est le **remède**, pas l'irrelevabilité *(Renvoi : le texte cité ici n'existe plus ailleurs dans le fichier, et « le commit suivant de cette PR même » est un pointeur que le squash efface ; les deux sont repris à l'entrée du 2026-08-30.)* |
| 2026-08-29 | Le tarif d'un paragraphe sort de la prose : « 73 à 125 o » était la plage d'un échantillon (#72) | Remesuré ici par la méthode que cette même entrée prescrit — retirer un vrai bloc de commentaire avec ses lignes entières, repeser — mais sur **les 44 blocs de 3 à 8 lignes que `style.css` contient réellement** et non sur dix : **68 à 238 o, moyenne 109,0**, flate2 niveau 6 (`Compression::default()`, l'encodeur de `gzipped`). **Huit blocs sur 44 dépassent 125 o** : 135, 143, 146, 151, 164, 203, 218 et 238. La moyenne annoncée restait plausible pour un échantillon de dix, la plage non — et elle se trompe dans le sens **optimiste** : un lecteur de #73/#74 qui budgète « au pire 125 o le paragraphe » sous-estime son pire cas d'un facteur 2. **La correction n'est pas une meilleure plage, c'est le retrait de la valeur** (arbitrage du 2026-08-28, #95) : la section budget dit maintenant la méthode et **l'encodeur**, pas le résultat. Aucune valeur du garde-fou ne bouge — `style.css` n'est pas touchée, la feuille pèse toujours 10 926 o et les déclarations 3 071 |
| 2026-08-29 | La convention de ce journal ne vaut que pour les entrées **atterries** (#72) | Arbitrage utilisateur. Écrite d'abord comme absolue — « une entrée datée n'est jamais réécrite » —, la règle était démentie par le lot qui la posait, et le constat est revenu à plusieurs reprises, toujours de la même façon : le commit qui écrit ou corrige la règle crée lui-même une entrée qui la viole. Ce n'était pas de l'indiscipline, c'était un périmètre trop large. **Ce dépôt fusionne en squash** : après le merge les commits de la branche n'existent plus, le lot atterrit sur `main` comme un texte unique, et une édition faite avant cet atterrissage ne réécrit aucune histoire — elle rédige. La règle est donc bornée aux entrées déjà atterries, et l'appareil qui n'avait de sens qu'à l'intérieur d'une branche part avec la borne : l'exception et ses conditions, l'obligation pour une entrée réécrite de porter la **marque** de sa réécriture, la clause qui exemptait la pose d'une marque, et tout décompte d'usages. Les marques déjà posées sont retirées — elles racontaient des éditions qu'aucun lecteur de `main` ne peut voir ni vérifier, et elles avaient déjà dû abandonner leurs shas, injoignables après le squash. Les **renvois** restent, et là où une marque portait un pointeur vers une autre entrée ce pointeur devient un renvoi : un renvoi désigne une autre entrée du même document, il reste vrai et vérifiable après le merge. Effet de bord : la règle devient mécanisable, un contrôle la comparant au journal de `main` et non à un historique de branche que le squash efface (#95) |
| 2026-08-29 | `SHEET_CEILING` ne se relève pas sans arbitrage, écrit là où il est dérivé (#72) | Le document et le doc-comment bornaient correctement la **valeur** — rien au-dessus de 14 254 — sans jamais restater la **procédure**. L'asymétrie était dans le fichier même : `DECLARATIONS_CEILING` ferme sur un garde-fou de process (refaire l'arithmétique contre la feuille du jour et le dire dans le corps de PR), quand `SHEET_CEILING` fermait sur « entre 13 312 et 14 254 il n'y a qu'un argument à faire sur les nombres ronds » — vrai, et lisible comme une invitation à le faire seul. Les deux relèvements qu'a connus ce plafond — 10 → 11 KiB par #89, 11 → 13 KiB par #72 — sont l'un et l'autre passés par un arbitrage de l'utilisateur avant que la valeur bouge, comme l'a fait le relèvement du plafond des déclarations dans ce même lot. La règle est maintenant à côté de la constante et dans la section budget, avec sa marche de plus : demander d'abord |
| 2026-08-30 | Les valeurs mesurées sortent de la prose de ce document (#95) | Arbitrage du 2026-08-28. `DESIGN.md` recopiait à la main le poids de la feuille et des déclarations, les deux plafonds, la marge d'inversion, le tarif d'un paragraphe, les ratios marginaux par lot et les poids par route ; chaque PR design devait les recalculer et les réécrire. La vérification de #72 a compté cinq tours, et à chaque tour le défaut était dans la prose chiffrée, **jamais dans le code** — `style.css` est resté byte-identique du premier au dernier commit. Les garde-fous d'`apps/web/src/app.rs` disposaient déjà de ces mesures : ils en deviennent la **seule source**, et `cargo test -p manage_our_home_web budget_report -- --nocapture` les imprime. **Un seul encodeur, nommé dans la sortie** — c'est ce qui ferme par construction l'ambiguïté qui a produit trois constats de vérification : flate2 niveau 6 (`Compression::default()`, l'encodeur de `gzipped`), le zlib système et celui de Node ne rendent pas le même nombre sur la même feuille. Un test plutôt qu'un `xtask` ou un second binaire, parce que le rapport doit être mesuré par *le même* encodeur que les garde-fous et non par un qui prétend l'être : `flate2` est délibérément une dev-dependency (rien de ce que le binaire livre ne compresse quoi que ce soit) et ce crate n'a pas de cible `lib`, donc toute autre forme redéclarerait l'encodeur et son niveau. Ce qui reste écrit dans la prose : les décisions, leurs motifs, les invariants, les contraintes de forme, et la fenêtre de congestion initiale — le seul chiffre qui ne soit pas de notre fait. Les entrées datées de ce journal et les campagnes datées de la section budget gardent les leurs : c'est un relevé historique, pas un état courant. Le critère retenu n'est pas « mesuré ou pas » mais **daté ou pas** — une campagne datée garde ses octets, une valeur attribuée à un lot sans date est retirée, une valeur au présent sans attribution l'est a fortiori. La vérification de ce lot a trouvé deux survivantes de la troisième espèce, retirées ici : « les commentaires sont 58 % de la feuille brute et 68 % de la compressée » (exact à `e5785ac`, faux aux six commits suivants ; la part est désormais imprimée par la commande) et « les 7 274 o de `<script>` inline y sont toujours » (recopie au présent, dans la campagne du 2026-08-03, d'un octet-comptage relevé par celle du 2026-07-30). **Ce second retrait demande de nommer le span des deux côtés**, faute de quoi on compare deux objets différents : la campagne du 2026-07-30 écrit « `thread.rs` **émet** un `<script>` inline de 7 274 octets », donc l'objet **émis**, quand une lecture pressée va mesurer le littéral de la source. Les deux spans, en octets UTF-8, mesurés sur cette branche. Le **littéral source** est celui du `format!` de `live_script` (`apps/web/src/routes/messagerie/thread.rs`), de `r#"<script>` à `</script>"#` — accolades encore doublées, `{ws_url_js}` non substitué : **7 341 o** pour 7 321 caractères, ses 13 caractères non-ASCII valant 20 octets de plus qu'ils ne comptent de caractères. C'est un span qui n'existe que dans la source et n'atteint aucun navigateur. Le **`<script>` émis** est ce que `live_script` renvoie, et il n'a pas de taille unique : elle dépend de l'URL qu'on lui passe. Sur la forme de production — base `/api` derrière Caddy, donc `/api/groups/<uuid>/messages/ws`, 60 caractères — il fait **7 298 o** ; sur l'URL courte des tests unitaires, 7 263 o. **Aucun écart n'est calculé ici contre « 7 274 »** : ce nombre n'a été reproduit sous aucune des conventions essayées, et le soustraire d'un terme qu'on ne sait pas refaire n'ajouterait au journal qu'un invérifiable de plus. Ce qui se prouve sans rien mesurer, et qui suffit : le littéral **n'a pas bougé d'un octet** depuis `e5785ac`, le commit que la campagne du 2026-07-30 nomme elle-même — empreinte identique à `9e7c734`, `9f08e97`, `643e6da` et sur cette branche, par `git show <rev>:apps/web/src/routes/messagerie/thread.rs`. Le retrait ne tient donc pas à une croissance du script, mais à la forme de la phrase : un nombre d'octets recopié au présent, sans dire de quel span, mesuré comment, ni comparable à quoi |
| 2026-08-30 | La convention de ce journal est tenue par un garde-fou, pas par la discipline (#95) | Arbitrages du 2026-08-29, les deux. La convention posée par #72 n'était relue par aucun test, et le lot qui l'a écrite l'a lui-même enfreinte : quatre réécritures en place par trois commits, trouvées au septième tour de vérification, à la main, par comparaison de révisions. `apps/web/src/design_journal.rs` relit cette table, empreinte chaque entrée et compare à `DESIGN.journal.lock` ; une entrée atterrie dont le texte change fait **échouer** la suite au lieu de signaler quelque chose. Le point de comparaison est, **pour l'instant**, un fichier compagnon versionné : un test unitaire n'a pas d'historique et la CI fait un checkout de profondeur 1, donc `main` n'y est même pas. **Arbitrage utilisateur rendu pendant ce lot : il doit devenir `main` lui-même** (`git show origin/main:DESIGN.md`), le seul montage qu'une PR ne puisse pas éditer — hors périmètre ici parce que ça touche la CI et double le lot, donc reporté à une issue de suivi. Le verrou compagnon est une étape vers ça, pas le dispositif arrêté. L'empreinte couvre la date, la décision et le motif **privé de ses renvois**, de sorte que la seule modification que la convention autorise est exactement la seule qui ne bouge pas la ligne. En contrepartie un renvoi prend une forme stricte, et les **deux** conditions comptent : entre parenthèses, il doit se nommer (`Renvoi`, ou `voir l'entrée`) **et** désigner une autre entrée datée (`l'entrée du AAAA-MM-JJ`). La première version ne demandait que le mot, quelque part dans la parenthèse ; la vérification a montré qu'une entrée atterrie recevant `(le Renvoi de ce choix est resté sans suite)` restait verte, et que le contenu de cette parenthèse se réécrivait ensuite librement — une zone franche au milieu d'une entrée figée. La deuxième version ne demandait de la date que la **forme** : `2026-13-45` la passait, et `2099-01-01`, dont ce journal n'a aucune entrée, aussi. Il faut désormais une date que le calendrier a, et qui désigne une entrée existante — cette seconde vérification se fait sur la table entière et **hors du retrait**, parce que la fonder sur les dates présentes ferait déplacer, au simple ajout d'une entrée, l'empreinte d'une entrée atterrie que personne n'a touchée. Effet de bord assumé du resserrement : `(Renvoi ajouté par #72 — …)`, posé sur l'entrée du 2026-07-30, ne porte pas de date et cesse d'être un renvoi ; il est donc gelé avec le reste de son entrée, ce qui est le bon sens de la règle. **Ce que ça ne fait pas**, dit plutôt que découvert, deux trous : empêcher une réécriture *déclarée* **tant que le point de comparaison est un fichier** — la PR transporte le verrou, donc peut l'éditer avec l'entrée ; c'est exactement le trou que le passage à `main` fermera — et geler le **corps** d'un renvoi bien formé, qui est le prix exact de le retirer avant de comparer et que ce passage-là ne fermera pas. Un plafond de longueur a été envisagé puis écarté : le nombre aurait été arbitraire et aurait acheté de la confiance sans fermer le trou. Fermé en revanche, plutôt que déclaré : une ligne de table qui ne rend pas trois cellules — une barre verticale échappée dans un motif — était **sautée en silence**, donc atterrissait hors du verrou à vie ; elle échoue maintenant bruyamment |
| 2026-08-30 | Le texte que citent deux entrées du 2026-08-06, restaté (#95) | Résidu constaté à la vérification de #92 et repris ici : ces entrées sont atterries, donc elles ne se corrigent plus, et le remède est une entrée nouvelle. Chacune cite une phrase que ce document a portée et que #72 a retirée en la corrigeant, si bien qu'un lecteur de `main` ne peut plus la localiser — `grep` n'en trouve qu'une occurrence, la citation elle-même. Les voici restatées, pour que la citation redevienne vérifiable : ce document a écrit que le relèvement de `SHEET_CEILING` comptait « ce que l'ancienne soustraction n'avait jamais à compter » (faux : #89 n'avait rien omis, elle n'avait pas chiffré), et il a écrit « `SHEET_CEILING` n'est plus relevable : 13 312 est dérivé de sa borne physique » (faux : 13 312 est le palier de KiB sous cette borne, pas la borne). Même famille, réglée au passage : la prose du corps renvoyait elle aussi à « le commit suivant de cette PR même », un pointeur que le squash efface ; elle renvoie désormais à l'entrée de journal du 2026-08-06 |
| 2026-09-03 | La couleur d'un événement à plusieurs assignés se mélange dans le navigateur, pas sur le serveur (#73) | L'agenda gagne l'assignation (`event_assignees`, un ou plusieurs membres par événement) et la couleur rendue d'un événement en découle : celle du membre assigné, ou une moyenne pour plusieurs. « Moyenne par canal RGB » demandait en apparence des nombres — moyenner des octets côté serveur et écrire `style="color:#hex"`. Rejeté : `member_colour` ne rend jamais un hex, seulement un jeton (`--m1`..`--m8`), précisément parce que la valeur derrière diffère entre les thèmes clair et sombre (`:root` / `@media (prefers-color-scheme: dark)`) — moyenner des octets aurait figé le résultat sur les octets d'**un** thème, celui actif au moment du calcul, reconstituant pour ce cas précis exactement la classe de bug que `.claude/CLAUDE.md` nomme (« c'est ce motif qui a cassé le thème sombre de l'agenda sans que personne le voie ») et que l'interdiction des replis `var(--x, #hex)` existe pour fermer. `combined_member_colour` (`apps/web/src/app.rs`) mélange donc les **jetons**, pas leurs octets : un seul assigné rend `var(--mN)`, plusieurs chaînent `color-mix(in srgb, …)` un à un, chaque nouvelle couleur pesant `1/(k+1)` où `k+1` est le compte mélangé jusque-là — l'identité d'une moyenne glissante exprimée en mélanges deux-à-deux. `color-mix(in srgb, …)` mélange chaque canal linéairement : c'est l'arithmétique que « moyenne par canal RGB » demandait, exécutée par le navigateur sur des valeurs que cette fonction ne connaît jamais en nombres, et le résultat continue de suivre la déclaration claire/sombre de chaque jeton d'origine au lieu de la geler. Le résultat n'est délibérément **pas** l'un des huit jetons de la rampe pour plus d'un assigné — exception étroite au système de jetons, actée pour ce cas précis, pas un précédent pour des couleurs calculées ailleurs. Câblé sur `agenda_row` (`apps/web/src/routes/home.rs`), où l'attribut `style="color:…"` existait déjà (#68) : seul le contenu change, aucun site `style=` de plus, donc `INLINE_STYLE_CEILING` (6, sans marge depuis #72) ne bouge pas. `/agenda` (la grille mensuelle/hebdomadaire, `apps/web/src/routes/agenda/calendar.rs`) reste sans couleur par assigné dans ce lot : son propre commentaire de module documente déjà le coût que cela ajouterait (une requête membres de plus, et WCAG 1.4.1 exige le nom à côté de la teinte sur chaque puce, pas seulement dans le tableau de bord) — décision antérieure à #73, non rouverte ici faute de temps pour la traiter avec le même soin, signalée dans le corps de la PR plutôt que forcée |
| 2026-09-28 | Le jeton de réinitialisation expire en 1 h et disparaît à l'usage (#279) | Correction de l'entrée du 2026-07-30 sur BREACH, atterrie donc gelée : elle dit la péremption vérifiée à 24 h, ce qui était exact à sa date. L'arbitrage du 2026-09-19 l'a ramenée à 1 h (`PASSWORD_RESET_TTL_HOURS`, `apps/api/src/auth/mod.rs`), appliquée par #273, qui supprime aussi le jeton à l'usage au lieu de le marquer consommé : l'usage unique tient à la suppression de la ligne, et un second usage répond 404. Le raisonnement BREACH de l'entrée corrigée n'en dépend pas — la page n'a toujours qu'une variable, le jeton |
| 2026-10-01 | Cinq jetons changent de valeur pour tenir AA, et le contraste devient un test (#74) | Arbitrage utilisateur du 2026-10-01, qui approuve explicitement les cinq valeurs ci-dessous. Deux paires avaient été laissées à #74 par l'entrée du 2026-07-30 (`--success`, `--warning`), une par celle du 2026-08-05 (`--muted` sur `--accent-soft` en sombre) ; les teintes `--m3` et `--m4` l'étaient par le commentaire de `.avatar` dans la feuille. Mesuré ici en WCAG 2.x sur les valeurs de la feuille : en clair, `--success` sur `--success-soft` 4,43:1, `--warning` sur `--warning-soft` 4,06:1, `--m3` et `--m4` sur `--bg` 3,95:1 et 3,55:1 ; en sombre, `--muted` sur `--accent-soft` 4,38:1, paire réelle — la case du jour quand il tombe hors du mois affiché, `.cal-day.outside` dans `.current`. Le remède assombrit **la moitié texte** de chaque paire, à teinte et saturation constantes, juste au-delà de 4,5:1, sans toucher aux fonds : `--success` `#3F7A34` → `#3E7733` (4,61:1), `--warning` `#9A6B10` → `#8E630F` (4,62:1), `--m3` `#4B8B4A` → `#457F44` (4,60:1 sur `--bg`), `--m4` `#B07A2E` → `#976928` (4,61:1) ; seule exception, `--accent-soft` sombre `#1E3A39` → `#1C3635`, puisque c'est le fond qu'on ne peut pas éclaircir sous le texte (4,63:1). Deux paires de survol, trouvées à la vérification, se règlent par une déclaration et non par un jeton : l'avatar peint son propre fond `--surface` (sur une ligne survolée, `--hover`, six teintes sur huit tombaient à 4,16–4,44:1 en clair), et `.chip:hover` repasse le texte en `--fg` (une pastille faite, `--muted` sur `--border`, mesurait 4,34:1 en clair et 4,38:1 en sombre). La couleur d'un membre reste accompagnée de son nom (WCAG 1.4.1). **Le contraste est désormais un test** (`every_text_colour_the_sheet_paints_meets_aa_in_both_themes`), qui calcule ces rapports depuis la feuille pour les paires qu'il liste : les ratios écrits au présent sous [Couleur](#couleur) et [Interaction et motion](#interaction-et-motion) en sortent. `.badge.warn` garde son `--error` plein |
| 2026-10-10 | Les documents légaux passent dans un pied de page commun, et la connexion est recadrée (#419) | Demande du 2026-10-09. Les trois liens légaux étaient des lignes de la colonne `.links` des formulaires de connexion et d'inscription ; aucune page n'avait de `<footer>`, et une page connectée ne les montrait que dans « Mon compte ». `shell()` et `shell_with_header()` rendent désormais le même `<footer>` après `<main>` (repère `contentinfo`), avec session ou sans. Il n'est pas une navigation : la règle « une page sans session ne rend aucune navigation » de [Layout](#layout) tient. Il ne coûte aucune règle propre : c'est `.links.centered`, la ligne centrée que prennent aussi « Créer un compte » et « Mot de passe oublié ? » sous le formulaire de connexion. Sur une page connectée il suit la grille au lieu d'y entrer : dedans, au-dessus de 861 px, il tombait dans la colonne latérale, et le placer sous le contenu demandait deux déclarations de plus (`grid-column` pour lui, `grid-row` pour la colonne latérale) que le budget des déclarations n'avait plus. Il s'étend donc sous les deux colonnes, centré sur la page et non sur le contenu. « Continuer avec Google » prend la largeur du bouton du formulaire par `.actions.stacked`, ajouté au sélecteur de `.list-row.stacked`, et reste en variante `secondary`. Les liens de compte de l'inscription et des autres formulaires restent alignés à gauche : la demande ne visait que la connexion |
| 2026-10-20 | Plafond de feuille : **13 KiB → 42 KiB** (43 008 o), la borne passe d'un aller-retour à deux | Arbitrage utilisateur du 2026-10-20. La question change, pas la méthode. Manquer l'aller-retour unique coûte **un RTT, à cache froid seulement** — une fois par visiteur et par déploiement, la feuille étant `immutable` sous une URL à empreinte. Les utilisateurs sont un foyer qui revient chaque jour, sur des téléphones de dix ans au plus, pour qui analyser 40 Kio de CSS coûte quelques millisecondes : le budget achetait un RTT au premier affichage après déploiement, au prix d'un plafond qui ne laissait que 1 349 o (flate2 niveau 6). Dérivation, celle de #72 prolongée d'une fenêtre : le slow start double la `cwnd` après le premier vol — 14 254 o au premier vol (IW10 moins 280 o d'en-têtes et 66 o de cadrage TLS), 20 × 1 460 = 29 200 o au second moins 44 o de cadrage pour ses deux enregistrements TLS, soit **43 410 o** en deux allers-retours. 42 KiB est le plus grand palier de KiB qui tienne, 402 o dessous — prix de l'arrondi, pas réserve. La borne reste conservatrice : la feuille part sur la connexion qui vient de porter le document, `cwnd` déjà crue. **Ce que ça abandonne** : le garde-fou de feuille ne sonne plus au fil du travail ordinaire ; il devient une alarme contre les accidents (framework recopié, police en base64), et la pression vers la sobriété passe aux tests de redondance de l'entrée suivante. **Ce que ça garde** : le remède au-delà (découper la feuille) et la règle de demander avant de bouger la valeur. Test renommé `the_compressed_stylesheet_arrives_within_two_round_trips` |
| 2026-10-20 | `DECLARATIONS_CEILING` supprimé, la redondance est tenue par trois tests | Arbitrage utilisateur du 2026-10-20, après le relèvement de `SHEET_CEILING` le même jour. Le plafond ne laissait plus que 2 o (3 134 sur 3 136, flate2 niveau 6), et une passe de chasse aux doublons faite à la main n'a rendu que 7 o — un `font-weight: 400` resté de l'extraction des styles inline (#68), retiré. La feuille était propre et le garde-fou bloquait quand même : il comptait des **octets**, pas des **répétitions**, et ne parlait qu'une fois le total débordé. Remplacé par ce qu'il prétendait tenir, chaque test nommant la ligne fautive : un même sélecteur ouvert deux fois dans le même contexte (`@media` compris), une même propriété posée deux fois dans un bloc, une classe stylée que plus aucune source n'émet — le sens inverse de `every_class_a_source_references_exists_in_the_stylesheet`, qui manquait. Les trois ont été vérifiés rouges sur une classe morte et deux doublons injectés. **Ce que ça abandonne** : toute borne sur le volume des déclarations, et la contrainte d'ordre des deux garde-fous, qui était la borne basse de `SHEET_CEILING`. **Pas couvert, dit plutôt que laissé à trouver** : une valeur en dur là où un token existe (les `rem` de `.prose`) — c'est une décision de design, pas un doublon, à traiter à part. Rapport `budget_report` allégé de la section d'ordre |
| 2026-10-28 | Direction « chaleureux, aéré, tactile », et l'application s'appelle MHome (#521) | Demande du 2026-10-21, « rendre l'application plus esthétique, agréable à utiliser, interactive et moderne », avec ses maquettes ; rangée sombre ajoutée le 2026-10-22. Elle renverse un point de la direction « utilitaire chaleureux » posée avec le système initial : les ombres portées et les cartes flottantes, que la section Direction esthétique refusait, deviennent l'unique élévation. Une seule ombre, celle de `.card`, portée par un jeton à deux valeurs, `--shadow` — deux couches douces en clair, un liseré `--hover` plus une ombre portée en sombre, où une ombre seule ne se voit pas. Le garde-fou de redéclaration sombre ne lisait une couleur qu'en tête de valeur et aurait laissé passer une ombre déclarée en clair seulement : il la lit désormais n'importe où dans la valeur. Rayons 12 / 16 / 20 px au lieu de 4 / 8 / 12, mêmes trois jetons ; boutons et champs passent sur `--r-sm`, comme dans les maquettes. Nouveau jeton `--line` pour les lignes fines (séparateurs de liste, piste de la jauge de mot de passe), `--border` restant le bord d'un contrôle. Titres en Fraunces 600, champs et bouton secondaire sur `--surface`. Les neutres de la demande (`#FBFAF7`, `#1C1A17`, `#6B655C`, `#E3DFD7`) étaient déjà ceux de la feuille et ne bougent pas, ni aucun jeton sombre existant. Le markup des routes ne change pas : les écrans sont repris un par un ensuite. Le nom **MHome** entre dans le titre de chaque page ; les courriels, les documents légaux et le README gardent « Manage Our Home » dans ce lot |
| 2026-10-28 | Un jeu d'icônes en SVG inline, tracés Lucide, trait porté par la feuille (#522) | Demande du 2026-10-21 (maquettes). Inline plutôt qu'un sprite ou une `<img>` : rien de plus à charger, rien qui sorte du site, et le trait suit `currentColor`, donc le thème et les contrastes forcés. Le trait (`currentColor`, épaisseur 2, extrémités et jointures arrondies) et l'absence de remplissage sont une règle `.icon` de la feuille plutôt que des attributs de chaque `<svg>` : ces attributs pèseraient 98 o bruts par icône dans le document, à chaque page vue, quand la règle se paie une fois par déploiement. Taille `1.25em`, que tient la ligne de Source Sans 3 : une flèche de l'agenda et le bouton « Aujourd'hui » mesurent 48 px de haut l'un et l'autre dans Chromium. L'icône est toujours `aria-hidden` ; seule dans un lien, elle passe par `icon_link`, dont le libellé est un paramètre. Les premières posées sont les flèches de l'agenda, à la place de ◀ et ▶ : 171 o bruts de plus par page de l'agenda, deux `<svg>` de 89 et 88 o à la place de deux glyphes de 3 o. Les onglets restent sans icône (entrée du 2026-07-31) |
| 2026-10-28 | Six onglets sur téléphone, une colonne latérale avec la marque et le profil sur PC, transition de page sans JavaScript (#523) | Demande du 2026-10-21 (maquettes « Mobile — Accueil », « PC — Accueil »). Elle renverse deux points posés plus haut. Les onglets portent une icône (entrée du 2026-07-31) : devant le libellé, `aria-hidden`, donc sans toucher au nom du lien, qui était l'objection. Et une transition accompagne le changement de page, là où Interaction et motion n'en voulait aucune : c'est le fondu que le navigateur fait d'un document au suivant, `@view-transition`, pas une animation rejouée au chargement, et elle n'est demandée que sous `prefers-reduced-motion: no-preference`. Un seul markup reste la règle : ce qu'une disposition ne dessine pas est `display: none` (`.pc`, `.phone`), donc absent de l'arbre d'accessibilité, et `aria-current` reste sur un seul lien dessiné de l'en-tête — l'onglet Cuisine du téléphone sur les stocks et les recettes, Stocks ou Recettes sur PC. Le sélecteur de famille et la déconnexion quittent l'en-tête pour le profil de #529, qui poste au même `POST /groups/switch`. Budget est montré à tout membre sur PC jusqu'à #531 (arbitrage utilisateur du 2026-10-28), Notifications attend #535 |
| 2026-10-29 | La messagerie en conversation : des bulles, et la zone de saisie qui colle aussi sur téléphone (#528) | Demande du 2026-10-21 (maquettes « Mobile — Messages », « PC — Messagerie »). Le message propre n'est plus une ligne `--surface` à barre `--accent` (entrée du 2026-08-05) mais une bulle `--accent-fg` sur `--accent`, à droite ; l'objection de l'époque à `--accent-soft` — `--muted` sous AA dessus — ne se pose plus, la bulle ne portant que le contenu, en `--accent-fg`, paire déjà mesurée par `TEXT_PAIRS` (celle du bouton primaire). L'auteur, l'heure, la citation et les actions restent hors de la bulle, sur `--bg`. Elle renverse aussi l'entrée du 2026-08-05 sur la zone de saisie, qui ne collait qu'au-dessus de 861 px parce que deux éléments collés « mangeraient la moitié d'un écran de téléphone » : la zone faisait alors trois lignes ; elle en fait une, qui grandit avec le texte, et la maquette la dessine fixe au-dessus de la barre d'onglets. Son pied y vaut `--s16`, la hauteur que `body` réserve déjà à la barre. Ce que les maquettes dessinent et que le fil ne porte pas, faute de données : plusieurs fils par famille (puces sur téléphone, liste sur PC — un seul fil par famille dans le modèle), la pièce jointe (un message n'en a pas), « Chloé écrit… » et « lu » |
| 2026-10-30 | Le budget d'un mois, la saisie d'une dépense et ses réglages (#533) | Demande du 2026-10-21 (maquettes « Budget », « Nouvelle dépense », « Réglages du budget »), sur l'API de #532, #536 et #633. `/budget` montre un mois (`?month=AAAA-MM`, ‹ › autour de son nom) : ce qu'il a dépensé, le plafond de la famille et ce qu'il en reste, sa barre, puis une barre par catégorie dans sa couleur avec « n % de [plafond] » et « Dépassé », enfin les dépenses du mois. Les barres sont des `<progress>` `aria-hidden` — la forme de la jauge de l'accueil, sans `style=` — et leur légende les dit en mots. Les couleurs de catégorie sont des clés posées sur des jetons ; quatre existaient, l'orange de « Maison » devient `--orange` ([Couleurs des catégories du budget](#couleurs-des-catégories-du-budget)). La dépense prend sa catégorie en pastilles (`.picks`, comme « Assigné à ») et les articles de courses cochés qu'elle a payés ; les réglages tiennent le plafond, les catégories (une disclosure chacune, nom, couleur en liste déroulante, plafond facultatif, suppression), les deux interrupteurs d'alerte et qui voit le budget. Tout est formulaire sans JavaScript. **Pas de « payé par »** : l'issue le demande, l'API n'a pas ce champ |
| 2026-10-30 | Le thème se choisit : Automatique, Clair ou Sombre, et les valeurs sombres restent écrites une seule fois (#585) | Demande du 2026-10-22 (maquette « Mobile — Apparence »). Le thème sombre ne suivait que l'appareil. Une page « Apparence » du compte pose un cookie `__Host-theme` (un an, préférence d'interface exemptée de consentement), que chaque page traduit en `data-theme` sur `<html>` ; Automatique est l'absence du cookie. La feuille applique les jetons sombres sous `[data-theme="dark"]` et sous `prefers-color-scheme: dark` hors `[data-theme="light"]` ; le second bloc est dérivé du premier au démarrage plutôt que recopié à la main, parce qu'une copie tenue à la main est exactement ce qui a laissé passer #65 et #74. `light-dark()` écarté : `--shadow` change de forme d'un thème à l'autre, pas seulement de couleur. Détail sous Couleur → Thème choisi |
| 2026-10-30 | La couleur de la famille : huit teintes, que `<html data-accent>` applique à chaque page de la famille active (#538) | Demande du 2026-10-21 (maquettes « Mobile — Famille et couleur », clair et sombre), sur l'API de #537. Une famille n'avait que l'accent du thème. La feuille déclare trois jetons par teinte et par thème, et une règle par teinte repointe `--accent`, `--accent-soft` et `--accent-hover`. Les valeurs sombres restent écrites une seule fois, sous `[data-theme="dark"]` (entrée de #585). Le CSS n'est pas généré par requête, il n'y a pas de `<style>` dynamique (CSP `style-src 'self'`) et `style=` n'est pas utilisé. La teinte est posée par l'en-tête commun, qui connaît déjà la famille active, plutôt que passée par chacune des routes. Détail sous Couleur → Couleur de la famille |
| 2026-10-30 | Le formulaire de recette en lignes et en étapes, sans JavaScript (#539) | Demande du 2026-10-21 (maquette « Nouvelle recette », illisible pour ce lot : le formulaire suit les composants existants). Le champ texte « Ingrédients » à barres verticales devient une ligne par ingrédient — quantité, unité, ingrédient, saison, « Facultatif », « Retirer » — et les instructions, des étapes numérotées. Sans JavaScript, le formulaire est dessiné avec des lignes vides (cinq lignes et trois étapes pour une recette neuve, trois lignes et deux étapes de plus sous celles d'une recette existante) ; une ligne vide est ignorée, une ligne cochée « Retirer » est écartée à la lecture, et « Ajouter des lignes », second bouton du formulaire, le renvoie avec des lignes de plus sans rien enregistrer. Il vient **après** « Créer la recette » : la touche Entrée presse le premier bouton d'envoi d'un formulaire. Les mois de saison, que la liste de l'issue ne nommait pas, gardent leur champ : arbitrage du 2026-10-30, ils ne doivent pas être perdus. L'import par lien passe en tête de la page, un formulaire à part en `.card.inline`. Les étapes sont rangées une par ligne dans `instructions` ; le détail les montre en `<ol>`. Coût : deux classes, `.lines` et `.line`, six règles ; la feuille passe de 63 930 à 64 635 o bruts et de 20 775 à 20 988 o compressés (flate2 niveau 6, `budget_report`, mesuré sur `origin/main` 162a89e et sur cette branche) |
| 2026-10-31 | Le logo MHome : favicon, icônes d'écran d'accueil, manifeste, et le symbole en tête de la colonne latérale (#542) | Demande du 2026-10-21. Trois pistes, puis leurs variantes, proposées en commentaire de l'issue ; retenue le 2026-10-26 : **A5**, le double pignon en M, fenêtre à gauche, porte à droite. Il n'y avait ni favicon, ni icône d'écran d'accueil, ni manifeste. Les fichiers sont servis depuis le binaire sous une empreinte, comme la feuille ; le manifeste et `/favicon.ico`, qui n'en portent pas, en `no-cache`. La tête de la colonne latérale perd l'icône de l'accueil, qui doublait le premier lien juste en dessous, pour le symbole, dont la feuille donne les couleurs. Le logotype vectorisé reste hors des pages (5,6 ko chacune) : le mot y reste du texte dans la même police. Usage, zone de protection et tailles minimales : [Logo](#logo) |
| 2026-11-02 | Une mini-grille de la période au-dessus de la liste des jours, sur téléphone (#675) | Demande du 2026-11-02 : sous 861 px, `/agenda` n'affichait aucune case de jour — la liste de #71 ne garde que les jours qui portent quelque chose, et un mois vide n'avait plus que son en-tête. Arbitrage utilisateur du même jour : mini-grille + liste. Sept colonnes de la période (mois ou semaine), les initiales des jours, les numéros, ceux d'un autre mois en `--muted`, aujourd'hui en aplat `--accent` et `aria-current="date"` ; un jour qui porte quelque chose est une ancre vers son entrée dans la liste (`#jAAAA-MM-JJ`, posé sur la seule cellule qui la porte), marqué d'un point et nommé « 15 juillet, 2 événements ». Sous la grille, la liste inchangée, ou « Rien de prévu ce mois-ci » / « cette semaine » quand elle est vide — pas quand les événements n'ont pas pu être lus, l'erreur de #455 étant alors la vérité. Le tout `.phone`. C'est un second rendu, ce que #71 écartait ; il ne renverse pas son motif, une liste qui grandit avec les données : la mini-grille tient 42 jours au plus et compte sans lister. **Coût mesuré** (`npm run seed` puis `npm run measure`, même base semée, binaire web de `main` f64cf40 puis de cette branche, la feuille hors document) : `/agenda` passe de 17 958 à 21 822 o bruts, de 4 608 à 5 101 o gzip (+493, `node:zlib` niveau par défaut, l'encodeur du script) et de 4 737 à 5 174 o zstd, sous le budget de réponse de 14 336 o ; les autres routes ne bougent pas. Feuille : sept règles `.mini`, de 66 703 à 67 758 o bruts et de 21 682 à 21 926 o gzip (`node:zlib`), sous `SHEET_CEILING`. Détail : [La mini-grille au-dessus de la liste](#la-mini-grille-au-dessus-de-la-liste-675) |
| 2026-11-07 | `[hidden] { display: none !important }` en tête de feuille (#670) | L'attribut `hidden` du navigateur perd contre toute règle d'auteur qui pose un `display` : `button, .btn` affichait le bouton Google natif de l'app avant que son script ait trouvé le plugin. Le seul `!important` de la feuille : un élément `hidden` doit rester caché quelle que soit sa classe, et aucune règle ne doit le défaire |
| 2026-11-10 | Un lien de texte en gras plutôt que souligné (#752) | Demande du 2026-11-08 : « mettre les textes cliquables en gras plutôt que de les souligner, meilleure lecture ». La feuille n'avait aucune règle `a { … }` : un lien sans classe gardait le bleu et le soulignement du navigateur, `#0000EE` sur le fond sombre. Un lien sans classe, `.more` et `.replies` passent en `--accent`, 600, sans soulignement ; le soulignement revient au survol et au focus clavier, second indice après la graisse (WCAG 1.4.1). La règle est dans `:where()`, de spécificité nulle, pour qu'aucun lien à boîte ne change ; les moitiés du `.segment` en sont exclues, la non-courante y serait passée en 600. Le titre d'une carte de l'accueil reste souligné dans la couleur du titre, et sa règle se restreint à `.dash h2 > a`. `--accent` est désormais mesuré aussi sur `--hover`, `--warning-soft` et `--success-soft` (`TEXT_PAIRS`), pour les huit couleurs de famille et les deux thèmes. Feuille : de 22 551 à 22 814 o compressés (flate2 niveau 6), sous `SHEET_CEILING`. Détail : [Composants](#composants), ligne « lien de texte » |
| 2026-11-12 | Une galerie et une visionneuse pour les pièces jointes d'un événement (#776) | Demande du 2026-11-10, maquette A1–A3 : la fiche d'un événement listait le nom, la taille et un lien de téléchargement, et n'affichait jamais une image. Une grille de tuiles (miniature d'une image, icône d'une vidéo, d'un PDF) dont chacune mène au fichier sans JavaScript et ouvre avec lui une visionneuse modale : le fichier entier, « n sur N », précédente et suivante, Télécharger, Ouvrir dans un onglet, Supprimer. **Écart avec la maquette, arbitré le 2026-11-12** : A1–A3 dessinent la visionneuse sur un fond quasi noir ; elle est ici la `.card` des fenêtres (`dialog`), sur les jetons existants, sans aucune couleur nouvelle — un fond sombre fixe aurait été une couleur hors des deux thèmes, à redéclarer et à mesurer à part. Aucune paire de contraste nouvelle : l'icône, le genre et le nom d'une tuile posent `--accent`, `--muted` et `--fg` sur `--hover`, trois paires que `TEXT_PAIRS` mesurait déjà et dont l'usage est désormais nommé. Pour qui peut supprimer, la liste de #455 reste sous la grille ; le script la cache (`data-hidden-with-js`, étendu à tout élément), et sans lui elle seule permet de supprimer. Trois icônes Lucide de plus (`image`, `play`, `file-text`). Feuille : de 22 814 à 23 282 o compressés (flate2 niveau 6), sous `SHEET_CEILING`. Détail : [Composants](#composants), lignes `.gallery` et `.viewer` |
| 2026-11-12 | Le bouton d'un formulaire en cours d'envoi attend, une roue devant son libellé (#778) | Demande du 2026-11-10, maquette B2 ; la barre de progression de page et les squelettes sont écartés. Chaque navigation est un rechargement complet : un envoi lent (une connexion faible, une pièce jointe de 20 Mo) ne montrait rien jusqu'à la page suivante et laissait cliquer deux fois. **Exception à « aucune animation d'entrée » (Interaction et motion)** : la roue est une animation, mais un état d'attente, pas une animation de page — elle ne tourne que pendant qu'un envoi est en route et ne se rejoue sur aucun chargement. Figée, et non retirée, sous `prefers-reduced-motion: reduce`. Aucune couleur nouvelle : la roue est en `currentColor`, la couleur du texte du bouton, une paire déjà mesurée. Un bouton nommé par son `aria-label` (icône, case `.tick`) ne reçoit pas de libellé : il garde sa taille et son nom, la roue seule posée au milieu de sa boîte (WCAG 2.5.3). Feuille : de 23 282 à 23 764 o compressés (flate2 niveau 6), sous `SHEET_CEILING`. Détail : [Interaction et motion](#interaction-et-motion) |
| 2026-11-12 | Le jour de la semaine dans la liste de l'agenda sur téléphone et dans la pastille « Ensuite » de l'accueil (#792) | Demande du 2026-11-11 : « ajouter le jour, jeudi par ex ». Reprend la première concession de #71 (Layout → « Ce que #71 a livré, et ce qu'il concède »). Sous 861 px, chaque jour de la liste de `/agenda`, vue mois comme vue semaine, se lit « jeudi 15 » ; au-dessus, la cellule de grille reste le numéro seul, le jour étant dans l'en-tête de colonne. Un seul rendu : le nom est un `<span class="phone">` devant le numéro, que `display: none` retire du dessin et de l'arbre d'accessibilité sur PC — le lecteur d'écran ne l'entend pas deux fois. Il n'est écrit que dans les cellules que la liste montre (un événement, ou un jour national écrit en toutes lettres) : les autres ne sont pas dessinées sur téléphone. Sur l'accueil, la pastille d'un jour suivant dit « jeu. 12/11 » au lieu de « 12/11 » ; « Journée », « En cours » et l'heure des événements du jour ne changent pas. **Coût mesuré** (`npm run seed` puis `npm run measure`, même base semée, binaire web de `main` dca65bd puis de cette branche) : `/agenda` passe de 22 008 à 22 972 o bruts, de 5 147 à 5 248 o gzip (+101, `node:zlib` niveau par défaut, l'encodeur du script) et de 5 232 à 5 340 o zstd, sous le budget de réponse de 14 336 o ; `/` de 10 871 à 10 896 o bruts et de 3 241 à 3 259 o gzip ; les autres routes ne bougent pas. Feuille inchangée — `.phone` existait — : 23 764 o compressés (flate2 niveau 6), sous `SHEET_CEILING`. |
| 2026-11-13 | Un module WebAssembly same-origin, pour le scan de codes-barres seulement (#806) | Arbitrage de l'utilisateur du 2026-11-13 : « Autoriser et amender DESIGN.md ». Le scan en direct (#807) lit les codes dans le navigateur quand `BarcodeDetector` manque, avec zxing-wasm. La contrainte n°1 interdisait tout WASM ; elle visait un bundle de framework (hydratation), qui reste exclu. L'exception est bornée : ce seul module, servi depuis le binaire sous une URL à empreinte, aucun CDN ; la CSP gagne `'wasm-unsafe-eval'` et jamais `'unsafe-eval'`, ce que `apps/web/src/csp.rs` vérifie. |
| 2026-11-13 | Une vue jour, heure par heure, sur téléphone comme sur PC (#793) | Demande du 2026-11-11, sur le modèle de Google Agenda ; arbitrages du 2026-11-11 : blocs proportionnels à la durée, le téléphone garde le mois par défaut ; maquette validée le 2026-11-13. Reprend la concession « pas de `view=day` » de #71, comme une vue à elle et non une relecture de la grille : `?view=day`, un bandeau « Journée » (jours nationaux, événements d'un jour ou plus, un horaire de 24 h ou plus compris), puis les heures, un bloc par événement à son heure et haut de sa durée, les chevauchements côte à côte, coupés à minuit. Les blocs sont placés à la minute, comme la maquette, par un `style` inline par bloc (`top`, `bottom`, `left`, `right` en centièmes de l'heure et de la largeur, dans la cellule de l'heure où le bloc commence) : arbitrage du 2026-11-13, qui relève `INLINE_STYLE_CEILING` de 5 à 6. Une minute n'est pas une classe — il en faudrait une par minute de l'heure et une par fraction de largeur —, et la première version, une table d'un quart d'heure par ligne placée par `rowspan` et `colspan`, dessinait un événement de 10:05 à 10:00 ; elle passe à une ligne par heure. Le site est unique (`day::block_html`), sa valeur ne porte que des longueurs, jamais une couleur. Arbitrage du même jour : les cibles de la maquette sont gardées sous les 44 px — bloc court 26 px de haut, ligne du bandeau `.ad` 32 px, numéro de jour de la grille 28 × 28 px sur PC et 25 px de haut dans la liste du téléphone —, écart assumé, suivi par #838. 8 h en haut au chargement sans script par `scroll-initial-target` (Chromium), par `enhance.js` ailleurs. Les événements de plusieurs jours prennent l'ocre des jours générés (arbitrage de la maquette). Le numéro de chaque jour de la grille et de la mini-grille, et « +N autres », mènent à la vue jour ; les ancres `#jAAAA-MM-JJ` de la liste, qui n'avaient plus de lien, sont retirées. Une paire de contraste nouvelle, `--fg` sur `--warning-soft` (`.ad.gen`), ajoutée à `TEXT_PAIRS`. **Coût mesuré** (`npm run seed` puis `npm run measure`, même base semée, binaire web de `main` b7d052a puis de cette branche, `node:zlib` niveau par défaut) : `/agenda` passe de 22 726 à 25 493 o bruts, de 5 234 à 5 304 o gzip (+70) et de 5 327 à 5 407 o zstd — un lien par numéro de jour, 42 dans la grille et 42 dans la mini-grille ; les autres routes ne bougent pas à 1 o près. `/agenda?view=day`, placé à la minute, pesé sur chaque jour du mois semé (même script de connexion, même encodeur) : de 2 218 à 2 457 o gzip (7 061 à 7 769 bruts), sous le budget de réponse de 14 336 o compressés ; ce jeu de données ne met pas plus de deux événements horaires sur un jour, et un jour chargé de 24 blocs d'une heure, un toutes les demi-heures depuis 08:00, pèse de 3 253 o gzip (14 590 bruts) avec des titres courts (« Rendez-vous numéro 7 ») à 3 645 o gzip (14 762 bruts) avec des titres de 20 à 34 caractères — le poids d'un tel jour dépend d'abord de ses titres. Feuille : de 23 764 à 25 605 o compressés (flate2 niveau 6, `budget_report`), sous `SHEET_CEILING` ; les trois tests de redondance restent verts. |
| 2026-11-14 | Cliquer un créneau de la vue jour ouvre la création à cette heure (#794) | Demande du 2026-11-11 ; arbitrage du même jour : des créneaux de 30 min, une heure par défaut, comme Google. Chaque demi-heure, libre ou occupée, est un lien (`.slots`) vers `/agenda/new?debut=AAAA-MM-JJTHH:MM` ; le bandeau « Journée », dessiné désormais même sans entrée, ouvre `/agenda/new?jour=AAAA-MM-JJ`, la case cochée. Fin = Début + 1 h en temps écoulé, sauf la nuit où l'on recule l'heure, où 02:30 finit à 03:30 à l'horloge (une heure plus tard se lirait encore 02:30, et `form_bounds` relirait le même instant). La sélection des familles de la vue suit ; créé depuis là, l'événement ramène à la vue jour de son jour. **Le clavier**, que l'issue laissait au choix : les créneaux sont après la table dans le document, le lien du bandeau après ses entrées — chaque événement du jour vient avant le premier créneau, sans `tabindex` ni script, et les créneaux restent atteignables, nommés (« Créer un événement le jeudi 12 novembre à 09:30 »). Écartés : `tabindex="-1"`, qui les retirait du clavier, et un lien d'évitement, qui n'aidait pas à atteindre un événement du milieu de la journée. Les liens couvrent la colonne des heures, sous les blocs : une demi-heure occupée reste cliquable par son heure. Un créneau fait 28 px de haut, la moitié d'une ligne de 56 px : l'exception des cibles de la vue jour (arbitrage du 2026-11-13, #838) s'étend à lui. La note d'un jour vide sort du flux (`.hours p`), pour qu'aucune ligne ne grandisse sous les créneaux. **Coût mesuré** (`npm run seed`, puis chaque jour de novembre 2026 pesé avec la session du compte semé, binaire web de `main` 5f5c4f7 puis de cette branche sur la même base, `node:zlib` niveau par défaut) : `/agenda?view=day` passe de 2 218–2 458 à 2 653–2 868 o gzip (7 061–7 769 à 13 479–14 275 bruts ; zstd 2 324–2 556 à 2 655–2 873), et un jour de 24 blocs d'une heure, un toutes les demi-heures depuis 08:00, titrés « Rendez-vous numéro N », de 3 251 à 3 688 o gzip (14 590 à 21 057 bruts) — sous le budget de réponse de 14 336 o compressés. Les créneaux et le lien du bandeau coûtent, jour par jour, de 6 369 à 6 565 o bruts et de 408 à 438 o gzip : un nom et une URL par créneau, très répétitifs. Feuille : de 25 605 à 25 875 o compressés (flate2 niveau 6, `budget_report`), sous `SHEET_CEILING`. |
| 2026-11-14 | La grille du mois en barres de titres, sur téléphone comme sur PC (#836) | Demande du 2026-11-13, en prolongement de #793 ; maquette validée le 2026-11-13. La mini-grille du téléphone (#675) ne montrait qu'un point par jour, la grille du PC (#71) s'arrêtait à trois lignes puis « +N autres », et aucune ne disait le type d'un événement ni s'il concernait le visiteur. Le mois est une seule grille de barres de titres (`routes/agenda/month.rs`) : trois par jour sur téléphone, quatre sur PC, puis « +N » vers la vue jour ; pleine pour ce qui concerne le visiteur, à contour pour ce qui concerne d'autres membres (WCAG 1.4.1 : la forme, pas la teinte seule) ; « ↻ » devant un récurrent, « ☐ » / « ☑ » devant une tâche ; un événement de plusieurs jours, un jour national et des vacances scolaires en barres ocre (`.gen`), sur toutes leurs colonnes, coupées au bord de la semaine ; chaque jour un lien vers sa vue jour, toute sa case, nommé « jeudi 12 novembre, 7 événements, 3 qui te concernent ». Reprend pour le mois la concession « liste en projection de la grille » de #71 : la liste et la mini-grille ne restent qu'à la vue semaine. **Arbitrage du 2026-11-14, « Garder 12 px, consigner »** : sur téléphone, le titre d'une barre est en 12 px, sous le plancher de 14 px (Layout → « La grille du mois en barres », et Plancher typographique). Aucune couleur ni paire de contraste nouvelle : `--fg` sur la teinte d'un membre, sur `--warning-soft`, `--hover` et `--surface`, `--muted` et `--accent` sur `--hover`, toutes déjà mesurées. Le placement passe par des classes, aucun `style=` de plus. En passant, dans la vue jour (#793) : un bloc court trop étroit garde son titre plutôt que ses heures, et le trait de l'heure courante prend la pastille de la maquette. **Coût mesuré** (`npm run seed` puis `npm run measure`, même base semée, binaire web de `main` 1c4498f puis de cette branche, `node:zlib` niveau par défaut) : `/agenda` passe de 25 488 à 18 264 o bruts, de 5 311 à 5 040 o gzip et de 5 413 à 5 197 o zstd, sous le budget de réponse de 14 336 o compressés — la mini-grille et la liste du mois ne sont plus rendues ; les autres routes ne bougent pas à 1 o près. Feuille : de 25 875 à 27 582 o compressés (flate2 niveau 6, `budget_report`), sous `SHEET_CEILING` (43 008 o). |
| 2026-11-14 | Choisir le jour et l'heure d'un événement dans le calendrier, depuis son formulaire (#795) | Demande du 2026-11-11 ; arbitrage du même jour : un `<dialog>` avec JavaScript, une page de choix sans lui ; maquette validée le 2026-11-13 ; arbitrage du 2026-11-14, « Tout conformer à la maquette ». Création et modification montraient deux champs, rien de ce qui est déjà prévu. À côté de « Journée entière », un bouton icône ouvre le mois du jour de Début et ce jour, pour la seule famille du formulaire ; un créneau remplit Début et Fin à durée gardée, une entrée du bandeau coche « Journée entière ». Dans le `dialog`, en-tête et pied fixes, le jour est **rendu par la vue jour** (`day::Use::Pick`) ; au survol d'un créneau, un cadre (`.ghost`) et une ligne disent la durée posée et ce qu'elle chevauche. Sans JavaScript, la page (`/agenda/choisir`) porte les valeurs saisies en champs cachés et les renvoie au formulaire — la pièce jointe exceptée, ce que le formulaire revenu dit ; ses jours et ses mois sont des liens, qui portent ces valeurs dans leur adresse ; ses demi-heures, une liste de boutons de 44 px. Le point d'un jour occupé fait 5 px, comme la maquette, entre `--s1` et `--s2x` : hors de l'échelle d'espacement, pour cette seule marque. Une paire de contraste nouvelle, `--warning` sur `--surface` (`.clash`), ajoutée à `TEXT_PAIRS` ; `--accent` sur `--accent-soft`, `--fg` sur `--border` et `--accent-fg` sur `--accent` étaient mesurées. Feuille : de 27 582 à 28 755 o compressés (flate2 niveau 6, `budget_report`, `main` a2fb458 puis cette branche), sous `SHEET_CEILING` ; `enhance.js` : de 27 224 à 37 197 o bruts, de 9 122 à 11 988 o compressés (zlib niveau 6 de Python) ; réponse de `/agenda/new` d'un foyer d'un membre : de 8 728 à 9 204 o bruts, de 3 132 à 3 251 o compressés (zlib de Node, niveau par défaut, binaires de `main` et de cette branche), sous les 14 KiB. CSP inchangée. Détail : [vue jour](#lagenda-sur-téléphone--vue-jour), ligne `.chooser` de [Composants](#composants) |
| 2026-11-15 | Le créneau d'abord dans la vue jour, et le numéro d'un jour de la semaine à 44 px par son padding (#838) | L'exception de #793 (2026-11-13) gardait sous les 44 px une ligne du bandeau « Journée » (32 px), un bloc court (26 px) et le numéro d'un jour de la semaine (28 × 28 px sur PC, 25 px de haut dans la liste du téléphone). Arbitrage de l'utilisateur pour #838 : des cibles de 44 px, ou une zone cliquable étendue sans changer le rendu. Une boîte qui ne peint rien (`::before`) les portait à 44 px, mais elle se posait sur ses voisins : sur la ligne du bandeau et sous un bloc, sur un créneau de création de #794 (un tap sous un événement court l'ouvrait au lieu de créer) ; sur téléphone, celle du numéro sur la dernière ligne de pixels de la dernière pastille du jour précédent. Arbitrage du 2026-11-14, « Créneau d'abord » : les zones de 44 px ne recouvrent jamais un créneau ; la ligne du bandeau et un bloc de moins de 50 minutes restent sous les 44 px, avec le créneau lui-même (28 px). Arbitrage du 2026-11-15, maquette validée le même jour : le numéro d'un jour de la semaine atteint ses 44 px par un padding réel, sans boîte étendue — 44 × 44 px sur PC (`--s2x` autour du numéro de 28 px, décalé de `--s1` à gauche ; la ligne du numéro grandit de 16 px), 48 px de haut dans la liste du téléphone (le padding du haut du jour passe dans le lien) ; la pastille d'aujourd'hui passe du `div` au lien, son fond rogné au contenu, sans élément ni pseudo-élément de plus — sur téléphone, sans padding sur les côtés, ses coins deviennent elliptiques (20 × 8,5 px), comme la maquette les dessine ; le rayon de 20 px arrondit aussi la cible du lien d'aujourd'hui, dont les coins, hors de la courbe, ne réagissent pas au clic. `touch-targets.spec.ts` mesure ce lien par sa boîte et vérifie, sur chaque lien des vues jour et semaine, rangées et colonnes de bord comprises, qu'aucun autre lien n'est à ce point, sauf un bloc ou une ligne du bandeau sur un créneau et un lien d'une barre fixe ou collante, admis seulement là où ils peignent (le fond selon son `background-clip`, une bordure non transparente ; une bordure transparente ne compte pas) ; hors de la question, les points qu'un coin arrondi laisse hors du lien et, à l'intérieur, ceux à moins de 1,5 px de la courbe ; il sème pour cela, à une semaine, deux événements de 24 h et un bloc d'une demi-heure, et un événement la veille et le lendemain. |
| 2026-11-15 | Un bouton ▾ déplie les unités et les catégories d'un article (#803) | Demande du 2026-11-12 ; maquette validée le 2026-11-13. Les deux champs avaient une `<datalist>` qu'un téléphone ne montre qu'au toucher (Android) ou à la frappe (iPhone) : sur iPhone, les listes existaient sans se voir. Le champ reste libre ; un ▾ accolé ouvre toutes ses valeurs, sur création et modification. Écart à la maquette : le chevron s'y retourne en `--dur`, ici d'un coup — une `transform` n'est pas dans les trois propriétés que [Interaction et motion](#interaction-et-motion) laisse transitionner. La liste porte l'ombre de la carte, `--shadow`, la seule de la feuille. Les libellés des champs ne changent pas ; « Voir les unités » contenant « unité » au sens de `getByLabel` (sous-chaîne, sans casse), les appels de la suite Playwright au champ Unité et Catégorie d'un article passent à `exact: true`. Feuille : de 28 968 à 29 497 o compressés (flate2 niveau 6, `budget_report`, `main` f369272 puis cette branche), sous `SHEET_CEILING` ; `enhance.js` : de 38 584 à 44 261 o bruts, de 12 415 à 13 852 o compressés (zlib niveau 6 de Python). Voir la ligne `.combo` de [Composants](#composants) |
| 2026-11-15 | Le jour et le repas d'une recette planifiée, sur sa fiche et dans la liste (#812) | Demande du 2026-11-12 ; maquette validée le 2026-11-14. Une recette « À réaliser » ne disait pas quand. Sur sa fiche, sans jour, un `<details>` « Choisir un jour » fermé : rien ne change à l'œil tant qu'on ne l'ouvre pas ; daté, le bloc reste visible avec « Retirer la date ». Tout membre peut dater, comme il règle le nombre de personnes. Le jour est un `<input type="date">` natif : le calendrier de #795 choisit Début et Fin d'un événement et ne revient qu'aux formulaires de l'agenda. Dans « Prévues » et « Toutes », une `.badge.accent` après le nom ; sans jour, aucune. Trois règles, `.when-form`. Feuille : de 29 733 à 29 868 o compressés (flate2 niveau 6, `budget_report`, `main` bd0c4af puis cette branche), sous `SHEET_CEILING`. Voir la ligne `.when-form` de [Composants](#composants) |
| 2026-11-15 | Scanner le code-barres d'un article dans l'aperçu de la caméra (#807) | Demande du 2026-11-12 ; maquette validée le 2026-11-14. Le scan d'un article passait par une photo envoyée au serveur. « Scanner en direct » lit l'aperçu sur l'appareil (`BarcodeDetector`, sinon zxing-wasm de #806) et envoie le formulaire « Code-barres » existant avec le premier EAN-13, EAN-8 ou UPC-A lu ; sans JavaScript ni `getUserMedia`, le bloc reste `hidden` et l'encadré est celui d'avant. Deux écarts à la maquette, tenus par cette page : la ligne de balayage du cadre est immobile, et l'attente de la caméra tourne avec la roue de #778 (`currentColor`) plutôt qu'un cercle `--line`/`--accent` — une seconde `@keyframes` aurait fait de la roue une animation parmi d'autres (Interaction et motion). « Arrêter » garde son icône dans tous les états. Feuille : de 29 868 à 30 515 o compressés (flate2 niveau 6, `budget_report`, `main` a85ee6f puis cette branche), sous `SHEET_CEILING`. Voir la ligne `.live` de [Composants](#composants) |
| 2026-11-16 | Le planning des repas, une page des recettes (#813) | Demande du 2026-11-12 ; maquette validée le 2026-11-14, ses arbitrages dans l'issue. Aucune vue ne montrait les recettes dans le temps. `/recipes/week`, « Planning des repas », s'ouvre par un quatrième filtre « Planning » des recettes, au-dessus du titre sur cette page ; aucune entrée de navigation de plus. Sans paramètre, hier, aujourd'hui et les sept jours à venir ; `?date=` ouvre les sept jours de ce jour ; `‹` et `›` décalent de sept jours, si bien que « précédent » depuis la fenêtre courante ne retombe pas sur une semaine calendaire (choix de l'utilisateur). Un jour par ligne, midi et soir ; un repas vide mène à la liste des recettes avec son jour et son repas, où « À réaliser » planifie la recette dessus. Les recettes complètes ne portent aucune pastille ; « Il manque n éléments » reste. Le résumé compte la fenêtre affichée : ses repas, et les ingrédients qu'ils manquent, chaque nom une fois ; la liste de courses, elle, part toujours de toutes les recettes prévues. Le `.when` de l'accueil et `.current` sont repris ; `.week-nav`, `.summary` et `.meals` sont nouveaux, sans jeton ni repli `var(--x, #hex)`. Feuille : de 30 515 à 31 247 o compressés (flate2 niveau 6, `budget_report`, `main` 49168b0 puis cette branche), sous `SHEET_CEILING`. Voir la ligne `.week-nav` de [Composants](#composants) |
| 2026-11-16 | Une carte « Ce soir » en tête de l'accueil (#814) | Demande du 2026-11-12 ; maquette validée le 2026-11-14, ses arbitrages dans l'issue. L'accueil montrait l'agenda mais rien du repas du jour. La carte nomme la recette planifiée aujourd'hui pour le repas en cours — « Ce midi » avant 15 h, heure de Paris, « Ce soir » ensuite —, sa durée et ce que le stock en couvre ; sans recette, aucune carte, pas de bloc vide. Une seconde recette grisée, au-delà « … » vers le planning. Une pastille nouvelle, `.badge.ok`, sur une paire déjà mesurée (`--success` sur `--success-soft`) ; `.meta` est partagé avec le planning. Feuille : de 31 247 à 31 456 o compressés (flate2 niveau 6, `budget_report`, `main` afed39a puis cette branche), sous `SHEET_CEILING`. Voir la ligne `.tonight` de [Composants](#composants) |
| 2026-11-16 | Une ligne de courses comptée en paquets entiers (#824) | Demande du 2026-11-12 ; maquette validée le 2026-11-16, ses arbitrages dans l'issue. Une ligne dont l'ingrédient correspond, par son nom ou sa catégorie, à un article scanné de contenance lisible et d'unité compatible se lit « 380 g → 1 paquet (500 g) », à acheter comme dans le panier ; la quantité de la ligne reste exacte en base. La flèche est `aria-hidden`, un lecteur d'écran entend « 380 g, soit 1 paquet (500 g) » (`.sr-only`). À la réception, une aide « ≈ 1 paquet de 1 kg » sous « Unité », reliée à la quantité par `aria-describedby`, sans changer les valeurs pré-remplies. Une règle, `.what .pack` : `--fg` en 600 sur `--surface`, paire déjà mesurée. Feuille : de 31 994 à 32 055 o compressés (flate2 niveau 6, `budget_report`, `main` c59aaf5 puis cette branche), sous `SHEET_CEILING`. Voir la ligne `.pack` de [Composants](#composants) |
| 2026-11-16 | Le partage des allergies à l'arrivée dans une famille, en contrôle segmenté (#827) | Demande du 2026-11-12 ; maquette validée le 2026-11-16, ses arbitrages dans l'issue : contrôle segmenté, et la gravité d'une allergie jamais affichée. Le partage d'une allergie est propre à chaque famille (#817) : qui crée une famille ou en rejoint une, et a une allergie, passe par « Partager vos allergies avec … » avant « Mes groupes » ; sans allergie, aucun écran. Tout est « Privé » tant qu'il n'a pas validé, et « Plus tard » laisse tout tel quel. Les trois niveaux sont un contrôle segmenté (`.levels`) plutôt que les trois lignes de `/account/allergies` (#819) : l'écran est un passage, à valider d'un coup d'œil, et ne redit pas l'effet de chaque niveau sous chaque allergie — une seule légende `.key` le dit pour toutes. Un motif `:has()` de plus, chiffré : la feuille passe de 32 055 à 32 396 o compressés (flate2 niveau 6, `budget_report`, `main` e520123 puis cette branche), sous `SHEET_CEILING`. Cinq écarts à la maquette, tenus par cette page : la légende de chaque allergie garde la taille d'un libellé de champ (`fieldset.plain`), le nom en gras ; une case n'a pas d'état de survol propre : le survol est celui de `.list-row`, qui teinte toute la ligne de l'allergie, cases comprises ; l'attente de l'envoi est celle de tout formulaire (« Enregistrement… », #778), sans squelette ; « Anonyme » dit « Les membres savent qu'un membre a une allergie, sans votre nom ni laquelle » plutôt que « voient l'allergie sans votre nom », que la migration 0057 contredit ; l'alerte d'échec ne dit pas « vos allergies restent privées », faux après une écriture partielle. Voir la ligne `.levels` de [Composants](#composants) |
| 2026-11-17 | Les premières questions des repas, au premier accès aux recettes (#820) | Demande du 2026-11-12 ; maquette validée le 2026-11-17, ses arbitrages dans l'issue : le partage en trois options par famille, Privé par défaut, un réglage par famille appliqué à toutes les allergies du membre, le détail par allergie et le consentement restant sur `/account/allergies` ; « vu une fois » gardé dans le navigateur. `/recipes/depart` pose trois questions, chacune ignorable — le nombre de personnes à table, proposé au nombre de membres de la famille ; les allergies et aversions avec le partage ; les équipements de la cuisine, en cases pour le propriétaire et les admins, en liste pour les autres —, puis « C'est prêt ». `enhance.js` y mène depuis la liste des recettes tant que le membre n'a ni terminé ni choisi « Plus tard » ; sans JavaScript, rien n'y mène. Aucune classe nouvelle : `hgroup` et `.eyebrow`, `.card`, `fieldset.plain.share` et ses `label.list-row.pick`, `.picks`, `.actions`, `.notice` ; la feuille ne change pas. Écarts à la maquette, tenus par cette page : la borne du nombre de personnes est celle de « À réaliser » (50), pas 20 ; « Passer cette étape » et, pour qui ne modifie pas les équipements, « Terminer » sont des liens en bouton plutôt que des `<button>` ; l'attente de l'envoi est celle de tout formulaire (#778), « Passer » n'est pas désactivé ; les équipements sont les 15 de #817 ; une famille où les allergies du membre n'ont pas toutes le même niveau n'a aucune option cochée et le dit ; des allergies ou des équipements illisibles sont dits en alerte, sans formulaire ; la liste des recettes peut s'afficher un instant avant que le script ne mène aux questions ; la phrase qui ouvre le partage ajoute « pour toutes vos allergies ; le détail allergie par allergie reste dans votre compte », que la maquette n'a pas, pour dire la portée du réglage arbitrée ; « C'est prêt » sans réponse au nombre de personnes, état que la maquette ne montre pas, dit que les recettes partiront du nombre de personnes de chacune. |
| 2026-11-17 | L'avertissement d'allergie d'une recette, sans identifier le membre (#825) | Demande du 2026-11-12 ; maquette validée le 2026-11-17, ses arbitrages dans l'issue. Un bandeau non bloquant (`.allergy`, `role="status"`, icône avertissement nouvelle et mots, jamais la teinte seule) sur la fiche, chaque recette du planning et d'« À placer », les propositions de « Changer ce plat », la carte « Ce soir », et les recettes de l'onglet « Possibles » ; une ligne par type et par membre public, l'anonyme sans lequel ni qui, les ingrédients non vérifiés nommés — l'API les nomme depuis cette PR, ainsi que le nom français de chaque allergène. Mention « Aide uniquement : ne remplace pas la lecture des étiquettes. » sous les bandeaux, une fois par page ; jamais de « sans allergène ». La case « Éviter les recettes contenant les allergènes de la famille », précochée, sur « Possibles » et « Changer ce plat » : **décochée, aucun bandeau sur ces deux pages, tous types compris** (arbitrage qui remplace « les avertissements restent affichés » de l'issue) ; les recettes écartées case cochée ne laissent aucune trace. Risque consigné : case décochée, une recette qui contient l'allergène d'un membre est proposée sans aucun signe à cet endroit ; sa fiche, le planning et « Ce soir », où la case ne joue pas, l'affichent toujours. Aucune couleur ni paire nouvelle (`--fg` sur `--warning-soft`, la paire de `.ad.gen`) ; la feuille pèse 32 990 o compressés (flate2 niveau 6, `budget_report`, cette branche), sous `SHEET_CEILING`. Écarts à la maquette, tenus par cette page : la case porte « Appliquer » / « Actualiser » en `button.secondary`, `enhance.js` l'envoyant au changement ; les suggestions de l'onglet « Toutes », que la maquette ne dessine pas, restent sans bandeau ni case ; la carte « Ce soir » n'avertit que de sa première recette, la seconde, grisée, n'ayant que son nom et sa durée ; deux membres publics de même nom affiché se lisent sur une seule ligne, l'API ne les distinguant pas sans révéler un identifiant. Voir la ligne `.allergy` de [Composants](#composants) |
| 2026-11-17 | Le mode cuisine, une étape à la fois avec ses minuteurs (#823) | Demande du 2026-11-12 ; maquette validée le 2026-11-17, ses arbitrages dans l'issue : une fourchette de durée compte sa borne basse (« 8-10 min » → 8 min, on peut toujours cuire plus) ; l'étape et les minuteurs (leur heure de fin) gardés par recette dans le navigateur quand on quitte la page et qu'on y revient, un stockage indisponible ne cassant rien — un minuteur qui tourne ou en pause n'est jamais oublié, le reste l'est 12 h après le plus tard du dernier changement et de la fin du dernier minuteur ; la barre d'onglets gardée (pas de dérogation au Layout) ; aucune notification hors de la page (elle exige du natif). « Mode cuisine » est sur la fiche de toute recette, planifiée ou non. La page `/recipes/:id/cook` sert, sans JavaScript, la liste lisible (`.nojs-list`) et, `hidden`, le pas-à-pas que `enhance.js` révèle (`data-cook`) ; les durées sont lues côté serveur par un parseur pur (`recipes::cook::durations`), qui écrit les `.dur` et les boutons de minuteur. Le signal de fin est un bip Web Audio, sans fichier, et une vibration là où elle existe ; le Wake Lock est demandé tant que la page est affichée et relâché quand on la quitte (`pagehide`). Classes nouvelles (Composants → Classes de soutien) : `.cook-*`, `.quit`, `.step`, `.dur`, `.timers`, `.trow`, `.wake`, `.ing-btn`, `.nojs-list`. L'état « terminé » d'un minuteur s'appelle `.ended` et non `.done` comme dans la maquette : `.done` barre déjà le texte de ce qui est traité. `.quit` rejoint les liens de texte. Aucune paire de contraste nouvelle : `.dur` reprend `--fg` sur `--accent-soft` (`.current`) et `.trow.ended` `--warning` sur `--warning-soft` (`.notice.warning`), notés dans `TEXT_PAIRS`. Une icône de plus, `list` (Lucide). **Coût mesuré** : feuille de 32 990 à 33 767 o compressés (flate2 niveau 6, `budget_report` ; 107 820 à 111 409 o bruts), sous `SHEET_CEILING` ; `enhance.js` de 14 952 à 18 456 o (deflate brut niveau 6 du zlib de Python ; 48 130 à 61 048 o bruts), servi haché depuis `/assets` et donc payé une fois par déploiement. Le poids de réponse de la page Cuisiner n'a pas été mesuré sur une stack semée : elle écrit deux fois le texte des étapes, liste lisible et pas-à-pas. |
| 2026-11-17 | Le thème, la couleur de la famille et le calendrier appliqués au clic (#844) | Demande du 2026-11-14 ; maquette validée le 2026-11-14. Le mécanisme des familles du profil (#751) gagne trois formulaires à un seul réglage : chaque champ porte `data-submit-on-change`, le formulaire `data-keep-scroll`, et la page revient avec son bandeau `role="status"` et le focus sur le champ changé — une case aussi bien qu'un radio. Une phrase dit que le choix s'applique au clic (WCAG 3.2.2) ; rendue `hidden`, `enhance.js` la montre (`data-shown-with-js`, nouveau, le pendant de `data-hidden-with-js`). Le bouton et la phrase « Sans JavaScript, le choix s'envoie avec le bouton. » sont le repli sans script (`app::submit_fallback`). Le calendrier envoie toujours la zone et Alsace-Moselle ensemble : le formulaire entier part. Les notifications, le budget, les rôles, les équipements et les formulaires de recette gardent leur bouton. (Renvoi : les notifications le perdent, voir l'entrée du 2026-11-18 sur #853.) Le repli est encadré de tirets (`.fallback`, arbitrage du 2026-11-18, la règle de la maquette sur les jetons existants), aucun jeton neuf. Feuille : de 33 767 à 33 874 o compressés (flate2 niveau 6, `budget_report`), sous `SHEET_CEILING`. |
| 2026-11-18 | Le repli sans script des réglages appliqués au clic, pleine largeur et sans cadre (#844) | Arbitrage du 2026-11-18, qui renverse le cadre en tirets de l'entrée du 2026-11-17 sur #844 : « étirer comme la base ». La règle `.fallback` est retirée, et la feuille revient à ce qu'elle était avant #844. Le `<div>` qui enveloppait la phrase et le bouton les sortait de la colonne du formulaire, et le bouton perdait la pleine largeur. La phrase et le bouton portent maintenant chacun `data-hidden-with-js`, en enfants directs du formulaire (`app::submit_fallback`). Le bouton est donc pleine largeur, comme celui de tout formulaire, sur téléphone comme sur PC. Aucune règle CSS ni aucun jeton ajouté. |
| 2026-11-18 | Le nombre de personnes d'une recette planifiée, changé dans son champ (#846) | Demande du 2026-11-14 ; maquette validée le 2026-11-17, ses défauts dans l'issue. Une recette « À réaliser » ne se changeait de nombre qu'en la retirant puis la replanifiant. Sur sa fiche, dans « Toutes » et dans « Prévues », le champ « Personnes » ferme la ligne de ses actions, après « Retirer », et part au changement ; le badge dit « À réaliser » seul. Vidé, le champ retire le nombre (`PATCH …/selection` avec `"servings": null`, nouveau dans l'API) ; le jour et le repas ne bougent pas. Le conteneur d'actions de ces lignes devient un `div` : un formulaire ne va pas dans un `span`. Quatre règles, `.servings-form`, aucun jeton neuf. Feuille : de 33 767 à 33 935 o compressés (flate2 niveau 6, `budget_report`, `main` 2767f8d puis cette branche), sous `SHEET_CEILING`. Voir la ligne `.servings-form` de [Composants](#composants) |
| 2026-11-18 | Les réglages de notification en interrupteurs enregistrés au changement, et les changements d'agenda (#853) | Demande du 2026-11-14 ; maquette validée le 2026-11-18 (v7), arbitrages du 2026-11-18. Un composant nouveau, `.switch` ([Classes de soutien](#classes-de-soutien)) : une case native `role="switch"` dessinée en piste et bouton, à gauche de son libellé. Tous les réglages de `/account/notifications` le prennent : les rappels par notification et par email (les deux éteints : `none`, le rappel reste dans le centre seul), le récapitulatif de péremption (éteint, son heure reste affichée, modifiable et gardée, arbitrage du 2026-11-19), et une carte « Changements de l’agenda » à trois interrupteurs, ajouts, modifications, suppressions. Les notifications ne gardent plus leur bouton (entrée du 2026-11-17 sur #844) : « Enregistrer » devient le repli sans script, chaque interrupteur et l'heure portent `data-submit-on-change`, le formulaire entier part (`data-keep-scroll`, et `data-lock-on-change`, nouveau : ses champs attendent `disabled` le temps de l'envoi) ; un échec revient avec un bandeau `role="alert"` et l'état enregistré. Le centre gagne la pastille « Changements d’agenda », la dernière de la rangée, et l'icône calendrier ; la ligne porte « Changement d’agenda », au singulier, comme la maquette. Une ligne dont l'événement n'existe plus (la suppression qu'elle annonce, ou une depuis) se marque lue et reste sur la page. Feuille : de 34 898 à 35 381 o compressés (flate2 niveau 6, `budget_report`), sous `SHEET_CEILING`. |
| 2026-11-19 | Rattacher un article de stock à un ingrédient depuis sa fiche (#904) | Demande du 2026-11-17 ; maquette validée le 2026-11-19. Un article qu'aucune catégorie ne reconnaît ne comptait pour aucune recette sans que rien ne le dise : sa fiche porte désormais une carte « Cet article ne compte pour aucune recette. Lequel est-ce ? », une recherche d'ingrédient (suggestions avec JavaScript, résultats en boutons radio sans), et, rattaché, la ligne « Ingrédient : … » avec « Changer » et « Retirer ». Un article créé par un scan sans catégorie reconnue mène à sa fiche plutôt qu'à la liste. **Écart accepté** : la carte porte un filet gauche `--accent` de 4 px, qu'aucune autre `.card` n'a — un repère discret plutôt qu'un fond plein ou une couleur d'alerte. Aucune couleur ni paire nouvelle. Écarts à la maquette, tenus par cette page : la famille d'un ingrédient (« produit laitier ») n'est ni dans les suggestions, ni dans les résultats, ni en `.badge` sur la ligne, `POST /taxonomy/search` ne la donnant pas ; le bouton des résultats sans JavaScript dit « Rattacher » et non « Rattacher à « Lait » », le nom d'un choix qu'on change sans script ne pouvant le suivre ; les cases radio gardent la taille de `label.list-row.pick` ; la roue d'attente est celle de `.status[data-busy-status]` (#778), pas un `.spin` de 16 px. Feuille : 36 156 o compressés (flate2 niveau 6, `budget_report`, cette branche), sous `SHEET_CEILING`. Voir la ligne `.ing` de [Composants](#composants) |
| 2026-11-20 | Publier une recette avec consentement, la signaler, « Mes publications » (#911) | Maquette validée le 2026-11-20 (v4), arbitrages dans l'issue. Trois écrans : `/recipes/:id/publish` (ce qui devient visible, ce qui ne l'est pas, consentement redemandé à chaque mise à jour), `/recipes/library/:id/report` (six motifs, « Autre » à commentaire obligatoire) et `/recipes/library/mine`, ouvert sans foyer actif. Classes nouvelles ([Classes de soutien](#classes-de-soutien)) : `.publish`, `.consent`, `.ticks`, `.crosses`, `.motifs`, `.pubs`, `.report-foot`, `.bib` ; `.spaced` couvre aussi les étapes d'une publication (#910). Aucun jeton nouveau ; une paire de contraste de plus dans `TEXT_PAIRS`, `--fg` sur `--error-soft` (le libellé de `.consent.invalid`), son message reprenant `--error` sur `--error-soft` (`.notice.error`). Feuille : de 36 519 à 37 170 o compressés (flate2 niveau 6, `budget_report`, `main` 2ef0f8f puis cette branche), sous `SHEET_CEILING` |
| 2026-11-22 | La barre d'onglets du téléphone passe devant le contenu (#981) | Demande du 2026-11-22. Au téléphone, les barres et le « +N » de la vue mois et les lignes du bandeau « Journée » de la vue jour portaient `z-index: 1`, la valeur de la barre d'onglets, dans le contexte d'empilement racine, et venaient après elle dans le document : défilés sous la barre, ils étaient peints et cliqués par-dessus. Au téléphone seulement, `.content` devient un contexte d'empilement à lui (`isolation: isolate`, dans la requête complémentaire de 861 px) : tout `z-index` de `<main>` s'y range seul et aucun ne peut plus atteindre la barre, qui reste hors de `<main>`. Pas sur PC : la colonne latérale n'y chevauche rien, et Chromium composite à part une colonne isolée, dont le texte passe de l'antialiasing sous-pixel aux niveaux de gris (jusqu'à 4 % des pixels d'une page à 1440 px) ; à 1440 px, clair et sombre, les captures de sept pages sont identiques à `main` au pixel près. Une règle de plus. Feuille : de 37 204 à 37 389 o compressés (flate2 niveau 6, `budget_report`, `main` 07b9384 puis cette branche), sous `SHEET_CEILING` |
| 2026-11-26 | « Logger ce repas » quitte la fiche recette, « Faite » revient à son pied (#1021) | Demande du 2026-11-25 ; maquette validée le 2026-11-25, arbitrage du 2026-11-25 (rien à la place pour une recette non planifiée). « Logger ce repas » enregistrait le repas sans toucher au stock, en doublon de « Faite » : le formulaire, sa route `/recipes/:id/log` et son bandeau disparaissent ; l'API garde `POST …/meal-history`. Une recette planifiée reprend « Faite » (primaire) et « Abandonner » dans une carte `.done-foot` sous « Dernier repas cuisiné » ; ceux du haut ne changent pas. Une classe nouvelle ([Classes de soutien](#classes-de-soutien)), cinq règles, dont deux dans une requête de 861 px, aucun jeton ni paire de contraste nouveaux. Feuille : de 37 443 à 37 589 o compressés (flate2 niveau 6, `budget_report`, `main` 22d105b puis cette branche), sous `SHEET_CEILING` |
| 2026-11-27 | Les minuteurs de cuisine hors de la page Cuisiner : une carte sur l'accueil, une fenêtre à la fin, la notification du navigateur (#1018) | Demande de l'issue ; maquette validée, arbitrages du 2026-11-27 : redirection automatique 20 s après la fin, la carte en tête de la grille sans squelette. Revient sur « aucune notification hors de la page » de l'entrée du 2026-11-17 (#823) : un minuteur laissé derrière soi ne sonnait plus nulle part. Un script nouveau, `cook-watch.js`, servi haché sous `/assets` et chargé après `enhance.js` sur toute page de l'application (jamais la connexion ni une page publique), relit les minuteurs gardés par les pages Cuisiner ; l'accueil les montre dans « Minuteurs en cours », en tête de `.dash` ; tant que sa page Cuisiner n'est ouverte dans aucun onglet, la fin d'un minuteur ouvre un `dialog` modal qui bipe jusqu'à « Arrêter » (Échap compris) et mène, 20 s après, à la page Cuisiner de sa recette ; « Prévenir à la fin » demande la permission des notifications, à l'appui seulement. Classes nouvelles ([Classes de soutien](#classes-de-soutien)) : `.timers-live`, `.tl*`, `.notify*`, `dialog.fin` et `.fin-*`. Aucun jeton nouveau ; une paire de contraste de plus dans `TEXT_PAIRS`, `--success` sur `--surface` (`.notify-state.ok`) ; l'en-tête de la fenêtre reprend `--warning` sur `--warning-soft`, et sur `--surface` (`.clash`), déjà mesurées. Feuille : de 37 589 à 38 114 o compressés (flate2 niveau 6, `budget_report`, `main` 9e0e038 puis cette branche), sous `SHEET_CEILING` ; `cook-watch.js` : 21 868 o bruts, 7 036 o compressés (deflate brut niveau 6 du zlib de Python) |
| 2026-12-03 | Vérifier un ticket de caisse ligne par ligne avant de l'importer (#1044) | Maquette validée (#1043 à #1045), arbitrages du 2026-12-03. La réponse à la lecture d'un ticket est une liste de lignes `.rl` (case, puis `<details>` ouvert au toucher pour corriger), une carte Budget et « Importer » ; classes nouvelles ([Classes de soutien](#classes-de-soutien)) : `.rl`, `.rl-body`, `.inc`, `.amt`, `[data-budget-only]`. `.sheet > .page-header` ne passe plus à la ligne et aligne ses bouts en haut (arbitrage : gardé sur les cinq feuilles) : une enseigne longue ne fait plus tomber « Fermer » sous le titre ; sur les autres feuilles à `.eyebrow`, la croix remonte de quelques pixels, et sur la reprise d'une photo de code, sans `.eyebrow`, c'est le titre qui remonte. Écarts à la maquette : la case `.inc` prend `min-height: var(--s12)` pour la cible ; la ligne courte de fusion dit « Fusionne avec le stock existant », sans la quantité ; le lieu de chaque ligne est proposé (celui de la ligne de stock complétée, sinon Congélateur, Frigo ou Placard selon la catégorie Open Food Facts reconnue), le libellé Open Food Facts restant affiché comme indice (arbitrage). Aucun jeton nouveau, aucune paire de contraste nouvelle (`--muted` sur `--hover` pour « Importer » désactivé, déjà mesurée). Feuille : de 38 189 à 38 733 o compressés (flate2 niveau 6, `budget_report`), sous `SHEET_CEILING` |
| 2026-12-09 | Un lien touché attend la page suivante (#1086) | Demande du 2026-12-05 ; maquette validée le 2026-12-09. Chaque page est un chargement complet : rien ne confirmait le toucher d'un lien, et « Ouvrir la recette » de la fenêtre de fin de minuteur pouvait être touché deux fois. Un `a.btn`, un onglet de la navigation (téléphone et barre latérale) ou une moitié de segment prend `aria-busy` jusqu'au déchargement : la roue de #778, sans autre `@keyframes` ni couleur (`currentColor`), figée sous `prefers-reduced-motion: reduce` ; le lien garde son libellé — contrairement au bouton de formulaire, dont le libellé devient « … en cours » — pour que ni un segment ni un onglet ne change de taille ; dans un onglet, la roue de 24 px (bordure comprise) remplace l'icône, et dans un `a.btn` qui commence par une icône, la roue de 1,25em la remplace aussi (arbitrage du 2026-12-09, la maquette ne montrant pas ce cas : ajoutée à côté, elle élargissait « Ajouter un produit » de 28 px et, à 390 px, faisait passer l'en-tête de /stocks à la ligne). « Chargement en cours » est dit dans une région `role="status"` visuellement masquée, vide jusque-là, que `enhance.js` ajoute à chaque page — aucune n'existait à l'échelle de la page — et, dans une fenêtre modale (`showModal`), qui retire de l'arbre d'accessibilité tout ce qui est hors d'elle, dans une région de la fenêtre même, créée vide à son premier lien touché et remplie 100 ms plus tard. Exclus : l'attribut `download` et les deux téléchargements de l'application qui ne le portent pas (`/account/export/download`, `?download=1`), `target` autre que `_self` (casse ignorée), une ancre de la page ou la page elle-même (l'onglet courant), un clic modifié ou d'un autre bouton. Levé par `pageshow` ; aucun navigateur ne signale une navigation qui n'aboutit pas (Chrome ne déclenche `navigateerror` qu'à la navigation suivante), d'où un délai de 10 s au bout duquel le lien est rendu. Feuille : de 38 733 à 38 991 o compressés (flate2 niveau 6, `budget_report`, `main` 6c8898f puis cette branche), sous `SHEET_CEILING`. Détail : [Interaction et motion](#interaction-et-motion) |
| 2026-12-09 | L'application Android sans le plugin des minuteurs le dit (#1087) | Demande du 2026-12-05 ; maquette validée le 2026-12-09, arbitrages du 2026-12-09 : l'avis n'apparaît qu'avec la section « Minuteurs » visible (au moins un minuteur) et dans la fenêtre de fin, son lien mène aux versions publiées du dépôt. Une application construite avant le plugin CookTimers (#1017) n'a que le bip de la page, page ouverte, sur le volume média, sans que rien ne le dise : `cook-watch.js` (`appOutdated`) y ajoute une `.notice.warning` `role="note"` sous les lignes de minuteurs de la page Cuisiner et dans `dialog.fin`, au-dessus du décompte ; ni dans un navigateur, ni dans l'application avec le plugin. Une classe nouvelle, `.app-old` ([Classes de soutien](#classes-de-soutien)), cinq règles : son lien est dans la couleur de l'avis et souligné, comme la maquette le dessine, et non en `--accent` sans soulignement comme un lien de `.notice` ([Composants](#composants), « lien de texte ») — `--warning` sur `--warning-soft` est déjà mesurée dans les deux thèmes, la couleur n'y est pas le seul indice. Aucun jeton ni paire de contraste nouveaux. Feuille : de 38 991 à 39 198 o compressés (flate2 niveau 6, `budget_report`, `main` 111bd2d puis cette branche), sous `SHEET_CEILING` |
