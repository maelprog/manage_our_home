# Politique de confidentialité — Manage Our Home

Dernière mise à jour : 2026-12-20.

## Qui est responsable de vos données ?

Manage Our Home est un projet développé et exploité par une personne
physique, désignée ici par un pseudonyme,
[pseudonyme du responsable de traitement — à renseigner avant la mise en
ligne], qui porte l'ensemble des rôles RGPD nécessaires :

- **Responsable de traitement (data controller)** : responsable du registre
  des traitements, de la présente politique, et de la base légale de chaque
  catégorie de données ; en cas de violation de données, c'est lui qui la
  constate, la qualifie, et décide de sa notification à la CNIL, dans les
  72 heures qui suivent sa prise de connaissance.
- **Contact vie privée / DPO de fait** : à l'échelle actuelle (déploiement
  familial/home-lab), un contact documenté suffit ; pas de DPO formel requis
  tant que le volume et la nature des traitements ne l'imposent pas
  légalement.
- **Administrateur technique** : responsable de la sécurité applicative, des
  migrations DB, de la rotation des secrets, et de la réponse technique à
  incident.

**Pour le joindre** : [adresse de contact — à renseigner avant la mise en
ligne]. Cette adresse est dédiée au service et relevée par une personne.
C'est l'adresse à laquelle adresser toute demande d'exercice de vos
droits que les écrans en libre-service ne couvrent pas — rectification hors
interface, opposition, limitation, directives après décès — ainsi que toute
question sur la présente politique.

## Quelles données sont collectées, et pourquoi

Le tableau ci-dessous donne, pour chaque catégorie de données, ce qui est
collecté et la base légale du traitement. La durée de conservation de
chaque catégorie est détaillée plus bas, dans « Combien de temps vos
données sont-elles conservées ? ».

| Catégorie | Exemples | Base légale |
|---|---|---|
| Compte | email, mot de passe (haché), nom affiché ; votre photo de profil si vous en ajoutez une — le fichier envoyé n'est pas conservé : le serveur en garde un petit carré (256 pixels de côté) ré-encodé, sans les métadonnées du fichier (ni position GPS, ni date de prise de vue, ni appareil), que seuls vous et les membres de vos groupes peuvent voir | Exécution du contrat (fournir le service) |
| Âge | la déclaration d'avoir 15 ans ou plus, faite à l'inscription (à la première connexion pour un compte ouvert avec Google), et sa date — aucune date de naissance n'est demandée ni conservée | Exécution du contrat (les conditions générales réservent le service aux 15 ans et plus) |
| Conditions d'utilisation | la version des conditions générales que vous avez acceptée — à l'inscription, ou à la première connexion pour un compte ouvert avec Google — ou dont vous avez indiqué avoir pris connaissance après un changement, et sa date | Exécution du contrat (garder trace des conditions qui régissent votre usage du service) |
| Connexion avec Google | identifiant de votre compte Google, email et nom de votre profil Google ; sur le web, le jeton de rafraîchissement que Google délivre parfois (chiffré) ; depuis l'application Android, le jeton d'identité signé par Google que l'application transmet au serveur, vérifié puis oublié, et le nonce à usage unique émis pour cette connexion, valable 5 minutes, dont le serveur ne garde que l'empreinte | Exécution du contrat (vous choisissez ce mode de connexion) |
| Vérification d'email et réinitialisation du mot de passe | jetons à usage unique envoyés par email, valables 24 h (vérification) ou 1 h (réinitialisation) | Exécution du contrat |
| Protection de la connexion | adresse IP (en IPv6, réduite à son préfixe /64) et email saisi à chaque tentative de connexion par mot de passe, conservés en base sous forme pseudonymisée seulement (empreinte HMAC calculée avec une clé secrète du serveur, jamais l'adresse ni l'email en clair), avec le nombre de tentatives et leurs horaires | Intérêt légitime (limiter les essais de mot de passe) |
| Limites d'usage | votre identifiant de membre quand vous importez une recette depuis l'adresse d'une page ; votre adresse email quand une tentative d'inscription avec elle vous fait envoyer l'avis « Vous avez déjà un compte » ; l'adresse IP (en IPv6, réduite à son préfixe /64) de votre navigateur quand il signale de lui-même au serveur un contenu bloqué par la politique de sécurité des pages (rapport CSP), ou de votre téléphone quand vous vous connectez avec Google depuis l'application Android ; votre identifiant de membre quand vous consultez la bibliothèque de recettes, y publiez ou y signalez une recette — chacune conservée en base sous forme pseudonymisée seulement (empreinte HMAC calculée avec la clé secrète de la protection de la connexion, jamais en clair), avec les horaires ou le nombre des demandes récentes | Intérêt légitime (sécurité du service, maîtrise des téléchargements que le serveur fait pour vous, éviter qu'un tiers vous fasse envoyer cet avis à répétition, limiter les tentatives de connexion avec Google, borner l'usage de la bibliothèque de recettes) |
| Invitations | adresse email de la personne invitée (si le membre qui invite la saisit), lien d'invitation valable 7 jours ; l'email envoyé nomme le groupe et le membre qui invite | Intérêt légitime (permettre à un membre d'inviter un proche dans son groupe) |
| Désactivation d'un compte | date à laquelle l'administrateur du service a désactivé le compte, date de l'email qui prévient de sa suppression ; si vous demandez la réactivation, la date de votre demande et le message facultatif que vous y joignez, et la date du premier refus | Intérêt légitime (exploitation et sécurité du service) |
| Agenda | événements, tâches, pièces jointes, membres assignés à un événement | Exécution du contrat |
| Rappels d'événements | délai choisi avant l'événement ; la façon dont vos rappels vous parviennent (notification, email ou les deux) ; pour chaque appareil où vous activez les notifications, l'adresse d'abonnement que le service de notification de votre navigateur lui attribue, les deux clés de cet abonnement avec lesquelles le message qui lui est envoyé est chiffré pour votre navigateur — ou, dans l'application Android, le jeton d'enregistrement que Firebase Cloud Messaging, le service de notification de Google, attribue au téléphone, sans clé —, et ses dates d'abonnement, de dernier renouvellement et de dernier envoi réussi, et le nombre et la date de début de ses envois échoués d'affilée, le nombre et le type des notifications qui lui ont été envoyées et qu'il n'a pas encore affichées (50 appareils au plus par compte). L'email de rappel porte le titre et la date de l'événement ; la notification n'affiche que « Rappel d'un événement à venir », ou « Nouvelle notification » quand l'appareil ne peut pas savoir laquelle il a reçue ; dans l'application Android, la notification est programmée sur le téléphone et affiche le titre de l'événement et son heure (voir « Application Android ») | Exécution du contrat |
| Notifications dans l'application | pour chaque notification qui vous est adressée : son type (rappel d'événement, article bientôt périmé, récapitulatif quotidien des articles bientôt périmés ou périmés, message, invitation, ajout à la liste de courses, alerte de plafond du budget pour les propriétaires et administrateurs d'une famille), la famille concernée, l'élément visé, un texte court (titre de l'événement et sa date, nom de l'article, nom affiché du membre à l'origine de l'action, nom du groupe, nom de la catégorie de dépense — jamais le contenu d'un message), la date de création, la date à laquelle vous l'avez lue et le membre à l'origine de l'action ; l'heure à laquelle vous recevez le récapitulatif des articles bientôt périmés (9 h par défaut), le jour du dernier, et les articles qu'il vous a déjà annoncés, pour ne pas vous les annoncer deux fois | Exécution du contrat |
| Stocks / recettes / liste de courses | articles (et leur code-barres quand il a été scanné ou saisi), recettes (et l'adresse de la page d'où une recette a été importée), ingrédients ; les liens d'un nom d'article vers un type d'aliment (« mon p'tit plaisir » → crème fraîche, ou « non alimentaire »), propres à la famille, avec le membre qui a posé chacun en dernier ; l'historique des repas : pour chaque recette marquée faite, le jour, le membre qui l'a marquée et son avis — aimé, neutre ou pas aimé, neutre par défaut, et, s'il en écrit un, un avis libre de 200 caractères au plus, que tous les membres de la famille peuvent lire (un texte libre : aucune information de santé n'y est demandée, mais il garde ce que vous y écrivez) ; la photo prise pour scanner un code-barres, lue puis oubliée (voir ci-dessous) | Exécution du contrat |
| Bibliothèque de recettes | si vous publiez une recette : ce qui en est publié, lisible par tous les utilisateurs (nom, instructions, nombre de personnes, durée, ingrédients et leurs saisons, adresse de la page d'où la recette a été importée s'il y en a une, dates de publication et de dernière mise à jour), et, visibles de vous seul, le lien entre vous et cette publication et la recette de votre famille d'où elle vient ; si vous copiez une recette de la bibliothèque dans votre famille, la publication d'où vient la copie | **Consentement explicite** pour la publication : rien n'est publié sans que vous le confirmiez, recette par recette, et vous le retirez en retirant la recette (voir « La bibliothèque de recettes ») ; exécution du contrat pour la copie |
| Signalements de la bibliothèque | si vous signalez une recette publiée : la recette visée, le motif choisi, votre commentaire facultatif (500 caractères au plus), la date, puis la décision prise et sa date | Intérêt légitime (modérer un contenu visible de tous les utilisateurs) |
| Allergies alimentaires | si vous en déclarez : la catégorie d'aliment concernée (par exemple les arachides) et sa date d'ajout ; pour chaque famille dont vous êtes membre, ce que vous choisissez d'en dire — **rien** (le choix par défaut), **anonymement** (la famille sait seulement qu'un de ses membres est allergique), ou **publiquement** (la famille voit votre nom et l'allergie). Une allergie est une **donnée de santé** : vous seul la voyez et la modifiez, ni le propriétaire ni les administrateurs d'une famille n'y ont accès, et elle n'apparaît ni dans le journal d'audit, ni dans les journaux techniques, ni dans une notification. Elle ne sert qu'à écarter ou signaler les recettes qui ne vous conviennent pas, à vous ou à votre famille | **Consentement explicite** (art. 9(2)(a)) : vous la saisissez vous-même, après avoir coché, pour la première, une case de consentement distincte des conditions d'utilisation, et vous le retirez aussi simplement — retirer une allergie, la repasser à « rien » dans une famille, ou tout effacer d'un coup |
| Aversions alimentaires et équipement de cuisine | les aliments que vous n'aimez pas, jamais montrés à personne, qui n'agissent que sur ce qui vous est proposé ; l'équipement de cuisine du foyer (four, robot…) et celui qu'une recette demande | Exécution du contrat |
| Budget | dépenses saisies manuellement, leur catégorie et le membre qui les a payées ; catégories de dépense de la famille (nom, couleur, plafond mensuel facultatif) et plafond mensuel de la famille | Exécution du contrat |
| Tickets de caisse | le fichier du ticket que vous envoyez (photo ou PDF) — il peut montrer l'enseigne et l'adresse du magasin, la date et l'heure d'achat, les articles et leurs prix, et selon le ticket les derniers chiffres d'une carte bancaire ou un numéro de fidélité ; ce que le serveur en garde en base : l'enseigne et la date d'achat qu'il y a lues, le type et la taille du fichier, le membre qui l'a envoyé, les dates de lecture et d'import. Le ticket est lu sur le serveur même, sans passer par aucun service extérieur ; le texte lu n'est ni conservé ni journalisé : seuls les articles, l'enseigne, la date et le total vous sont proposés, pour relecture avant l'import vers les stocks et, si vous le demandez, le budget (une dépense par article, rattachée au ticket) | Exécution du contrat |
| Messagerie | messages du fil familial (chiffrés au repos), date de votre dernière lecture du fil | Exécution du contrat |
| Import calendrier Google | URL de flux iCal (chiffrée), événements importés | Consentement explicite (vous fournissez volontairement l'URL) |
| Logs d'audit | actions sensibles : export, demande, annulation et exécution de la suppression d'un compte, suppression d'un groupe, transfert de propriété, changement de rôle, actions d'administration (les connexions ne sont pas journalisées) | Intérêt légitime (sécurité, traçabilité) |
| Journaux techniques | messages de fonctionnement et d'erreur du serveur, qui peuvent contenir l'adresse IP d'une connexion, l'identifiant de votre compte ou de votre groupe, ou une valeur reprise d'une erreur | Intérêt légitime (fonctionnement et sécurité du service) |

Si vous choisissez le thème clair ou sombre dans « Apparence », votre
navigateur garde ce choix dans un cookie pendant un an ; revenir à
« Automatique » le supprime. Ce cookie ne contient que ce choix et ne sert
qu'à afficher les pages dans ce thème : préférence d'interface, il ne
demande pas votre accord.

Les premières questions sur les repas, posées à votre première visite des
recettes, laissent deux traces dans votre navigateur : le nombre habituel de
personnes à table, si vous y répondez, gardé un an dans un cookie avec
l'identifiant de la famille concernée, pour préremplir le nombre de
personnes d'une recette à réaliser ; et le fait que vous avez terminé ou
remis ces questions à plus tard, gardé dans le stockage local du navigateur
avec l'identifiant de votre compte — à défaut, dans un cookie qui disparaît
à la fermeture du navigateur —, pour ne pas vous les reposer. Préférences
d'interface, ces deux traces ne demandent pas votre accord. Vos réponses aux
deux autres questions, elles, sont enregistrées sur nos serveurs, comme si
vous les donniez dans votre compte ou dans les paramètres de la famille : ce
que vous dites de vos allergies à chaque famille (voir « Allergies
alimentaires ») et l'équipement de la cuisine du foyer (voir « Aversions
alimentaires et équipement de cuisine »).

## Le service et les mineurs

Le service n'est pas ouvert aux moins de 15 ans. C'est le seuil retenu par la
loi française pour qu'un mineur consente seul au traitement de ses données
(art. 8 du RGPD) ; en deçà, il faudrait recueillir l'accord du titulaire de
l'autorité parentale, et le service ne propose pas ce chemin. L'inscription
demande donc de déclarer avoir 15 ans ou plus — un compte ouvert avec Google
fait cette déclaration à sa première connexion, avant tout accès au service —,
et les [conditions générales d'utilisation](/terms-of-service) en font une
condition d'accès.

Cette déclaration n'est pas vérifiée — aucune pièce d'identité, aucune date
de naissance : ce serait collecter bien plus de données que la vérification
n'en justifie. Si l'éditeur apprend qu'un compte a été ouvert par une
personne plus jeune, il le ferme et supprime ses données. Le titulaire de
l'autorité parentale peut le signaler à l'adresse de contact indiquée
ci-dessus.

Rien n'empêche en revanche un membre du foyer d'organiser, depuis son propre
compte, la vie d'enfants plus jeunes : ce sont alors ses données à lui qui
sont traitées, et le contenu qu'il dépose relève de sa responsabilité comme
tout autre contenu.

## Avec qui vos données sont-elles partagées ?

Aucune donnée n'est vendue ni partagée à des fins publicitaires. Le
service tourne sur un serveur loué à un hébergeur, nommé dans les
[mentions légales](/legal-notice). En dehors de lui, les flux sortants
possibles sont :

- **Google** (connexion) : uniquement si vous choisissez « Se connecter
  avec Google ». Sur le web, votre navigateur passe alors par Google, puis
  le serveur échange auprès de Google le code d'autorisation obtenu et lit
  votre profil (identifiant, email, nom). Dans l'application Android,
  c'est le téléphone qui passe par Google : son gestionnaire d'identifiants
  (services Google Play) vous fait choisir un compte Google et remet un
  jeton d'identité signé par Google, que l'application transmet au
  serveur. Le serveur en vérifie la signature avec les clés publiques de
  Google, qu'il récupère auprès de Google et garde en cache — cette
  demande ne porte aucune donnée vous concernant —, puis lit dans le jeton
  votre identifiant, votre email et votre nom. Le jeton porte aussi un
  nonce à usage unique que le serveur a émis pour cette connexion et que
  Google y recopie : il lie le jeton au téléphone qui l'a demandé, et un
  jeton déjà présenté est refusé. Dans les deux cas, Google sait que vous
  vous connectez à ce service.
- **Hébergeur du flux calendrier** (import calendrier, en pratique Google
  Agenda) : uniquement si un administrateur ou le propriétaire du groupe
  configure un import avec une URL de flux iCal privée fournie
  volontairement. Le serveur télécharge le flux à cette URL chaque fois
  qu'un membre du groupe lance un import ; aucun import ne tourne en
  arrière-plan.
- **Scaleway** (Scaleway SAS, Paris), dont le service d'emails
  transactionnels achemine les emails du site : vérification d'adresse, réinitialisation de mot de passe,
  invitation à un groupe, rappel d'événement, avertissement avant la
  suppression d'un compte désactivé, avis de la propriété d'un groupe
  qui vous revient sans que vous l'ayez demandée, avis « Vous avez déjà
  un compte » et avis de modification de votre mot de passe — les huit
  seuls emails que
  ce service envoie. Scaleway reçoit l'adresse du destinataire, l'objet et le
  corps de chacun : le corps d'un rappel reprend le titre et la date de
  l'événement, le corps d'une invitation nomme le groupe et le membre qui
  invite, le corps d'un avis de propriété nomme le groupe et dit pourquoi
  il vous revient, et le corps de l'avertissement avant suppression, celui
  d'un avis de propriété et celui de l'avis de compte existant vous nomment
  par votre nom affiché ; celui d'une réinitialisation de mot de passe
  aussi, si votre adresse est vérifiée, de même que celui de l'email qui
  vous demande de confirmer votre adresse quand vous ajoutez un mot de
  passe à votre compte. L'avis de compte existant part quand quelqu'un —
  vous ou n'importe qui d'autre — tente de créer un compte avec votre adresse alors qu'elle est
  déjà vérifiée, sauf si votre compte est désactivé ; il vous le signale,
  avec un lien vers la page « mot de passe oublié », sans que la personne
  qui a tenté l'inscription apprenne que le compte existe. Il part au plus
  3 fois par adresse sur 24 heures glissantes. L'avis de modification du
  mot de passe part à l'adresse de votre compte chaque fois que votre mot
  de passe est réinitialisé, changé ou ajouté : son corps donne la date et
  l'heure du changement, vous nomme par votre nom affiché si votre adresse
  est vérifiée, dit ce qu'il est advenu de vos sessions ouvertes et porte
  un lien vers la page « mot de passe oublié » ; son objet ne nomme
  personne. L'objet d'un rappel, lui, ne nomme aucun événement : c'est toujours
  « Rappel d'un événement à venir ». Un titre peut être sensible (un examen
  médical, un rendez-vous chez un professionnel) : il ne figure donc pas
  dans l'objet, la ligne que la liste des messages affiche en premier. Il
  reste en revanche dans le corps, dans la phrase qui suit sa première
  ligne, « Un événement approche », si bien que l'aperçu que la plupart des
  messageries et des notifications affichent sous l'objet peut le montrer ;
  et Scaleway comme votre fournisseur de
  messagerie le reçoivent avec le corps. Scaleway est un
  sous-traitant du responsable de traitement, inscrit à son registre des
  traitements. Le cadre contractuel qui les lie au titre de l'article 28 du
  RGPD sera indiqué ici avant l'ouverture du service : [cadre contractuel du
  sous-traitant email — à renseigner avant la mise en ligne].
- **Le service de notification de votre navigateur**, uniquement si vos
  rappels vous parviennent par notification et que vous les avez activées
  sur un appareil — il porte alors aussi les alertes de plafond du budget,
  si vous êtes propriétaire ou administrateur d'une famille, et le
  récapitulatif quotidien des articles bientôt périmés, et les changements
  qu'un autre membre fait à un événement de l'agenda que vous voyez : celui de Google pour Chrome et la plupart des
  navigateurs qui en dérivent, de Mozilla pour Firefox, d'Apple pour
  Safari, de Microsoft pour Edge. Ce n'est pas le service qui le choisit,
  c'est votre navigateur. À chaque rappel, le serveur lui envoie un message
  à l'adresse d'abonnement de votre appareil, qui ne porte que le numéro
  opaque, tiré au hasard, de la notification correspondante dans votre
  centre de notifications, **chiffré pour votre navigateur seul** : ni le
  titre de l'événement, ni sa date, ni aucun identifiant de l'événement ou
  de votre compte, et le service de notification ne peut pas lire ce
  numéro. Il apprend donc que ce serveur a envoyé un message à cet
  appareil, à cette heure, et sa taille. Quand vous touchez la notification, votre
  appareil demande au site, avec votre session, de marquer ce numéro lu
  dans votre centre de notifications. Une alerte de budget, le
  récapitulatif ou un changement de l'agenda arrivent de la même façon. Pour choisir le texte à afficher,
  votre appareil demande au site, avec votre session et son adresse
  d'abonnement, le type du message qu'il vient de recevoir ; le serveur
  tient pour cela, par appareil, le compte des messages envoyés et pas
  encore affichés, et leur type. Votre appareil affiche alors « Rappel d'un
  événement à venir » pour un rappel — rien sur l'écran verrouillé ne dit
  de quel événement il s'agit, le titre ne se lit qu'en ouvrant l'agenda —,
  « Alerte de budget » pour une alerte, sans montant ni catégorie,
  « Produits bientôt périmés » pour le récapitulatif, sans nom d'article,
  « Agenda de la famille modifié » pour un changement de l'agenda, sans
  titre de l'événement ni nom de son auteur, et
  « Nouvelle notification » quand il ne peut pas savoir lequel il a reçu :
  des messages de deux types en route vers lui en même temps, pas de session
  ou pas de réseau. Pas de repli : sans appareil abonné, un
  rappel par notification n'est pas envoyé du tout, et le site vous en
  avertit là où vous programmez vos rappels.
- **Google, par son service Firebase Cloud Messaging**, uniquement si vos
  rappels vous parviennent par notification et que l'application Android
  a enregistré votre téléphone auprès du serveur : il porte au téléphone
  les alertes de plafond du budget, si vous êtes propriétaire ou
  administrateur d'une famille, le récapitulatif quotidien des articles
  bientôt périmés, et les changements qu'un autre membre fait à un
  événement de l'agenda que vous voyez. Pas vos rappels : l'application
  les programme sur le téléphone (voir « Application Android »). Ce
  service-là, c'est le responsable de traitement qui le choisit. Le cadre
  contractuel qui le lie à Google sera indiqué ici avant l'ouverture du
  service : [cadre contractuel de Firebase Cloud Messaging — à renseigner
  avant la mise en ligne]. À chaque envoi, le serveur remet à Google le
  jeton d'enregistrement du téléphone, le type du message (alerte de
  budget, récapitulatif ou changement de l'agenda) et le numéro opaque,
  tiré au hasard, des notifications correspondantes dans votre centre de
  notifications. **Contrairement au message envoyé à un navigateur, il
  n'est pas chiffré pour votre téléphone** : Google peut lire ce type et
  ces numéros, et apprend donc, par exemple, qu'une alerte de budget part
  vers ce téléphone à cette heure. Il ne reçoit ni le titre de
  l'événement, ni le nom de son auteur, ni montant, ni catégorie, ni nom
  d'article, ni aucun identifiant de votre compte ou de votre famille.
- **Open Food Facts**, base publique de produits alimentaires, quand vous
  scannez ou saisissez le code-barres d'un article de stock : le serveur lui
  demande la fiche du produit, avec ce code pour seule information — ni
  votre adresse IP, ni cookie, ni identifiant de votre compte ou de votre
  famille, ni la photo du code si vous l'avez photographié. Open Food Facts
  voit l'adresse du serveur, pas la vôtre, et ne
  peut pas savoir qui a scanné quoi. Le code d'une étiquette de pesée du
  magasin ne lui est pas envoyé, ni celui d'un article que votre famille a
  déjà en stock. Ce n'est pas une donnée personnelle qui sort : ce flux est
  cité ici pour être complet.
- **Le site d'une recette que vous importez**, quand vous collez l'adresse
  d'une page de recette : le serveur télécharge cette page, une fois, au
  moment de l'import — sans votre adresse IP, sans cookie, sans identifiant
  de votre compte ou de votre famille. Le site voit l'adresse du serveur,
  pas la vôtre. Le serveur ne garde rien de la page : la recette qu'il y lit
  vous est proposée pour relecture, et seule l'adresse de la page est
  conservée, avec la recette, si vous l'enregistrez. Ce flux est cité ici
  pour être complet.
- **Sauvegardes** (Scaleway, stockage objet) : la base de données du
  service — ce que décrit cette page et que la base conserve : ni les
  fichiers des pièces jointes et des tickets de caisse, rangés à part, ni la photo d'un code-barres
  ou l'export de vos données, jamais écrits en base, ni les journaux
  techniques — est copiée en continu vers un espace de stockage loué à
  Scaleway (Scaleway SAS), dans sa région de Paris, pour pouvoir restaurer
  le service après une panne ou une erreur. La copie voyage chiffrée et
  Scaleway la chiffre sur ses disques, avec une clé qu'il détient ; ce qui
  est chiffré dans la base (messages, jetons OAuth, adresses de flux
  calendrier) le reste dans la copie. Elle est conservée 30 jours (voir
  « Combien de temps vos données sont-elles conservées ? »).
- **Tailscale** (Tailscale Inc.), uniquement si l'administrateur vous a
  ouvert l'accès au **serveur de test** du service, et pas pour le service
  public : ce serveur ne se joint que par un réseau privé virtuel (VPN)
  Tailscale. Pour chaque appareil que vous y inscrivez, Tailscale reçoit le
  compte Google avec lequel vous vous y connectez, le nom, le nom d'hôte
  et le système de l'appareil, son « user agent » (l'identification de son logiciel), ses réglages de langue,
  son adresse IP et les heures de ses connexions, ainsi que des journaux
  de ses connexions avec les autres appareils du réseau (ouverture et
  fermeture de chacune, volumes échangés), que l'application Tailscale
  lui envoie par défaut ; sur iOS et Android, Tailscale ne documente
  aucun moyen de désactiver cet envoi. Il ne voit pas le contenu de ce
  que vous échangez avec le serveur, chiffré de bout en bout. Il garde
  90 jours le journal des changements du réseau (appareils ajoutés,
  approuvés, retirés), et la fiche d'un appareil tant que celui-ci est
  inscrit ; il ne publie pas de durée au-delà, et aucune pour les
  journaux de connexions : leur durée de conservation est inconnue. Un
  appareil perd l'accès 90 jours après votre dernière authentification à
  Tailscale sur cet appareil, ou dès que l'administrateur le retire.
  Tailscale est un sous-traitant du responsable de traitement, inscrit à
  son registre des traitements. Un réseau privé hébergé par le service
  lui-même le remplacera.

Aucune autre donnée ne quitte le serveur applicatif. Les suggestions de
recettes sont calculées sur le serveur par des règles fixes (ingrédients en
stock, repas récents, saison, avis « aimé » ou « pas aimé » donnés par le
foyer quand une recette est faite — l'avis libre n'y entre pas, il n'est
gardé que pour le foyer) : aucun modèle d'intelligence artificielle
n'est appelé, ni sur le serveur ni chez un tiers.

Au sein du service, ce que vous déposez dans un groupe n'est visible que de
ses membres, à une exception près, que décide le membre qui publie : une
recette publiée dans la bibliothèque est lisible par tous les utilisateurs
du service, sans le nom de qui l'a publiée (voir ci-dessous).

## La bibliothèque de recettes

La bibliothèque rassemble les recettes que des membres ont choisi de
partager avec tous les utilisateurs du service, quelle que soit leur
famille. C'est la seule partie du service où ce qu'un membre dépose est lu
au-delà de ses groupes, et seulement si un membre qui peut modifier la
recette la publie.

- **Publier** : un membre qui peut modifier une recette de sa famille peut
  la publier, qu'il l'ait écrite ou non, après avoir confirmé son accord
  pour cette recette-là. Rien n'est publié sans cet accord. Une famille
  publie 50 recettes au plus, et un compte 200 au plus, toutes familles
  confondues.
- **Ce qui est visible** : une copie de la recette prise au moment de la
  publication — nom, instructions, nombre de personnes, durée, ingrédients
  avec leurs quantités et leurs saisons, et, pour une recette importée,
  l'adresse de la page d'où elle vient, montrée comme sa source —,
  lisible par tout utilisateur connecté, avec ses dates de publication et
  de dernière mise à jour. Ni photo, ni pièce jointe. Si vous modifiez
  ensuite la recette, la publication ne change pas, sauf si vous la
  publiez de nouveau (« Mettre à jour la publication ») : la nouvelle
  version remplace alors l'ancienne, après que vous avez confirmé de
  nouveau votre accord.
- **Ce qui ne l'est pas : qui l'a publiée.** Ni votre nom, ni votre
  famille, ni la recette d'origine ne sont montrés à qui lit la
  bibliothèque. Le service ne montre le lien entre vous et votre
  publication qu'à vous, dans la liste de vos publications et dans
  l'export de vos données : ni aux autres
  utilisateurs, ni à l'administrateur du service, ni au propriétaire de
  votre famille. Un
  autre membre de votre famille qui tenterait de publier la même recette
  apprendrait seulement qu'un membre l'a déjà publiée, sans savoir lequel.
- **Ce que vous y écrivez** : une recette publiée est lue par des personnes
  que vous ne connaissez pas, et son nom ou ses instructions peuvent vous
  désigner, vous ou un proche, s'ils portent un nom, une anecdote ou un
  détail de votre vie. N'y mettez aucune donnée personnelle, ni la vôtre ni
  celle de quelqu'un d'autre : les [conditions générales
  d'utilisation](/terms-of-service) l'interdisent, et l'administrateur du
  service peut retirer une recette publiée qui ne les respecte pas.
- **Les copies** : tout utilisateur peut copier une recette publiée dans sa
  famille. La copie devient une recette de cette famille, qui la garde :
  elle ne suit pas la publication et ne vous désigne pas.
- **Retirer une recette** : vous pouvez retirer votre publication à tout
  moment, depuis la recette ou depuis « Mes publications », la liste de
  vos publications dans la bibliothèque ; elle quitte aussitôt la
  bibliothèque. C'est aussi le retrait de
  votre consentement. Il ne reprend pas les copies déjà faites, qui restent
  dans les familles qui les ont faites. Votre publication est aussi
  retirée si vous quittez la famille d'où elle vient ou en êtes retiré, si
  le propriétaire de cette famille la retire, si l'administrateur du
  service la retire, et à la suppression de votre compte. Supprimer la
  recette d'origine ne la retire pas, ni la suppression de la famille
  d'où elle vient : la publication reste, et vous pouvez toujours la
  retirer vous-même, comme vos autres publications.
- **Signaler une recette** : tout utilisateur peut signaler une recette
  publiée, une fois, avec un motif (inapproprié ou choquant ; illégal,
  dont les données personnelles d'un tiers ; erreur ou danger ; droits
  d'auteur ; spam ; autre) et un commentaire, facultatif sauf pour le
  motif « autre ». L'administrateur du service lit le signalement
  et décide de le classer ou de retirer la recette de la bibliothèque ; les
  copies restent alors, et la recette d'origine ne peut plus être publiée
  tant qu'il ne l'a pas permis. Le service ne lui montre pas qui a
  signalé, et celui qui a publié la recette ne l'apprend jamais.

## Vos données quittent-elles l'Union européenne ?

Ce service n'est pas encore ouvert au public, et cette page n'affirmera pas
plus que ce qui est établi. Voici où en est chacun des cinq cas.

- **Le relais des emails reste dans l'Union européenne.** Les emails
  partent par Scaleway, qui déclare héberger et traiter l'ensemble des
  données de son service d'emails transactionnels dans l'Union européenne,
  sans recourir à un sous-traitant établi hors de l'Union pour ce service
  (déclaration consultée le 4 octobre 2026). La même déclaration précise
  que, pour l'ensemble de ses services, Scaleway peut, dans de rares cas
  exceptionnels, travailler avec des partenaires américains ou canadiens,
  sous un mécanisme d'adéquation reconnu (elle cite le cadre de protection
  des données UE–États-Unis) et sous les clauses contractuelles types de
  son accord de traitement des données. Cette garantie ne couvre que le
  relais : une fois l'email remis à votre fournisseur de messagerie, il est
  conservé là où celui-ci héberge votre boîte, qui peut se trouver hors de
  l'Union européenne.
- **Google** reçoit des données dans trois cas seulement : si vous
  choisissez la connexion avec Google, si un import calendrier est
  configuré dans votre groupe, et si l'application Android reçoit vos
  notifications par Firebase Cloud Messaging (voir plus haut). Son infrastructure est mondiale, donc pour partie hors de
  l'Union européenne. Le mécanisme qui encadre ce transfert sera indiqué ici
  avant l'ouverture du service : [transferts hors UE de Google — à renseigner
  avant la mise en ligne]. Si vous ne vous connectez pas avec Google,
  qu'aucun import calendrier n'est configuré dans votre groupe et que
  l'application Android ne reçoit pas vos notifications, rien ne part vers
  Google par ces chemins.
- **Les notifications de rappel** passent par le service de notification
  de votre navigateur (Google, Mozilla, Apple ou Microsoft), dont
  l'infrastructure est pour partie hors de l'Union européenne. Ce qu'il
  reçoit se limite à l'adresse d'abonnement de votre appareil et à l'heure
  d'un message chiffré qu'il ne peut pas lire (voir plus haut). Le mécanisme qui encadre ce transfert
  sera indiqué ici avant l'ouverture du service : [transferts hors UE des
  services de notification — à renseigner avant la mise en ligne]. Les
  alertes de budget et le récapitulatif quotidien des articles bientôt
  périmés passent par le même chemin, de la même façon. Si vos
  rappels vous parviennent par email seulement, rien ne part vers eux.
- **Tailscale**, pour les seuls appareils inscrits au serveur de test :
  Tailscale déclare héberger ses données au Canada, en Allemagne, aux
  États-Unis et au Royaume-Uni, et encadrer les transferts de l'Union
  européenne vers les États-Unis par les clauses contractuelles types de
  la Commission européenne (sa politique de confidentialité, consultée le
  4 novembre 2026) ; le Canada et le Royaume-Uni font l'objet d'une
  décision d'adéquation de la Commission. Ce transfert est accepté pour le
  serveur de test seulement, jusqu'à son remplacement par un réseau privé
  hébergé par le service lui-même. Si aucun de vos appareils n'est inscrit
  au serveur de test, rien ne part vers Tailscale.
- **Le reste ne quitte pas le serveur du service** : vos messages, votre
  agenda, vos listes, votre budget, vos pièces jointes et vos tickets de
  caisse n'y sont partagés
  avec aucun tiers, sinon par la sauvegarde de la base, conservée chez
  Scaleway dans sa région de Paris. L'hébergeur de ce serveur est nommé
  dans les [mentions légales](/legal-notice).

## Combien de temps vos données sont-elles conservées ?

Le serveur n'efface rien à date fixe en dehors des cas indiqués
ci-dessous : quand une ligne dit qu'une donnée « reste », aucune
suppression automatique n'est en place aujourd'hui.

Les suppressions automatiques décrites ci-dessous sont l'œuvre d'un passage
de purge qui a lieu **toutes les heures, et seulement quand le service
fonctionne et que sa configuration permet ce passage**. Une donnée arrivée
au terme de sa durée est donc supprimée au premier passage qui suit : dans
l'heure lorsque ces deux conditions sont réunies, après le redémarrage du
service s'il a été interrompu, et après le rétablissement de sa
configuration si elle a suspendu la purge — le service peut alors
fonctionner sans que rien ne soit supprimé. Les durées ci-dessous sont des
durées de conservation, pas des délais de suppression garantis : nous ne
promettons pas un délai que l'indisponibilité du service ou la suspension
de la purge dépasserait.

- **Allergies et aversions alimentaires** : tant que vous les gardez.
  Retirer une allergie ou une aversion, ou « tout effacer », les supprime
  aussitôt ; quitter une famille, ou en être retiré, supprime ce que vous
  aviez choisi d'y dire ; la purge du compte supprime tout.
- **Compte** (email, mot de passe haché, nom affiché, appartenance aux
  groupes et rôle) : tant que le compte existe, puis 30 jours de grâce
  après une demande de suppression, à l'issue desquels le compte est
  purgé : l'email et le nom sont remplacés, le mot de passe haché est
  effacé, et l'appartenance aux groupes et le rôle sont supprimés (voir
  ci-dessous).
- **Compte dont l'adresse n'a jamais été confirmée** : un compte ouvert
  avec un email et un mot de passe ne permet pas de se connecter tant que
  le lien de vérification envoyé à l'adresse n'a pas été suivi. S'il ne
  l'a toujours pas été 7 jours après l'inscription, le compte (email, mot
  de passe haché, nom affiché, déclaration d'âge, acceptation des
  conditions) est supprimé, avec ses jetons, au premier passage de purge
  qui suit. Demander un nouveau lien ne repousse pas ce délai, compté
  depuis l'inscription. L'adresse est alors libre : s'inscrire à nouveau
  avec elle crée un nouveau compte. Les invitations qu'il a envoyées, ses
  imports calendrier et les entrées des logs d'audit de ses actions sont
  supprimés avec lui. S'il a créé un contenu partagé avec une famille
  (événement, pièce jointe, tâche cochée, message, article, recette,
  sélection de recettes, repas, liste de courses, dépense, groupe), ce
  contenu appartient à la famille et reste : le compte n'est alors pas
  supprimé mais purgé dans le même délai de 7 jours, comme un compte dont
  la suppression a été demandée — email et nom remplacés, mot de passe
  haché, photo de profil, déclaration d'âge et acceptation des conditions
  effacés, tickets de caisse, sessions, jetons, invitations, imports
  calendrier et entrées des logs d'audit de ses actions supprimés —, et le
  contenu reste dans le groupe sous le nom « Utilisateur supprimé » ;
  l'adresse est de même libre. Un compte relié à Google, membre d'un
  groupe, qui a accepté une invitation, ou désactivé par l'administrateur
  du service, n'est jamais supprimé ni purgé ainsi ; un compte qui a
  envoyé un ticket de caisse sans avoir créé de contenu partagé non plus.
- **Photo de profil** : jusqu'à ce que vous la remplaciez ou la
  supprimiez, et au plus tard jusqu'à la purge du compte, qui la supprime.
  Le fichier d'une photo remplacée ou supprimée est effacé aussitôt ; si
  cet effacement échoue, un balayage quotidien du stockage le rattrape.
- **Compte désactivé par l'administrateur du service** : la désactivation
  révoque les sessions, sans rien effacer ; l'administrateur peut
  réactiver le compte. Une connexion avec les bons identifiants n'ouvre
  plus qu'une page, qui explique la désactivation et permet d'en demander
  la réactivation — une demande en attente à la fois, avec un message
  facultatif ; avec de mauvais identifiants, le message d'erreur est le
  même que pour tout autre compte. La demande est conservée jusqu'à la
  décision de l'administrateur, réactivation ou refus, qui la supprime, ou
  jusqu'à la purge du compte. Un compte qui reste désactivé
  2 ans — la durée que recommande la CNIL pour un compte inactif — est
  purgé comme ci-dessous. Son titulaire en est prévenu par email
  à l'adresse du compte, 30 jours avant ; la purge n'a jamais lieu moins
  de 30 jours après cet email, et, s'il n'a pas pu partir, pas avant 2 ans
  et 30 jours de désactivation. Une demande de réactivation en attente
  suspend cette échéance et l'email qui la précède, si c'est la première
  depuis la désactivation. Après le premier refus, vous pouvez en faire
  une nouvelle, mais elle ne suspend plus rien ; et si l'email
  d'avertissement était déjà parti, un nouvel email part une fois
  l'échéance à 30 jours ou moins, et la purge n'a pas lieu moins de 30
  jours après lui. Dans tous les cas, elle n'a pas lieu moins de 30 jours
  après le premier refus, que cet email parte ou non. Ce report n'a lieu
  qu'une fois : un refus suivant ne relance pas l'avertissement et ne
  repousse plus la purge. La date du premier refus est effacée à la
  réactivation, à une nouvelle désactivation et à la purge. Un compte
  dont la suppression avait été demandée avant sa désactivation est
  purgé au terme de ses 30 jours de grâce, comme tout autre, demande de
  réactivation en attente ou non.
- **Déclaration d'âge** : la déclaration et sa date restent tant que le
  compte existe, et sont effacées à la purge du compte.
- **Acceptation des conditions d'utilisation** : la version acceptée et sa
  date restent tant que le compte existe ; la prise de connaissance d'une
  nouvelle version les remplace, et la purge du compte les efface.
- **Sessions de connexion** : une session vaut 30 jours au plus, et prend
  fin plus tôt si elle reste 7 jours sans activité. La dernière activité
  n'est enregistrée qu'une fois par heure au plus : la fin peut donc
  survenir jusqu'à une heure avant ces 7 jours. Sa trace (dates
  de création, de dernière activité, d'expiration et de révocation) est
  supprimée au premier passage de purge qui suit la fin de la session :
  expiration, inactivité, déconnexion, changement de mot de passe ou
  désactivation du compte. La session qu'ouvre ensuite la connexion à un
  compte désactivé, limitée à la page de demande de réactivation, prend
  aussi fin à la réactivation du compte. La page « Sessions actives » de
  votre compte liste vos sessions en cours, avec leurs seules dates, et
  vous permet de déconnecter l'une d'elles ou toutes à la fois.
- **Connexion avec Google** : l'identifiant, l'email et le nom de votre
  profil Google et le jeton de rafraîchissement sont conservés jusqu'à
  l'anonymisation du compte, qui les supprime. Le jeton d'identité reçu
  de l'application Android n'est ni conservé ni journalisé : le serveur le
  vérifie et l'oublie avec la requête. Le nonce émis pour une connexion
  depuis l'application est valable 5 minutes ; la base n'en garde que
  l'empreinte et l'échéance (table `google_sign_in_nonces`, sans aucune
  donnée personnelle), supprimées dès qu'il sert, sinon à la première
  émission d'un nonce qui suit ces 5 minutes, quelle que soit la personne
  qui se connecte.
- **Vérification d'email et réinitialisation du mot de passe** : un jeton
  de vérification est valable 24 heures, un jeton de réinitialisation
  1 heure, et chacun ne sert qu'une fois. Un jeton de réinitialisation est
  supprimé dès qu'il sert, et avec lui tous les autres jetons de
  réinitialisation du compte ; ils le sont aussi dès que le mot de passe
  est changé depuis les paramètres ou ajouté à un compte qui n'en avait
  pas. Sinon, un jeton est supprimé au premier passage
  de purge qui suit sa durée de conservation : 48 heures après sa création
  pour la vérification, 1 heure pour la réinitialisation — ou à la purge du
  compte, ou à la suppression d'un compte jamais confirmé (voir
  ci-dessus), si elle vient avant.
- **Invitations** : un lien d'invitation est valable 7 jours et ne sert
  qu'une fois. L'invitation, adresse email de la personne invitée comprise,
  est supprimée dès qu'elle est acceptée ; sinon, au premier passage de
  purge qui suit les 30 jours de sa création, ou plus tôt si le groupe est
  supprimé ou si le compte du membre qui l'a envoyée est purgé.
- **Protection de la connexion** : conservée en base, sous forme
  pseudonymisée seulement — une empreinte HMAC de l'adresse et une du
  couple (adresse, email), calculées avec une clé secrète que la base ne
  contient pas ; ni l'adresse ni l'email n'y figurent en clair. Une donnée
  pseudonymisée reste une donnée personnelle : qui détient la clé peut
  recalculer l'empreinte d'une adresse ou d'un email donnés. Ces compteurs
  survivent au redémarrage du serveur (ils sont partagés entre les
  instances du service) ; un arrêt brutal de la base les efface. Une
  connexion réussie efface aussitôt les tentatives du même couple. Sinon,
  les tentatives cessent de compter au bout de 15 minutes (ou à la fin d'un
  blocage de 15 minutes), et une entrée est supprimée au plus tard au
  premier passage de purge (toutes les heures) qui suit les 30 minutes de
  sa première tentative — plus tôt à l'arrivée d'une nouvelle tentative
  après ces 30 minutes, ou quand le serveur suit déjà 10 000 couples.
- **Limites d'usage** (import d'une recette, avis « Vous avez déjà un
  compte », rapports CSP, connexion avec Google depuis l'application
  Android, bibliothèque de recettes) : conservées en base, sous forme
  pseudonymisée seulement, avec la même clé secrète que la protection de la connexion ;
  ni votre identifiant, ni votre adresse email, ni votre adresse IP n'y
  figurent en clair, mais une donnée pseudonymisée reste une donnée
  personnelle. Ces compteurs survivent au redémarrage du serveur ; un arrêt
  brutal de la base les efface. Une demande refusée n'est pas comptée.
  L'import d'une recette est limité à 10 par membre sur 10 minutes
  glissantes, et l'avis « Vous avez déjà un compte » à 3 par adresse sur
  24 heures glissantes : les horaires d'un compteur sont supprimés au plus
  tard au premier passage de purge qui suit les 10 minutes de votre dernier
  import ou les 24 heures du dernier avis, plus tôt par la première
  demande du même genre arrivée après ce délai. Les rapports CSP sont limités à 100 par
  adresse sur une fenêtre de 15 minutes : le compteur d'une adresse est
  supprimé au plus tard au premier passage de purge qui suit la fin de sa
  fenêtre, plus tôt quand le serveur suit déjà 10 000 adresses. Les
  lectures envoyées à Open Food Facts sont aussi limitées, à 15 par minute
  pour l'ensemble du serveur : ce compteur-là n'est rattaché à aucun membre.
  La connexion avec Google depuis l'application est limitée à 20 demandes
  par adresse IP sur 10 minutes glissantes, demande de nonce et envoi du
  jeton confondus : les horaires d'une adresse sont supprimés au plus tard
  au premier passage de purge qui suit les 10 minutes de sa dernière
  demande, plus tôt par la première demande du même genre arrivée après ce
  délai. La bibliothèque de recettes est limitée, par membre, à 60 lectures
  par minute, 10 publications et retraits par minute et 10 signalements
  par heure : les horaires d'un compteur sont supprimés au plus tard au
  premier passage de purge qui suit la minute ou l'heure de votre dernière
  demande, plus tôt par la première demande du même genre arrivée après ce
  délai.
- **Photo d'un code-barres** (scan d'un article de stock) : pas conservée
  du tout. Elle peut montrer l'intérieur de votre logement ; le serveur la
  lit en mémoire le temps de trouver le code, puis l'oublie avec la
  requête : elle n'est écrite nulle part, ni dans un fichier, ni en base,
  ni dans les journaux, et n'est transmise à personne. Seul le contenu du
  code continue, comme si vous l'aviez tapé : ses chiffres, ou, pour un
  code 2D GS1 (DataMatrix, QR), son texte — numéro du produit et, selon le
  code, date de péremption, numéro de lot ou de série. Seuls le numéro du
  produit et la date sont utilisés. Un autre code 2D présent sur la photo
  (QR d'une marque, d'un réseau Wi-Fi…) est ignoré.
- **Lien d'un nom d'article vers un type d'aliment** : tant que la famille
  existe et que le membre qui l'a posé en dernier en reste membre. Il est
  supprimé quand ce membre quitte la famille, en est retiré ou que son
  compte est purgé, et avec la famille ; supprimer l'article ne le
  supprime pas, puisqu'il vaut pour tous les articles de ce nom.
- **Agenda, stocks, recettes, liste de courses, budget, messagerie** : tant
  que le contenu n'est pas supprimé, et au plus tant que le groupe existe —
  la suppression d'un groupe supprime son contenu. Quand le compte de son
  auteur est anonymisé, le contenu reste dans le groupe sans être rattaché
  à son identité. Un repas de l'historique, avec son avis et son avis
  libre, ne se supprime pas seul : il reste tant que la recette existe, et
  disparaît avec elle ou avec le groupe. Le fichier d'une pièce jointe que le serveur a reçu sans
  pouvoir l'enregistrer est supprimé par un balayage quotidien moins de
  48 heures après son dépôt, tant que le serveur tourne et que sa
  configuration permet ce balayage, aux mêmes conditions que le passage de
  purge.
- **Tickets de caisse** : un ticket lu que vous n'avez pas importé est
  supprimé, fichier compris, au premier passage de purge qui suit les
  24 heures de sa lecture. Importé sans le budget, il est supprimé, fichier
  compris, à l'import. Importé au budget, il reste comme justificatif tant
  qu'une des dépenses importées le désigne, et la suppression de la
  dernière le supprime aussitôt, fichier compris ; s'il n'en a donné aucune
  (aucun article avec un prix), il est supprimé au premier passage de purge
  qui suit les 30 jours de son import. Il est aussi supprimé avec la
  famille, et à la purge du compte qui l'a envoyé ; les dépenses importées
  restent alors, sans lien vers lui. Le fichier d'un ticket dont la suppression a échoué,
  ou que le serveur a reçu sans pouvoir l'enregistrer, est supprimé par le
  balayage quotidien décrit ci-dessus.
- **Bibliothèque de recettes** : une recette publiée reste jusqu'à son
  retrait, qui la supprime avec le lien qui vous y rattache (voir « La
  bibliothèque de recettes » pour qui peut la retirer et quand). Les copies
  faites par d'autres familles sont leurs recettes, conservées comme
  celles-ci.
- **Signalements de la bibliothèque** : un signalement reste tant qu'il
  n'est pas clos. Il est clos quand l'administrateur du service le classe
  ou retire la recette, ou, si la recette quitte la bibliothèque autrement,
  au premier passage de purge qui suit. Il est supprimé au premier passage
  de purge qui suit les 6 mois de sa clôture, ou plus tôt à la purge de
  votre compte.
- **Rappels d'événements** : jusqu'à la suppression du rappel ou de
  l'événement ; l'historique des envois (heure, statut, tentatives) part
  avec eux.
- **Notifications dans l'application** : jusqu'au premier passage de purge
  qui suit les 30 jours de leur création, lues ou non ; ou plus tôt, à la
  suppression du groupe concerné, ou à la purge de votre compte — et à la
  purge du compte du membre à l'origine de l'action, que le texte peut
  nommer.
- **Appareils abonnés aux notifications** : jusqu'à ce que le service de
  notification du navigateur signale l'abonnement expiré ou retiré (il est
  alors supprimé au premier rappel qui l'essaie) — pour un téléphone de
  l'application Android, jusqu'à ce que Firebase Cloud Messaging signale
  son jeton périmé ou retiré, au premier envoi qui l'essaie —, que chaque envoi y
  échoue pendant au moins 7 jours, à raison d'au moins 20 échecs
  d'affilée, que vous désabonniez vos appareils depuis « Notifications de
  rappel », ou à la purge de votre compte. Un compte garde 50 appareils au
  plus : le 51e remplace celui qui a servi le moins récemment (dernier
  abonnement renouvelé ou dernier envoi réussi).
- **Assignations d'événements** : tant que l'événement existe et que
  l'assignation n'est pas retirée ; elle reste après votre départ du groupe,
  et est supprimée à la purge de votre compte.
- **Date de dernière lecture de la messagerie** : tant que le groupe
  existe ; elle reste après votre départ du groupe, et est supprimée à la
  purge de votre compte.
- **Import calendrier** : l'URL du flux et les événements importés restent
  jusqu'à la suppression de l'import par un administrateur ou le
  propriétaire du groupe, ou jusqu'à la suppression du groupe. Les
  événements importés restent après la suppression de l'import, sauf si
  leur suppression est demandée en même temps. La purge du compte du
  membre qui a configuré l'import supprime l'import, URL du flux comprise ;
  les événements importés restent dans le groupe.
- **Logs d'audit** : 6 mois glissants, durée recommandée par la CNIL pour
  les journaux ; une entrée plus ancienne est supprimée au premier passage
  de purge qui suit cette échéance. La purge de votre compte supprime
  aussitôt les entrées de vos propres actions ; celles qui concernent
  votre compte sans être de votre fait restent jusqu'à ce terme (voir
  « Suppression de votre compte » ci-dessous).
- **Journaux techniques** : 14 jours, puis supprimés dans les heures qui
  suivent. Le serveur garde en outre une copie des derniers messages de
  chaque composant jusqu'à ce que de plus récents les remplacent : cette
  rotation dépend du volume écrit, pas de l'âge, et peut donc venir après
  ces 14 jours pour un composant qui écrit peu. Ils restent sur le serveur, consultables par le seul
  responsable du service, et la suppression de votre compte ne les efface
  pas avant ce terme.
- **Export de vos données** : généré à la demande et renvoyé directement,
  il n'est pas conservé sur le serveur.
- **Sauvegardes de la base** : de quoi restaurer la base à n'importe quel
  instant des 30 derniers jours, et pas au-delà. Une donnée supprimée du
  service, purge d'un compte comprise, reste donc dans les sauvegardes
  jusqu'à 31 jours environ — les 30 jours, plus l'écart avec la copie
  complète de la nuit qui les précède — puis disparaît avec elles. Les
  sauvegardes ne contiennent pas les fichiers des pièces jointes ni ceux
  des tickets de caisse.

### Suppression de votre compte

- **Suppression de compte (droit à l'effacement, Art. 17)** : demandez la
  suppression via `POST /account/delete`. Un délai de grâce de 30 jours
  s'applique (annulable via `POST /account/delete/cancel`), après quoi
  votre compte est purgé au premier passage de purge qui suit.
- **Ce que la purge supprime** : vos identifiants de connexion (mot de
  passe haché, connexion avec Google), votre photo de profil, vos sessions, vos appareils abonnés
  aux notifications, les notifications qui vous sont adressées dans
  l'application et celles que vos actions ont fait adresser aux autres
  membres, vos jetons de
  vérification et de réinitialisation, votre appartenance aux groupes et
  votre rôle, votre date de dernière lecture de la messagerie, vos
  assignations d'événements, les entrées des logs d'audit dont vous êtes
  l'auteur, les invitations que vous avez envoyées (adresses des personnes
  invitées comprises), les imports calendrier que vous avez configurés
  (URL du flux comprise), les recettes que vous avez publiées dans la
  bibliothèque et les signalements que vous y avez faits, les tickets de
  caisse que vous avez envoyés et leurs fichiers (les dépenses importées
  d'un ticket restent dans le budget, sans lien vers lui), les liens d'un
  nom d'article vers un type d'aliment que vous avez posés en dernier dans
  vos familles. Aucun moyen de
  connexion ne subsiste : ni mot de passe, ni connexion avec Google, ni
  session, et un jeton de vérification ou de réinitialisation qui viserait
  encore le compte est refusé. Se connecter ensuite avec le même compte
  Google crée un nouveau compte, sans lien avec l'ancien. Votre email et votre nom sont remplacés, votre
  déclaration d'âge et votre acceptation des conditions d'utilisation sont
  effacées : il ne reste de votre compte qu'un
  identifiant technique rattaché à aucune identité.
- **Ce qu'elle laisse en place** : le contenu que vous avez créé au sein
  d'un groupe familial — événements et pièces jointes, tâches cochées,
  messages, stocks, recettes, sélections de recettes et historique des
  repas, liste de courses, budget, et les groupes que vous avez créés —
  reste visible pour les
  autres membres de ce groupe, mais n'est plus rattaché à votre identité.
  C'est un choix intentionnel, cohérent avec le fonctionnement d'un espace
  familial partagé, et un engagement contractuel autant qu'une
  description : il figure aussi dans les [conditions générales
  d'utilisation](/terms-of-service). Seule exception : un groupe dont
  vous étiez le dernier membre est supprimé avec tout son contenu, plus
  personne ne pouvant le voir. Les copies qu'une autre famille a faites
  d'une recette que vous aviez publiée restent aussi : ce sont les
  recettes de cette famille, et elles ne vous désignent pas.
- **Ce qui subsiste un temps** : les entrées des logs d'audit qui
  concernent votre compte sans être de votre fait — celle qui date la
  purge, celles des transferts de propriété de vos groupes qu'elle opère,
  celles où un autre membre ou l'administrateur du service a agi sur
  votre compte (changement de rôle, transfert de propriété, désactivation,
  réactivation, refus d'une demande de réactivation)
  et celles d'un transfert qui vous a désigné comme successeur à la purge
  d'un autre compte — jusqu'au premier passage de purge qui suit leurs
  6 mois ; elles ne désignent plus qu'un identifiant technique. Et une
  invitation qu'un membre aurait envoyée à votre adresse, jusqu'à son
  acceptation, à la suppression du groupe ou au premier passage de purge
  qui suit les 30 jours de son envoi (voir « Invitations » plus haut).
  Enfin, les journaux techniques qui citeraient l'identifiant de votre
  compte, jusqu'à leur suppression au terme de leurs 14 jours, ou plus
  tard pour la copie que le serveur garde jusqu'à sa rotation (voir
  « Journaux techniques » plus haut).
- **Ce qui subsiste dans les sauvegardes** : la copie de vos données dans
  les sauvegardes de la base, jusqu'à 31 jours environ après la purge,
  puis elle disparaît avec elles (voir « Sauvegardes de la base » plus
  haut).
- **Quand elle a lieu** : la purge passe toutes les heures, aux mêmes
  conditions que les suppressions automatiques décrites plus haut — quand
  le service fonctionne et que sa configuration permet ce passage. Elle a
  donc lieu au premier passage qui suit la fin du délai de grâce, pas à
  une date garantie.
- Un compte ne peut pas être supprimé tant qu'il est propriétaire d'un
  groupe : transférez la propriété (ou supprimez le groupe) au préalable.
  Si vous devenez propriétaire d'un groupe pendant le délai de grâce, la
  purge transfère la propriété du groupe, dans cet ordre : à son
  administrateur le plus ancien, à défaut à son membre le plus ancien,
  puis, si tous les autres membres ont eux-mêmes demandé leur
  suppression, à l'administrateur puis au membre le plus ancien parmi eux.
  Un compte désactivé par l'administrateur du service n'en hérite jamais :
  s'il ne reste que de tels comptes, le groupe reste sans propriétaire,
  jusqu'à ce que l'administrateur du service réactive l'un d'eux — la
  propriété est alors attribuée de nouveau, dans le même ordre — ou
  désigne un propriétaire parmi les membres actifs. Si vous en étiez le
  seul membre, il est supprimé avec tout son contenu : plus personne ne
  pourrait le voir.
- Le membre qui devient ainsi propriétaire d'un groupe sans l'avoir
  demandé en est averti : un avis s'affiche sur sa page d'accueil jusqu'à
  ce qu'il en prenne connaissance, et un email lui est envoyé, quelles que
  soient ses préférences de rappel. Sont conservées, avec son appartenance
  au groupe et jusqu'à ce qu'elle prenne fin, la date et le motif de cette
  attribution, la date de l'email et celle de sa prise de connaissance ;
  elles figurent dans l'export de vos données.

## Vos droits

- **Droit d'accès et de portabilité (Art. 15/20)** : `GET /account/export`
  retourne, au format JSON, l'intégralité des données qui vous concernent :
  votre profil, déclaration d'âge et version acceptée des conditions
  d'utilisation comprises, avec leurs dates ; le contenu que vous avez créé dans chaque groupe (les
  recettes avec leurs ingrédients, les repas que vous avez marqués faits
  avec l'avis et l'avis libre que vous avez donnés), y compris un groupe
  que vous avez quitté ou dont vous avez été retiré, tant que ce contenu y est conservé ;
  les événements qui vous sont assignés, y compris par un autre membre ;
  les rappels de vos événements et les envois qu'ils ont programmés, la
  façon dont ils vous parviennent et vos appareils abonnés aux
  notifications, sans leurs clés de chiffrement (voir plus bas) ; les notifications qui vous sont adressées dans
  l'application, tant qu'elles sont conservées ; vos
  pièces jointes ; les occurrences de tâches que vous avez cochées ; votre
  marqueur de lecture de la messagerie ; les invitations que vous avez
  émises et celles qu'un membre a adressées à votre adresse email (groupe,
  expéditeur, dates), tant qu'elles sont conservées — en attente, ou
  expirées et pas encore effacées (une invitation acceptée est supprimée,
  les autres le sont 30 jours après leur envoi) ; vos sessions ; votre
  identité Google liée ; vos vérifications d'adresse et réinitialisations
  de mot de passe ; les entrées du journal d'audit de vos propres actions
  et de celles qui visent votre compte, sans l'identité de leur auteur ;
  les recettes que vous avez publiées dans la bibliothèque, avec la recette
  de votre famille d'où chacune vient, et les signalements que vous y avez
  faits, avec la décision prise ; les tickets de caisse que vous avez
  envoyés, tant qu'ils sont conservés. Les
  pièces jointes y figurent par leurs métadonnées (nom, type, taille, date)
  et un lien de téléchargement valable 5 minutes, les tickets de caisse
  par ce que le serveur en a lu (enseigne, date d'achat), leur type, leur
  taille, leurs dates de lecture et d'import et un lien de même durée, votre photo de profil
  par son type et un lien de même durée : relancez l'export pour en
  obtenir un nouveau. N'y figurent ni le contenu créé par les autres
  membres, ni les secrets d'accès (identifiant de session, jeton
  d'invitation ou de vérification, jeton Google, URL de flux calendrier),
  ni les deux clés de chiffrement de l'abonnement d'un appareil aux
  notifications. Ces clés, créées par le navigateur de l'appareil, qui les
  garde, ne servent qu'à chiffrer pour lui le contenu d'une notification ;
  l'une est secrète. Les recopier dans un fichier ne vous apprendrait rien
  sur vous et ferait circuler ce secret : l'export donne chaque appareil
  sans elles. Les liens d'un nom d'article vers un type d'aliment n'y
  figurent pas non plus : ce sont des réglages de la famille, que vous
  voyez et modifiez par le type d'un article de stock, et qui ne vous
  désignent que comme le membre qui a posé chacun en dernier.
- **Droit à l'effacement (Art. 17)** : voir « Suppression de votre
  compte » ci-dessus.
- **Droit de rectification** : modifiable directement depuis les paramètres
  du compte / du contenu concerné.
- **Droit à la limitation (Art. 18)** : vous pouvez demander que vos
  données soient conservées sans être utilisées, notamment le temps de
  vérifier leur exactitude ou le bien-fondé d'une opposition, ou plutôt que
  d'être effacées. Aucun écran ne le propose : adressez la demande au
  responsable de traitement.
- **Droit d'opposition (Art. 21)** : vous pouvez vous opposer, pour des
  raisons tenant à votre situation particulière, aux traitements fondés sur
  l'intérêt légitime (invitations, protection de la connexion,
  désactivation d'un compte, signalements de la bibliothèque, logs
  d'audit). Le traitement cesse, sauf
  motifs légitimes et impérieux qui prévalent sur vos intérêts, ou
  nécessité pour la constatation, l'exercice ou la défense de droits en
  justice. Adressez la demande au responsable de traitement.
- **Retrait du consentement (Art. 7)** : l'import calendrier repose sur le
  consentement de la personne qui fournit l'URL du flux. Un administrateur
  ou le propriétaire du groupe peut supprimer l'import à tout moment ; le
  retrait ne remet pas en cause les imports déjà faits. Une recette publiée
  dans la bibliothèque repose sur votre consentement : vous le retirez en
  la retirant de la bibliothèque, à tout moment ; le retrait ne reprend pas
  les copies que d'autres familles en ont déjà faites.
- **Directives après le décès** (art. 85 de la loi Informatique et
  Libertés) : vous pouvez définir des directives sur la conservation,
  l'effacement et la communication de vos données après votre décès, et
  les adresser au responsable de traitement.
- **Réclamation auprès de la CNIL (Art. 77)** : si vous estimez que le
  traitement de vos données ne respecte pas la réglementation, vous pouvez
  adresser une réclamation à la Commission nationale de l'informatique et
  des libertés : [cnil.fr/fr/adresser-une-plainte](https://www.cnil.fr/fr/adresser-une-plainte).
- **Contact** : pour toute question ou exercice de droit non couvert par les
  endpoints en libre-service ci-dessus, écrivez au responsable de traitement
  à l'adresse donnée en en-tête de ce document (« Pour le joindre »).

## Si vous avez reçu une invitation sans avoir de compte

Un membre d'un groupe peut saisir votre adresse email pour vous inviter.
Vos données ne sont alors pas collectées auprès de vous : l'email
d'invitation porte donc lui-même l'information exigée par l'article 14 du
RGPD — qui est responsable du traitement et comment le joindre, quel membre
a communiqué votre adresse, pourquoi elle est traitée, sur quelle base
légale, combien de temps elle est conservée, un lien vers la présente
politique et le droit de saisir la CNIL.

Ignorer cet email suffit à ne pas rejoindre le groupe : le lien cesse de
fonctionner au bout de 7 jours. Votre adresse, elle, reste enregistrée avec
l'invitation pendant 30 jours après son envoi, puis est effacée au premier
passage de purge qui suit (ces passages ont lieu toutes les heures quand le
service fonctionne et que sa configuration les permet, et reprennent à son
redémarrage, ou au premier passage horaire qui suit le rétablissement de
cette configuration). Elle l'est aussitôt si le lien est utilisé.

Aucun écran de ce service ne permet d'agir sur cette adresse. Si vous
ouvrez un compte avec cette même adresse, l'export de ce compte contient
les invitations qui lui restent adressées (une invitation acceptée est
supprimée) ; mais la suppression du compte ne retire pas l'adresse d'une
invitation. Pour accéder à votre adresse sans compte, la faire rectifier ou
effacer, ou vous opposer à son traitement, adressez la demande au
responsable de traitement.

## Application Android

L'application Android de MHome est une fenêtre sur ce même site : elle
ouvre ses pages à son adresse, et toutes vos données restent servies et
conservées par le même serveur, aux conditions décrites sur cette page.
Elle ne contient aucune logique du service, aucun outil de mesure
d'audience, aucun SDK publicitaire ni de statistiques. Elle ne contacte
que le serveur du site, sauf dans les deux cas décrits ci-dessous. Les
liens vers un autre site s'ouvrent dans le navigateur du téléphone.

Le premier : pour recevoir les alertes de budget, le récapitulatif des
articles bientôt périmés et les changements de l'agenda, l'application
embarque le module de Firebase Cloud Messaging, le service de
notification de Google. Une fois les notifications autorisées sur le
téléphone, et seulement quand vous êtes connecté, ce module demande à
Google un jeton d'enregistrement du téléphone (Google lui associe un
identifiant d'installation qu'il crée pour cela), que l'application
remet au serveur à chaque page ouverte, puis reçoit les messages que le
serveur envoie par Google (voir « Avec qui vos données sont-elles
partagées ? »). Ces messages ne portent aucun texte : l'application
affiche elle-même un texte fixe selon leur type, par exemple « Agenda de
la famille modifié », jamais le titre d'un événement, un montant ou un
nom. L'application garde ce jeton sur le téléphone pour pouvoir le
retirer. Quand vous vous déconnectez, elle demande au serveur d'oublier
ce jeton, puis à Google de le retirer ; si vous retirez l'autorisation
des notifications, elle fait de même à la page ouverte suivante ; quand
vous changez de site, elle le retire chez Google. Vos rappels d'événements, eux, ne
passent pas par Google : ils sont programmés sur le téléphone.

Le second, à votre demande : si
vous touchez « Continuer avec Google », le téléphone demande à Google le
jeton d'identité du compte que vous choisissez (voir « Avec qui vos
données sont-elles partagées ? »). L'application demande au module de
connexion d'effacer ce jeton du téléphone, puis le remet au serveur, qui
ouvre votre session. Si cet effacement échoue, le jeton reste dans
l'espace privé de l'application, hors de portée des autres applications et
exclu des sauvegardes, jusqu'à votre connexion avec Google suivante ou la
désinstallation de l'application. Il ne peut de toute façon ouvrir qu'une
session : le serveur n'accepte un jeton qu'une fois, et dans les 5 minutes
qui suivent la demande de connexion.

Elle demande au téléphone :

- **l'accès à Internet**, pour ouvrir le site. Android l'accorde à
  l'installation, sans rien vous demander ;
- **l'appareil photo**, pour photographier le code-barres d'un article de
  stock. Android vous le demande la première fois, et vous pouvez refuser :
  le reste de l'application fonctionne sans. La photo suit le même chemin
  que depuis un navigateur : envoyée au serveur, lue puis oubliée (voir
  « Quelles données sont collectées, et pourquoi », Stocks) ;
- **les notifications**, pour vos rappels d'événements, et pour les
  alertes de budget, le récapitulatif des articles bientôt périmés et les
  changements de l'agenda que le serveur lui envoie par Firebase Cloud
  Messaging, le service de notification de Google (voir « Avec qui vos
  données sont-elles partagées ? »). Depuis Android 13,
  elle vous les demande quand vous appuyez sur « Autoriser les
  notifications sur ce téléphone », dans « Notifications de rappel » ; vous
  pouvez refuser, et vos rappels ne vous parviennent alors pas sur ce
  téléphone ;
- **les alarmes exactes** (« Alarmes et rappels »), pour qu'un rappel
  arrive à l'heure et non quelques minutes plus tard. Depuis Android 14,
  vous les accordez dans les réglages du téléphone, depuis la même page ;
  sans elles, les rappels arrivent quand même, avec ce léger retard
  possible.

Elle ne demande ni votre position, ni vos contacts, ni vos fichiers, ni le
micro.

**Les rappels programmés sur le téléphone.** Si vos rappels vous
parviennent par notification, l'application demande au site, à chaque
ouverture et à chaque retour au premier plan, vos prochains rappels (ceux
des 30 jours à venir, 64 au plus), et les confie à Android, qui les affiche
à leur heure même sans réseau et l'application fermée. Pour chacun, Android
garde sur le téléphone, jusqu'à l'heure du rappel, le titre de l'événement,
sa date et son heure, et le lien vers l'événement dans l'agenda. Rien de
cela ne passe par un tiers : ni service de notification, ni Google, ni le
serveur au moment du rappel. La notification affiche le titre de
l'événement et son heure, sur l'écran verrouillé aussi selon les réglages
de votre téléphone (Android peut masquer le contenu des notifications sur
l'écran verrouillé). À la déconnexion, et quand votre compte est désactivé
ou supprimé, l'application retire tous les rappels qu'elle avait
programmés dès sa prochaine page ouverte ; si vos rappels passent par
email, elle n'en programme aucun. Un événement modifié pendant que le
téléphone est hors ligne garde son rappel à l'ancienne heure jusqu'à la
prochaine ouverture de l'application.

Votre session est un cookie gardé par l'application, à part de votre
navigateur : se connecter dans l'une ne connecte pas l'autre. L'application
est exclue de la sauvegarde Android vers votre compte Google et du transfert
vers un nouveau téléphone, pour que ce cookie n'en sorte pas : sur un
nouveau téléphone, il faut se reconnecter.

L'application ne s'installe pas depuis le Play Store, mais depuis la page
des versions publiées du projet, chez l'hébergeur de son code, une société
établie aux États-Unis. Cet hébergeur voit l'adresse IP et le navigateur
de qui télécharge le fichier, selon sa propre politique de
confidentialité ; le service ne reçoit rien de ce téléchargement. Sur le téléphone, la
vérification des applications installées (Play Protect) et la fenêtre web
du système (Android System WebView) sont des composants de Google : ce
qu'ils transmettent à Google dépend des réglages de votre téléphone, pas de
l'application.

## Sécurité

Les données sensibles (contenu des messages, jetons OAuth, URL de flux
calendrier) sont chiffrées dans la base de données (`pgcrypto`) ; les mots
de passe n'y sont conservés que hachés. L'isolation entre familles est
appliquée au niveau base de données (Row-Level Security), pas seulement au
niveau applicatif. Sur le serveur, la base de données et les fichiers joints
sont conservés sur un volume chiffré, qui les protège si le support de
stockage est volé ou réutilisé ; ce chiffrement ne protège pas contre une
intrusion sur le serveur en marche.

Si une donnée personnelle vous concernant venait à fuir sans être chiffrée,
vous en seriez prévenu par email, à l'adresse de votre compte, même si le
risque est jugé faible : le service s'impose ce seuil, plus bas que celui du
RGPD, qui n'exige de prévenir les personnes qu'en cas de risque élevé.
L'email dit ce qui s'est passé, quelles données sont en cause, ce qui a été
fait et ce que vous pouvez faire.
