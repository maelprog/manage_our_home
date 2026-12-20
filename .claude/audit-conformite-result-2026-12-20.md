# Audit de conformité — 2026-12-20

Périmètre : `manage_our_home`, `origin/main` `4fd0c11` (2026-12-19), après la fusion de #1160 (`ffe0078`). Surfaces : **web** (Leptos SSR + axum, `apps/web`, `apps/api`) + **shell Android** (Capacitor, `apps/mobile`, qui embarque l'app web). Pas de desktop. Méthode : **lecture statique** (docs, migrations, code, diff `3ebc7d9..4fd0c11`) + `contrast.py` ; **aucun rendu**.
Cadre retenu (inchangé depuis l'audit du 2026-09-09) : service grand public ouvert à l'inscription, **sans paiement**, **utilisateurs mineurs prévisibles** (service fermé aux moins de 15 ans par déclaration), public France / UE, responsable de traitement : **une personne physique sous pseudonyme, pas encore renseigné**.
Pas d'addendum `.claude/audit-conformite.md` dans le dépôt (proposé en fin de rapport).

Audits précédents (restent en place) : `audit-conformite-result-2026-09-09.md` (complet), `-2026-11-15.md` (accessibilité seule), et un passage du **2026-12-18** sur `3ebc7d9` resté hors du dépôt (`.claude/audit-conformite-result-2026-12-18.md` dans l'arbre principal, non suivi par git). Celui-ci en **repart et le remplace** : il en reprend les constats, les revérifie sur `4fd0c11`, ajoute le delta `3ebc7d9..4fd0c11` (10 commits : #1155, #1156, #1154, #1151, #1158, #1159, #1160, #1161, #1162, #1157) et corrige trois affirmations du 2026-12-18 (cookies, export des liens d'ingrédients, #666 : voir « Corrections du passage du 2026-12-18 »).

Il ne rejoue pas l'audit complet. Il reste **à compléter après #1073** (journaux techniques et mesures du cluster de staging au registre et à la politique) **et #1117** (MinIO → Garage dans le registre) : ces deux issues sont ouvertes et hors de ce passage.

## Cadre juridique retenu

| Régime | Applicable ? | Pourquoi |
|---|---|---|
| RGPD | Oui | Service ciblant des personnes dans l'UE : compte, agenda, budget, tickets de caisse, allergies (art. 9) |
| ePrivacy / cookies (art. 82 LIL) | Oui, sans bandeau requis | Cookies : session, retour après connexion (`__Host-return_to`, 24 h, `apps/web/src/return_to.rs:31-36`), thème (`__Host-theme`, `apps/web/src/theme.rs:29,104`), nombre de personnes à table (`repas_personnes`, `apps/web/src/routes/recipes/start.rs:43,56`), questions de départ (`depart_repas`, `apps/web/src/enhance.js:1360,1374`) : nécessaires ou préférences demandées. `localStorage`/`sessionStorage` : minuteurs (`cook-watch.js`), jeton de notification native (`local-reminders.js:352`), heure d'ouverture d'une notification (`enhance.js:680`, `sessionStorage`), position de défilement (`enhance.js:1302`), identifiant d'onglet des minuteurs (`cook-watch.js:527`, `mhome.onglet`), questions de départ (`enhance.js:1371`) : demandés par l'utilisateur. **Ajouter un bandeau serait une régression** ; voir constat 9 pour l'information |
| LCEN (mentions légales) | Oui | `docs/legal-notice.md`, routé `/legal-notice` — crochets à remplir (constat 1) |
| CGU | Oui (utile) | Routé `/terms-of-service` ; #1160 arbitré le 2026-12-18, la clause de licence de l'éditeur reste à écrire (#1165, ouverte) |
| CGV / rétractation | **Non** | Aucun paiement (constaté au 09-09, rien dans le delta n'en ajoute) |
| DSA | À qualifier par le responsable | Bibliothèque de recettes publiée entre familles, avec signalement et modération (#908, #911). Messagerie = groupe fermé, hors champ |
| AI Act | Non à ce jour | OCR local (Tesseract, poppler), appariement des libellés de ticket par règles et taxonomie embarquée (#1157, `apps/api/src/receipts/recognise.rs`) : aucun modèle génératif ni service distant |
| EAA / RGAA | Aucun régime contraignant | Pas de service marchand, pas de secteur public ; objectif interne WCAG 2.1 AA (`DESIGN.md`) |
| Post-mortem (art. 85 LIL) | Oui | Couvert par la politique (« Directives après le décès ») |
| Données de connexion (décret 2021-1362) | Écarté par arbitrage | Registre, ligne « Logs d'audit » : arbitrages du 2026-09-19 et du 2026-11-21 (#961) |
| Autres juridictions | Non audité | Public FR/UE ; CCPA, UK GDPR, LPD suisse non vérifiés |

## Verdict

**Le delta depuis le 2026-12-18 n'ouvre aucune exposition nouvelle** : aucune migration, aucun hôte sortant, aucun traceur (le diff `3ebc7d9..4fd0c11` n'ajoute aucune requête vers un tiers ; les URL ajoutées dans `receipts/parse.rs` sont du texte de ticket lu pour en tirer l'enseigne, jamais appelé). #1160 a aligné la politique et le registre sur l'anonymisation du compte.

**Ce qui bloque une ouverture publique reste des textes, pas du code** : les crochets « à renseigner avant la mise en ligne » (responsable, contact, hébergeur, transferts Google et services de notification, registre des violations, signature de l'AIPD) et la conclusion de l'AIPD, toujours au statut « projet » alors que le traitement croise données de santé et mineurs prévisibles.

L'écart documentaire sur `ingredient_links` (constat 3) est **corrigé dans la même PR que ce rapport** pour le registre et la politique ; il en reste une question de droit d'accès à trancher (constat 3 bis).

Aucun verdict global « conforme » n'est rendu : ceci est un constat à une date.

## Constats

| # | Gravité | Domaine | Constat | Remède | Preuve |
|---|---|---|---|---|---|
| 1 | **Bloquant** (ouverture publique) | Documents | Crochets « à renseigner avant la mise en ligne » encore présents : pseudonyme du responsable et adresse de contact, hébergeur (nom, adresse, téléphone), cadre contractuel du sous-traitant email et de Firebase Cloud Messaging, mécanismes de transfert de Google et des services de notification, adresse de la procédure de violation, emplacement du registre des violations, signature de l'AIPD. Décompte des lignes qui ouvrent un crochet (`grep -n 'à renseigner'` sur `4fd0c11`, crochets sur deux lignes compris) : politique 6, registre 6, mentions légales 3, procédure de violation 1, registre des violations 1, AIPD 1 | Renseigner avant la bascule ; le pseudonyme et l'adresse relèvent de #604 (ouverte). Les mécanismes de transfert demandent la vérification de la liste DPF | Lignes sur `4fd0c11` : `docs/privacy-policy.md:9,25,176,221,382,393`, `docs/registre-traitements.md:85,86,172,234,440,441` (décalées de 4 lignes par cette PR), `docs/legal-notice.md:27,40,42`, `docs/procedure-violation.md:23`, `docs/registre-violations.md:12`, `docs/aipd.md:289` |
| 2 | **Bloquant** (ouverture publique) | Organisation | AIPD au statut « projet » : la conclusion est une proposition, sans décision signée. Arbitrage du 2026-10-02 : AIPD menée **avant l'ouverture publique** | Relire, trancher et signer ; consigner dans `.claude/arbitrages.md` | `docs/aipd.md:14-17,289` |
| 3 | Majeur → **corrigé dans cette PR** (registre, politique) | Registre / information | La table `ingredient_links` (liens nom d'article → type d'aliment par famille, `created_by` du membre, migration 0064) n'était nommée ni au registre, ni dans la politique, alors que depuis #1135 et #1137 chaque article saisi avec un type, chaque ticket importé et chaque réception de courses en écrit (`stocks/ingredient_links.rs:228`, `receipts/import.rs:199`, `stocks/reception.rs:630`) | Fait : registre ligne 3a, purge (« Droit à l'effacement », point 1) et ligne 12 (export) ; politique : tableau des données, conservation, purge du compte, export | `grep -c ingredient_links docs/registre-traitements.md` = 0 sur `4fd0c11` ; politique : aucune mention des liens |
| 3 bis | Mineur | Droits (art. 15/20) | L'export n'inclut pas les liens posés par la personne : choix de développement écrit dans le test (`apps/api/tests/rgpd_flow.rs:1397-1401` : « family content, no personal data »), pas un arbitrage du responsable. Or `created_by` désigne la personne, et la politique annonce que l'export retourne « l'intégralité des données qui vous concernent ». La politique le dit désormais (exception nommée, comme pour les clés d'abonnement), mais la décision reste à prendre : soit l'arbitrer et le consigner, soit exporter les liens dont la personne est l'auteur dans `rgpd/export.rs` | Arbitrage du responsable ; selon lui, issue de code (export) ou ligne dans `.claude/arbitrages.md` | `apps/api/tests/rgpd_flow.rs:1397-1401,1533-1535` ; `docs/privacy-policy.md` (« Droit d'accès et de portabilité ») |
| 4 | Majeur | Tiers / éditeur | Les User-Agent sortants (Open Food Facts, import de recettes) portent l'URL du dépôt sous le compte GitHub de l'éditeur, pseudonymisé partout ailleurs. Inchangé depuis le 2026-12-18 | #604 (ouverte) : adresse de service dédiée | `apps/api/src/stocks/openfoodfacts.rs:55-58`, `apps/api/src/recipes/import.rs:52` |
| 5 | Mineur | Registre | Le registre nomme **MinIO** (7 occurrences), **Garage** n'apparaît ni au registre ni dans la politique. La bascule de stockage objet est planifiée | **Hors de ce passage** : #1117 (ouverte), au moment de la bascule | `grep -ciE 'minio' docs/registre-traitements.md` = 7 ; `grep -ci garage` = 0 dans les deux documents |
| 6 | Mineur | Registre | Les journaux techniques et mesures du cluster de staging ne sont pas encore décrits au registre et à la politique | **Hors de ce passage** : #1073 (ouverte) | #1073 |
| 7 | Mineur | Natif | Le shell demande `USE_FULL_SCREEN_INTENT`, `SCHEDULE_EXACT_ALARM`, `FOREGROUND_SERVICE_MEDIA_PLAYBACK`, que Google Play restreint ou fait déclarer ; la trame Data safety existe dans le README mobile. **Arbitrage de l'epic #671 (2026-11-01) : diffusion par APK signé téléchargé, pas de Play Store** : ces déclarations ne sont donc pas dues aujourd'hui. #666 (APK signé en release GitHub, page de confidentialité de l'app) est fermée, et aucune issue ne garde trace de ce qu'une publication sur le magasin demanderait | Pas de travail tant que l'arbitrage de #671 tient. Issue proposée, à ouvrir seulement si le responsable le souhaite : consigner, dans le README mobile ou `.claude/arbitrages.md`, les déclarations à faire le jour où le Play Store serait retenu (permissions restreintes, Data safety, suppression de compte) | `apps/mobile/android/app/src/main/AndroidManifest.xml`, `apps/mobile/README.md` ; #671 (« Diffusion : APK signé téléchargé, pas de Play Store ») ; `gh issue view 666` : CLOSED |
| 8 | Mineur | Documents | Les CGU ne citent pas les sélections de recettes parmi les contenus conservés à la purge (le registre le note, « à reprendre avec #1165 ») | #1165 (ouverte), avec le préavis de 30 jours | `docs/registre-traitements.md`, « Droit à l'effacement » |
| 9 | Mineur | Cookies / information | La politique décrit les cookies de préférence (thème, nombre de personnes, questions de départ) mais ni le cookie de session web, ni `__Host-return_to`, ni le stockage local des minuteurs de cuisine et du jeton de notification. Exemptés de consentement (art. 82 LIL), leur information reste recommandée par la CNIL | Ajouter à la politique un paragraphe « cookies et stockage strictement nécessaires » | `apps/web/src/return_to.rs:31-36`, `apps/web/src/cook-watch.js:527,572`, `apps/web/src/local-reminders.js:352` ; `grep -n -i cookie docs/privacy-policy.md` : l. 66-77 et 969 (Android) seulement |

## Détail par domaine

### Documents légaux
- Atteignables sans compte : `/privacy-policy`, `/terms-of-service`, `/legal-notice` (repris du 2026-12-18, routes non modifiées par le delta).
- #1160 (`ffe0078`) : politique et registre citent les sélections de recettes parmi le contenu conservé ; politique datée du 2026-12-18 sur `4fd0c11`, **du 2026-12-20 après cette PR**. Le constat 6 du 2026-12-18 (date à rafraîchir) est donc clos.
- Les gardes des documents servis tiennent : `cargo test -p manage_our_home_shared --lib validation::rgpd` (crochets attendus, rendu sans balisage résiduel, âge minimal, durée des journaux) — 149 tests verts sur l'arbre de cette PR.
- CGV : non applicable.

### Cookies, stockage terminal et consentement
- Inventaire relevé par `grep` sur `apps/web/src` (tableau du cadre juridique). Tous servent une fonction demandée ou la session : **pas de bandeau requis**.
- Attributs : `__Host-theme` et `__Host-return_to` en `Secure; HttpOnly; SameSite=Lax` (lus) ; `repas_personnes` `HttpOnly; SameSite=Lax` sans `Secure` explicite ; `depart_repas` posé en JavaScript (`SameSite=Lax`, de session). Cookie de session : non relu.
- Constat 9 pour l'information.

### Traceurs, tiers et transferts hors UE
- Aucun tiers sur une page vue (CSS, JS, polices servis par le binaire).
- Par action volontaire : Open Food Facts (code-barres seul), sites de recettes (URL collée), Google (connexion, Agenda), FCM (jeton d'appareil Android), services Web Push. Inchangé par le delta.
- Les mécanismes de transfert de Google et des services de notification restent des crochets (constat 1).
- Constat 4.

### Données collectées, conservation et purge
- `ingredient_links` : supprimés avec l'appartenance du membre qui les a posés (clé composite vers `group_members`, `ON DELETE CASCADE`, `0064_ingredient_links.sql:35-38`) ; la purge du compte supprime les appartenances (`jobs/account_purge.rs:338`) et le test le compte (`apps/api/tests/account_purge_flow.rs:286-287`). 1 000 liens au plus par famille (`LINKS_MAX`, `stocks/ingredient_links.rs:54`). Constats 3 et 3 bis.
- Tickets de caisse : le delta améliore la lecture (enseigne lue depuis l'URL imprimée, #1151 ; agrandissement borné, #1158) sans nouvelle colonne : `store_name` est déjà déclaré (registre ligne 6a).
- Allergies (art. 9) : inchangé ; voir constat 2.

### Emails et notifications
Non rejoué : le delta ne touche aucun gabarit (`git diff --stat 3ebc7d9..4fd0c11` ne liste rien sous `apps/api/src/email`). L'audit du 09-09 et #832/#873 restent la référence.

### Organisation — AIPD, violations, registre
- **AIPD** : constat 2.
- **Violations** : procédure et registre écrits ; adresse et emplacement à renseigner (constat 1).
- **Registre art. 30** : complet module par module après cette PR (ligne 3a) ; reste MinIO/Garage (#1117) et le staging (#1073). **DPO** : non requis a priori ; décision non retrouvée par écrit.

### Mobile, desktop et magasins
- **Desktop : non applicable** (aucun `tauri.conf.json` ni `electron-builder.*`, repris du 09-09, non rejoué).
- **Android (shell Capacitor)** : le delta ne touche pas `apps/mobile` (`git diff --stat 3ebc7d9..4fd0c11 -- apps/mobile` vide). Constat 7. iOS : non applicable.

### Accessibilité
- Delta web : `reception.rs`, `review.rs`, `item_type.rs` (pré-remplissage et recherche du type d'article, un champ caché `stock_name.{i}`), `enhance.js` (roue d'attente sur `_top`/`_parent`, #1159). Aucun nouveau contrôle visible, aucune feuille modifiée (`git diff --stat 3ebc7d9..4fd0c11 -- '*.css'` vide).
- `contrast.py --only-fail` : **0 paire déclarée sous 4,5:1**. Non mesuré : les couleurs `transparent`/`none` des boutons nus (`.pw-toggle`, `.slots button`, `.tbox .end`…), non résolubles statiquement. Couleurs hors feuilles : 23 (pages locales du shell `hors-ligne.html`, `choix-du-site.html`, écran de lancement Android, gabarit email, tests) — aucune ne bascule avec le thème, à trancher à la main.
- Sélecteur de type (#1135) : relu au 2026-12-18 (combobox complet, dégradation sans JavaScript) ; non modifié dans son markup par le delta.

## Corrections du passage du 2026-12-18
- « Seul cookie : session » : inexact. Il y a aussi les cookies de préférence et de retour listés plus haut, tous exemptés ; la conclusion (pas de bandeau) tient.
- Constat 3 : le remède « ajouter les liens à l'export » ignorait que leur exclusion est écrite dans `rgpd_flow.rs`. Requalifié en constat 3 bis (décision à prendre), la partie documentaire étant corrigée.
- Constat 7 : #666 est fermée ; le passage du 12-18 demandait de « remplir les déclarations Play (#666) avant publication » sans citer l'arbitrage de #671 (pas de Play Store), qui rend ces déclarations sans objet tant qu'il tient.

## Non vérifié

- **Tout rendu** : ordre de tabulation, focus, lecteur d'écran sur les écrans de réception et de relecture modifiés, reflow à 320 px, zoom 200 %, thème sombre. L'audit du 2026-11-15 reste la dernière mesure en rendu.
- **Production / staging** : `SECURE_COOKIES`, en-têtes, CSP servie ; journaux du staging (#1073) ; stockage Garage (#1117).
- **Cookie de session** : attributs non relus dans ce passage.
- **Mécanismes de transfert** Google / FCM / Web Push : crochets, liste DPF non consultée.
- **Purge effective** des journaux et des tickets : lue dans les documents et le code, pas exécutée.
- **Emails**, **PWA**, **`docs/terms-of-service.md`** en entier : non rouverts.
- **Droit étranger, DSA, DPO** : non qualifiés au-delà du tableau.

## Proposition

Créer `.claude/audit-conformite.md` avec : chemins réels (`apps/api/migrations/`, `apps/api/src/rgpd/export.rs`, `apps/api/tests/rgpd_flow.rs` — qui liste les tables et colonnes personnelles hors export —, `docs/registre-traitements.md`, gardes `apps/shared/src/validation/rgpd.rs`), tiers connus (Open Food Facts, Google / FCM, services Web Push, Scaleway, sites de recettes), décisions arbitrées (pas de bandeau ; service fermé aux moins de 15 ans ; AIPD avant l'ouverture publique ; 6 mois pour le journal d'audit), crochets à surveiller (`grep -rn 'à renseigner avant la mise en ligne' docs`).

Issues à ouvrir sur validation : **3 bis** (export des liens, après arbitrage), **9** (information sur les cookies et le stockage nécessaires). Le constat 7 n'appelle une issue que si le responsable veut garder trace des déclarations Play pour un éventuel changement de l'arbitrage de #671. Les constats 1 et 4 sont portés par #604, 5 par #1117, 6 par #1073, 8 par #1165 ; 2 demande une décision du responsable.
