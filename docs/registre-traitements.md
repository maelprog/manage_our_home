# Registre des traitements — Manage Our Home

Registre tenu au titre de l'article 30 du RGPD. Dernière mise à jour :
2026-12-20 (liens d'un nom d'article vers un type d'aliment de la
famille, `ingredient_links`, ligne 3a ; leur suppression avec
l'appartenance du membre qui les a posés, « Droit à l'effacement » ;
leur absence de l'export, ligne 12, #1163) ;
2026-12-18 (sélections de recettes citées parmi le contenu partagé que la
purge du compte conserve, « Droit à l'effacement », #1160) ;
2026-12-05 (compte jamais vérifié, auteur d'un contenu partagé avec une
famille, anonymisé 7 jours après sa création au lieu d'être conservé,
son contenu restant, ligne 1, #1068) ;
2026-12-03 (ticket de caisse montré comme justificatif de ses dépenses
aux membres qui voient le budget, et supprimé, fichier compris, avec la
dernière dépense qui le désigne, ligne 6a, #1045) ;
2026-11-24 (notifications de l'application Android poussées par Firebase
Cloud Messaging : Google destinataire du jeton d'enregistrement de
l'appareil, du type du message et des identifiants opaques des entrées du
centre qu'il annonce, lisibles par Google ; ni les rappels, programmés sur
le téléphone, ni aucun texte, #1003) ;
2026-11-23 (sessions fermées et jetons de réinitialisation supprimés à la
prise de possession d'un compte non vérifié par une connexion Google,
désactivé ou non ; identifiant Google conservé jusqu'à la réactivation
d'un compte désactivé ainsi repris, lignes 1 et 1b, #956, #987) ;
2026-11-21 (emails de réinitialisation et de vérification à l'ajout d'un
mot de passe, qui nomment le destinataire ; export sans les clés
d'abonnement aux notifications, ligne 12 ; conservation du journal
d'audit maintenue malgré la bibliothèque de recettes ; suppression des
jetons de réinitialisation à l'écriture d'un mot de passe, ligne 1b,
#957 ; #961) ;
2026-11-20 (bibliothèque de recettes partagée entre toutes les familles :
publication anonyme sur consentement, copie dans une famille, signalements
et modération par le superadmin, lignes 4b et 4c, #905 à #909 ; retrait par
le publieur hors de toute famille, #947 ; adresse de la page d'import
d'une recette publiée avec elle, écrans de publication, de signalement et
« Mes publications », #911 ; CGU en
vigueur le 2026-11-20, qui en font une exception à la visibilité limitée au
groupe et y interdisent les données personnelles) ;
2026-11-15 (scan en direct du code-barres d'un article : aperçu de la
caméra lu sur l'appareil, aucune image envoyée ni conservée, #807) ;
2026-11-14 (tags de goût d'un repas marqué fait, qui nourrissent les
suggestions de recettes, #821) ;
2026-11-14 (allergies et aversions alimentaires d'un membre, l'allergie
étant une donnée de santé traitée sur son consentement explicite ;
équipements de cuisine du foyer, #817) ;
2026-11-13 (jour et repas prévus d'une recette choisie, #811) ;
2026-11-10 (origine d'une session, application ou web, sans User-Agent
ni adresse IP, #754) ;
2026-11-07 (connexion avec Google dans l'application Android par jeton
d'identité natif : même fournisseur, mêmes données, nonce à usage unique
et limite de débit par adresse, #669) ;
2026-11-07 (rappels programmés sur le téléphone par l'application Android :
titre et heure gardés par Android, sans tiers ; permissions notifications
et alarmes exactes, #668) ;
2026-11-06 (application Android : permissions, aucun SDK tiers, APK
diffusé en release GitHub, #666) ;
2026-11-06 (limites de débit en base, `rate_limit_log` et
`csp_report_throttle` : pseudonymes HMAC et horaires, #602) ;
2026-11-04 (accès au serveur de test par le VPN Tailscale, coordinateur
hors UE accepté pour le staging, #684) ;
2026-11-04 (nom de domaine chez Scaleway, bureau d'enregistrement et zone
DNS, anonymisation WHOIS ; certificat Let's Encrypt et journaux de
transparence, #681) ;
2026-10-23 (photo de profil : ré-encodée sans métadonnées, montrée aux
seuls membres d'un groupe commun, supprimée à la purge du compte, #467) ;
2026-10-16 (journaux techniques du cluster de production, gardés 14 jours,
et alertes de supervision, #437) ;
2026-10-15 (hébergement sur un VPS loué à un hébergeur tiers, sauvegardes
de la base hors site, #440, #433) ;
2026-10-11 (protection de la connexion : compteurs en base, pseudonymisés
HMAC, #427) ;
2026-10-10 (chiffrement au repos du volume des données retenu, #380) ;
2026-10-09 (recette importée depuis l'adresse d'une page : adresse conservée,
page téléchargée par le serveur, #405 ; responsable désigné par un
pseudonyme et risque résiduel au regard de l'art. 13, #379) ;
2026-10-08 (code-barres d'un article de stock, photo du code lue sans être conservée, Open Food Facts, #402 ;
date de péremption lue sur un code 2D GS1, #403) ;
2026-10-05 (fin d'une session inactive et jetons de réinitialisation, #327 ;
jetons stockés par leur empreinte, #335) ;
2026-10-04 (sous-traitant email, #328 ; acceptation des CGU, #319 ;
propriété d'un groupe héritée ou désignée et groupe sans membre, #323) ; relu le 2026-09-28 contre les
migrations `apps/api/migrations/0001` à `0016` et la table des routes de
`apps/api/src/lib.rs`. Un registre des traitements est requis dès qu'un
traitement de données personnelles est effectué, y compris à petite échelle
— voir `docs/architecture.md` §10.

**Responsable de traitement** : le porteur du projet, personne physique,
désigné par un pseudonyme —
[pseudonyme du responsable de traitement — à renseigner avant la mise en ligne],
joignable à [adresse de contact — à renseigner avant la mise en ligne] (voir
`docs/architecture.md`, "Questions résolues" #3, et
`docs/privacy-policy.md`). Ces deux valeurs sont des placeholders jusqu'à
l'ouverture publique : voir `docs/v2-deployment.md` #16.

**Pseudonyme du responsable — risque résiduel, à valider en relecture**
(arbitrage du 2026-10-05, #379). Le responsable de traitement est aussi
l'éditeur, qui use de l'anonymat de la LCEN (art. 1-1, II) : publier son
nom civil dans la politique viderait cet anonymat. Tous les textes publiés
le désignent donc par un pseudonyme, joignable à une adresse dédiée au
service. Or l'article 13(1)(a) du RGPD exige de communiquer à la personne
concernée « l'identité et les coordonnées du responsable du traitement ».
Un pseudonyme suivi d'une adresse relevée remplit les coordonnées ; il ne
remplit l'identité qu'au sens où il désigne une personne unique et
joignable, ce que le texte ne dit pas suffire. Le risque résiduel est qu'une
personne concernée, ou la CNIL saisie d'une réclamation, tienne
l'information pour incomplète au regard de l'article 13. Ce qui le réduit :
l'identité civile n'est pas cachée à qui peut l'exiger — elle est
communiquée à l'hébergeur (LCEN art. 1-1, II), qui la tient à la
disposition de l'autorité judiciaire, et elle est communiquée à la CNIL
sur sa demande ; le service est gratuit, non professionnel et ouvert à
quelques familles. Ce qui le supprimerait : publier le nom civil, au prix
de l'anonymat LCEN. Ce choix ne tient qu'avec un hébergeur tiers : en
auto-hébergement, l'éditeur est son propre hébergeur et doit publier ses
coordonnées (`docs/v2-deployment.md` #17). C'est pourquoi le service
tourne sur un VPS loué à un hébergeur tiers (arbitrage du 2026-10-10,
#440).

**Sous-traitants (destinataires)** :
- Le contenu applicatif est traité par Postgres et MinIO, sur
  l'infrastructure exploitée par le responsable de traitement ; ses
  données sont portées par l'hébergeur du VPS et par le stockage des
  sauvegardes, nommés plus bas. Le conteneur `ollama` déclaré dans
  `infra/docker-compose.yml` ne reçoit aucune donnée : aucun code de
  `apps/` ne l'appelle, et les suggestions de recettes sont un tri par
  règles (`apps/api/src/recipes/suggestions.rs`).
- **Scaleway** (Scaleway SAS, Paris), relais SMTP transactionnel (Scaleway
  Transactional Email) — les huit seuls emails que le service envoie :
  vérification d'adresse, réinitialisation de mot de passe, invitation à un
  groupe, rappel d'événement, avertissement avant la purge d'un compte
  désactivé (#256), avis de propriété d'un groupe reçue sans l'avoir
  demandée (#323), avis « Vous avez déjà un compte » (#460) et avis de
  modification du mot de passe (#833). Reçoit
  l'adresse du destinataire, l'objet et le corps de
  chacun (le corps d'un rappel recopie le titre et la date de l'événement, son objet
  est neutre — « Rappel d'un événement à venir » ; le corps
  d'une invitation nomme le groupe et le membre qui invite ; le corps d'un
  avis de propriété nomme le groupe et dit pourquoi la propriété revient
  au destinataire, son objet ne nomme aucun groupe ; le corps de
  l'avertissement avant purge et celui d'un avis de propriété nomment le
  destinataire par son nom affiché (#832) ; le corps d'un email de
  réinitialisation de mot de passe nomme le titulaire du compte par son nom
  affiché si son adresse est vérifiée, personne sinon (#831), et celui de
  la vérification d'adresse envoyée quand un compte connecté ajoute un mot
  de passe le nomme aussi, l'email de vérification envoyé à l'inscription
  ne nommant personne ; le corps de l'avis de
  compte existant nomme le titulaire du compte par son nom affiché et porte
  un lien vers la page « mot de passe oublié », sans jeton, son objet est
  « Vous avez déjà un compte »). Ce dernier est déclenché par une tentative
  d'inscription (`POST /auth/register`) avec l'adresse d'un compte vérifié
  et non désactivé, par n'importe qui : la réponse est la même que pour une adresse libre, et
  seul le titulaire de la boîte apprend qu'un compte existe ; il part au plus
  3 fois par adresse sur 24 heures glissantes (#570,
  `apps/api/src/auth/account_exists_notice.rs`). Il relève de la finalité
  existante des emails transactionnels de gestion de compte (ligne 1) :
  aucune finalité nouvelle n'est créée. L'avis de modification du mot de
  passe part à l'adresse du compte après chaque réinitialisation,
  changement ou ajout de mot de passe réussi, jamais après un échec
  (`apps/api/src/auth/mod.rs`, #833) ; son corps porte la date et l'heure
  du changement, le nom affiché du titulaire si son adresse est vérifiée,
  ce qu'il est advenu des sessions ouvertes et un lien vers la page « mot
  de passe oublié », sans jeton ; son objet ne nomme personne et ne porte
  aucune date (« Votre mot de passe a été modifié », ou « Un mot de passe a
  été ajouté à votre compte »). Il relève de la même finalité (ligne 1) :
  aucune finalité nouvelle n'est créée. Retenu par
  l'arbitrage du 2026-10-02 (#328), qui remplace celui du 2026-09-19 (#136,
  Mailjet) : Mailjet recourt à des sous-traitants ultérieurs établis hors UE
  (#316), Scaleway déclare traiter le flux entièrement dans l'UE (voir
  « Transferts hors de l'Union européenne » ci-dessous) ; l'auto-hébergement
  a été écarté pour la délivrabilité et la charge d'exploitation
  (`docs/architecture.md`). Scaleway porte un accord de traitement des
  données (DPA, art. 28) dans son cadre contractuel, accepté depuis la
  console du compte ; la liste de ses sous-traitants ultérieurs est publiée
  à une URL publique (`scaleway.com/en/subprocessorlist/`) plutôt
  qu'annexée au contrat. La version du DPA acceptée, la date de son
  acceptation et le compte d'envoi qu'elle couvre restent à établir :
  [cadre contractuel du sous-traitant email — à renseigner avant la mise
  en ligne]. À ce jour aucun compte d'envoi n'est ouvert et aucune donnée
  personnelle ne lui a été transmise ; l'établir est bloquant avant la
  mise en ligne (`docs/v2-deployment.md` #18). Les alertes de
  supervision du cluster de production (#437) passent par le même relais :
  elles ne vont qu'au responsable de traitement et ne portent que des noms
  de composants (namespace, pod, certificat, disque) et des mesures, aucune
  donnée d'utilisateur.
- Google, pour deux flux distincts, chacun déclenché seulement par
  l'utilisateur :
  - la **connexion avec Google** (`/auth/google/start`,
    `/auth/google/callback`, portées `openid email profile`) — un mode de
    connexion au choix, à côté du mot de passe ; dans l'application
    Android, par le gestionnaire d'identifiants du téléphone, qui remet un
    jeton d'identité signé par Google que la page envoie au serveur
    (`/auth/google/nonce`, `/auth/google/id-token`, #669) ;
  - l'**import calendrier** (Epic #9), si un administrateur ou le
    propriétaire du groupe fournit une URL de flux iCal privée.
- Le **service de notification du navigateur** de chaque membre qui reçoit
  ses rappels par notification (#306) — Google (FCM, pour Chrome et la
  plupart des navigateurs qui en dérivent), Mozilla (Firefox), Apple
  (Safari), Microsoft (Edge). Destinataire de fait : c'est le navigateur du
  membre qui le choisit, pas le responsable de traitement, et aucun contrat
  ne les lie. Reçoit, à chaque rappel, un message à l'adresse d'abonnement
  de l'appareil, signé de la clé VAPID du serveur, dont la seule charge
  utile est l'identifiant opaque de l'entrée du centre de notifications
  qu'il annonce (`notifications.id`, un UUID tiré au hasard, #862 —
  arbitrage du responsable de traitement du 2026-11-19), **chiffré pour le
  navigateur de l'appareil** (RFC 8291, avec les clés de son abonnement,
  `push_subscriptions.p256dh` et `auth`) : le service ne lit pas cet
  identifiant, et l'identifiant ne dit rien de l'événement à qui le lirait.
  Un appareil abonné avant #862, dont le serveur n'a pas les clés, reçoit
  un message vide jusqu'à ce que sa page le réenregistre. Le service
  apprend donc qu'un message part de ce serveur vers cet appareil, à cette
  heure, et sa taille, rien de l'événement. Au clic, l'appareil demande au
  site, avec la session du membre, de marquer ces entrées lues
  (`/notifications/pushed/read`). Les alertes de plafond du budget (#536)
  passent par le même chemin, vers les propriétaires et admins dont le
  canal comprend les notifications : même charge utile. De même pour le récapitulatif
  quotidien des articles bientôt périmés (#566), vers les membres de la
  famille dont le canal comprend les notifications, et pour les
  changements de l'agenda (#851), vers les membres prévenus d'un ajout,
  d'une modification ou d'une suppression d'événement, ou d'un import de
  calendrier (#852), dont le canal comprend les notifications. Pour choisir son texte, l'appareil
  demande au site, avec la session du membre et en se désignant par son
  adresse d'abonnement, le type du message qu'il a reçu
  (`/account/notifications/last-push`) : le serveur compte, par appareil,
  les messages envoyés et pas encore affichés, et leur type
  (`push_subscriptions.pending_*`). L'appareil affiche « Rappel d'un
  événement à venir » pour un rappel, « Alerte de budget » pour une alerte,
  sans montant ni catégorie, « Produits bientôt périmés » pour le
  récapitulatif, sans nom d'article, « Agenda de la famille modifié » pour
  un changement de l'agenda, sans titre de l'événement ni nom de son
  auteur, et « Nouvelle notification » quand il ne peut
  pas savoir lequel il a reçu : messages de deux types en route vers lui
  en même temps, pas de session ou pas de réseau.
- **Google, par Firebase Cloud Messaging (FCM)**, pour les appareils de
  l'application Android (#1003). Destinataire choisi cette fois par le
  responsable de traitement : le serveur appelle l'API FCM HTTP v1 au nom
  d'un compte de service du projet Firebase du service (`FCM_PROJECT_ID`,
  `FCM_SERVICE_ACCOUNT_FILE`, `apps/api/src/notifications/fcm.rs`). Sa
  qualité et le cadre contractuel qui le lie au responsable de traitement :
  [cadre contractuel de Firebase Cloud Messaging — à renseigner avant la
  mise en ligne]. Reçoit, pour chaque changement de l'agenda, alerte de
  plafond du budget ou récapitulatif des articles bientôt périmés qui part
  vers un membre dont le canal comprend les notifications (les mêmes
  destinataires que ci-dessus), un message par appareil `fcm` de ce
  membre : le jeton d'enregistrement de l'appareil
  (`push_subscriptions.endpoint`, #1002), le type du message
  (`agenda_change`, `budget_alert` ou `stock_expiry`) et les identifiants
  opaques des entrées du centre de notifications qu'il annonce (20 au plus,
  comme sur le web), avec sa durée de conservation chez FCM et une
  priorité haute. **Ces valeurs ne sont pas chiffrées pour l'appareil**,
  contrairement au Web Push (RFC 8291) : seul le transport l'est, et Google
  peut les lire. Le type lui apprend donc qu'une alerte de budget, un
  récapitulatif ou un changement de l'agenda part vers cet appareil ; le
  message ne porte ni titre d'événement, ni auteur, ni montant, ni
  catégorie, ni nom d'article, ni identifiant de compte ou de famille, ni
  bloc `notification` : l'application choisit son texte d'après le type.
  Pour obtenir le jeton d'accès de l'API, le serveur présente à Google
  (`oauth2.googleapis.com`) une assertion signée de la clé du compte de
  service, qui ne porte aucune donnée de personne. Les rappels d'événements
  ne passent pas par FCM : l'application les programme sur le téléphone
  (#668). Sans configuration FCM sur le serveur, rien ne part vers Google
  par ce chemin.
- **Open Food Facts** (#402) n'est destinataire d'aucune donnée
  personnelle, et n'appelle donc pas de ligne au tableau ci-dessous. Quand
  un membre scanne ou saisit le code-barres d'un article, c'est le serveur
  qui interroge Open Food Facts (`apps/api/src/stocks/openfoodfacts.rs`),
  avec le code seul : ni photo, ni cookie, ni identifiant de compte ou de famille, et
  l'adresse IP vue est celle du serveur, pas celle du membre. Il n'est pas
  interrogé pour une étiquette de pesée du magasin, pour un code qu'un
  article de la famille porte déjà, ni pour un code dont la fiche est en
  cache (`off_products`, table de fiches publiques rattachée à aucune
  famille ni à aucun compte). Mentionné pour que la liste des flux sortants
  soit complète.
- **Le site d'une recette importée** (#405) n'est destinataire d'aucune
  donnée personnelle non plus. Quand un membre colle l'adresse d'une page
  de recette, c'est le serveur qui télécharge cette page, une fois, au
  moment de l'import (`apps/api/src/recipes/import.rs`) : sans cookie ni
  identifiant de compte ou de famille, et l'adresse IP vue est celle du
  serveur. Le serveur ne suit que des adresses publiques
  (`apps/api/src/public_destination.rs`) et n'enregistre rien de la page :
  il en tire un brouillon que le membre relit, et seule l'adresse de la
  page est conservée, avec la recette si elle est créée. Mentionné pour que
  la liste des flux sortants soit complète.

- L'**hébergeur du VPS**, qui fournit la machine sur laquelle tourne le
  service, et donc les disques qui portent ses données : sous-traitant
  (art. 28) au titre de l'infrastructure. Il n'est pas choisi
  (`docs/v2-deployment.md` #1) ; son nom, son cadre contractuel et la
  localisation de ses centres de données sont inscrits ici au même pas
  que dans les mentions légales (#17). Le service est prévu sur ce VPS ;
  il n'est pas encore déployé.
- **Scaleway** (Scaleway SAS, Paris), stockage objet (Scaleway Object
  Storage, région `fr-par`), pour les sauvegardes de la base décrites
  ci-dessous. Même fournisseur que le relais email : le cadre contractuel
  s'établit au même pas (`docs/v2-deployment.md` #18).
- **Scaleway** (Scaleway SAS, Paris), bureau d'enregistrement du nom de
  domaine public et hébergeur de sa zone DNS (Scaleway Domains and DNS),
  retenus le 2026-11-04 (#681). Ce flux ne porte aucune donnée
  d'utilisateur : Scaleway tient l'identité civile du titulaire du domaine
  — le responsable de traitement — pour son propre compte de bureau
  d'enregistrement, et la transmet au registre de l'extension comme tout
  bureau d'enregistrement. La diffusion de ces données dans l'annuaire
  WHOIS est restreinte : anonymisation activée, déclarée par le
  responsable de traitement le 2026-11-04, ce qui tient l'anonymat de
  l'éditeur (LCEN art. 1-1, II ; `docs/v2-deployment.md` #16). Cette
  anonymisation ne masque que le titulaire, pas le nom lui-même : ni le nom
  de domaine ni ses sous-domaines ne doivent nommer la personne civile
  (`docs/v2-deployment.md` #16 et #17). Les
  serveurs de noms de Scaleway reçoivent les requêtes des résolveurs DNS
  des visiteurs : l'adresse IP vue est celle du résolveur (celui du
  fournisseur d'accès, en général), pas celle du visiteur, sauf un préfixe
  tronqué de celle-ci quand le résolveur l'y ajoute (extension EDNS Client
  Subnet). Le service ne lit aucun journal de requêtes de la zone ; si
  Scaleway en tient de son côté, leur contenu et leur durée ne sont pas
  établis, et se relisent au même pas que le reste de son cadre
  contractuel (`docs/v2-deployment.md` #18).
- **Let's Encrypt** (Internet Security Research Group, États-Unis), émetteur
  du certificat TLS de production (cert-manager, #432 et #434 ; branche de
  déploiement, `platform/components/cert-manager/cluster-issuers.yaml`),
  n'est destinataire d'aucune donnée personnelle : la demande ACME ne
  porte que les noms à certifier, et le compte ACME n'a pas d'adresse de
  contact. Tout certificat émis est inscrit dans les journaux publics de
  transparence des certificats (Certificate Transparency), consultables
  par quiconque et sans limite de durée : **chaque nom de sous-domaine
  certifié y est public**, ce qui est une raison de plus pour qu'aucun ne
  nomme la personne civile. Le serveur de test n'y figure pas : son
  certificat vient d'une autorité locale (`home-ca`), pour un nom en
  `.home.arpa`. Mentionné pour que la liste des flux sortants soit
  complète.
- **Tailscale** (Tailscale Inc., hors UE), coordinateur du VPN par lequel
  la famille et l'administration joignent le **serveur de test** (#684,
  `docs/staging-tailscale.md`) : sous-traitant (art. 28) au titre de ce
  réseau. Il ne concerne que les personnes dont un appareil est inscrit au
  tailnet, pas les utilisateurs du service public. Retenu pour le staging
  seul, transfert hors UE compris, par arbitrage du 2026-11-04 ; Headscale,
  coordinateur auto-hébergé sur le VPS de production (#443), le
  remplacera, et cette entrée avec lui. Tailscale reçoit, pour chaque
  personne, l'adresse et le nom du compte Google avec lequel elle se
  connecte au tailnet (fournisseur d'identité arbitré le 2026-11-04) ; pour
  chaque appareil, son nom, son système, la version du client, son adresse
  IP publique, sa clé publique, son adresse dans le tailnet et les dates et
  heures de ses connexions (politique de confidentialité de Tailscale, en
  vigueur le 2026-08-25, consultée le 2026-11-04, « Tailscale Solution
  Information »). Il ne voit pas le contenu du trafic, chiffré de bout en
  bout, y compris quand ses relais le transportent. Conservation : le
  journal d'audit de la configuration (appareils ajoutés, approuvés,
  retirés, changements de politique) est gardé 90 jours, durée que le
  client ne peut ni régler ni désactiver ; les journaux de flux réseau
  (*network flow logs*) sont désactivés par défaut, réservés aux offres
  payantes, et ne sont pas activés ; la même politique déclare en outre
  recevoir de chaque appareil son nom d'hôte, son *user agent* et ses
  réglages de langue, ainsi que des journaux décrivant ses connexions avec
  les autres appareils et les volumes échangés (« Inter-Node Traffic
  Logs »), sans durée de conservation autre que « no longer than
  necessary » ; chaque client envoie par défaut ses journaux à
  `log.tailscale.com`, dont l'ouverture et la fermeture de chaque
  connexion entre appareils (`tailscale.com/kb/1011`, consultée le
  2026-11-04) : durée de conservation **inconnue** (non publiée), et
  aucune désactivation documentée sur iOS ni Android (sur Linux,
  `--no-logs-no-support`, non activé sur le serveur) ;
  la fiche d'un appareil vit tant que l'appareil est inscrit, et Tailscale ne donne pas de durée après son
  retrait (« no longer than necessary »). La clé d'un appareil de la
  famille expire 90 jours après sa dernière authentification (arbitrage du
  2026-11-04) : c'est la durée maximale pendant laquelle un appareil perdu
  et non signalé garde l'accès. Les groupes de la politique d'accès
  nomment les adresses Google des personnes ; ils ne sont pas écrits dans
  le dépôt, qui est public, mais dans un secret du dépôt
  (`infra/tailscale/policy.json`, `TS_ACL_GROUPS`). Google, en
  authentifiant la personne, apprend qu'elle se connecte à Tailscale : il
  le fait pour le compte de la personne, titulaire de son compte Google,
  pas pour celui du responsable de traitement. L'accord de traitement des
  données (DPA) de Tailscale, auquel sa politique renvoie, n'a pas été
  relu, et son acceptation pour ce tailnet n'est pas établie.

**Sauvegardes de la base** (#433 ; manifests de la branche de déploiement,
`apps/manage-our-home/base/postgres/`). La base est sauvegardée en continu
(CloudNativePG, barman-cloud) : chaque segment de WAL dès qu'il est
complet, et au moins toutes les 5 minutes, plus une copie complète chaque
nuit à 3 h UTC. Destination : Scaleway Object Storage, région `fr-par`,
bucket `manage-our-home-backups-prod` ; la clé d'accès est un secret
scellé du cluster (`postgres-backup`). Conservation : 30 jours
(`retentionPolicy: "30d"`) — l'opérateur supprime les copies et les WAL
dont une restauration à un instant des 30 derniers jours n'a plus besoin ;
la plus ancienne copie complète gardée a donc jusqu'à 31 jours environ.
Après une restauration, l'ancien dossier de sauvegarde échappe à cette
rétention : il est purgé à la main sur la même fenêtre, puis supprimé en
entier trente jours plus tard (README de la branche de déploiement,
« Restaurer »). Chiffrement : HTTPS en transit, chiffrement par défaut du
bucket au repos, dont Scaleway détient la clé ; pas de chiffrement côté
client. Les colonnes chiffrées par `pgcrypto` le restent dans les
sauvegardes. Une donnée effacée de la base (purge d'un compte comprise) y
reste donc jusqu'à la fin de cette fenêtre. Le bucket des pièces jointes
(MinIO) n'est pas encore sauvegardé (#435). Rien n'est déployé à ce
jour : ces sauvegardes commencent avec le cluster.

**Mesures de sécurité communes** : chiffrement au repos via `pgcrypto` pour
les colonnes sensibles, isolation multi-tenant appliquée au niveau base de
données (Row-Level Security, `FORCE ROW LEVEL SECURITY` sur chaque table
tenant-scoped), TLS en transit entre le navigateur et le serveur,
`cargo audit` en CI, logs d'audit sur les actions sensibles (`audit_log`).
Le TLS est terminé par Caddy, frontal de la pile (`infra/Caddyfile`, #141) :
le nom de domaine public placé dans `SITE_ADDRESS` (par
`infra/generate-env.sh`) lui fait obtenir et renouveler seul un certificat,
répondre sur le port 443 et ne faire du port 80 qu'une redirection vers
443 ; l'en-tête `Strict-Transport-Security` interdit ensuite le HTTP en
clair au navigateur pendant un an. Il faut pour cela que le nom résolve
vers l'hôte et que les ports 80 et 443 y soient ouverts depuis Internet
(README, « Running it for real »). Sans `SITE_ADDRESS`, Caddy écoute en
HTTP en clair sur `:80` : c'est la pile locale de développement, jamais
un déploiement public. Derrière Caddy, le trafic vers `apps/web` et
`apps/api` reste en HTTP sur le réseau Docker interne à l'hôte.
Chiffrement au repos du volume qui porte les données de Postgres et de
MinIO sur le serveur de production (mesure 5 de l'AIPD, arbitrage du
2026-10-05, #380) : **retenu, pas encore en place** — il vient avec le
serveur (`docs/v2-deployment.md` #1 et #20). Il couvre aussi les pièces
jointes et le texte libre que `pgcrypto` ne chiffre pas, contre le vol ou
la réutilisation du support, pas contre une intrusion sur le serveur en
marche ; les sauvegardes, qui lisent les données en clair, se chiffrent à
part (#8).
Les journaux techniques et les mesures du cluster de production (#437 ;
branche de déploiement, `platform/components/observability/`) ne se
lisent que depuis le cluster : Loki, Prometheus et Grafana n'ont aucune
entrée publique (pas d'Ingress, services internes au cluster), et Grafana
se consulte par `kubectl port-forward`, réservé à qui détient les accès
d'administration du cluster, puis avec son mot de passe d'administration.
Les mesures (Prometheus, 15 jours) ne portent que des noms de composants
et des compteurs, aucune donnée personnelle.

## Transferts hors de l'Union européenne

Les flux sortants sont ceux nommés ci-dessus, et aucun autre. Le mécanisme de
transfert (art. 44-49) se juge destinataire par destinataire. Le relais email
n'en demande aucun : Scaleway déclare ne transférer aucune donnée du service
hors de l'UE. Pour les autres destinataires tiers, **aucun mécanisme n'est
arrêté à ce jour** : le service n'est pas ouvert, et la dernière colonne porte
donc un placeholder plutôt qu'une affirmation. Une exception, hors du service
public : le coordinateur Tailscale du serveur de test, dont le transfert est
accepté pour le staging (arbitrage du 2026-11-04) sur la base que sa
politique de confidentialité déclare. Ce qui est vérifié est écrit tel
quel, avec sa source et sa date ; le reste attend la mise en ligne
(`docs/v2-deployment.md` #18).

| Destinataire | Ce qui sort | Ce qui est vérifié | Mécanisme (art. 44-49) |
|---|---|---|---|
| Scaleway (relais SMTP, Scaleway Transactional Email) | adresse du destinataire, objet et corps de l'email | Aucun transfert hors UE. La FAQ du service (`scaleway.com/en/docs/transactional-email/faq/`, revue par Scaleway le 2025-09-24, consultée le 2026-10-04) répond : « no personal data is transferred outside the EU […] All data is hosted and processed entirely within the European Union », et, à la question des sous-traitants hors UE : « No. The entire Transactional Email (TEM) technical stack is fully managed by Scaleway, within the EU ». La même réponse ajoute que, pour l'ensemble de ses services, Scaleway peut, « in rare, exceptional cases », recourir à des partenaires américains ou canadiens, ces transferts étant alors encadrés par « recognized adequacy mechanisms (e.g. the EU–U.S. Data Privacy Framework) » — la décision d'adéquation du 10 juillet 2023 — et par les clauses contractuelles types de l'article 11 de son DPA. La liste des sous-traitants ultérieurs (`scaleway.com/en/subprocessorlist/`, revue en juillet 2025, consultée le 2026-10-04) ne nomme aucun sous-traitant pour ce service — son seul sous-traitant canadien est rattaché à un autre produit (Dedibox VPS) — et tous les centres de données qu'elle cite traitent dans l'UE | Sans objet : aucun transfert hors UE |
| Google (connexion avec Google) | la demande d'autorisation, l'échange du code par le serveur, la lecture du profil (`sub`, email, nom) ; dans l'application Android, l'émission sur le téléphone du jeton d'identité portant ce même profil, et la lecture par le serveur des clés publiques de Google, qui ne porte aucune donnée de la personne (#669) | Google Ireland Limited pour les utilisateurs de l'UE, sur une infrastructure mondiale dont une partie est aux États-Unis. Google déclare que « Google LLC, y compris ses filiales américaines détenues à 100 % (sauf exclusion explicite) » adhère aux principes du cadre de confidentialité des données — la réserve laisse ouverte l'entité qui traite effectivement, et la liste officielle du cadre n'a pas pu être consultée le 2026-09-21, le site répondant en erreur. Rien n'est donc vérifié ici au-delà de la déclaration | [transferts hors UE de Google — à renseigner avant la mise en ligne] |
| Services de notification des navigateurs (Google, Mozilla, Apple, Microsoft) | l'adresse d'abonnement d'un appareil (`push_subscriptions.endpoint`) et, à chaque rappel, une requête signée de la clé VAPID du serveur, dont la charge utile, chiffrée pour le navigateur (RFC 8291), ne porte que l'identifiant opaque de l'entrée du centre de notifications qu'elle annonce (#862), ou rien pour un appareil enregistré sans ses clés | Infrastructures mondiales, pour partie hors UE ; l'adresse d'abonnement nomme le service (`fcm.googleapis.com`, `updates.push.services.mozilla.com`, `*.push.apple.com`, `*.notify.windows.com` — les seuls hôtes que `notifications::push::validate_endpoint` accepte). Rien d'autre n'est vérifié | [transferts hors UE des services de notification — à renseigner avant la mise en ligne] |
| Google (Firebase Cloud Messaging, application Android) | le jeton d'enregistrement d'un appareil `fcm` (`push_subscriptions.endpoint`) et, à chaque changement de l'agenda, alerte de budget ou récapitulatif des articles bientôt périmés, le type du message et les identifiants opaques des entrées du centre de notifications qu'il annonce, lisibles par Google (#1003) ; l'assertion du compte de service échangée contre un jeton d'accès, sans donnée de personne | Les hôtes appelés sont fixés dans le code (`fcm.googleapis.com`, `oauth2.googleapis.com`, `notifications::fcm`) ; pour l'entité et l'infrastructure, voir la ligne « Google (connexion avec Google) ». Rien d'autre n'est vérifié | Celui de la ligne « Google (connexion avec Google) » ci-dessus, à établir avec lui |
| Hébergeur du flux iCal (Google en pratique) | l'URL de flux fournie et la requête du serveur vers cette URL | Le code accepte toute URL `http`/`https` et ne la contraint pas à l'UE : la localisation dépend de ce que le membre a collé | Celui de la ligne Google ci-dessus tant que le flux est hébergé par Google ; à rappeler à qui configure un import dans le cas contraire |
| Postgres, MinIO, Ollama | rien : ils tournent sur l'infrastructure du responsable de traitement | Aucun code de `apps/` n'appelle un tiers pour ces trois services | Sans objet : pas de tiers, pas de transfert |
| Hébergeur du VPS | la machine et ses disques : toutes les données du service | Rien : l'hébergeur n'est pas choisi (`docs/v2-deployment.md` #1) | À établir avec son choix, au même pas que les mentions légales (`docs/v2-deployment.md` #17) |
| Scaleway (stockage objet des sauvegardes, Scaleway Object Storage) | les sauvegardes de la base (copies complètes et WAL) | Région `fr-par` (Paris) fixée dans les manifests (#433). La liste des sous-traitants ultérieurs de Scaleway n'a pas été relue pour ce service | À établir au pas 2 de `docs/v2-deployment.md` #18, comme pour le relais email |
| Scaleway (bureau d'enregistrement et zone DNS, Scaleway Domains and DNS) | aucune donnée d'utilisateur ; l'identité du titulaire du domaine, pour le compte propre de Scaleway | Scaleway SAS, établie à Paris ; aucun transfert hors UE n'est connu pour ce service (#681). La liste des sous-traitants ultérieurs de Scaleway n'a pas été relue pour ce service : la page ne répondait pas le 2026-11-04 | Sans objet tant qu'aucun sous-traitant hors UE n'apparaît ; relecture au pas 2 de `docs/v2-deployment.md` #18 |
| Let's Encrypt (émetteur du certificat TLS) | rien de personnel : les noms à certifier ; publiés ensuite par les journaux de transparence des certificats | Le compte ACME de production n'a pas d'adresse de contact (`cluster-issuers.yaml`, branche de déploiement) | Sans objet : aucune donnée personnelle ne sort |
| Tailscale (coordinateur du VPN du serveur de test, #684) | pour les seuls appareils inscrits au tailnet : compte Google de la personne, nom, nom d'hôte, système, *user agent*, langue, adresse IP publique et clé publique de l'appareil, heures de connexion, journaux des connexions entre appareils (« Inter-Node Traffic Logs », et journaux envoyés par chaque client à `log.tailscale.com`) ; jamais le contenu du trafic | Tailscale Inc. ; données hébergées « in Canada, Germany, the United States and the United Kingdom », et possiblement dans d'autres pays, selon sa politique de confidentialité (en vigueur le 2026-08-25, consultée le 2026-11-04), qui ne cite pas le cadre de protection des données UE–États-Unis. Son DPA n'a pas été relu | Clauses contractuelles types (art. 46(2)(c)) pour les transferts vers les États-Unis : « for transfers from the EU/EEA, UK and Switzerland to the US, we rely on standard contractual clauses » (même politique) ; décisions d'adéquation (art. 45) pour le Canada et le Royaume-Uni. Transfert accepté pour le staging par le responsable de traitement le 2026-11-04, jusqu'à Headscale (#443) |

**Ce que cette section ne garantit pas.** La localisation du relais est une
garantie d'exploitation, pas une propriété du code : l'hôte vient de la
variable d'environnement `SMTP_HOST` (`apps/api/src/main.rs`), que rien ne
contraint à pointer sur Scaleway (`smtp.tem.scaleway.com`) ni sur l'UE. Le contrôle correspondant est
porté par `docs/v2-deployment.md` #18, à faire avant la première mise en
ligne.

## Catégories de traitement (une par epic)

| # | Épic | Données traitées | Finalité | Base légale | Durée de conservation | Destinataires |
|---|---|---|---|---|---|---|
| 1 | Auth + Groupes | email, mot de passe (haché argon2), nom affiché, photo de profil facultative (#467) — le fichier téléversé (JPEG ou PNG, 32 Mio au plus — #588) n'est jamais conservé : le serveur en garde un carré JPEG de 256 px ré-encodé, sans aucune métadonnée (ni EXIF, ni position GPS, ni appareil), dans le stockage objet (MinIO), désigné par `users.avatar_key` ; elle n'est servie qu'au titulaire et aux membres d'un groupe qu'il partage avec eux —, déclaration d'avoir au moins 15 ans et sa date (`users.age_declared_at` ; aucune date de naissance — art. 8 RGPD, #137), version des CGU acceptée et sa date (`users.terms_accepted_version` / `terms_accepted_at`, #319 : à l'inscription, à la première connexion d'un compte ouvert avec Google, ou à la prise de connaissance d'une nouvelle version, qui remplace la précédente), appartenance aux groupes et rôle — avec, pour un membre devenu propriétaire sans l'avoir demandé (héritier de la purge, membre réactivé d'un groupe sans propriétaire, ou désigné par le superadmin), la date et le motif, la date de l'email qui le lui annonce et celle où il a pris connaissance de l'avis affiché à la connexion (`group_members.ownership_*`, #323) —, identifiant Google du profil qui a pris possession d'un compte désactivé à l'adresse non vérifiée, en attente de la réactivation (`users.pending_google_sub`, #987 : effacé à la réactivation, qui lie l'identité au compte, ou à la purge du compte), sessions (création, dernière activité, expiration, révocation, origine : application ou web — `sessions.client`, #754, déduite à l'ouverture du marqueur que l'application Android ajoute à son User-Agent ; ni le User-Agent, ni l'adresse IP, ni le modèle d'appareil ne sont conservés ; inconnue pour une session ouverte avant) | Authentification, gestion de compte, isolation familiale | Exécution du contrat | Compte actif + 30j de grâce après demande de suppression, puis purge du compte (voir « Droit à l'effacement » ci-dessous) : la ligne `users` est anonymisée, déclaration d'âge, acceptation des CGU et identifiant Google en attente de réactivation effacés compris, et l'appartenance aux groupes et le rôle sont supprimés, avec les dates de l'avis de propriété (qui partent aussi avec l'appartenance quand le membre quitte le groupe) ; une session vaut 30 jours au plus et prend fin après 7 jours sans activité, jusqu'à 1 h plus tôt puisque `last_seen_at` n'est réécrit qu'une fois par heure ; sa ligne est supprimée par la purge de conservation horaire (`apps/api/src/jobs/retention_purge.rs`, #138) dès que la session a pris fin — révocation (déconnexion, y compris de toutes depuis la page « Sessions actives » du compte, #225 ; changement de mot de passe ; prise de possession par une connexion Google d'un compte dont l'adresse n'avait jamais été vérifiée, qui efface aussi son mot de passe, #956), `expires_at` dépassé, ou `last_seen_at` plus vieux que 7 jours, le même critère que l'extracteur de session (`last_seen_at` n'est réécrit qu'une fois par heure) — ou que l'état du compte la refuse pour de bon : session ordinaire d'un compte désactivé, session restreinte (`sessions.restricted`, #289) d'un compte qui ne l'est plus ; et au plus tard à la purge du compte. Un compte désactivé par le superadmin est purgé après 2 ans de désactivation (voir ligne 8) ; un compte dont la suppression a été demandée l'est au terme de ses 30 jours de grâce, désactivé ou non (#139). Un compte e-mail/mot de passe dont l'adresse n'a jamais été vérifiée — il ne peut pas se connecter — est supprimé (la ligne `users` elle-même, pas anonymisée) par la purge de conservation horaire 7 jours après sa création, comptés depuis l'inscription et non depuis le dernier lien envoyé, sauf s'il a une identité Google, une appartenance à un groupe, une invitation acceptée, un ticket de caisse téléversé (#1048) ou un contenu partagé avec une famille dont il est l'auteur (#1042), ou s'il est désactivé ; les entrées du journal d'audit dont il est l'acteur, les invitations qu'il a émises et ses imports calendrier partent avec lui (0075, #1042) ; son adresse peut alors ouvrir un nouveau compte (#834). Celui qui est l'auteur d'un contenu partagé avec une famille, sans identité Google, appartenance à un groupe ni invitation acceptée, et non désactivé, est purgé par la même passe dans le même délai de 7 jours, comme à la purge du compte (voir « Droit à l'effacement » ci-dessous) : la ligne `users` est anonymisée, ses tickets de caisse et ses autres lignes personnelles supprimés, son contenu reste dans la famille sous « Utilisateur supprimé », et son adresse peut ouvrir un nouveau compte (arbitrage du responsable de traitement du 2026-12-04, #1068). La photo de profil vit jusqu'à son remplacement par une autre ou sa suppression par le titulaire, et au plus tard jusqu'à la purge du compte, qui la supprime ; le fichier d'une photo remplacée part aussitôt, et si cette suppression échoue, par le balayage quotidien des fichiers orphelins (ligne 2) | Scaleway (l'avis de propriété : adresse et nom affiché du membre, nom du groupe, motif ; l'avis « Vous avez déjà un compte » : adresse du compte, nom affiché du titulaire ; l'avis de modification du mot de passe : adresse du compte, nom affiché du titulaire si l'adresse est vérifiée, date et heure du changement) ; membres des groupes communs (photo de profil) |
| 1a | Connexion avec Google | identifiant Google (`sub`), email et nom du profil Google (le nom sert de nom affiché si le compte est créé à cette occasion), jeton de rafraîchissement chiffré via `pgcrypto` quand Google en délivre un — aucun code ne le relit aujourd'hui (`oauth_identities`). Deux modes de collecte, mêmes données : sur le web, le serveur échange un code d'autorisation et lit le profil chez Google ; dans l'application Android (#669), le gestionnaire d'identifiants du téléphone remet un jeton d'identité signé par Google (`sub`, email, email vérifié, nom), que la page envoie au serveur, qui en vérifie la signature avec les clés publiques de Google (lues sans aucune donnée de la personne) — ce mode ne délivre pas de jeton de rafraîchissement. Le jeton n'est ni conservé ni journalisé ; il est lié au navigateur par un nonce à usage unique, dont la base ne garde que l'empreinte SHA-256 et l'échéance (`google_sign_in_nonces`, aucune donnée personnelle) | Authentification par un fournisseur d'identité, au choix de l'utilisateur | Exécution du contrat | Jusqu'à la purge du compte, qui supprime la ligne `oauth_identities`. Nonce : 5 min ; dépensé à la connexion, sinon supprimé par l'émission d'un nonce suivant (table `UNLOGGED`, migration 0050) | Google (fournisseur d'identité : reçoit la demande d'autorisation, échange le code, sert le profil ; dans l'application, émet le jeton d'identité sur le téléphone) |
| 1b | Jetons de vérification d'email et de réinitialisation du mot de passe | empreinte SHA-256 du jeton (le jeton lui-même n'est conservé nulle part, #335), compte concerné, dates de création et d'expiration (`email_verification_tokens`, `password_reset_tokens`), date de consommation d'un jeton de vérification (`email_verification_tokens.consumed_at`) ; la colonne `password_reset_tokens.consumed_at` n'est plus écrite depuis #286 — un jeton de réinitialisation est supprimé à l'usage | Prouver la possession de l'adresse ; réinitialiser un mot de passe oublié | Exécution du contrat | Valables 24 h (vérification) et 1 h (réinitialisation), à usage unique ; un jeton de réinitialisation est supprimé à l'usage, avec tous les autres jetons de réinitialisation du compte, et tous le sont aussi au changement ou à l'ajout d'un mot de passe (#957), ainsi qu'à la prise de possession du compte par une connexion Google, qui efface son mot de passe (ligne 1, #987) ; la purge de conservation horaire (#138) supprime un jeton de vérification 48 h après sa création, consommé ou non, et un jeton de réinitialisation inutilisé 1 h après ; la purge du compte supprime ceux qui restent, la suppression d'un compte jamais vérifié (ligne 1, #834) aussi | Scaleway (le lien porteur du jeton part par email) |
| 1c | Invitations à un groupe | adresse email de la personne invitée, facultative (une invitation peut n'être qu'un lien) et stockée en clair, empreinte SHA-256 du jeton (le jeton lui-même n'est conservé nulle part, #335), auteur, dates (`invitations`) ; la colonne `consumed_by`, qui nommait le membre ayant accepté, n'est plus jamais renseignée depuis #138 — l'acceptation supprime la ligne | Faire entrer une personne dans un groupe ; la personne invitée est un tiers qui n'a pas encore de compte | Intérêt légitime (du membre qui invite un proche) | Valable 7 jours, à usage unique ; la ligne, adresse comprise, est supprimée à l'acceptation, sinon par la purge de conservation horaire 30 jours après sa création (#138), ou avant, avec le groupe s'il est supprimé ou à la purge du compte du membre qui l'a émise (#139), ou avec ce compte s'il est supprimé faute d'avoir jamais vérifié son adresse (ligne 1 ; 0075, #1042) | Scaleway (si une adresse est saisie : email portant le nom du groupe, le nom affiché du membre qui invite, le lien, et la notice d'information de l'art. 14 — identité et contact du responsable, finalité, base légale, durée de conservation, source de l'adresse, lien vers la politique, droit de réclamation ; #134) |
| 1d | Protection de la connexion | adresse IP du client (en IPv6, réduite à son /64) et email saisi, à chaque tentative de connexion par mot de passe (`apps/api/src/auth/throttle.rs`) ; en base, seulement leurs pseudonymes HMAC-SHA256 (adresse ; couple adresse-email) sous une clé dérivée de `LOGIN_THROTTLE_KEY`, que la base ne contient pas, avec le nombre de tentatives et leurs horaires | Limiter les essais de mot de passe par couple (adresse, email) | Intérêt légitime (sécurité du service) | Table `login_throttle` (`UNLOGGED`, migration 0028) : survit au redémarrage de l'API et à un arrêt propre de Postgres, vidée par un arrêt brutal ; oubliée dès une connexion réussie ; une entrée cesse de compter 15 min après sa première tentative (ou à la fin du blocage de 15 min) et est supprimée au plus tard par la purge horaire qui suit les 30 min de sa première tentative (`purge_cutoff`, `jobs::retention_purge`), plus tôt par une nouvelle tentative arrivée après ces 30 min ou quand la table atteint `MAX_TRACKED` (10 000 couples) | Aucun tiers |
| 1e | Limites de débit des appels coûteux (#428, #570, #669, #906, #908, #989, #1040) | table `rate_limit_log`, une ligne par sujet compté : la limite (`kind`), le pseudonyme HMAC-SHA256 du sujet (32 octets) et les horaires des admissions encore dans la fenêtre — jamais le sujet en clair. Huit limites : **connexion avec Google dans l'application** (`google_sign_in`, #669), sujet = adresse IP du client (en IPv6, réduite à son /64), pour la demande de nonce et l'envoi du jeton ensemble (`apps/api/src/auth/google_id_token.rs`) ; **import d'une recette** depuis l'adresse d'une page (`recipe_import`), sujet = identifiant du membre qui importe (`apps/api/src/recipes/import.rs`) ; **lectures envoyées à Open Food Facts** (`openfoodfacts`), un seul sujet, le serveur entier (`apps/api/src/stocks/openfoodfacts.rs`) : ses horaires ne sont rattachés à aucun membre ; **avis « Vous avez déjà un compte »** (`account_exists_notice`), sujet = adresse email du compte vérifié à qui l'avis part (`apps/api/src/auth/account_exists_notice.rs`) ; **lectures de la bibliothèque de recettes** (`library_read` : liste, fiche et copie d'une publication), **publications et retraits** de publications dans la bibliothèque, comptés ensemble (`library_publish`, #989) et **signalements** d'une publication (`library_report`), sujet = identifiant du membre (`apps/api/src/recipes/library.rs`, lignes 4b et 4c) ; **lectures d'un ticket de caisse** téléversé (`receipt_upload`, #1040), sujet = identifiant du membre qui téléverse (`apps/api/src/receipts/routes.rs`). Pseudonymes calculés sous une clé dérivée de `LOGIN_THROTTLE_KEY`, que la base ne contient pas, chaque limite sous un libellé à elle (`auth::throttle::Pseudonyms::limit`) | Borner les appels sortants qu'un membre déclenche (une page téléchargée par import), tenir les lectures envoyées à Open Food Facts sous un budget commun à tout le serveur, empêcher qu'un tiers fasse envoyer l'avis de compte existant à répétition à une même adresse, borner les tentatives de connexion avec Google par adresse, borner ce qu'un membre lit, publie, retire et signale dans la bibliothèque de recettes, borner les lectures de tickets (OCR) qu'un membre déclenche | Intérêt légitime (sécurité du service, maîtrise des appels sortants, protection du titulaire de l'adresse) | Fenêtre glissante : au plus 10 imports par membre sur 10 min, 15 lectures Open Food Facts par minute pour le serveur, 3 avis par adresse sur 24 h, 20 requêtes de connexion avec Google par adresse sur 10 min, 60 lectures de la bibliothèque par membre par minute, 10 publications et retraits par membre par minute, 10 signalements par membre par heure, 10 lectures de ticket par membre par heure ; une demande refusée n'est pas comptée. Table `UNLOGGED` (migrations 0029, 0043 et 0050 ; limites de la bibliothèque ajoutées par 0067 et 0068, lecture de ticket par 0074) : survit au redémarrage de l'API et à un arrêt propre de Postgres, vidée par un arrêt brutal. Un horaire sorti de la fenêtre est retiré à l'admission suivante du même sujet ; la ligne d'un sujet est supprimée dès que sa dernière admission a l'âge de la fenêtre de sa limite — 10 min, 1 min, 1 h ou 24 h —, par la première admission qui suit pour la même limite, quel qu'en soit le sujet, et au plus tard par la purge horaire qui suit (`rate_limit::purge_expired`, `jobs::retention_purge`). Aucun plafond du nombre de lignes | Aucun tiers |
| 1f | Limite des rapports CSP (#428) | adresse IP du client (en IPv6, réduite à son /64) de chaque requête `POST /csp-report` (`apps/api/src/csp_report_throttle.rs`) ; en base (`csp_report_throttle`), seulement son pseudonyme HMAC-SHA256 (32 octets), sous la même clé dérivée de `LOGIN_THROTTLE_KEY`, avec le nombre de requêtes de la fenêtre en cours et son début ; l'adresse n'est jamais journalisée | Borner le volume de rapports qu'une adresse peut faire écrire dans les journaux techniques | Intérêt légitime (sécurité du service) | Fenêtre fixe de 15 min par adresse, 100 requêtes au plus (`WINDOW`, `MAX_REPORTS`) ; une requête refusée n'est ni comptée ni lue. Table `UNLOGGED` (migration 0029) : survit au redémarrage de l'API et à un arrêt propre de Postgres, vidée par un arrêt brutal. Une adresse qui revient après sa fenêtre repart sur une nouvelle fenêtre, sur la même ligne ; une ligne est supprimée au plus tard par la purge horaire qui suit les 15 min de sa fenêtre (`csp_report_throttle::purge_expired`, `jobs::retention_purge`), plus tôt par l'arrivée d'une nouvelle adresse quand la table atteint `MAX_TRACKED` (10 000 adresses) ; table pleine de fenêtres en cours, une nouvelle adresse est refusée jusqu'à la fin de la plus ancienne | Aucun tiers |
| 2 | Agenda | événements, tâches et membre ayant coché une tâche, pièces jointes (photos/documents) | Planification familiale | Exécution du contrat | Tant que l'événement/le compte existe ; supprimé avec le groupe ou anonymisé (`created_by`) à la purge du compte auteur ; un fichier de pièce jointe, de photo de profil (ligne 1) ou de ticket de caisse (ligne 6a) orphelin (sans ligne en base) est supprimé par un balayage quotidien moins de 48 h après son écriture (fenêtre de 24 h + intervalle de 24 h) tant que l'API tourne, et à condition que `ADMIN_DATABASE_URL` désigne un rôle `BYPASSRLS` — sinon le balayage refuse de tourner et l'orphelin reste | Aucun tiers |
| 2a | Rappels d'événements, par notification ou par email | délai avant l'événement (`event_reminders`) ; file d'envoi par occurrence : heure d'envoi, statut, tentatives, dernière erreur de transport (`scheduled_notifications`) ; canal choisi par compte — notification (par défaut pour un compte créé depuis #306), email, les deux ou aucun, le rappel n'étant alors que dans le centre de notifications (`users.reminder_channel`, #853) ; par appareil abonné aux notifications, l'adresse d'abonnement attribuée par le service de notification du navigateur — ou, pour l'application Android, le jeton d'enregistrement que Firebase Cloud Messaging attribue à l'appareil (#1002 : remis au serveur par l'application, qui le retire à la déconnexion) —, la plateforme (`web` ou `fcm`), les dates d'abonnement, de dernier enregistrement et de dernier envoi réussi, le nombre et la date de début des envois échoués d'affilée, le nombre, le type et l'expiration des messages envoyés et pas encore affichés, les deux clés de l'abonnement avec lesquelles la charge utile est chiffrée (`p256dh`, `auth`, #862 ; aucune pour un appareil `fcm`) (`push_subscriptions`, 50 appareils au plus par compte, navigateurs et appareils Android confondus : le 51e remplace celui qui a servi le moins récemment, enregistrement ou envoi réussi — arbitrage du 2026-10-01). L'email porte le titre et la date de l'événement ; la notification ne porte que l'identifiant opaque de l'entrée du centre qu'elle annonce, chiffré pour le navigateur (#862), et l'appareil affiche « Rappel d'un événement à venir », ou « Nouvelle notification » quand il ne peut pas savoir lequel il a reçu (voir ci-dessus) ; dans l'application Android, la notification est programmée sur le téléphone et affiche le titre et l'heure de l'événement, gardés par Android jusqu'au rappel (voir « Application Android », #668). Pas de repli d'un canal sur l'autre : sans appareil abonné, un rappel par notification n'est pas envoyé et l'application en avertit (arbitrage du responsable de traitement du 2026-10-01) | Prévenir avant un événement | Exécution du contrat | Un rappel vit jusqu'à sa suppression ou celle de l'événement ; les lignes de la file restent après envoi (statut `sent` ou `failed`) et partent avec le rappel ou l'événement. Un appareil abonné reste jusqu'à ce que son service de notification le dise expiré ou retiré (réponse 404 ou 410 ; pour un appareil `fcm`, réponse `UNREGISTERED` ou 404 de FCM, #1003 : la ligne est supprimée au premier envoi qui la reçoit), jusqu'à ce que chaque envoi y échoue pendant au moins 7 jours avec au moins 20 échecs d'affilée (`MAX_CONSECUTIVE_FAILURES`, `MIN_FAILING_DAYS`), jusqu'au désabonnement par le membre, ou jusqu'à la purge du compte | Scaleway (email) ; service de notification du navigateur (notification, voir ci-dessus) ; le rappel part au **créateur de l'événement**, quel que soit le membre qui l'a posé, sur le canal du compte de ce créateur (`apps/api/src/jobs/scheduled_notifications.rs`) |
| 2b | Assignations d'événements | événement, membre assigné, date (`event_assignees`) ; posées par un membre, par défaut le créateur de l'événement, et pour un événement importé le membre qui a lancé l'import | Indiquer pour qui est un événement | Exécution du contrat | Tant que l'événement existe et que l'assignation n'est pas retirée ; elle survit au départ du groupe, pas à la purge du compte, qui la supprime (#139) | Membres du groupe |
| 3 | Stocks | articles du garde-manger/frigo, quantités, seuils, dates de péremption, code-barres d'un article scanné ou saisi (`stock_items.barcode`, #402) ; photo du code-barres envoyée pour le scan, qui peut montrer l'intérieur du logement : lue en mémoire par apps/web (`apps/web/src/routes/stocks/photo.rs`), ni écrite, ni journalisée, ni transmise à apps/api ou à un tiers — seul le code décodé continue : ses chiffres, ou, pour un code 2D GS1 (DataMatrix, QR, #403), son texte (numéro du produit et, selon le code, date de péremption, lot ou numéro de série), dont apps/api n'utilise que le produit et la date ; un autre code 2D de la photo est ignoré ; aperçu de la caméra du « Scanner en direct » (#807, `apps/web/src/live-scan.js`) : lu image par image sur l'appareil, par le lecteur du navigateur (`BarcodeDetector`) ou par la bibliothèque servie par apps/web (zxing-wasm, exécutée dans la page), jamais envoyé ni enregistré — seuls les chiffres lus partent, par le même formulaire que le code tapé à la main ; la caméra est coupée dès la lecture, à « Arrêter » ou en quittant la page | Gestion de l'inventaire familial | Exécution du contrat | Idem #2 pour les articles ; la photo n'est pas conservée : elle disparaît avec la requête qui l'apporte | Aucun tiers (le code-barres seul est envoyé à Open Food Facts, sans donnée personnelle : voir « Sous-traitants (destinataires) ») |
| 3a | Liens d'un nom d'article vers un type d'aliment (#903, #1134, #1135) | par famille (`ingredient_links`) : le nom d'un article tel qu'un membre l'a saisi (200 caractères au plus) et sa forme normalisée, le type d'aliment qui lui est rattaché (une catégorie Open Food Facts, ou « non alimentaire »), le membre qui a posé le lien en dernier (`created_by`), les dates de création et de mise à jour ; 1 000 liens au plus par famille (`LINKS_MAX`). Écrit quand un membre choisit un type à l'ajout ou à la modification d'un article, à l'import d'un ticket de caisse (ligne 6a) ou à la réception des courses dans le stock ; tout membre peut poser ou remplacer un lien, son auteur, un administrateur ou le propriétaire le supprimer ; lisible par les membres de la famille seulement (RLS forcée, migration 0064) | Rattacher les articles de la famille à un type d'aliment, pour les recettes réalisables avec le stock et le nombre de paquets de la liste de courses | Exécution du contrat | Tant que la famille existe et que le membre qui a posé le lien en reste membre : supprimé quand il quitte la famille, en est retiré ou que son compte est purgé (clé vers `group_members`, `ON DELETE CASCADE`), et avec la famille ; la suppression d'un article laisse le lien de son nom | Aucun tiers |
| 4 | Recettes | recettes, ingrédients, historique des repas, avec l'avis donné quand une recette est marquée faite (#821, #822 : `meal_history.taste`, aimé, neutre ou pas aimé, neutre par défaut, et `meal_history.taste_note`, **texte libre** facultatif de 200 caractères au plus, saisi par le membre ; donnée d'usage du foyer, rattachée au repas comme le reste de l'historique, membre qui l'a marqué fait compris, lisible par les membres de la famille ; aucune donnée de santé n'est demandée, mais un texte libre peut en contenir si le membre en écrit) ; adresse de la page d'où une recette a été importée (`recipes.source_url`, #405) ; recettes choisies pour les prochaines courses, avec leur statut, le nombre de personnes, le jour et le repas (midi ou soir) où elles sont prévues (#811) et le membre qui les a choisies (`recipe_selections`, #469) ; pour une recette copiée depuis la bibliothèque (ligne 4b), la publication d'où elle vient (`recipes.library_recipe_id`, #907), qui ne nomme ni son auteur ni sa famille ; pour une recette dont le superadmin a retiré la publication, le blocage de sa republication (`library_withdrawn_sources`, #908 : la recette, la publication retirée, la date ; aucun compte), lisible par la famille | Suggestions de repas (algorithme local, pas d'IA tierce) ; choix des recettes à réaliser | Exécution du contrat | Idem #2 | Aucun tiers (à l'import, le serveur télécharge la page de la recette sans donnée personnelle : voir « Sous-traitants (destinataires) ») |
| 4a | Contraintes alimentaires (#817) | **allergies** d'un membre — **donnée de santé** (art. 9) : catégorie Open Food Facts concernée (`en:peanuts`…), date d'ajout (`user_allergies`), et, pour chaque famille dont il est membre, qui en est informé (`allergy_sharing.share`) : `public` (son nom et l'allergie, à toute la famille), `anonymous` (le seul fait qu'un membre de la famille est allergique ; la catégorie sert au calcul du serveur et n'est jamais renvoyée), `private` (rien, à personne), **`private` par défaut** ; **aversions** du membre (`user_dislikes`), jamais partagées ; **équipements de cuisine** du foyer (`group_equipment`) et ceux qu'une recette demande (`recipes.required_equipment`), codes d'une liste fermée, non sensibles. Aucune gravité, aucun texte libre. | Écarter ou signaler les recettes qui ne conviennent pas à un membre ou à sa famille (#818) | Allergies : **consentement explicite** (art. 9(2)(a)), donné par la saisie du membre lui-même — la première allergie ne s'enregistre qu'une case de consentement cochée, distincte des CGU, sur « Mes allergies et aversions » (#819), qui affiche ensuite le consentement donné et la date de la plus ancienne allergie —, allergie par allergie et famille par famille, et retiré aussi simplement : retrait d'une allergie, passage à `private`, ou « tout effacer » (`DELETE /me/dietary-constraints`, art. 7(3)). Aversions et équipements : exécution du contrat | Tant que le membre garde l'allergie ou l'aversion : supprimée à son retrait, par « tout effacer » ou à la purge du compte ; un niveau de partage, jusqu'à ce que le membre quitte la famille, en soit retiré ou qu'elle soit supprimée ; les équipements, tant que la famille existe | Aucun tiers. Dans la famille, ce que le niveau choisi ouvre, et rien d'autre : la lecture d'un autre membre passe par trois fonctions de la base (0057), recalculées à chaque lecture, sans copie. Ni le journal d'audit, ni les journaux techniques, ni une notification ne portent une allergie, un niveau ou un changement de niveau |
| 4b | Bibliothèque de recettes (#905, #906, #907, #908, #911, #947, #989) | **publication** : instantané d'une recette de la famille pris au moment où un membre la publie — nom, instructions, nombre de personnes, durée, ingrédients avec quantité, unité, caractère facultatif et mois de saison (`library_recipes`, `library_ingredients`), et, pour une recette importée, l'adresse de la page d'où elle vient (`library_recipes.source_url`, #911, arbitrage du responsable de traitement du 2026-11-20 : elle désigne un site, pas le publieur ni sa famille ; seule une adresse `http` ou `https` est publiée) ; ni photo, ni pièce jointe ; republier remplace l'instantané, et une modification de la recette ne le suit pas. Les champs sont du **texte libre** saisi par la famille : aucune donnée personnelle n'y est demandée, mais un nom ou des instructions peuvent en contenir si le membre en écrit. Les CGU (version 2026-11-20, « Vos contenus ») l'interdisent, et le superadmin peut retirer une publication qui les enfreint (ligne 4c). Les dates de publication et de dernière mise à jour sont celles de la publication (`library_recipes.published_at`, `updated_at`), lisibles par tous ses lecteurs. **Lien avec le publieur** (`library_recipe_publishers`) : le compte qui a publié et la recette d'origine, qui désigne la famille d'où elle vient ; une politique RLS ne le montre qu'au publieur lui-même, et aucune route de l'API ne le renvoie à quelqu'un d'autre — ni aux lecteurs de la bibliothèque, ni au superadmin, ni au propriétaire de la famille. Les tables de la publication n'ont aucune colonne qui désigne un compte, une famille ou une recette. Dans la famille, un membre qui tente de publier une recette déjà publiée apprend qu'un autre membre l'a fait (409 `published_by_another_member`), sans savoir lequel. **Copie** : tout membre d'une famille, celle d'où vient la publication comprise, peut copier une publication dans sa famille ; la copie est une recette de cette famille (ligne 4), créée par lui, qui ne suit pas la publication | Partager des recettes entre familles : une recette publiée est lisible par tout utilisateur connecté, quelle que soit sa famille, qui peut la copier dans la sienne | **Consentement explicite** (art. 6(1)(a)) du membre qui publie, donné recette par recette : sans `{"consent": true}`, rien n'est publié (`POST /groups/{id}/recipes/{recipe_id}/publish`, 400 `consent_required`) ; l'écran de publication (`/recipes/{id}/publish`, #911) dit ce qui devient visible et ce qui ne l'est pas, rappelle de n'y mettre aucune donnée d'un tiers, et ne transmet rien tant que la case de consentement n'est pas cochée ; republier redemande ce consentement ; retiré en dépubliant, ce qui ne reprend pas les copies déjà faites. Peut publier une recette le membre qui peut la modifier (seuil `recipes_edit` de la famille, #866), qu'il l'ait écrite ou non. 50 publications au plus par famille, et 200 au plus par compte, toutes familles confondues (#989) | Jusqu'au retrait de la publication, qui la supprime avec ses ingrédients et le lien avec son publieur : par le publieur, à tout moment ; par le propriétaire de la famille d'où elle vient, quel que soit le publieur, ancien membre compris ; au départ du publieur de cette famille (départ ou retrait par un administrateur) ; par le superadmin, avec ou sans signalement (ligne 4c) ; à la purge du compte du publieur. Elle survit à la suppression de sa recette d'origine. Elle survit aussi à la suppression de la famille, et son publieur la retire encore lui-même : il liste ses publications et retire chacune sans passer par une famille (`GET /library/recipes/mine`, `DELETE /library/recipes/{id}`, #947), routes qui ne montrent et ne retirent que les siennes. Les copies faites par d'autres familles restent les recettes de ces familles après le retrait ; leur lien vers la publication est effacé (`ON DELETE SET NULL`) | Tous les utilisateurs connectés du service : le contenu de la publication, jamais son publieur ni sa famille. Aucun tiers |
| 4c | Signalements de la bibliothèque et modération (#908) | par signalement (`library_reports`) : la publication visée, le compte qui signale, le motif dans une liste fermée de six (`illegal`, `copyright`, `hateful`, `spam`, `health_hazard`, `other`), un commentaire facultatif en **texte libre** de 500 caractères au plus, la date ; la décision — classé (`dismissed`), publication retirée (`withdrawn`) ou publication disparue autrement (`lapsed`) — et sa date. Un signalement par compte et par publication. Le superadmin lit, pour chaque signalement, le motif, le commentaire, l'état, les dates et le nom de la publication tant qu'elle existe — **jamais le compte qui signale** ; l'API ne le montre à personne, au publieur moins qu'à quiconque | Modérer un contenu visible de tous les utilisateurs : recevoir les signalements, retirer une publication illicite ou contraire aux conditions d'utilisation | Intérêt légitime (protéger les utilisateurs et les droits des tiers d'un contenu publié dans le service) | Un signalement ouvert reste jusqu'à sa clôture : classement ou retrait par le superadmin, ou, si la publication disparaît autrement (retrait par le publieur ou le propriétaire, départ ou purge du publieur), clôture `lapsed` par la purge horaire. Un signalement clos est supprimé par la purge horaire qui suit les **6 mois** de sa clôture (`library_reports.closed_at`, arbitrage du responsable de traitement du 2026-11-20) ; la purge du compte qui signale supprime ses signalements. Le signalement survit à la publication qu'il vise, pour que la décision et ce qui l'a motivée restent lisibles jusqu'à ce terme | Le superadmin, sans l'identité de qui signale. Aucun tiers |
| 5 | Liste de courses | articles à acheter, source (manuel/recette/stock bas) | Liste de courses partagée | Exécution du contrat | Idem #2 | Aucun tiers |
| 6 | Budget | dépenses saisies manuellement (montant, nom, date, catégorie, membre qui l'a payée — `paid_by`, #638, vidé quand il quitte la famille) ; catégories de dépense de la famille (nom, couleur, plafond mensuel facultatif, `budget_categories`, #532) et plafond mensuel de la famille et interrupteurs de ses alertes de plafond (`budget_settings`, #536) ; alertes de plafond déjà envoyées : mois, catégorie, seuil (`budget_alerts`, #536, aucune donnée personnelle) | Suivi du budget alimentaire familial | Exécution du contrat | Idem #2 | Aucun tiers |
| 6a | Lecture de tickets de caisse (#1036, #1039, #1040, #1041, #1042, #1045) | le fichier du ticket téléversé par un membre (PNG, JPEG, WebP ou PDF), qui peut montrer l'enseigne et l'adresse du magasin, la date et l'heure d'achat, les articles et leurs prix, et selon le ticket les derniers chiffres d'une carte bancaire ou un numéro de fidélité, rangé dans le stockage objet (MinIO, désigné par `receipts.storage_key`) ; en base (`receipts`) : enseigne et date d'achat lues (`store_name`, `purchased_on`, vides quand la lecture ne les trouve pas), type et taille du fichier, membre qui l'a téléversé (`uploaded_by`), dates de lecture et d'import (`created_at`, `imported_at`) ; le lien de chaque dépense importée vers son ticket (`budget_entries.receipt_id`). Le texte lu n'est ni conservé, ni journalisé, ni renvoyé en entier : seuls les libellés des articles, l'enseigne, la date et le total sont proposés au membre, qui les corrige avant l'import vers les stocks et, à sa demande, le budget (une dépense par article au prix supérieur à 0) | Remplir le stock et le budget de la famille à partir d'un ticket de caisse, et garder le ticket comme justificatif des dépenses qui en sont importées | Exécution du contrat | Ticket lu et jamais importé : 24 h après sa lecture (`created_at`) ; importé sans le budget : supprimé à l'import ; importé au budget : tant qu'une dépense le désigne — la suppression de la dernière le supprime aussitôt (#1045) —, et 30 jours après son import (`imported_at`) s'il n'en a donné aucune (arbitrage du responsable de traitement du 2026-12-02) — ces deux durées appliquées par la purge de conservation horaire (ci-dessous). Supprimé aussi avec la famille, et à la purge du compte qui l'a téléversé (ci-dessous), les dépenses restant, sans lien vers lui. Le fichier part avec la ligne : juste après la transaction de la purge, dans la transaction de l'import, de la suppression de la dernière dépense ou de la suppression de la famille ; un fichier dont la suppression échoue, ou écrit sans que sa ligne aboutisse, est supprimé par le balayage quotidien des orphelins (ligne 2). Une ligne dont le fichier manque est traitée comme celle d'une pièce jointe : rien ne la supprime avant ses durées, et son lien d'export ne mène à rien | Aucun tiers : la lecture se fait sur le serveur, dans l'image de l'API (Tesseract pour les images, poppler pour les PDF, sans accès au réseau) ; si elle passait par un service distant, ce serait un nouveau traitement à déclarer |
| 7 | Messagerie | contenu des messages (chiffré au repos via `pgcrypto`) | Communication au sein du groupe familial | Exécution du contrat | Idem #2 | Aucun tiers |
| 7a | État de lecture de la messagerie | un horodatage par (groupe, membre), avancé quand le membre ouvre la messagerie (`message_read_state`) | Compter les messages non lus de ce membre | Exécution du contrat | Tant que le groupe existe ; survit au départ du groupe, pas à la purge du compte, qui la supprime (#139) | Aucun tiers |
| 7b | Notifications dans l'application (#534) | par destinataire : type (`agenda_reminder`, `stock_expiry`, `message`, `invitation`, `grocery_item`, `budget_alert`, `agenda_change`), groupe, identifiant de l'élément visé, texte court (titre et date de l'événement, nom de l'article, nom affiché du membre à l'origine de l'action, nom du groupe, nom de la catégorie de dépense — jamais le contenu d'un message, chiffré au repos, ligne 7), membre à l'origine de l'action (`actor_id`, vide pour les jobs), clé d'unicité des jobs, dates de création et de lecture (`notifications`) ; par compte, l'heure du récapitulatif de péremption, de 0 h à 23 h, heure de Paris, 9 h par défaut (`users.expiry_digest_hour`), et si le récapitulatif est envoyé, activé par défaut, l'heure restant gardée quand le membre le désactive (`users.expiry_digest_enabled`, #853) — réglées sur `/account/notifications`, exportées dans le profil, et le jour de son dernier passage (`users.expiry_digest_sent_on`), qui le borne à un par jour (#700). ; par compte encore, s'il est prévenu quand un autre membre ajoute, modifie ou supprime un événement qu'il voit, trois interrupteurs activés par défaut, comptes existants compris (`users.notify_agenda_added`, `users.notify_agenda_changed`, `users.notify_agenda_deleted`, #853, un seul réglage `notify_agenda_changes` depuis #848 ; exportés dans le profil ; réglés sur `/account/notifications` ; appliqués aux changements de l'agenda, #849, et aux imports par les deux premiers, #852). Écrites pour un rappel dû (au créateur de l'événement, quel que soit son canal et même sans appareil abonné), un article dont la date de péremption entre dans les 3 jours (`jobs::stock_expiry`, à chaque membre, une fois par article et par date), le récapitulatif quotidien des articles de quantité non nulle périmés ou dont la date tombe dans les 3 jours (`jobs::stock_expiry_recap`, #566, à chaque membre, à l'heure qu'il a choisie : leur nombre et au plus deux noms, sans quantité ; chaque article une fois par date et par membre, `stock_expiry_announcements` — compte, article, date annoncée —, supprimé avec l'article et à la purge du compte, #700), un message ou un ajout manuel à la liste de courses (aux autres membres), une invitation adressée à une adresse qui a un compte (à ce compte, sans le jeton), une dépense du mois courant qui fait atteindre 80 % ou 100 % du plafond mensuel de la famille, ou dépasser celui de sa catégorie (aux propriétaires et admins de la famille, auteur de la dépense compris, une fois par seuil, par catégorie et par mois, #536), un événement ajouté, modifié ou supprimé par un membre (aux autres membres qui le voient et gardent l'interrupteur de ce changement, un événement privé à ses seuls participants, jamais pour un événement importé : nom affiché de l'auteur, titre, et date ou champs modifiés, #849), un import de calendrier qui a créé ou modifié au moins un événement (une seule notification par import, aux autres membres qui gardent l'interrupteur des ajouts ou celui des modifications et voient au moins un de ces événements — un événement importé rendu privé, à ses seuls participants : nom affiché du membre qui l'a lancé et nombre des événements que le destinataire voit, sans titre, #852). Événements arbitrés le 2026-10-21. Lues, marquées lues et (personne ne le fait encore) supprimées par leur seul destinataire : politique RLS par destinataire (migration 0036) | Montrer dans l'application ce qui s'est passé, indépendamment des notifications envoyées aux appareils | Exécution du contrat | 30 jours après leur création, lues ou non (`NOTIFICATION_RETENTION_DAYS`, arbitrage du 2026-10-21), par la purge horaire ; plus tôt avec le groupe, et à la purge du compte destinataire ou du compte à l'origine de l'action (son nom affiché peut figurer dans le texte) | Aucun tiers pour leur contenu ; pour un appareil `fcm` de l'application Android, le type de la notification et son identifiant opaque partent en clair à Google (Firebase Cloud Messaging, #1003 : voir « Sous-traitants (destinataires) » et « Transferts hors de l'Union européenne ») ; exportées à leur destinataire (`notifications`) |
| 8 | User admin (superadmin) | liste des groupes/utilisateurs à l'échelle globale, avec pour chaque groupe s'il a un propriétaire ; pour un groupe resté sans propriétaire seulement, la liste de ses membres (nom affiché, email, rôle, date d'arrivée, compte désactivé ou en suppression demandée) et la désignation de l'un des membres actifs comme propriétaire (#323) ; désactivation et réactivation d'un compte, date de désactivation (`users.deactivated_at`) et date de l'email d'avertissement (`users.deactivation_notice_sent_at`) ; demande de réactivation du titulaire, sa date et son message facultatif de 1000 caractères au plus (`account_reactivation_requests`, #289), date du premier refus depuis la désactivation (`users.reactivation_refused_at`) | Support technique/maintenance de la plateforme | Intérêt légitime (exploitation du service) | La désactivation n'efface rien et dure jusqu'à la réactivation, qui efface les deux dates. La demande de réactivation — une en attente à la fois — est supprimée par la décision du superadmin (réactivation ou refus) ou par la purge du compte ; tant qu'elle est en attente, la purge à 2 ans et son email d'avertissement sont suspendus, si c'est la première depuis la désactivation — pas la purge d'un compte dont la suppression a été demandée (ci-dessous). Le premier refus depuis la désactivation date `reactivation_refused_at` : une nouvelle demande reste possible mais ne suspend plus rien (arbitrage du responsable de traitement du 2026-09-29) ; il efface aussi la date de l'email, si bien que, si l'avertissement était déjà parti, un nouveau part une fois l'échéance à 30 jours ou moins, et la purge a lieu 30 jours après lui au plus tôt ; elle n'a de toute façon jamais lieu moins de 30 jours après le refus, que ce nouvel email parte ou non (#296). Ce report de 30 jours n'a lieu qu'une fois : un refus suivant supprime la demande sans rien changer d'autre, ni la date du premier refus ni celle de l'email, et ne repousse donc plus la purge (arbitrage du responsable de traitement du 2026-10-02, #313). `reactivation_refused_at` est effacé par la réactivation, une nouvelle désactivation et la purge. Sans réactivation, le compte est purgé (voir « Droit à l'effacement » ci-dessous) après 2 ans de désactivation — durée recommandée par la CNIL pour un compte inactif, arbitrage du responsable de traitement du 2026-09-28 (#256) ; son titulaire est averti par email 30 jours avant (de nouveau après le premier refus, s'il suit un avertissement, dans le cas ci-dessus), et la purge n'a jamais lieu moins de 30 jours après cet email ; s'il n'a pas pu partir, elle a lieu au plus tôt 2 ans et 30 jours après la désactivation. Exception : un compte dont la suppression a été demandée est purgé au terme de ses 30 jours de grâce, désactivé ou non, demande de réactivation en attente ou non, refus ou non (ligne 1, #139) | Scaleway (l'email d'avertissement : adresse et nom affiché du compte, dates de désactivation et de purge, identité et contact du responsable) |
| 9 | Import calendrier Google | URL de flux iCal privée (chiffrée), libellé, date du dernier import, événements importés et leur identifiant externe | Miroir en lecture seule d'un agenda Google externe | Consentement explicite (l'utilisateur fournit volontairement l'URL) | Jusqu'à la suppression de l'import par un administrateur ou le propriétaire du groupe, ou du groupe ; les événements importés restent après la suppression de l'import sauf si leur suppression est demandée avec lui ; la purge du compte du membre qui a configuré l'import supprime l'import, URL de flux comprise, et laisse ses événements dans le groupe (#139) ; l'import part de même, URL de flux comprise, avec ce compte s'il est supprimé faute d'avoir jamais vérifié son adresse (ligne 1 ; 0075, #1042) | Hébergeur du flux (Google en pratique ; le code accepte toute URL `http`/`https`), interrogé par le serveur à chaque import lancé par un membre — aucune synchronisation en arrière-plan |
| — | Logs d'audit (transverse) | horodatage, acteur, action, cible, métadonnées (identifiants et compteurs) ; actions journalisées : export, demande et annulation de suppression de compte, demande de réactivation d'un compte désactivé, purge, suppression de groupe (y compris par la purge, faute de membre), transfert de propriété (y compris par la purge, par la réactivation d'un membre d'un groupe sans propriétaire et par la désignation du superadmin, avec le motif), changement de rôle, consultation des listes et des membres d'un groupe sans propriétaire, désactivation et réactivation d'un compte et refus d'une demande de réactivation par le superadmin, classement d'un signalement de la bibliothèque, retrait d'une publication et levée du blocage de sa recette par le superadmin (#908 : identifiants de la publication ou du signalement et compteurs, jamais le compte qui signale ni le publieur) — les connexions ne le sont pas | Traçabilité de sécurité, obligations RGPD (preuve des actions d'export/suppression) | Intérêt légitime | 6 mois glissants (recommandation de la CNIL pour les journaux, délibération n° 2021-122), appliqués par la purge de conservation horaire (#138) ; la purge d'un compte supprime aussitôt les entrées dont il est l'acteur, et elles partent de même avec un compte supprimé faute d'avoir jamais vérifié son adresse (ligne 1 ; 0075, #1042) ; restent, pour la même durée, celles qui le concernent sans être de son fait (voir « Droit à l'effacement » ci-dessous) (#139). Le minimum d'un an du décret n° 2021-1362 a été écarté : il vise les hébergeurs et les services de communication au public, pas une application familiale portée par une personne physique — arbitrage du responsable de traitement du 2026-09-19, à revoir si le service change de nature. La bibliothèque de recettes (ligne 4b), lisible par tous les utilisateurs connectés quelle que soit leur famille, ne change pas cette nature : arbitrage du responsable de traitement du 2026-11-21 (#961), qui maintient les 6 mois | Aucun tiers |
| — | Accès au serveur de test (VPN Tailscale, #684) | pour chaque personne dont un appareil est inscrit au tailnet du staging (famille, administration) : adresse et nom de son compte Google, groupe d'accès (`famille` ou `admin`) ; pour chaque appareil : nom, nom d'hôte, système, version du client, *user agent*, langue, adresse IP publique, clé publique, adresse dans le tailnet, dates et heures de connexion, journaux de ses connexions avec les autres appareils (ouverture, fermeture, volumes) | Restreindre l'accès au serveur de test aux appareils inscrits, sans port ouvert sur la box | Intérêt légitime (sécurité du serveur de test) | Appareil : tant qu'il est inscrit ; il perd l'accès 90 jours après sa dernière authentification, ou aussitôt retiré de la console. Journal d'audit de la configuration : 90 jours chez Tailscale, non réglable. Journaux des connexions entre appareils (Inter-Node Traffic Logs, journaux des clients envoyés à `log.tailscale.com`) : durée inconnue, non publiée. Après le retrait d'un appareil, Tailscale ne donne pas de durée (voir « Sous-traitants (destinataires) ») | Tailscale (coordinateur, hors UE : voir « Transferts hors de l'Union européenne ») ; Google (authentification de la personne, pour son propre compte) |
| — | Journaux techniques (transverse) | ce que les conteneurs du cluster de production écrivent sur leur sortie — api, web, Postgres, MinIO, Traefik et les composants de la plateforme : messages de fonctionnement et d'erreur, horodatés, rattachés à leur namespace, leur pod et leur conteneur (#437). Les applications n'y écrivent pas l'adresse IP des clients, mais un message peut citer l'identifiant d'un compte ou d'un groupe, ou une valeur reprise d'une erreur (celle du relais email ou de Postgres, par exemple) ; ceux de Traefik et de Postgres peuvent contenir une adresse IP | Diagnostiquer une panne, détecter et comprendre un incident de sécurité | Intérêt légitime (fonctionnement et sécurité du service) | 14 jours dans Loki (`retention_period: 336h`, `platform/components/observability/loki.yaml` de la branche de déploiement), après quoi son compacteur les supprime à son passage suivant, dans les heures qui suivent ; le nœud garde aussi les derniers journaux de chaque conteneur jusqu'à leur rotation par kubelet. La purge d'un compte ne les touche pas : ils s'effacent à ce terme | Aucun tiers : Loki tourne dans le cluster, sur le VPS (voir « Hébergeur du VPS ») |
| 12 | RGPD (export/suppression) | export à la demande (Art. 20), demande/annulation de suppression (Art. 17) | Exercice des droits RGPD | Obligation légale | L'export n'est pas persisté côté serveur (généré à la demande, retourné directement). Il omet les secrets d'accès (liste dans la politique), dont l'URL d'un flux calendrier (ligne 9, l'import y figure sans elle), et les deux clés d'abonnement d'un appareil aux notifications (`push_subscriptions.p256dh`, clé publique du navigateur, et `auth`, secret d'authentification ; ligne 2a, #862 : l'appareil y figure sans elles) — créées et gardées par le navigateur, elles ne servent qu'à chiffrer pour lui la charge utile, et le secret `auth` circulerait dans l'export sans rien apprendre à la personne (arbitrage du responsable de traitement du 2026-11-21). Il omet aussi les liens d'un nom d'article vers un type d'aliment (ligne 3a) : un réglage de la famille, dont seule la colonne `created_by` désigne la personne, et qui part avec son appartenance (`apps/api/tests/rgpd_flow.rs`, #903) | Aucun tiers |

## Application Android

L'application Android (#665, `apps/mobile/`) n'est pas un traitement à
part : c'est une coquille Capacitor dont la WebView ouvre le site à son
adresse https (modèle A de `docs/front-stack-study.md` § 2). Les données
qu'elle montre et saisit sont celles des catégories ci-dessus, servies et
conservées par le même serveur. L'APK n'embarque aucun SDK tiers
d'analytics, de publicité ni de rapport de plantage : ses seules
dépendances sont Capacitor (`@capacitor/android`, `@capacitor/app`,
`@capacitor/local-notifications`) et les
bibliothèques AndroidX (`apps/mobile/package.json`,
`apps/mobile/android/app/build.gradle`), et il ne contacte que l'origine du
site. Diffusé signé, en release GitHub, hors Play Store (#666,
`.github/workflows/mobile-release.yml`) ; la variante `staging`, qui ouvre
le serveur de test, n'est jamais publiée.

| Permission (manifeste) | Usage | Demandée à la personne |
|---|---|---|
| `INTERNET` | ouvrir le site | non : accordée à l'installation |
| `CAMERA` | photographier le code-barres d'un article de stock (ligne 3) ; la photo suit le chemin du navigateur, lue sans être conservée ; ou le lire dans l'aperçu de la caméra (« Scanner en direct », #807), sur l'appareil, sans image envoyée | oui, au premier usage ; refusable, le reste fonctionne sans |
| `fr.watallo.mhome.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION` | permission interne ajoutée par AndroidX (`androidx.core`), propre à l'application : aucune autre application ne peut l'obtenir ; aucune donnée | non |
| `POST_NOTIFICATIONS` | afficher les rappels d'événements programmés sur le téléphone (#668, ligne 2a) | oui, à partir d'Android 13, sur un bouton de « Notifications de rappel » ; refusable : aucun rappel n'est alors programmé sur le téléphone |
| `SCHEDULE_EXACT_ALARM` | déclencher ces rappels à l'heure exacte malgré l'économie de batterie | oui, à partir d'Android 14, dans les réglages « Alarmes et rappels », depuis la même page avec une explication ; refusable : les rappels partent en alarme non exacte |
| `RECEIVE_BOOT_COMPLETED`, `WAKE_LOCK` | ajoutées par le plugin `@capacitor/local-notifications` : reprogrammer les rappels après un redémarrage du téléphone, et réveiller le téléphone à leur heure ; aucune donnée | non : accordées à l'installation |

Ni position, ni contacts, ni stockage partagé, ni micro.

**Rappels programmés sur le téléphone (#668).** Pour un membre dont les
rappels passent par notification (canal `push` ou `both`), le script
`apps/web/src/local-reminders.js`, chargé dans les seules pages de
l'application, lit `GET /account/notifications/upcoming` (relais de
`GET /account/reminders/upcoming`, #667 : 30 jours, 64 échéances au plus)
à chaque page et à chaque retour au premier plan, annule tout ce que
l'application a programmé, et reprogramme la liste avec le plugin
`@capacitor/local-notifications` (8.3.1, MIT, sans SDK tiers ni
communication réseau). Android garde sur le téléphone, par rappel et
jusqu'à son heure : un identifiant entier dérivé de l'UUID de
l'échéance, le titre de l'événement, un texte portant son heure (ou
« toute la journée ») et sa date, l'heure du rappel, et le lien vers
l'événement dans l'agenda (UUID de l'événement, de la famille, instant de
l'occurrence). Stockage local de l'application, exclu de la sauvegarde et
du transfert comme la session (ci-dessous) ; aucun tiers : la
notification est affichée par Android sans réseau, sans service de
notification. Canal `email` : liste vide, rien n'est programmé. Réponse
401 (déconnexion, compte désactivé ou supprimé) : tout est annulé. La
notification affiche le titre (texte arrêté le 2026-11-01), visible sur
l'écran verrouillé selon les réglages du téléphone. Limite assumée : un
événement modifié pendant que le téléphone est hors ligne garde son rappel
à l'ancienne heure jusqu'à la synchronisation suivante.

La session est un cookie de la WebView, propre à l'application.
`allowBackup="false"` et `dataExtractionRules` (tous les domaines exclus)
la tiennent hors de la sauvegarde Android et du transfert d'appareil
(`apps/mobile/android/app/src/main/AndroidManifest.xml`).

Le téléchargement de l'APK passe par GitHub (GitHub, Inc., États-Unis),
qui voit l'adresse IP et le *user agent* de qui le télécharge ; le service
n'en reçoit rien. La qualification de ce flux et son mécanisme de
transfert hors UE ne sont pas établis : à faire avant la diffusion aux
familles. Play Protect et Android System
WebView, composants de Google sur le téléphone, transmettent à Google selon
les réglages du téléphone, hors du contrôle de l'application.

## Droit à l'effacement — modalités de purge

Décrit en détail dans `docs/privacy-policy.md` et implémenté par
`apps/api/src/jobs/account_purge.rs` : à l'expiration du délai de grâce de
30 jours suivant `POST /account/delete` — que le compte ait été désactivé
depuis ou non (#139), et qu'une demande de réactivation soit en attente ou
non — ou après 2 ans de désactivation par le superadmin sans première
demande de réactivation en attente (ligne 8, #256, #289), le job de purge,
en une
transaction par compte, et — pour un compte jamais vérifié de plus de 7
jours, auteur d'un contenu partagé avec une famille (ligne 1, #1068) — la
purge de conservation horaire, en une transaction par passe, avec la même
opération (`account_purge::anonymise`) :

1. Supprime les lignes que le schéma rattache au compte par
   `ON DELETE CASCADE` — la ligne `users` n'étant qu'anonymisée, aucune
   cascade ne se déclenche d'elle-même : identités OAuth
   (`oauth_identities`), sessions, jetons de vérification et de
   réinitialisation, appartenance aux groupes et rôle (`group_members`),
   état de lecture de la messagerie (`message_read_state`), assignations
   d'événements (`event_assignees`), demande de réactivation en attente
   (`account_reactivation_requests`, #289), appareils abonnés aux
   notifications (`push_subscriptions`, #306), notifications adressées au
   compte dans l'application (`notifications`, #534), allergies, niveaux
   de partage et aversions alimentaires (`user_allergies`,
   `allergy_sharing`, `user_dislikes`, #817), et, avec l'appartenance aux
   groupes, les liens d'un nom d'article vers un type d'aliment que le
   compte a posés en dernier (`ingredient_links`, ligne 3a, #903).
2. Supprime la part personnelle des autres tables : les entrées
   `audit_log` dont le compte est l'acteur, les notifications que ses
   actions ont adressées aux autres membres (`notifications.actor_id`,
   #534 : leur texte peut porter son nom affiché), les invitations qu'il a
   émises (adresses de tiers comprises) et les imports calendrier qu'il a
   configurés (`calendar_imports`, URL de flux comprise — un porteur
   d'accès à un agenda externe ; les événements importés restent), les
   recettes qu'il a publiées dans la bibliothèque (`library_recipes`, avec
   leurs ingrédients et leur lien avec lui, #905 ; les copies faites par
   d'autres familles restent, ligne 4b) et les signalements qu'il a faits
   (`library_reports`, #908 : leur commentaire peut dire n'importe quoi de
   lui), et les tickets de caisse qu'il a téléversés, importés ou non
   (`receipts`, #1042 : le fichier peut montrer les derniers chiffres de sa
   carte ou son numéro de fidélité ; les dépenses qui en ont été importées
   restent, sans lien vers lui). Leurs fichiers sont supprimés juste après
   la transaction, et, si cette suppression échoue, par le balayage
   quotidien des fichiers orphelins (ligne 2).
3. Anonymise la ligne `users` : email et nom remplacés, mot de passe
   haché, date de déclaration d'âge et acceptation des CGU (version et
   date) effacés, référence à la photo de profil (`avatar_key`, #467)
   effacée, `deleted_at` renseigné. Le fichier de la photo est supprimé
   juste après la transaction, et, si cette suppression échoue, par le
   balayage quotidien des fichiers orphelins (ligne 2).
4. Écrit, sans acteur, une entrée `audit_log` `account_purged` qui
   date la purge (métadonnée `reason` `unverified` quand c'est la purge de
   conservation qui l'a faite, #1068), une entrée `ownership_transferred` par groupe dont
   il transfère la propriété et une entrée `group_deleted` par groupe
   qu'il supprime faute de membre (ci-dessous).

Arbitrage du responsable de traitement du 2026-09-19 (#139) : est
supprimé tout ce qui n'est pas du contenu partagé avec le groupe. Le
contenu partagé reste, rattaché à la ligne anonymisée : événements, pièces
jointes et leurs fichiers, tâches cochées
(`event_occurrence_completions`), messages, stocks, recettes, sélections
de recettes (`recipe_selections`), historique des repas, liste de courses,
budget, et les groupes créés par le compte.
Cette conservation est portée par les conditions générales
d'utilisation (« Vos contenus »), qui nomment les recettes sans encore
citer leurs sélections (à reprendre avec #1165). Exception (arbitrage du
responsable de traitement du 2026-10-04, #323) : un groupe que la purge
laisse sans aucun membre est supprimé, avec tout son contenu — plus
personne ne peut le voir ni le supprimer. Les lignes partent dans la
transaction de la purge ; les fichiers des pièces jointes et des tickets
de caisse juste après,
et, si cette suppression échoue, par le balayage quotidien des fichiers
orphelins (ligne 2). Une recette publiée dans la bibliothèque n'est pas
du contenu partagé avec le groupe : la purge la supprime (étape 2), et
seules restent les copies que des familles en ont faites, qui sont leurs
recettes. Restent aussi, jusqu'au
terme de leurs 6 mois, les entrées `audit_log` qui concernent le compte
sans être de son fait : `account_purged` et les `ownership_transferred`
écrites par sa purge, celles d'un autre acteur qui le désignent
(changement de rôle, transfert de propriété, action du superadmin), et
les `ownership_transferred` qui le désignent comme successeur à la purge
d'un autre compte. Elles ne désignent plus qu'un identifiant anonymisé.
Reste enfin une invitation adressée à l'adresse du compte, jusqu'à son
acceptation, la suppression du groupe ou le terme de ses 30 jours
(ligne 1c). Hors de la base, la copie de ce que la purge supprime ou
anonymise reste dans les sauvegardes de la base jusqu'à la fin de leur
fenêtre, 31 jours environ (« Sauvegardes de la base » ci-dessus), et
les journaux techniques qui citeraient l'identifiant du compte restent
jusqu'à leur terme de 14 jours dans Loki, ou jusqu'à leur rotation par
kubelet pour la copie du nœud (ligne « Journaux techniques »).

Le job tourne une fois par heure, dès le démarrage de l'API, aux mêmes
conditions que la purge de conservation ci-dessous : quatorze des tables qu'il
vide (`groups`, `group_members`, `message_read_state`, `event_assignees`,
`invitations`, `calendar_imports`, `notifications`,
`stock_expiry_announcements`, `user_allergies`, `allergy_sharing`,
`user_dislikes`, `library_recipes`, `library_reports`, `receipts`) sont sous une
politique RLS forcée, et
sur un rôle sans `BYPASSRLS` il refuse de tourner plutôt que de marquer un
compte purgé en laissant ces lignes en place.

Un compte peut devenir propriétaire d'un groupe pendant son délai de grâce
(en en créant un, ou parce qu'on lui en a transféré la propriété). La purge
transfère alors la propriété, dans la même transaction, et l'inscrit au
journal (`ownership_transferred`, sans acteur). Ordre de succession, le
plus ancien d'abord dans chaque rang (`joined_at`, puis `user_id`) :
administrateurs actifs, membres actifs, administrateurs dont la
suppression est demandée (`deletion_requested_at` — ils peuvent encore
l'annuler), membres dont la suppression est demandée. Un membre désactivé
par le support (`deactivated_at`) n'hérite jamais : s'il ne reste que de tels
membres, le groupe reste sans propriétaire et ils gardent leur
appartenance — jusqu'à ce que le superadmin réactive l'un d'eux, ce qui
rejoue la succession sur les membres du moment, ou désigne un
propriétaire parmi les membres actifs (ni désactivés ni en suppression
demandée), le seul levier de secours (arbitrage du 2026-10-04, #323). Un
groupe dont le compte était le seul membre est supprimé avec son
contenu (même arbitrage, qui remplace celui du 2026-09-28).

Le membre qui devient ainsi propriétaire — héritier de la purge, membre
réactivé ou désigné — en est averti (#323) : un avis s'affiche sur sa page
d'accueil jusqu'à ce qu'il en prenne connaissance, et un email part au
passage horaire suivant du même job, quelles que soient ses préférences de
rappel (un email refusé par le relais est retenté au passage suivant).
Les dates de l'avis sont portées par son appartenance au groupe
(`group_members.ownership_*`) et partent avec elle.

Un compte purgé ne peut plus se connecter par aucune voie : la connexion
par mot de passe et l'extracteur de session refusent une ligne
`deleted_at` ; ses sessions, son identité Google et ses jetons sont
supprimés ; la vérification d'email et la réinitialisation du mot de passe
refusent un jeton d'un compte `deleted_at` ; la connexion avec Google ne
retrouve ni l'identité ni l'email, et crée un compte nouveau, distinct.

Un compte désactivé par le support (`deactivated_at`) n'obtient plus de
session ordinaire (#289). Avec de mauvais identifiants, la connexion par
mot de passe répond comme pour un identifiant inconnu. Avec les bons — mot
de passe sur une adresse vérifiée, ou profil Google vérifié, qui retrouve
le compte par son identité ou son email sans lui lier d'identité (#194) —
elle ouvre une session restreinte (`sessions.restricted`) : l'extracteur
de session la refuse partout (403 `account_deactivated`), sauf sur les
deux routes du compte désactivé (`/account/deactivated` et sa demande de
réactivation) et la déconnexion (`POST /auth/logout`). La vérification
d'email, la
réinitialisation du mot de passe (ses jetons subsistent jusqu'à la purge
de conservation), la demande de lien de réinitialisation et le renvoi de
vérification le refusent comme un identifiant inconnu. La demande de
réactivation (`POST /account/deactivated/reactivation-request`, journal
`account_reactivation_requested`) est acceptée ou refusée par le
superadmin : la réactivation (`POST /admin/users/:id/reactivate`, journal
`admin.user.reactivate`, qui indique si elle répondait à une demande) lui
rend la connexion ; les sessions révoquées à la désactivation le restent,
et la session restreinte est révoquée. Le refus
(`POST /admin/users/:id/reactivation-request/refuse`, journal
`admin.user.reactivation_refuse`) laisse le compte désactivé et date
`reactivation_refused_at` (ligne 8).
Le profil Google n'écrit au compte désactivé que la prise de possession
d'un compte dont l'adresse n'avait jamais été vérifiée, comme sur un
compte actif (#987) : mot de passe et jetons de réinitialisation
supprimés, adresse vérifiée, sessions fermées. Par dérogation à #194,
l'identifiant Google (`sub`) du profil qui en est l'auteur est conservé,
sans être lié au compte (`users.pending_google_sub`) : le compte n'a plus
aucun autre moyen de connexion, et la réactivation lie cette identité
Google au compte puis efface l'identifiant conservé. Si cette identité a
été liée à un autre compte entre-temps, ou si le compte n'a ni moyen de
connexion ni identifiant conservé, la réactivation est refusée (409) et
le compte reste désactivé. L'identifiant conservé vit jusqu'à la
réactivation, et au plus tard jusqu'à la purge du compte, qui l'efface.

## Durées de conservation — purge horaire

`apps/api/src/jobs/retention_purge.rs` (#138) applique, une fois par heure
et dès le démarrage de l'API, les durées du tableau ci-dessus, décidées par
le responsable de traitement le 2026-09-19 sauf date contraire indiquée
sur la ligne :

| Table | Supprimé |
|---|---|
| `audit_log` | entrée de plus de 6 mois (`occurred_at`) |
| `email_verification_tokens` | jeton créé il y a plus de 48 h |
| `password_reset_tokens` | jeton créé il y a plus de 1 h (un jeton utilisé l'est déjà à l'usage) |
| `invitations` | invitation créée il y a plus de 30 jours (une invitation acceptée l'est déjà à l'acceptation) |
| `sessions` | session révoquée, expirée, inactive depuis plus de 7 jours, d'un compte purgé, ordinaire d'un compte désactivé, ou restreinte d'un compte qui ne l'est plus (#289) |
| `notifications` | notification créée il y a plus de 30 jours, lue ou non (#534, durée décidée le 2026-10-21) |
| `library_reports` | signalement clos depuis plus de 6 mois (`closed_at`) ; la même passe clôt d'abord, comme `lapsed`, un signalement ouvert dont la publication n'existe plus. Un signalement ouvert n'est jamais supprimé (#908, durée décidée le 2026-11-20) |
| `users` | compte dont l'adresse n'a jamais été vérifiée (`email_verified` faux), créé il y a plus de 7 jours (`created_at` ; un lien renvoyé depuis ne repousse rien), sans identité Google, sans appartenance à un groupe, ni invitation acceptée, ni ticket de caisse téléversé (#1048), ni contenu partagé avec une famille dont il est l'auteur — groupe, événement, pièce jointe, tâche cochée, message, article de stock, recette, repas, sélection, article de courses, dépense (#1042 : ce contenu reste, comme à la purge d'un compte) —, ni désactivé ni déjà purgé ; ses jetons et autres lignes rattachées partent avec lui, dont les entrées `audit_log` dont il est l'acteur, les invitations qu'il a émises et ses imports calendrier (#834, durée décidée le 2026-11-13 ; clés de 0075, #1042). Le même compte, auteur d'un tel contenu (ticket de caisse téléversé ou non), n'est pas supprimé mais anonymisé dans le même délai, par la même opération que la purge d'un compte (`account_purge::anonymise`) : ligne `users` anonymisée, lignes personnelles et tickets de caisse supprimés, contenu conservé (#1068, arbitrage du 2026-12-04) |
| `receipts` | ticket de caisse lu et jamais importé (`imported_at` vide) depuis plus de 24 h (`created_at`) ; ticket importé depuis plus de 30 jours (`imported_at`) qu'aucune dépense ne désigne (`budget_entries.receipt_id`) ; son fichier est supprimé juste après la transaction, et, si cette suppression échoue, par le balayage quotidien des orphelins (ligne 2) (#1042 ; 30 jours décidés le 2026-12-02) |

Une ligne vit jusqu'à une heure de plus que sa durée **tant que la passe
tourne**, et la passe ne tourne qu'à deux conditions : l'API est démarrée,
et `ADMIN_DATABASE_URL` (à défaut, `DATABASE_URL`) désigne un rôle
`BYPASSRLS`. `invitations` et `receipts` sont sous une politique RLS forcée : sur un autre
rôle, la passe refuse de tourner (erreur journalisée à chaque heure) plutôt
que de ne rien supprimer en se disant réussie. Une interruption de l'API
diffère les suppressions jusqu'au premier passage après le redémarrage ; un
rôle sans `BYPASSRLS` — le recours que `docs/v2-deployment.md` (item 9)
indique avant une restauration — les suspend, API debout, jusqu'à ce que la
configuration soit rétablie. Aucune de ces deux situations n'a de durée
bornée : aucun plafond de suppression n'est donc promis, ni ici ni dans les
documents publics (`docs/privacy-policy.md`, notice de l'art. 14). Ce qui
est publié, c'est la durée de conservation et la fréquence de la passe.

Le contenu créé par l'utilisateur au sein des groupes (événements, messages,
etc.) n'est **pas** supprimé — il reste attribué à l'utilisateur anonymisé,
un choix documenté (le contenu appartient fonctionnellement au groupe
familial partagé, pas uniquement à son auteur). Un utilisateur ne peut pas
demander sa suppression tant qu'il est propriétaire d'un groupe, que ce
groupe ait ou non d'autres membres (transfert de propriété ou suppression
du groupe requis au préalable) — appliqué dans
`apps/api/src/auth/mod.rs::delete_account`.
