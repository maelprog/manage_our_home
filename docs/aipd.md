# Analyse d'impact relative à la protection des données — Manage Our Home

AIPD au titre de l'article 35 du RGPD, suivant la trame de la CNIL :
contexte, principes fondamentaux, risques, validation. Rédigée le
2026-10-02 (#143), relue contre `docs/registre-traitements.md` (mis à jour
le 2026-09-28) et le code de `main` à cette date ; sous-traitant email et
transferts mis à jour le 2026-10-04 (Scaleway remplace Mailjet, #328) ;
état de TLS mis à jour le 2026-10-05 (#327) ; responsable désigné par un
pseudonyme le 2026-10-09 (#379) ; mesure 5 (chiffrement du volume)
retenue le 2026-10-10 (#380) ; photo de profil prise en compte le
2026-10-23 (#467) ; allergies alimentaires d'un membre prises en compte le
2026-11-14 (#817).

**Statut : projet.** L'analyse est rédigée ; la conclusion (dernière
section) est une **proposition**, qui ne vaut décision qu'une fois relue et
signée par le responsable de traitement. Arbitrage du 2026-10-02 : l'AIPD
est menée **avant l'ouverture publique**.

## 1. Faut-il une AIPD ?

La CNIL retient neuf critères, tirés des lignes directrices du CEPD ; un
traitement qui en réunit au moins deux requiert en principe une AIPD.

| Critère | Ici | Pourquoi |
|---|---|---|
| Évaluation ou notation | non | Les suggestions de recettes sont un tri par règles sur le contenu du groupe (`apps/api/src/recipes/suggestions.rs`), pas une évaluation de personnes |
| Décision automatique avec effet juridique | non | Aucune |
| Surveillance systématique | non | Aucune journalisation des connexions, aucune géolocalisation |
| Données sensibles ou à caractère hautement personnel | **oui** | Un champ en nomme une depuis #817 : les allergies alimentaires d'un membre (`user_allergies`), donnée de santé, saisies par le membre lui-même sur son consentement explicite (section 4, « Allergies alimentaires »). Le texte libre (`events.title`, `events.description`, `messages.content`, recettes, liste de courses) et les pièces jointes (PNG, JPEG, WebP, **PDF**, vidéo MP4 et WebM, 20 Mio au plus ; pour une image, le serveur garde en plus une miniature dérivée, un JPEG de 400 px au plus sur son grand côté, #774) en recevront : un rendez-vous médical, une ordonnance, un régime révélant une conviction. La messagerie est une correspondance privée. La photo de profil (#467) est la photo d'une personne, parfois d'un mineur : elle n'est pas une donnée biométrique au sens de l'art. 4(14) — aucun traitement technique n'en tire de quoi identifier quelqu'un —, mais elle révèle un visage, et parfois un lieu ou une appartenance. Le serveur n'en garde qu'un carré de 256 px ré-encodé, sans métadonnées (ni position GPS, ni date, ni appareil), servi au titulaire et aux membres d'un groupe commun seulement |
| Collecte à grande échelle | pas aujourd'hui | Cible de premier déploiement : 10 à 15 familles (`docs/v2-deployment.md`). Le critère se réévalue si le service est ouvert largement |
| Croisement de données | non | Seul l'import iCal fait entrer des données d'ailleurs, à l'initiative d'un membre, sans croisement |
| Personnes vulnérables | **oui** | Des mineurs de 15 à 17 ans peuvent ouvrir un compte (arbitrage du 2026-09-19, #137), et le contenu d'un foyer parle d'enfants plus jeunes |
| Usage innovant | non | Application web classique ; aucun système d'IA |
| Exclusion du bénéfice d'un droit ou d'un contrat | non | Aucune |

**Deux critères sont réunis.** Ni la liste des traitements pour lesquels une
AIPD est requise (délibération CNIL n° 2018-327) ni celle des traitements
qui en sont dispensés (délibération n° 2019-118), consultées le 2026-10-02,
ne nomment un type de traitement qui corresponde à celui-ci ; la seconde
rappelle qu'en cas de doute, l'AIPD est recommandée.

## 2. Contexte

**Le traitement.** Une application de gestion du foyer — agenda partagé,
stocks, recettes, liste de courses, budget, messagerie — organisée en
groupes familiaux étanches les uns aux autres. Le détail des données, des
finalités, des bases légales, des durées et des destinataires, catégorie par
catégorie, est dans `docs/registre-traitements.md` ; cette analyse ne le
recopie pas.

**Le responsable de traitement** est une personne physique, seule à
développer et à exploiter le service, sans délégué à la protection des
données. Il n'est pas requis (art. 37(1)) : le responsable n'est pas un
organisme public, ses activités de base ne consistent ni en un suivi
régulier et systématique des personnes à grande échelle, ni en un
traitement **à grande échelle** de catégories particulières de données —
celles qui arrivent ici le font par la bande, sauf les allergies
alimentaires (#817), que le membre déclare de lui-même pour adapter les
recettes, et le service n'est pas à grande échelle (section 1).

**Les supports.**
- Le service, prévu sur un VPS loué à un hébergeur tiers, sous-traitant
  pour l'infrastructure (#440) : `api`, `web`, Postgres et MinIO (pièces
  jointes, tickets de caisse) sur un cluster k3s exploité par le responsable
  (`docs/v2-deployment.md` #1). Rien n'est déployé à ce jour.
- Scaleway (Scaleway Object Storage, région `fr-par`), sous-traitant pour
  les sauvegardes continues de la base, conservées 30 jours (#433), qui
  commencent avec le cluster.
- Scaleway (Scaleway Transactional Email), sous-traitant pour les emails
  transactionnels (adresse, objet, corps), traités dans l'UE.
- Google, pour la connexion avec Google et, le cas échéant, l'hébergement
  d'un flux iCal importé.
- Les services de notification des navigateurs, qui reçoivent à chaque
  rappel par notification un message dont la seule charge utile,
  l'identifiant opaque de l'entrée du centre de notifications, est
  chiffrée pour le navigateur (#862).
- Google, par Firebase Cloud Messaging, pour les téléphones de
  l'application Android (#1003) : à chaque changement de l'agenda, alerte
  de plafond du budget ou récapitulatif des articles bientôt périmés, un
  message par appareil portant le jeton de l'appareil, le type du message
  et les identifiants opaques des entrées du centre de notifications. Cette
  charge n'est **pas** chiffrée pour l'appareil : Google peut la lire. Les
  rappels d'événements n'y passent pas, l'application les programme sur le
  téléphone (#668).
- Le navigateur de chaque membre.

**La lecture des tickets de caisse** (#1036 à #1042) se fait sur le
serveur, dans le processus `api` : Tesseract pour une image, poppler pour
un PDF, lancés sans shell, sans environnement, sans accès au réseau (filtre
seccomp) et bornés en mémoire, en durée et en sortie
(`apps/api/src/receipts/ocr.rs`). Aucun service extérieur ne voit le
ticket ; s'il en passait un, ce serait un nouveau traitement, et cette
analyse serait à reprendre.

## 3. Principes fondamentaux

| Principe | Où il est tenu | Ce qui reste ouvert |
|---|---|---|
| Finalités déterminées | Une par catégorie, registre | — |
| Bases légales | Registre ; exécution du contrat pour l'essentiel ; consentement explicite pour les allergies (art. 9(2)(a)), retirable par « tout effacer » (#817) | — |
| Minimisation | Une allergie n'est qu'une catégorie d'aliment, sans gravité ni texte libre, partagée famille par famille au choix du membre, `private` par défaut (#817) ; pas de date de naissance (déclaration d'âge seule), pas de téléphone, pas d'adresse, pas d'IP ni d'user-agent en base ; photo de profil facultative, réduite à 256 px et privée de ses métadonnées avant d'être stockée (#467) ; du ticket de caisse, seuls l'enseigne et la date d'achat lues restent en base, le texte lu n'est ni conservé ni journalisé, et le fichier ne reste que 24 h s'il n'est pas importé, part à l'import s'il ne va qu'au stock, et, importé au budget, reste comme justificatif tant qu'une dépense le désigne et part avec la dernière (#1045), ou 30 jours après son import s'il n'en a donné aucune (#1042) | — |
| Durées de conservation | Purge du compte, purge horaire de conservation (#138, #139, #256 ; tickets de caisse : #1042) | — |
| Information | `docs/privacy-policy.md`, notice de l'art. 14 dans l'email d'invitation | Pseudonyme et contact du responsable encore à renseigner (`docs/v2-deployment.md` #16) ; un pseudonyme plutôt que le nom civil, risque résiduel au regard de l'art. 13(1)(a) décrit au registre, à valider (#379) |
| Droits d'accès et de portabilité | `GET /account/export` | — |
| Effacement | `POST /account/delete`, purge à 30 jours ; le contenu partagé reste au groupe, anonymisé (CGU, « Vos contenus ») | — |
| Rectification, opposition, limitation | Écrans de compte, ou adresse de contact | Même réserve que l'information |
| Sous-traitance (art. 28) | Scaleway, DPA du fournisseur accepté depuis la console ; Google pour Firebase Cloud Messaging (#1003), choisi par le responsable | Version opposable à établir pour Scaleway, cadre contractuel de Firebase Cloud Messaging à établir (`docs/v2-deployment.md` #18) |
| Transferts hors UE | Aucun voulu ; aucun pour les emails (Scaleway déclare traiter le service dans l'UE, registre) | Mécanismes à établir pour Google et les services de notification (#18) |

## 4. Risques

Échelle de la CNIL : négligeable, limitée, importante, maximale. Les
**sources de risque** retenues : un attaquant externe visant le serveur ou
un compte ; un membre d'un groupe qui outrepasse ses droits ; le
responsable lui-même (accès total au serveur et aux clés) ; une erreur
d'exploitation ; un sous-traitant.

### Accès illégitime aux données

**Impacts.** Révélation d'une donnée de santé, d'une correspondance privée,
de l'emploi du temps d'un foyer (absences comprises), de données de
mineurs. **Gravité : importante.**

**Mesures existantes.** Isolation entre familles par la base (Row-Level
Security forcée sur chaque table rattachée à un groupe) ; trois colonnes
chiffrées par `pgcrypto`, chacune avec sa clé (`messages.content`, jeton
de rafraîchissement Google, URL de flux iCal) ; mots de passe hachés
argon2 ; cookie de session `HttpOnly`, `Secure`, `SameSite=Lax`, préfixé
`__Host-` derrière `SECURE_COOKIES` (#224), session de 30 jours au plus et
close après 7 jours sans activité ; les quatre jetons porteurs (session,
invitation, réinitialisation, vérification d'adresse) stockés par leur
seule empreinte SHA-256 (`token_hash`, #222 pour la session, #335 pour les
trois autres) ; limitation des
essais de mot de passe ; politique de sécurité du contenu ; `cargo audit`
en CI ; journal d'audit des actions sensibles ; la photo de profil n'est
servie qu'au titulaire et aux membres d'un groupe qu'il partage, contrôle
écrit dans la requête comme celui de la fiche d'un membre (#466), et par
l'API elle-même, sans lien vers le stockage hors export — l'export de
l'art. 15 et 20 en remet un, présigné et valable 5 minutes (#467) ; le
fichier d'un ticket de caisse n'est servi à personne, sinon par ce même
export, au seul membre qui l'a envoyé (#1042).

**Ce qui reste exposé.**
- Les pièces jointes, les tickets de caisse (qui peuvent porter les
  derniers chiffres d'une carte bancaire ou un numéro de fidélité), les
  photos de profil et tout le texte libre hors
  messagerie ne sont pas chiffrés au repos par l'application. Le chiffrement du volume (mesure 5,
  retenue) les couvrira contre le vol du support, pas sur le serveur en
  marche.
- Les jetons porteurs ne sont plus en base que par leur empreinte (#222,
  #335), mais ils circulent en clair hors de la base : dans le cookie du
  navigateur pour la session, dans l'e-mail pour les trois autres. Qui lit
  la boîte de l'invité ou du titulaire, ou les messages chez le
  sous-traitant e-mail, tient un jeton utilisable : une invitation
  (7 jours) fait entrer n'importe quel compte dans le groupe, l'adresse
  invitée n'étant pas vérifiée à l'acceptation ; une réinitialisation (1 h)
  donne le compte ; une vérification (24 h) valide une adresse sans la
  posséder.
- Les clés de chiffrement sont des variables d'environnement du processus
  `api` : qui prend le serveur prend les clés.
- TLS est configuré (`docs/v2-deployment.md` #2, depuis #141) : Caddy
  obtient et renouvelle le certificat dès que le nom de domaine public est
  donné à `SITE_ADDRESS` ; sans lui, la pile reste en HTTP simple. Il ne
  protège donc rien avant le serveur de production (#1) et ce réglage. Les
  secrets ne passent pas encore par Sealed Secrets (#15).

**Vraisemblance : limitée**, une fois TLS en place ; **importante** sans lui.

### Allergies alimentaires (#817)

**Impacts.** Révélation d'une donnée de santé d'un membre à sa famille ou
à un tiers. **Gravité : importante.**

**Mesures existantes.** L'allergie appartient au membre, pas à une
famille : ses lignes (`user_allergies`, `allergy_sharing`,
`user_dislikes`) sont sous une politique RLS forcée qui ne laisse lire et
écrire que leur titulaire, quel que soit son rôle dans une famille
(migration 0057). Ce qu'un autre membre en apprend passe par trois
fonctions de la base, recalculées à chaque lecture, sans copie : rien pour
`private` (le défaut), un booléen « au moins un membre est allergique »
pour `anonymous`, le nom et la catégorie pour `public` ; elles ne
répondent qu'à un membre de la famille, pour cette famille. La catégorie
d'une allergie anonyme ne sert qu'au calcul du serveur et n'est jamais
renvoyée. Ni le journal d'audit, ni les journaux techniques, ni une
notification ne portent une allergie ou un niveau de partage ; la
catégorie passe dans le corps des requêtes, jamais dans une adresse
qu'un journal d'accès garderait. Quitter une famille supprime les niveaux
de partage qui y étaient posés ; « tout effacer », la purge du compte et
l'export (art. 15, 20) couvrent ces tables.

**Ce qui reste exposé.**
- **Inférence dans une famille de deux membres** : l'indication anonyme
  « un membre est allergique » désigne l'autre membre à celui qui sait ne
  pas l'être.
- **Inférence par les propositions** : une recette écartée des
  propositions de la famille pour une allergie anonyme (#818) laisse
  deviner la catégorie d'aliment, par élimination, à qui compare les
  recettes proposées et celles qui ne le sont pas.
- Comme le reste des données, les allergies ne sont pas chiffrées au
  repos par l'application, et le responsable, qui a accès au serveur, peut
  les lire.

**Vraisemblance : limitée.**

### Modification non désirée des données

**Impacts.** Un rendez-vous déplacé ou supprimé, un message altéré : des
conséquences pratiques pour le foyer, rarement durables. **Gravité :
limitée.**

**Mesures existantes.** Les mêmes contrôles d'accès ; permissions par rôle
dans le groupe ; journal d'audit des actions d'administration.
**Vraisemblance : limitée.**

### Disparition des données

**Impacts.** Perte de l'agenda, des messages et des pièces jointes d'un
foyer, sans recours. **Gravité : importante.**

**Mesures existantes.** Aucune sauvegarde n'est en place : Postgres et
MinIO chiffrés et restauration éprouvée sont deux items bloquants non faits
(`docs/v2-deployment.md` #8 et #9). **Vraisemblance : importante** tant
qu'ils ne le sont pas.

## 5. Plan d'action

Mesures à mettre en place **avant l'ouverture publique**, déjà portées par
le suivi de déploiement :

1. Sauvegardes chiffrées de Postgres et de MinIO, restauration éprouvée au
   même point (`docs/v2-deployment.md` #8, #9).
2. TLS en production — configuré (#2), à activer sur le serveur (#1) en
   y donnant le nom de domaine — et secrets via Sealed Secrets (#15).
3. Supervision et journaux consultables (#12, #13), sans quoi une violation
   peut passer inaperçue.
4. Pseudonyme du responsable, contact, sous-traitant et transferts (#16, #18) ;
   risque résiduel du pseudonyme au regard de l'art. 13(1)(a) : registre,
   « Pseudonyme du responsable », à valider (#379).

Mesures **proposées** par cette analyse :

5. Chiffrer le volume qui porte les données de MinIO et de Postgres sur le
   serveur, ce qui couvre les pièces jointes et le texte libre en cas de vol
   du support (pas en cas d'intrusion sur le serveur en marche) —
   **retenue** (arbitrage du 2026-10-05, #380) : `docs/v2-deployment.md`
   #20, à faire avant l'ouverture publique, avec la gestion de la clé et
   l'effet sur les sauvegardes, qui restent à chiffrer à part (#8).
6. Ne stocker qu'une empreinte de chaque jeton porteur, pour qu'une copie
   de la base ne suffise plus à prendre une session, un compte ou une place
   dans un groupe — **réalisée** : la session depuis #222, l'invitation, la
   réinitialisation et la vérification d'adresse depuis #335.

La procédure en cas de violation et le registre des violations sont posés
par la même issue (`docs/procedure-violation.md`,
`docs/registre-violations.md`).

**Avis des personnes concernées** (art. 35(9)) : non recueilli ; le
service n'est pas ouvert.

## 6. Données de connexion — décret n° 2021-1362

Aucune donnée de connexion n'est conservée en clair : ni IP ni user-agent
en base. L'adresse IP d'une tentative de connexion n'y entre que
pseudonymisée (empreinte HMAC sous une clé que la base ne contient pas),
le temps de la limitation des essais : 30 minutes au plus après la première
tentative, plus l'heure de la purge (registre, ligne 1d). Pseudonymisée,
elle reste une donnée personnelle. Le minimum d'un an du décret
n° 2021-1362 a été **écarté** : il vise les hébergeurs et les services de
communication au public, pas une application familiale portée par une
personne physique — arbitrage du responsable de traitement du 2026-09-19
(#138), à revoir si le service change de nature. La bibliothèque de
recettes, lisible par tous les utilisateurs connectés quelle que soit leur
famille, ne change pas cette nature — arbitrage du 2026-11-21 (#961). Il
n'appelle donc aucune mesure ici.

## 7. Conclusion

**Proposition, non signée.** L'AIPD est **requise** (deux critères sur neuf)
et **menée** par le présent document. Les risques résiduels sont acceptables
**à la condition** que les mesures 1 à 4 du plan d'action soient en place
avant l'ouverture publique : sans sauvegarde, la disparition des données
reste d'une gravité et d'une vraisemblance importantes, et sans TLS l'accès
illégitime aussi. Les mesures 5 et 6 réduisent le risque résiduel sans en
être la condition. L'analyse est à reprendre si le service s'ouvre à une
échelle qui rend le critère de grande échelle rempli, s'il ajoute une
fonction qui touche à un autre critère, ou après toute violation.

Décision du responsable de traitement : [conclusion de l'AIPD, date et
signature — à renseigner avant la mise en ligne]
