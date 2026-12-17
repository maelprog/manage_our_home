# Formats de tickets de caisse par enseigne

Relevé du 2026-12-17 (#1126). Il décrit, enseigne par enseigne, la mise en
page des tickets que l'analyseur (`apps/api/src/receipts/parse.rs`,
`parse_receipt`) doit lire, et le score de l'analyseur sur un cas
**synthétique** par format. Méthode du score et cliquet :
`docs/receipt-quality.md`.

## Sources, et ce qu'elles valent

Trois sources possibles par enseigne :

- **ticket de l'utilisateur** : un ticket réel, anonymisé, déjà au corpus
  (#1123) ;
- **exemple public** : une transcription ou une photo publiée, citée par
  URL ;
- **de mémoire — à confirmer** : la mise en page telle que l'auteur du
  relevé se la rappelle, sans pièce à l'appui.

Une recherche d'exemples publics (moteur de recherche, 2026-12-17 : tickets
E.Leclerc, Delhaize, jeux de données de tickets français) n'a trouvé aucune
transcription utilisable : articles de presse sur le ticket dématérialisé,
jeux de données en anglais ou en arabe. Aucune section ne cite donc d'exemple
public : hormis les trois enseignes dont l'utilisateur a fourni un ticket,
**chaque mise en page ci-dessous est de mémoire et reste à confirmer**.

Conséquence pour le banc : un cas synthétique mesure l'analyseur sur la mise
en page décrite ici, pas sur le ticket réel de l'enseigne. Un échec ne prouve
un défaut de l'analyseur que si un vrai ticket confirme la mise en page ;
c'est la première chose à faire avant d'ouvrir une issue de suivi.

## Les cas synthétiques

`apps/api/tests/fixtures/receipts/corpus/synth-<enseigne>.txt` et
`.expected.json`. Chaque `.expected.json` porte un champ `source` qui le
dit synthétique. Règles :

- adresse, téléphone, numéros de carte, de caisse et de ticket fictifs
  (`Villebourg`, des `0`) ; aucun nom de client ; l'enseigne reste, comme
  dans la procédure d'anonymisation de #1123 ;
- le texte est celui qu'une lecture propre donnerait (aucune faute d'OCR
  simulée) : le cas isole la mise en page ;
- la somme des articles attendus égale le total imprimé ; une remise
  imprimée sous un article vient en déduction de cet article ;
- le libellé attendu est le nom du produit, sans le code article qui le
  précède sur la même ligne (Picard, Action) : c'est le nom qu'il faut au
  stock.

Les vrais tickets que l'utilisateur ajoutera (originaux dans `docs/media/`
ou ailleurs) suivent la procédure d'anonymisation de
`docs/receipt-quality.md` : seul le texte anonymisé entre au corpus, sous un
nom `<enseigne>-<date>`, à côté du cas synthétique de son enseigne.

## Par enseigne

Colonnes du tableau de chaque section : **support** (papier ou e-ticket),
**colonnes** des lignes d'article, **poids** (article pesé), **remise**,
**TVA** (code imprimé par ligne et récapitulatif), **rayons** (titres de
rayon), **source**, **cas** et score (articles exacts / attendus, faux,
total, date, magasin).

### E.Leclerc

| | |
|---|---|
| Support | papier ; e-ticket dans l'application de l'enseigne |
| Colonnes | libellé, prix de la ligne, code TVA en chiffre (`1`, `2`) |
| Quantité | ligne `2 x 1,05` sous l'article |
| Poids | ligne `0,832 kg x 1,96 EUR/kg` sous l'article |
| Remise | `REMISE IMMEDIATE -0,40` sous l'article |
| TVA | code chiffre par ligne ; récapitulatif par code |
| Rayons | non |
| Après le total | `Nombre d'articles`, paiement, cagnotte « Ticket E.Leclerc » |
| Source | de mémoire — à confirmer |
| Cas | `synth-leclerc` : 5/5, 0 faux, total, date et magasin justes |

### Intermarché

| | |
|---|---|
| Support | papier, et PDF envoyé par courriel |
| Colonnes | libellé, prix suivi de `EUR` et du code TVA lettre (`A`) |
| Quantité | ligne `2 X 0,99 EUR` sous l'article |
| Poids | ligne `0,850 kg x 2,49 EUR/kg` sous l'article |
| Remise | `REMISE IMMEDIATE -0,70 EUR` sous l'article |
| TVA | lettre par ligne ; `RECAPITULATIF TVA` par code |
| Rayons | non |
| Après le total (`MONTANT DU`) | paiement, `Nombre d'articles vendus`, vignettes, fidélité, date et heure en pied |
| Source | ticket de l'utilisateur (`intermarche-2026-12-05`, PDF) pour la mise en page ; poids et remise de mémoire — à confirmer |
| Cas | `intermarche-2026-12-05` : 9/9 ; `synth-intermarche-poids` : 4/4, 0 faux, total, date et magasin justes |

### Lidl

| | |
|---|---|
| Support | papier ; e-ticket dans l'application Lidl Plus |
| Colonnes | papier : en-tête `Article P.U.EUR Qté EUR`, ligne `libellé pu qté total code` ; e-ticket : `libellé pu x qté total code` |
| Poids | ligne `1,232 kg x 1,79 EUR/kg` sous l'article, prix sur la ligne de l'article |
| Remise | `Rem <libellé>`, `Prix en baisse`, `Lidl Plus remise` sous l'article |
| TVA | codes `A`/`B` collés ou suivis de `T` (titre-restaurant) ; tableau `TVA Taux` |
| Rayons | non |
| Après le total (`A payer`) | HT, `Total éligible TR`, paiement, tableau TVA, reçu CB à la suite |
| Source | papier : ticket de l'utilisateur (`lidl-photo-2026-12-05`, photo) ; e-ticket : de mémoire — à confirmer |
| Cas | `lidl-photo-2026-12-05` : 23/26 (fautes d'OCR, voir `docs/receipt-quality.md`) ; `synth-lidl-plus` : 3/4, 0 faux, total, date et magasin justes |

### Aldi

| | |
|---|---|
| Support | papier |
| Colonnes | libellé, prix, code TVA lettre ; en-tête `EUR` |
| Quantité | `2 x 0,89` en bout de ligne de l'article, prix sur la ligne suivante |
| Poids | ligne `1,060 kg x 1,49 EUR/kg` sous l'article |
| Remise | non vue |
| TVA | lettre par ligne ; tableau `Net / TVA / Brut` |
| Rayons | non |
| Date | `Date: 22.11.26 Heure: 11:42` en pied |
| Remarque | le prix `1,78 A` seul sur sa ligne, sous `Lait entier 1L 2 x 0,89`, est signalé illisible bien que l'article soit lu juste : le score (exacts, faux, total) ne compte pas les lignes illisibles |
| Source | de mémoire — à confirmer |
| Cas | `synth-aldi` : 5/5, 0 faux, total, date et magasin justes |

### Auchan

| | |
|---|---|
| Support | papier ; e-ticket dans l'application |
| Colonnes | libellé, prix suivi de `€`, sans code TVA |
| Quantité | ligne `2 X 1,15 €` **au-dessus** de l'article |
| Poids | ligne `0,985 kg x 1,19 €/kg` sous l'article |
| Remise | `REMISE AUCHAN -0,50 €` sous l'article |
| TVA | récapitulatif en pied |
| Rayons | non |
| Total | `SOUS-TOTAL`, puis `TOTAL A PAYER (5 ARTICLES)` ; cagnotte Waaoh ensuite |
| Source | de mémoire — à confirmer |
| Cas | `synth-auchan` : 4/4, 0 faux, total, date et magasin justes |

### Carrefour (France)

Le Carrefour Market belge (`carrefour-market-2026-07-14`, colonnes `Qté.
P.pc/kg Montant`, rayons entre étoiles) est une autre mise en page, déjà au
corpus.

| | |
|---|---|
| Support | papier ; e-ticket dans l'application |
| Colonnes | libellé, prix suivi de `€`, taux de TVA en chiffres (`5`, `20`) |
| Poids | ligne `1,026 kg x 2,00 €/kg` sous l'article |
| Remise | `BON IMMEDIAT -0,30 €` sous l'article |
| TVA | taux par ligne ; tableau `Taux / HT / TVA / TTC` |
| Rayons | titres en capitales sans étoiles (`CREMERIE`, `ENTRETIEN`) |
| Source | de mémoire — à confirmer |
| Cas | `synth-carrefour-fr` : 3/4, 0 faux, total, date et magasin justes |

### Monoprix

| | |
|---|---|
| Support | papier ; e-ticket dans l'application |
| Colonnes | libellé, prix, sans code TVA |
| Quantité | ligne `2 x 2,45` sous l'article |
| Poids | **sur la ligne de l'article** : `CLEMENTINES 0,642 KG 3,49 €/KG 2,24` |
| Remise | `PROMO -0,50` sous l'article |
| TVA | récapitulatif en pied |
| Rayons | non |
| Source | de mémoire — à confirmer |
| Cas | `synth-monoprix` : 3/4, 0 faux, total, date et magasin justes |

### Franprix

| | |
|---|---|
| Support | papier |
| Colonnes | libellé, prix, code TVA lettre |
| Quantité | ligne `2 X 1,99` sous l'article |
| Poids | non vu (magasin de proximité, peu de vrac) |
| Remise | non vue |
| TVA | lettre par ligne |
| Rayons | non |
| Date | `27/11/26` (année sur deux chiffres) |
| Source | de mémoire — à confirmer |
| Cas | `synth-franprix` : 3/3, 0 faux, total, date et magasin justes |

### Casino / Géant Casino

| | |
|---|---|
| Support | papier |
| Colonnes | libellé, prix, code TVA chiffre (`1`) |
| Poids | ligne `0,612 KG A 2,85 E/KG` sous l'article (`A` pour « à », `E` pour l'euro) |
| Remise | `REMISE FIDELITE -0,60` sous l'article |
| TVA | chiffre par ligne |
| Rayons | non |
| Date | `28-11-2026` |
| Source | de mémoire — à confirmer |
| Cas | `synth-geant-casino` : 4/5, 0 faux, total, date et magasin justes |

### Picard

| | |
|---|---|
| Support | papier ; e-ticket avec le compte Picard & Moi |
| Colonnes | **code article à 6 chiffres** en tête, libellé, prix |
| Quantité | ligne `2 x 3,95` sous l'article |
| Poids | non (surgelés à l'unité) |
| Remise | `Remise Picard & Moi -0,64` sous l'article |
| TVA | une ligne de récapitulatif (5,5 %) |
| Rayons | non |
| Total | `TOTAL TTC` |
| Source | de mémoire — à confirmer |
| Cas | `synth-picard` : 0/3, 0 faux, total, date et magasin justes |

### Delhaize (Belgique)

| | |
|---|---|
| Support | papier ; e-ticket par courriel avec l'application |
| Langue | néerlandais ou français selon le magasin ; cas en néerlandais |
| Colonnes | en-tête `Omschrijving … Bedrag` ; libellé, `2 x 1,09` en ligne, prix, code TVA lettre |
| Poids | libellé seul, puis ligne `0,964 kg x 1,99 EUR/kg 1,92 A` |
| Remise | `KORTING -0,50` sous l'article |
| TVA | lettres `A` (6 %), `C` (21 %) ; tableau `BTW % Excl. BTW Incl.` |
| Rayons | non |
| Total | `TOTAAL TE BETALEN`, paiement `Bancontact` |
| Source | de mémoire — à confirmer |
| Cas | `synth-delhaize` : 4/4, 2 faux, total faux, date et magasin justes |

### Colruyt (Belgique)

| | |
|---|---|
| Support | papier |
| Langue | français ou néerlandais ; cas en français |
| Colonnes | en-tête `Article Qté Prix unit. Montant` : quantité (ou poids `1,250 kg`), prix unitaire, montant |
| Poids | dans la colonne quantité |
| Remise | non vue |
| TVA | non reprise au cas |
| Rayons | non |
| Source | de mémoire — à confirmer |
| Cas | `synth-colruyt` : 0/4, 0 faux, total, date et magasin justes |

### Action

| | |
|---|---|
| Support | papier |
| Colonnes | **code article à 7 chiffres** en tête, libellé, prix |
| Quantité | ligne `3 x 0,89` sous l'article |
| Poids | non (non alimentaire) |
| Remise | non vue |
| TVA | récapitulatif en pied (non repris au cas) |
| Rayons | non |
| Total | `TOTAL EUR`, puis `Nombre d'articles` |
| Date | `02.12.2026` |
| Source | de mémoire — à confirmer |
| Cas | `synth-action` : 0/4, 0 faux, total, date et magasin justes |

### Leroy Merlin

| | |
|---|---|
| Support | papier, et PDF envoyé par courriel |
| Colonnes | titre de rayon, libellé sur sa ligne, puis `H <EAN>` et le prix |
| Quantité | ligne `2 x 6.90 13.80` sous l'EAN |
| Mesure | article coupé : ligne `2,50 m x 1.99 EUR/m 4.98` sous l'EAN |
| Remise | non vue |
| TVA | lettre `H` devant l'EAN ; bloc `*** TVA EUR ***` |
| Rayons | titres en capitales (`ELECTRICITE-PLOMBERIE`) |
| Source | ticket de l'utilisateur (`leroy-merlin-2026-09-19`, PDF) pour la mise en page ; quantité et coupe au mètre de mémoire — à confirmer |
| Cas | `leroy-merlin-2026-09-19` : 4/4 ; `synth-leroy-merlin-coupe` : 1/2, 0 faux, total, date et magasin justes |

## Scores

Mesurés le 2026-12-17 sur la branche de #1126 (analyseur de `main`
inchangé), `cargo test -p manage_our_home --test receipt_corpus --
--nocapture` :

| | Articles exacts | Faux | Total | Date | Magasin |
|---|---|---|---|---|---|
| 6 cas réels | 55/58 | 0 | 6/6 | 5/6 | 5/6 |
| 14 cas synthétiques | 39/55 | 2 | 13/14 | 14/14 | 14/14 |
| **Corpus** | **94/113 (83,2 %)** | 2 | 19/20 | 19/20 | 19/20 |

Les cas mal lus restent au banc avec leur score réel, figé dans
`corpus/baseline.json`.

## Échecs par cause

16 articles inexacts, 2 faux articles et 1 total faux sur les cas
synthétiques, classés par cause. Chaque ligne propose une issue de suivi,
**à ouvrir après validation de l'utilisateur** et, la mise en page étant de
mémoire, après confirmation sur un vrai ticket de l'enseigne.

| # | Cause | Cas | Effet mesuré | Issue de suivi proposée |
|---|---|---|---|---|
| 1 | Code article en tête du libellé (`012345 POELEE…`, `3012345 BOUGIES…`) | `synth-picard`, `synth-action` | 7 articles : prix et quantité justes, le code reste dans le libellé | Retirer du libellé un code numérique de 6 à 7 chiffres qui l'ouvre, le garder hors du nom (référence produit) |
| 2 | En-tête de colonnes `Qté  Prix unit.  Montant` non reconnu | `synth-colruyt` | 4 articles : prix juste, quantité (ou poids) et prix unitaire laissés dans le libellé, quantité lue 1 | Reconnaître `Prix unit.` comme colonne de prix unitaire après `Qté`, et un poids `1,250 kg` dans la colonne quantité |
| 3 | Quantité ou poids imprimés sur la ligne de l'article, avant le prix (`0,99 x 2  1,98`, `0,642 KG 3,49 €/KG 2,24`) | `synth-lidl-plus`, `synth-monoprix` | 2 articles : prix juste, quantité lue 1, le détail reste dans le libellé | Lire `pu x qté` et `poids unité pu €/unité` placés entre le libellé et le prix |
| 4 | Ligne de poids écrite `0,612 KG A 2,85 E/KG` (`A` pour « x », `E` pour l'euro) | `synth-geant-casino` | 1 article : prix juste, poids non lu, ligne signalée illisible | Accepter `A` comme signe de multiplication et `E/KG` comme prix au kilo sur une ligne de poids |
| 5 | Unité au mètre (`m`, `EUR/m`) non reconnue sur une ligne de détail (`2,50 m x 1.99 EUR/m 4.98`) | `synth-leroy-merlin-coupe` | 1 article : la ligne de mesure devient l'article, quantité 1 sans unité, et le libellé `CABLE R2V 3G2,5 COUPE` est perdu. La même ligne en `kg` et `EUR/kg` se rattache au libellé, ligne EAN comprise | Reconnaître le mètre (`m`, `EUR/m`) comme unité d'une ligne de détail, au même titre que le kilo |
| 6 | Taux de TVA à deux chiffres après le prix (`1,49 € 20`) | `synth-carrefour-fr` | 1 article signalé illisible, sa remise aussi ; le total ne s'accordant plus, les titres de rayon sont signalés | Accepter un taux de TVA entier (`5`, `10`, `20`) après un prix suivi de `€` |
| 7 | Vocabulaire néerlandais (`TOTAAL TE BETALEN`, `Bancontact`, `BTW`) | `synth-delhaize` | total non lu ; 2 faux articles (le total et le paiement) ; lignes du tableau BTW signalées | Ajouter le vocabulaire néerlandais du total, du paiement et de la TVA (tickets belges) |

Hors des cas synthétiques, le seul cas réel encore mal lu est la photo Lidl
(fautes d'OCR sur trois libellés, date et magasin) : sa cause et son plafond
sont dans `docs/receipt-quality.md`.
