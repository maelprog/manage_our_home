# Rattacher les libellés de ticket à une catégorie — évaluation (#1129)

Rapport de mesure, sans changement de comportement en production :
`receipts::recognise` et `recipes::taxonomy` ne sont pas touchés. Suite de
#1038 ; jeu de libellés tiré du corpus de #1123.

Chiffres mesurés le 2026-12-12 sur `main` (`7d294b2`) avec la commande :

```sh
cargo test -p manage_our_home --test receipt_taxonomy -- --nocapture
```

## Méthode

### Étalon

`apps/api/tests/fixtures/receipts/taxonomy-labels.tsv` : **61 libellés
distincts**, étiquetés à la main.

- 54 viennent des six tickets réels anonymisés du corpus de #1123
  (`tests/fixtures/receipts/corpus/*.expected.json`, 58 articles dont 4
  doublons), tels que le ticket les imprime ;
- 7 viennent des deux tickets inventés de `tests/fixtures/receipts/`
  (`receipt-text.pdf`, `receipt-unreadable.pdf`).

Chaque libellé porte la ou les catégories de la taxonomie embarquée
(`data/off-categories-fr.tsv.gz`, Open Food Facts) qu'il désigne, ou `-` :
**47 libellés alimentaires, 14 « aucune »** (bricolage, sport, hygiène,
papier, un sachet à TVA 20 % non identifié). Chaque ligne donne le
libellé et sa source — le cas du corpus (enseigne et date d'achat, déjà
dans `corpus/`) ou le ticket inventé — ; ni prix, ni donnée qui désigne le
client.

Étiquetage tranché par moi, à vérifier : `PYROS B.NRJ POMME CA` lu comme une
boisson énergisante (TVA 5,5 %, 0,99 €) ; `SACHET MAOCROQUI 2` (TVA 20 %)
compté « aucune » ; `Crème fraîche fleure` (fleurette, liquide) rangé en
`en:unfermented-creams` ou `fr:cremes-fleurettes`, pas en crème épaisse ;
`Poitrine fumée` accepte `en:smoked-bacon`, `en:pork-belly` et
`en:smoked-pork-belly`.

### Score

Fonctions pures du banc `apps/api/tests/receipt_taxonomy.rs` (`judge`,
`Counts`, testées d'abord). Pour une catégorie proposée :

- **exacte** : une des catégories de l'étalon ;
- **plus large** : un ancêtre de l'une d'elles (juste, moins précise) ;
- **fausse** : toute autre catégorie — sœur, autre branche, **ou
  descendante** (plus précise que ce que l'étalon affirme) —, et toute
  catégorie pour un libellé « aucune » ;
- **manquée** : aucune catégorie pour un libellé qui en a une ;
- **aucune à raison** : aucune catégorie pour un libellé « aucune ».

**Rattachés** = exacte + plus large + fausse, sur les 61 libellés.
**Faux positifs** = fausse, sur les 61 libellés. Une « suggestion juste » est
exacte ou plus large.

La voie 1 est figée (`BASELINE` dans le banc) : le test échoue si un compte
bouge, dans un sens ou dans l'autre. Les voies 2 à 4 sont imprimées, pas
figées.

## Résultats

| Voie | Rattachés | Exacte | Plus large | Fausse | Manquée | Aucune à raison |
|---|---|---|---|---|---|---|
| 1 base (`recognise`) | 21 (34,4 %) | 18 | 2 | 1 (1,6 %) | 26 | 14 |
| 2a mots en désordre | 42 (68,9 %) | 29 | 6 | 7 (11,5 %) | 7 | 12 |
| 2b 2a + troncature / 1 faute | 42 (68,9 %) | 30 | 5 | 7 (11,5 %) | 7 | 12 |
| 2c 2b + abréviations in-sample | 41 (67,2 %) | 31 | 3 | 7 (11,5 %) | 8 | 12 |
| 4a OFF, libellé imprimé | 27 (44,3 %) | 11 | 2 | 14 (23,0 %) | 20 | 14 |
| 4a OFF, sans quantité | 29 (47,5 %) | 15 | 3 | 11 (18,0 %) | 18 | 14 |
| 4a base, sinon OFF | 32 (52,5 %) | 25 | 3 | 4 (6,6 %) | 15 | 14 |
| plafond (étalon) | 47 (77,0 %) | 47 | 0 | 0 | 0 | 14 |

Le plafond est 77,0 % : 14 libellés sur 61 ne sont pas des aliments.

### 1. Base — `recognise` actuel

| Niveau | Libellés | Exacte | Plus large | Fausse |
|---|---|---|---|---|
| `Exact` | 12 | 12 | 0 | 0 |
| `Alias` | 1 | 1 | 0 | 0 |
| `Approximate` | 8 | 5 | 2 | 1 |
| `None` | 40 | — | — | — |

21 libellés rattachés sur 61 (34,4 %), 20 justes ; 26 des 47 libellés
alimentaires restent sans catégorie. Le seul faux : `Crème fraîche fleure`
→ `en:fermented-creams` (`Approximate` : le mot tronqué `fleure` tombe, il
reste « crème fraîche », alias de la crème épaisse). Les 14 libellés non
alimentaires restent tous sans catégorie : la règle « jamais au hasard » de
#1038 tient.

Les manqués tiennent à trois causes : une marque **en tête**
(`CAR OLIVES VERTES`, `MERCI FARINE DE BLE`, `CHAB.CASSONADE`), qui n'est
jamais retirée — seuls les mots de fin le sont ; un mot **tronqué** par la
largeur du ticket (`Ravioli Ricotta épin`, `Saucisson sec pur po`,
`SIMPL MOZZARE`) ; un mot **dans le désordre** (`AOP CAR MOZZA.BUFF`).

### 2. Taxonomie interne élargie

Code d'expérience dans le banc (`Names::suggest`), appliqué seulement aux
40 libellés que la base laisse sans catégorie : les mots du libellé (nom
épelé par `recognise`, sans quantité) couvrent, **dans n'importe quel
ordre**, tous les mots d'un nom de la taxonomie ou d'un alias ; le nom le
plus long gagne ; plusieurs catégories à égalité ne donnent rien, sauf si
l'une est l'ancêtre de toutes les autres (la règle de `canonical_ingredient`).
2b lit en plus un mot inconnu comme la troncature d'un mot des noms (3
lettres au moins) ou ce mot à une faute près (5 lettres au moins).

Sur ces 40 libellés, 2b propose 21 suggestions : **15 justes** (12 exactes,
3 plus larges) et **6 fausses** :

| Libellé | Suggestion fausse | Cause |
|---|---|---|
| `SHORT PUMA TECH NOI` | `en:walnuts` | `noi` lu comme troncature de « noix » |
| `CEINTURE PORTE DOSS` | `fr:porto` | `porte` à une faute de « porto » |
| `PYROS B.NRJ POMME CA` | `en:apples` | « pomme » seul mot connu |
| `NESTLE DESSERT NOIR` | `en:desserts` | « dessert » seul mot connu |
| `Chocolat lait noiset` | `en:hazelnut-based-drinks` | « lait noisette » couvre plus de mots que « chocolat lait » |
| `ORANGE A JUS I 5/6` | `en:orange-juices` | « orange jus » en désordre : jus d'orange, pas orange à jus |

Avec le faux de la base, 7 faux sur 61 (11,5 %). Le désordre seul (2a)
apporte l'essentiel : de 21 à 42 rattachés, 21 suggestions dont 15 justes
(11 exactes, 4 plus larges) et 6 fausses. 2a se trompe sur
`LUNETTES SPIRIT NOI` (→ `en:walnuts`) et `Spé. ail & herbes` là où 2b se
trompe sur `CEINTURE PORTE DOSS` et `Chocolat lait noiset` ; les quatre
autres faux sont communs. Troncature et faute (2b) changent une suggestion
plus large en exacte (`AOP CAR MOZZA.BUFF`), en gagnent deux
(`SIMPL MOZZARE`, `Ravioli Ricotta épin`) et en perdent deux justes
(`CAR OLIVES VERTES`, `CHAB.CASSONADE` : un mot de marque se met à
ressembler à un mot des noms et crée une égalité) : même total, autant de
faux, d'autres faux.

**2c, abréviations tirées des `None` observés** (13 abréviations,
`IN_SAMPLE_ABBREVIATIONS` : `buff`, `dx`, `nrj`, `choco`, `vanill`, `po`…) :
41 rattachés, 7 faux. Mesure **in-sample** — les abréviations sont tirées
des libellés mêmes qu'elles notent — : c'est un plafond optimiste, et il
n'apporte rien au total (deux plus larges deviennent exactes, une juste se
perd : `dx` → « doux » met à égalité « beurre doux » et « beurre moulé »).
Étendre la table d'abréviations ligne à ligne ne paie pas sur ce jeu.

### 3. Autres taxonomies de l'appli

- **`stocks::shelf_life`** n'est pas un rattachement : il lit une catégorie
  OFF déjà trouvée et propose une durée pour 25 catégories. Sur l'étalon,
  la catégorie juste donnerait une durée pour **16 libellés** sur 61 ; la
  base en donne 6, 2b 13, toutes égales à celle de la catégorie juste ;
  OFF (sans quantité) en donne 12, dont 8 justes. Il profite de toute voie
  qui rattache mieux ; il n'en est pas une.
- **Catégories de budget** (`budget/categories.rs`) : propres à chaque
  foyer (nom libre, UUID), aucune liste commune. Aucun rattachement
  libellé → catégorie de budget ne se mesure hors ligne. Ce qui se mesure :
  les **14 libellés non alimentaires** (23 % de l'étalon) n'ont de
  catégorie que de ce côté-là, et 9 d'entre eux viennent de deux tickets
  entièrement non alimentaires (Decathlon, Leroy Merlin), où une catégorie
  par **ticket** (par enseigne) suffirait.
- **Catégorie libre d'une ligne de stock** (`receipts/import.rs`) : texte
  saisi par le membre, aucune donnée dans le dépôt, aucune base déployée :
  rien à mesurer.

Un second rattachement libellé → catégorie de budget serait distinct de
celui des recettes : il n'a pas la même cible (une liste du foyer, pas OFF),
il couvre le non-alimentaire, et il s'apprendrait des imports passés du
foyer (dernière catégorie choisie pour ce libellé ou cette enseigne). C'est
un autre sujet que la taxonomie ; proposé en issue ci-dessous.

### 4. Open Food Facts

#### a. Recherche par texte

Mesure par `apps/api/data/measure_off_search.py`, lancé à la main le
2026-12-12, résultats figés dans
`tests/fixtures/receipts/taxonomy-off-search.tsv` et notés hors ligne par le
banc (aucun appel externe en test ni en CI). Par libellé, deux requêtes :
le libellé imprimé, et le libellé sans ses mots qui portent un chiffre.
Catégorie retenue : la plus profonde, connue de la taxonomie embarquée, du
premier des cinq premiers produits qui en a.

Conditions de la mesure : le libellé seul (ni magasin, ni date, ni prix,
ni compte) ; 6 s entre deux requêtes (10/min) ; `User-Agent` de
l'application, `manage_our_home/0.1.0 (+https://github.com/maelprog/manage_our_home)`.
La documentation de l'API
(`openfoodfacts.github.io/openfoodfacts-server/api/`, lue le 2026-12-12)
fixe **10 requêtes/min/IP pour la recherche** (15 pour la lecture d'un
produit) et demande un `User-Agent` `AppName/Version (ContactEmail)` ; elle
indique que la recherche plein texte n'est pas dans l'API v2 mais dans
Search-a-licious.

**Écart à cette demande** : l'en-tête envoyé nomme l'application et sa
version, mais pointe vers le dépôt au lieu d'une adresse de contact. C'est
celui du scan (`stocks/openfoodfacts.rs`) ; l'import de recettes envoie le
même, la mention `recipe import` en plus, vers le même dépôt. Les deux
restent ainsi tant que l'adresse de contact dédiée, publiée sous
pseudonyme, n'est pas choisie : le test
`the_user_agents_carry_the_contact_address_once_it_is_filled` impose d'y
mettre cette adresse le jour où la politique de confidentialité la porte.
L'écart relève de #604 (pseudonymiser l'éditeur partout, en-têtes sortants
compris) ; la mesure ne l'a pas corrigé, et n'y ajoute aucune donnée
personnelle. Constat du 2026-12-12 : `/cgi/search.pl` répond **503,
« Page accessible to users with an Open Food Facts account »** à un client
anonyme ; la mesure a donc utilisé `search.openfoodfacts.org` (Search-a-
licious), dont la page de l'API ne donne pas de limite propre.

Résultats (sans quantité) : 29 rattachés (47,5 %), **11 faux (18,0 %)**.
Le libellé imprimé fait pire (14 faux) : `LAIT DEMI ECREME 1L` y donne des
penne. La recherche est un ET de tous les mots : **33 des 61 libellés
imprimés n'ont aucun résultat** (30 sans leurs quantités) (abréviations, marques de distributeur,
troncatures : `CAR OLIVES VERTES`, `Saucisson sec pur po`,
`Butternut vrac`).

Les 11 faux se répartissent ainsi (lecture de ma part) :

- 3 catégories **plus précises** que l'étalon, probablement justes mais
  non vérifiables sur le libellé (`en:smoked-salmons-from-farming`,
  `en:refrigerated-chocolate-creamy-puddings`,
  `en:grated-emmentaler`) ;
- 7 catégories d'un **autre axe** — mode de conservation ou de vente —
  qui ne sont pas des ancêtres de la catégorie juste dans la taxonomie
  (`en:uht-milks` pour du lait demi-écrémé, `en:fresh-apples`,
  `en:fresh-vegetables`, `en:frozen-fishes`, `en:uht-creams`,
  `en:refrigerated-creamy-puddings`, `en:canned-pineapples-in-juice`) ;
- 1 vraiment fausse (`Chocolat lait noiset` → `en:biscuits`).

Le premier produit trouvé n'est pas le produit acheté : ses catégories
portent ses particularités (élevage, UHT, surgelé), que le libellé n'affirme
pas.

**Combinée** (base, sinon OFF) : 32 rattachés (52,5 %), 4 faux (6,6 %),
11 libellés de plus que la base pour 3 faux de plus.

**Débit** : 10 requêtes/min par IP pour tout le serveur. Un ticket de
30 articles dont 20 sans catégorie, c'est 2 minutes d'attente pour un seul
import, et un foyer qui importe en même temps qu'un autre double l'attente :
incompatible avec une revue d'import synchrone.

**RGPD** : le libellé d'un article acheté par le foyer part chez un tiers
(Open Food Facts, association française, hébergement en France). Un libellé
seul n'identifie personne, mais la suite des requêtes depuis l'IP du serveur
reconstitue des paniers. Si cette voie était retenue : ligne au registre
(`docs/registre-traitements.md`, destinataire Open Food Facts, finalité,
données : libellés d'articles), mention dans la politique de
confidentialité, analyse dans l'AIPD (`docs/aipd.md`), envoi depuis le
serveur seulement. Elle n'est pas retenue.

#### b. Export hors ligne

Tailles relevées le 2026-12-12 (en-têtes HTTP) :

| Fichier | Taille |
|---|---|
| `en.openfoodfacts.org.products.csv.gz` | 1,56 Go |
| `fr.openfoodfacts.org.products.csv.gz` | 1,40 Go |
| `openfoodfacts-products.jsonl.gz` | 14,0 Go |
| `food.parquet` (Hugging Face) | 7,83 Go |

Mis à jour chaque jour (dernière modification 2026-12-11). Licence ODbL :
attribution à Open Food Facts avec un lien, partage à l'identique de toute
base dérivée. Non mesuré séparément : l'export contient les mêmes produits
que la recherche ; une recherche locale aurait un autre classement, mais le
défaut de fond resterait — le premier produit trouvé n'est pas celui du
ticket, et ses catégories en disent plus que le libellé. Coût : plusieurs Go
à télécharger, indexer et rafraîchir, pour un binaire qui embarque
aujourd'hui une taxonomie de 205 Ko compressée. Écarté.

**Aucun taux n'est donné pour 4b**, et la voie n'a pas de ligne au tableau
des résultats : la mesurer aurait demandé de télécharger et d'indexer
l'export, puis d'y écrire un classement propre, pour une voie écartée sur
son coût et sur un défaut qui ne dépend pas du classement. Les taux de 4a
n'en sont pas une estimation : un autre classement donne d'autres premiers
produits.

#### c. Code-barres imprimé

Sur les 58 articles du corpus, **4 portent un EAN** sur le ticket, tous sur
le ticket Leroy Merlin (bricolage, absent d'Open Food Facts) ; **aucun
article alimentaire** n'en porte. Le rattachement par code-barres existe
déjà pour le scan (`stocks/openfoodfacts.rs`) ; pour les tickets, il ne
servirait aujourd'hui à aucun article de l'étalon. Écarté.

## Recommandation

**Voie retenue : 2a, la correspondance en désordre sur la taxonomie
interne, comme suggestion à confirmer (confiance basse), après la base.**
Mesuré sur l'étalon : 42 libellés rattachés sur 61 (68,9 %, contre 34,4 %),
35 justes, **7 faux (11,5 %, contre 1,6 %)** ; parmi les 40 libellés que la
base laisse vides, 21 suggestions dont 15 justes (71 %). Coût : aucun appel
externe, aucune donnée nouvelle, un index des mots des noms en mémoire.

Conditions pour limiter les faux, à intégrer à l'implémentation :

- une suggestion qui ne couvre qu'**un seul mot** du libellé (`POMME`,
  `DESSERT`) quand le libellé en a trois ou plus explique au moins 2 des
  6 faux suggérés : exiger au moins deux mots couverts, à mesurer ;
- la troncature / la faute (2b) n'ajoute rien au total et déplace des
  justes en faux : à ne pas implémenter tel quel ; la troncature du
  **dernier** mot seulement (largeur du ticket) est à mesurer à part ;
- le niveau de confiance reste distinct (`Suggestion`), jamais confondu
  avec `Exact`/`Alias`/`Approximate`, et la revue d'import le montre comme
  à confirmer.

**Voies écartées** :

- 2c, étendre la table d'abréviations depuis les libellés observés : rien
  gagné sur ce jeu, même mesuré in-sample ;
- 4a, recherche OFF : 18,0 % de faux seule, 6,6 % en complément pour 11
  libellés de plus, un débit de 10/min incompatible avec un import, et un
  transfert de données à un tiers ;
- 4b, export OFF : plusieurs Go, même défaut que 4a (non mesuré, voir 4b) ;
- 4c, code-barres : aucun article alimentaire de l'étalon n'en imprime.

**Issues d'implémentation proposées** (1 et 2 faites par #1138, voir
plus bas ; 3 et 4 reprises dans le découpage de #1157) :

1. `feat(receipts)` : niveau `Suggestion` dans `recognise` — mots en
   désordre sur les noms de la taxonomie et des alias, au moins deux mots
   couverts, égalité → aucune ou l'ancêtre commun ; le banc
   `receipt_taxonomy` passe la voie 2 de l'expérience au code et relève
   `BASELINE`.
2. `feat(receipts)` : la revue d'import affiche une suggestion comme « à
   confirmer », distincte d'une catégorie reconnue.
3. `test(receipts)` : agrandir l'étalon (nouveaux tickets du corpus), seul
   moyen de confirmer les taux ci-dessus sur plus de 61 libellés.
4. `feat(budget)` : catégorie de budget proposée à l'import d'après la
   dernière choisie pour la même enseigne ou le même libellé dans le foyer
   (couvre le non-alimentaire, hors taxonomie).

## Suite : le niveau `Suggestion` (#1138)

La voie 2a est passée dans `recognise` (`Confidence::Suggestion`) avec
le minimum recommandé, `SUGGESTION_MIN_WORDS` = 2 : la suggestion est la
catégorie du plus long nom d'au moins deux mots dont le libellé contient
tous les mots, dans n'importe quel ordre. Si plusieurs catégories ont un
nom de cette longueur, la suggestion est celle dont toutes les autres
descendent, sinon il n'y en a pas. Le banc fige désormais `recognise`
entier, ses suggestions comprises (`BASELINE`).

Mesuré sur l'étalon après ce changement (même commande) :

| Voie | Rattachés | Exacte | Plus large | Fausse | Manquée | Aucune à raison |
|---|---|---|---|---|---|---|
| 1 base (sans `Suggestion`) | 21 (34,4 %) | 18 | 2 | 1 (1,6 %) | 26 | 14 |
| 2a sans minimum (expérience) | 42 (68,9 %) | 29 | 6 | 7 (11,5 %) | 7 | 12 |
| 2a `recognise`, au moins 2 mots | 30 (49,2 %) | 24 | 4 | 2 (3,3 %) | 17 | 14 |

Sur les 40 libellés que la base laisse vides, le minimum de deux mots
ramène les suggestions de 21 (15 justes, 6 fausses) à **9 : 8 justes
(6 exactes, 2 plus larges) et 1 fausse**, `ORANGE A JUS I 5/6` →
`en:orange-juices`. Les 14 libellés non alimentaires restent sans
catégorie. Le minimum écarte 5 des 6 fausses suggestions
(`PYROS B.NRJ POMME CA`, `NESTLE DESSERT NOIR`, `Spé. ail & herbes`, et
`SHORT PUMA TECH NOI` et `LUNETTES SPIRIT NOI` → `en:walnuts`), mais aussi
7 justes qui ne tenaient qu'à un mot : 5 exactes (`FIESTA COLA 1,5L`,
`CHAB.CASSONADE P.CAN`, `Dos de cabillaud MSC`, `Avocat mûr à point`,
`SALADE BATAVIA`) et 2 plus larges (`AOP CAR MOZZA.BUFF`,
`VOLAE 4 OEUFS BIO G/`).

## Décision et découpage (#1157)

Décision du 2026-12-18 : **voie 2a avec au moins deux mots couverts**,
celle que #1138 a mise en production. Les totaux de chaque voie sont ceux
des tableaux ci-dessus (relevé le 2026-12-19, même commande). Seul le
niveau d'un libellé a changé depuis : `MELON GALIA (800G)` passe de
`Approximate` à `Exact` par #1151, même catégorie juste ; le tableau par
niveau de la section 1, daté du 2026-12-12, compte encore 12 `Exact` et 8
`Approximate` (13 et 7 aujourd'hui).

Reste à faire, en issues de la taille d'une PR :

1. `test(receipts)` : agrandir l'étalon avec les libellés des tickets
   **réels** entrés au corpus depuis #1129, et pour un ticket photographié
   le texte que l'OCR lit à côté du libellé imprimé ; relever `BASELINE` et
   reprendre les taux de ce rapport. Les cas `synth-*` du corpus sont
   écrits de mémoire : ils n'entrent pas dans l'étalon, qui mesurerait
   alors ce que leur auteur a imaginé. À ouvrir quand un ticket réel
   s'ajoute (#1152, #1153 en demandent).
2. `test(receipts)` : mesurer dans le banc la troncature du **dernier** mot
   seulement (largeur du ticket), par-dessus 2a à deux mots : suggestions
   gagnées, justes perdues, faux ajoutés. Le passage dans `recognise`
   serait une issue de plus, si la mesure le justifie.
3. `feat(budget)` : catégorie de budget proposée à l'import, d'après la
   dernière choisie dans le foyer pour la même enseigne ou le même libellé
   (proposition 4 ci-dessus). Hors taxonomie, elle couvre les 14 libellés
   non alimentaires ; à cadrer à part.

Les corrections de #1129 relevées avec la décision :

- seuils de `Names::candidates` (3 lettres pour une troncature, 5 pour une
  faute) : testés ;
- légende du détail par libellé : corrigée par #1138, elle nomme les voies
  dans l'ordre des colonnes ;
- `User-Agent` de la recherche OFF : écart dit en 4a, en-tête inchangé ;
- voie 4b : sans taux, et le rapport dit pourquoi (4b) ;
- `label_words` rendait un mot vide pour `Croûtons à l'ail pou` (l'article
  `l`, lu seul, ne laisse rien) : corrigé, sans effet sur les comptes, un
  mot vide ne couvrant aucun nom.

## Limites

- 61 libellés, six tickets réels : un libellé de plus change un taux de
  1,6 point. Les taux sont des ordres de grandeur.
- L'étalon est l'œuvre d'une seule personne ; quelques étiquettes sont des
  lectures (voir Méthode).
- La recherche OFF a été interrogée une fois : ses résultats varient avec
  la base ; le fichier figé le dit (date de la mesure).
- Les libellés Lidl sont ceux imprimés, pas ceux que l'OCR lit ; sur le
  texte lu (`saunon`, `Croëtons`), la voie 2b aurait plus d'occasions de
  servir, non mesuré ici.
