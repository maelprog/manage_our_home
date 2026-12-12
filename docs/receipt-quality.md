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

### Cas encore mal lus

- **Match** (0/6) : le ticket est imprimé sur deux colonnes, le reçu CB à
  droite. Aucun article lu ; « MONTANT » 10,37 € (reçu CB) lu comme article ;
  total 10,84 € au lieu de 10,37 € (« Total hors avantages » pris pour le
  total) ; magasin lu « FACTURETTE PAIEMENT ». Les titres de rayon sont
  déclarés illisibles.
- **Carrefour Market** (0/8) : sous l'en-tête `Qté. P.pc/kg Montant`, la
  quantité et le prix unitaire restent dans le libellé (« FIESTA COLA 1,5L 2
  0,79 ») et la quantité vaut toujours 1 ; les deux sous-totaux de rayon
  (`*** S/Total … ***`) sont lus comme articles, d'où un écart au total de
  −15,29 €.
- **Intermarché** (8/9) : « MERCI FARINE DE BLE » n'est pas lu ; le
  magasin lu est l'adresse, l'enseigne n'étant imprimée que dans l'URL de
  pied de ticket.
- **Lidl, photo** (23/26) : les trois articles inexacts sont des libellés que
  l'OCR a mal lus (« saunon », « Croëtons », « aluminiun ») ; prix et
  quantités sont justes. La date est lue « 85.12.26 » et « 95-12-26 » ;
  en tête du ticket, l'enseigne n'est que dans le logo. Plafond de ce texte tant que l'analyseur
  ne corrige pas les libellés.

Corrections de l'analyseur prévues : #1124, #1125, #1127 ; nouvelles
enseignes : #1126.
