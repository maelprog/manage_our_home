# Qualité de lecture des tickets de caisse

Étalon de l'analyseur de tickets (`apps/api/src/receipts/parse.rs`,
`parse_receipt`) sur des tickets réels (#1123). À relancer avant et après
toute modification de l'analyseur.

```sh
cargo test -p manage_our_home --test receipt_corpus -- --nocapture
```

## Le corpus

`apps/api/tests/fixtures/receipts/corpus/` : un cas = deux fichiers.

- `<cas>.txt` : le texte que la lecture de l'API (`receipts::ocr::extract_text`)
  a tiré du ticket — `pdftotext -layout` pour un PDF qui porte son texte,
  Tesseract `fra+eng --psm 6` pour une photo —, **anonymisé**. Extraction du
  2026-12-11 avec les versions de l'image de l'API (`apps/api/Dockerfile`) :
  poppler-utils 22.12.0, Tesseract 5.3.0.
- `<cas>.expected.json` : ce que le ticket imprime — magasin (`store`), date
  (`purchased_on`), total en centimes (`total_cents`), articles (`items` :
  `label` tel qu'imprimé, `quantity`, `unit` — unité métrique d'un article
  pesé, `null` pour un compte —, `price_cents` remises de l'article
  déduites). La somme des articles égale le total.

L'attendu est le ticket, pas le texte : pour une photo, un libellé ou une
date que l'OCR a mal lus restent attendus tels qu'imprimés.

Ajouter un cas, c'est ajouter ces deux fichiers, puis sa ligne dans
`baseline.json` (le test la donne).

Les cas `synth-<enseigne>` (#1126) ne viennent pas d'un ticket : leur texte
est écrit d'après la mise en page décrite dans `docs/receipt-formats.md`, et
leur `.expected.json` le dit dans un champ `source`.

### Anonymisation

Les originaux (PDF, photo) ne sont pas versionnés. Dans le texte, chaque
donnée qui désigne le client, son paiement ou le lieu d'achat est remplacée
par une valeur de même longueur, pour que les colonnes de `pdftotext -layout`
ne bougent pas :

- nom du client, n° client, de carte de fidélité, de facture, de transaction,
  d'autorisation, cryptogramme, fin de carte bancaire, codes-barres du
  ticket, numéros de série, soldes de cagnotte et de points : des `0` (ou un
  nom fictif) ;
- adresse, ville, code postal, téléphone, SIRET et TVA du magasin : une
  adresse fictive (`Villebourg Est`, `Ville-Est`…) et des `0` ;
- banque émettrice de la carte : `BANQUE TIERCE` ;
- restent : l'enseigne, la date et l'heure d'achat, les articles, les codes
  produit (EAN, référence), les montants.

Chaque cas a été relu ; l'analyseur rend les mêmes articles, total, date et
nombre de lignes illisibles sur le texte anonymisé que sur le texte
d'origine. Le texte de certaines lignes illisibles diffère (il porte une
valeur anonymisée), et le magasin lu change quand il contenait la ville,
l'adresse ou le n° du magasin.

## Le score

Par cas :

- **articles exacts / attendus** : un article lu est exact quand son libellé
  normalisé, sa quantité, son unité et son prix égalent ceux d'un article du
  ticket. Normalisation : minuscules, accents et ligatures français repliés
  (`Crème` → `creme`, `Œufs` → `oeufs`), tout ce qui n'est ni lettre ni
  chiffre pris pour une espace, espaces resserrées.
- **faux articles** : les articles lus qui ne s'apparient à aucun article du
  ticket. Chaque article du ticket s'apparie à un seul article lu, en trois
  passes : exact, puis libellé qui contient l'autre (`FIESTA COLA 1,5L 2 0,79`
  pour `FIESTA COLA 1,5L`), puis même prix (`4 pavés de saunon` pour
  `4 pavés de saumon`). Un article apparié mais inexact n'est ni exact ni
  faux : c'est un article lu de travers. Un sous-total ou une ligne de
  paiement pris pour un article est faux, sauf s'il porte le prix d'un
  article du ticket resté sans lecture : la passe « même prix » l'apparie
  alors à cet article (lu de travers, non faux).
- **appariés inexacts** (#1154) : les articles du ticket appariés par la
  deuxième ou la troisième passe (libellé, puis prix), donc appariés moins
  exacts. Un article bien lu qui se met à être lu de travers fait baisser
  les exacts : le cliquet le voyait déjà. Sans ce compte, trois changements
  lui échappaient : une lecture fausse qui s'apparie à un article manquant,
  sans le lire juste (les faux baissent : le banc y voyait un progrès) ; un
  article manquant qui revient lu de travers (rien ne bougeait) ; un article
  lu de travers qui cesse d'être lu (rien ne bougeait). Un article du ticket qui ne s'apparie à rien
  n'est ni exact ni inexact : il manque (attendus − exacts − inexacts).
- **total**, **date** justes ; **magasin** juste quand le nom lu contient
  l'enseigne attendue normalisée (`CARREFOUR MARKET <ville>` pour
  `Carrefour Market`).

**% reconnu = articles exacts / articles attendus**, par cas et sur le corpus.

### Cliquet

`corpus/baseline.json` fige le score de chaque cas. Le test échoue :

- si un compte baisse (moins d'exacts, plus de faux, un total, une date ou un
  magasin qui devient faux), même si un autre monte ;
- si un compte monte sans rien qui baisse : relever la base dans le même
  changement (le message d'échec donne le fichier à jour) ;
- si un cas manque à la base, ou la base à un cas.

Les appariés inexacts ont leur propre cliquet (#1154), à côté de celui des
exacts et des faux, qui reste tel quel : par cas, `inexact` ne doit pas
monter, et `exact` ne doit toujours pas baisser. Pas de pondération entre les
comptes. Un article manquant qui revient lu de travers, ou une lecture
fausse qui s'apparie à lui, fait monter `inexact` : le test échoue (« the
corpus reads worse than its baseline »), même si les faux baissent. Un
article qui passe d'inexact à exact fait monter `exact` et baisser
`inexact` : la base est à relever. Un article inexact qui cesse
d'être lu ne fait que baisser `inexact` : le test demande aussi de relever la
base, et c'est la relecture de ce relèvement (des inexacts en moins sans
exacts en plus) qui le montre.

## Scores de départ

Mesurés le 2026-12-11 sur `main` (`533aa91`), analyseur inchangé :

| Cas | Articles exacts | Faux | Total | Date | Magasin |
|---|---|---|---|---|---|
| `carrefour-market-2026-07-14` (PDF, Belgique) | 0/8 | 2 | juste | juste | juste |
| `decathlon-2026-05-30` (PDF) | 5/5 | 0 | juste | juste | juste |
| `intermarche-2026-12-05` (PDF) | 8/9 | 0 | juste | juste | faux |
| `leroy-merlin-2026-09-19` (PDF) | 4/4 | 0 | juste | juste | juste |
| `lidl-photo-2026-12-05` (photo) | 23/26 | 0 | juste | faux | faux |
| `match-2026-12-09` (e-ticket PDF) | 0/6 | 1 | faux | juste | faux |
| **Corpus** | **40/58 (69,0 %)** | 3 | 5/6 | 5/6 | 3/6 |

### Depuis

- #1124 : sous un en-tête qui nomme la quantité avant le prix unitaire
  (`Qté. P.pc/kg Montant`), la quantité est lue et retirée du libellé ; les
  titres et sous-totaux de rayon entre étoiles sont écartés. Carrefour Market
  passe à 8/8, 0 faux ; corpus à 48/58 (82,8 %), 1 faux.
- #1125 : l'e-ticket Match. Une ligne `libellé  qté TVA x % pu € total €`
  lit sa quantité et son prix, le taux n'étant ni l'un ni l'autre ; une
  ligne de texte seule, sans chiffre, au-dessus d'un article est un titre de rayon,
  signalé seulement si le total ne s'accorde pas ; `Total hors avantages`
  n'est pas le total, et chaque avantage imprimé sous lui vient en
  déduction de l'article qu'il nomme ; une page sur deux colonnes (le reçu
  CB à droite, que `pdftotext -layout` garde côte à côte) est lue sans sa
  colonne de droite. Match passe à 6/6, 0 faux, total juste ; corpus à
  54/58 (93,1 %), 0 faux.
- #1127 : une ligne de politesse (`MERCI`, `A BIENTOT`, `BONNE JOURNEE`)
  n'est écartée que si elle ne porte pas de prix d'article (`MERCI FARINE DE
  BLE 0,96 EUR A` est un article) ; les lignes de vignettes (`10E=1Vignette`,
  `Total Vign.`) ne sont ni articles ni illisibles, sauf suivies d'une ligne
  de quantité. Le magasin n'est jamais une adresse (mot de voie en tête,
  code postal en tête de ligne) ni une mention de paiement (`FACTURETTE
  PAIEMENT`) ; une enseigne connue nommée dans une phrase (« dans votre
  supermarché Match de ») remplace le nom de tête qui ne la contient pas ;
  sans nom, le site du ticket (`www.intermarche-…`) le donne.
  Intermarché passe à 9/9, magasin juste ; Match, magasin juste ; corpus à
  55/58 (94,8 %), 0 faux, magasin 5/6.
- #1154 : le banc compte les appariés inexacts, analyseur inchangé. Mesuré
  le 2026-12-18 : 18 sur le corpus, dont 3 sur les cas réels (la photo
  Lidl) et 15 sur les cas synthétiques (`synth-action` 4, `synth-colruyt` 4,
  `synth-picard` 3, `synth-geant-casino`, `synth-leroy-merlin-coupe`,
  `synth-lidl-plus` et `synth-monoprix` 1 chacun). 94 exacts et 18
  inexacts sur 113 attendus : le seul article manquant est dans
  `synth-carrefour-fr`. Exacts, faux, total, date et magasin
  inchangés.
- #1151 : reliquats de #1127, #1125 et #1124. Un nom ouvert par `MERCI`
  au-dessus d'un montant seul est un article ; une ligne de vignettes
  au-dessus du décompte de l'article précédent, ou en tête avant tout nom,
  est signalée, jamais article ni magasin ; l'enseigne d'une phrase se lit
  sans sa ponctuation finale et en plusieurs mots (`Carrefour Market`,
  `AD Delhaize`), l'en-tête ne la contenant que par mots entiers ; le code
  postal se lit en minuscules (`fr35000`), le numéro de rue avec `BIS`/`TER`,
  `PARC`/`PLACE`/`ZONE` n'ouvrent une adresse qu'après un numéro ou devant
  un complément (`DE`, `D'`, `COMMERCIALE`…) ; le site se lit après
  `https://` ; une taille entre parenthèses (`MELON GALIA (800G)`) est lue
  par la reconnaissance et retirée du nom, que le banc ne mesure pas.
  Aucun cas du corpus n'imprime les formes corrigées dans l'analyseur :
  mesuré le 2026-12-18, banc inchangé (94/113 exacts, 18 inexacts,
  2 faux).

### Cas encore mal lus

- **Lidl, photo** (23/26) : les trois articles inexacts sont des libellés que
  l'OCR a mal lus (« saunon », « Croëtons », « aluminiun ») ; prix et
  quantités sont justes. La date est lue « 85.12.26 » et « 95-12-26 » ;
  en tête du ticket, l'enseigne n'est que dans le logo. Plafond de ce texte tant que l'analyseur
  ne corrige pas les libellés.

- **Cas synthétiques** (#1126) : 14 cas, un par format relevé, 39/55 ;
  corpus à 94/113 (83,2 %), 2 faux. Scores et échecs classés par cause :
  `docs/receipt-formats.md`.
