# Essai de Garage à la place de MinIO (#1109)

L'édition communautaire de MinIO est archivée ; cet essai dit si Garage peut
la remplacer pour l'API, sans rien changer au code. Il a été mené le
2026-12-12, en local sous Docker, contre `main` à `c3d77d2`
(`aws-sdk-s3` 1.163.0 dans `Cargo.lock`). Rien de ce document ne touche
`ci.yml`, le Compose ni le cluster.

## Verdict : GO

Les 213 tests des dix `*_flow.rs` qui appellent `real_minio_from_env`
passent contre Garage, aucun ne s'est sauté, et les cinq cas S3 demandés se
comportent comme l'API l'attend. La mémoire tient largement dans la limite
du pod MinIO actuel. Aucun écart bloquant ; les écarts à reporter dans les
issues suivantes (CI, Compose, cluster) sont listés plus bas.

## Image

| | |
|---|---|
| Image | `dxflrs/garage:v2.6.0` (Docker Hub, image officielle du projet) |
| Digest (index multi-arch) | `sha256:4b5a318fc9fe2fbec5d3af590eeafe05d83492e6411266fa0b9e215c20264013` |
| Version rapportée | `garage v2.6.0 [features: bundled-libs, consul-discovery, fjall, journald, k2v, kubernetes-discovery, lmdb, metrics, sqlite, syslog, telemetry-otlp, webadmin]` |
| Construite le | 2026-11-24 (`docker inspect`) |

L'image est tirable sans authentification (`docker manifest inspect`
répond). Elle ne contient que le binaire `/garage` : pas de shell, donc
pas de sonde `exec`.

## Configuration

`/etc/garage.toml`, monté en lecture seule :

```toml
metadata_dir = "/var/lib/garage/meta"
data_dir = "/var/lib/garage/data"
db_engine = "sqlite"
metadata_fsync = true
metadata_auto_snapshot_interval = "6h"
replication_factor = 1
rpc_bind_addr = "[::]:3901"
rpc_public_addr = "127.0.0.1:3901"
rpc_secret = "<openssl rand -hex 32>"

[s3_api]
s3_region = "us-east-1"
api_bind_addr = "[::]:3900"

[admin]
api_bind_addr = "[::]:3903"
```

Démarrage, sans aucune commande après coup : `--single-node` crée le
layout, `--default-bucket` crée la clé et le bucket à partir des variables
d'environnement.

```sh
docker run -d --name garage --read-only --cap-drop ALL \
  --security-opt no-new-privileges --memory 384m --memory-swap 384m \
  --user 1000:1000 -v garage-data:/var/lib/garage \
  -v "$PWD/garage.toml":/etc/garage.toml:ro \
  -e GARAGE_DEFAULT_ACCESS_KEY="GK$(openssl rand -hex 12)" \
  -e GARAGE_DEFAULT_SECRET_KEY="$(openssl rand -hex 32)" \
  -e GARAGE_DEFAULT_BUCKET=manage-our-home \
  dxflrs/garage:v2.6.0@sha256:4b5a318fc9fe2fbec5d3af590eeafe05d83492e6411266fa0b9e215c20264013 \
  /garage server --single-node --default-bucket
```

Le volume doit appartenir à l'uid 1000. Au premier démarrage, les journaux
disent `Creating default access key` puis
`` Creating default bucket `manage-our-home` ``. Un redémarrage, y compris
après un `docker kill` (SIGKILL), rouvre la base sans rien recréer, et un objet posé avant reste
listé.

Les contraintes du pod MinIO sont reprises : racine en lecture seule,
capacités retirées, utilisateur non root, limite de 384 Mi sans swap.
Garage tourne ici sous l'uid 1000 ; le pod MinIO, lui, tourne sous
`runAsUser: 1001`. Garage écrit seulement dans `/var/lib/garage`.

## Tests `*_flow.rs` contre Garage

Recette : celle de la CI (`test`), avec Postgres 16.15 migré, le rôle
`app_role` `NOSUPERUSER NOBYPASSRLS` (`FLOW_TEST_RUNTIME_ROLE`),
Tesseract et poppler installés, et `MINIO_ENDPOINT=http://<garage>:3900`
plus la clé, le secret et `MINIO_BUCKET=manage-our-home`. Commande :
`cargo test -p manage_our_home --test <binaire> … -- --nocapture`.

| Binaire | Tests passés |
|---|---|
| `agenda_flow` | 77 |
| `attachment_reconcile_flow` | 8 |
| `avatar_flow` | 11 |
| `body_bounds_flow` | 6 |
| `google_calendar_flow` | 25 |
| `groups_flow` | 21 |
| `receipts_flow` | 25 |
| `retention_purge_flow` | 14 |
| `rgpd_flow` | 23 |
| `thumbnail_catch_up_flow` | 3 |
| **Total** | **213 passés, 0 échoué, 0 ignoré** |

La sortie ne contient aucune ligne `skipping ` : aucun test ne s'est sauté
faute de stockage. La suite a tourné deux fois, à l'identique : avec
`db_engine = "lmdb"`, puis avec la configuration ci-dessus (SQLite). Après
la première passe, le bucket contenait 54 objets (20,2 Mio) : les tests
ont bien écrit dans Garage.

## Cas S3 de l'API

Rejoués avec `amazon/aws-cli` 2.43.7 et `curl` 8.24.0, contre la
configuration ci-dessus. `$AWS` vaut `aws --endpoint-url http://<garage>:3900`
avec la clé par défaut et `AWS_DEFAULT_REGION=us-east-1`.

| Cas | Commande ou test | Résultat |
|---|---|---|
| GET pré-signé lu par `curl` | `$AWS s3 presign s3://manage-our-home/essai/blob --expires-in 300`, puis `curl` de l'URL | 200, 1 000 octets identiques à l'objet posé. Signature altérée : 403. Sans signature : 403. |
| Lecture avec `Range` | `$AWS s3api get-object --range bytes=100-199` ; test `an_attachment_is_served_in_ranges` (`agenda_flow`), qui passe par `Storage::get_object_stream` | `Content-Range: bytes 100-199/1000`, 100 octets identiques ; le test passe. |
| `list_objects_v2` au-delà de 1 000 clés | 1 050 clés sous `page/`, puis `list-objects-v2 --no-paginate`, puis la même avec `--continuation-token` | Page 1 : 1 000 clés, `IsTruncated` vrai, jeton rendu. Page 2 : 50 clés, `IsTruncated` faux, pas de jeton. C'est la condition d'arrêt de `Storage::list_objects`. |
| `delete_objects` avec une clé absente | `delete-objects` sur une clé présente et une clé jamais posée ; puis 1 000 clés d'un coup | 2 supprimées, 0 erreur ; 1 000 supprimées, 0 erreur. Le rapport d'erreurs est vide : `delete_errors_report` n'échoue pas. |
| GET d'une clé absente | `$AWS s3api get-object --key essai/absente-jamais-posee` ; test `the_file_of_a_ticket_gone_from_the_storage_is_gone` (`receipts_flow`), qui passe par `is_missing_object` | Code d'erreur `NoSuchKey` ; le test reçoit son 410 `gone`. |

## Moteur de métadonnées et instantanés

Choix : **SQLite**, avec `metadata_fsync = true` et un instantané
automatique toutes les 6 heures.

La documentation de Garage
([configuration](https://garagehq.deuxfleurs.fr/documentation/reference-manual/configuration/))
dit :

- LMDB est le moteur par défaut, recommandé pour les grappes à
  `replication_factor` ≥ 2. Mais il est « prone to database corruption
  after an unclean shutdown (e.g. a process kill or a power outage) ».
- Avec une réplication de 2 ou plus, une base corrompue se reconstruit
  depuis les autres nœuds. Ici il n'y a qu'un nœud : rien ne la
  reconstruirait.
- SQLite « does not have the issues listed above for LMDB ». Il est plus
  lent, ce qui ne compte pas au volume d'un foyer. Il tourne toujours en
  mode WAL.
- `metadata_fsync` est désactivé par défaut. Activé, il passe SQLite de
  `synchronous = OFF` à `synchronous = NORMAL`, ce qui « reduces the risk
  of metadata corruption in case of power failures », au prix des
  performances d'écriture.
- `metadata_auto_snapshot_interval` (aucune valeur par défaut, donc
  inactif tant qu'on ne le règle pas) copie la base dans
  `<metadata_dir>/snapshots/` ; Garage garde les deux derniers instantanés.
  Il faut prévoir jusqu'à 4 fois la taille de la base. La restauration est
  décrite dans
  [recovering](https://garagehq.deuxfleurs.fr/documentation/operations/recovering/) :
  arrêter Garage, remplacer `db.sqlite` par l'instantané, redémarrer, puis
  `garage repair -a --yes tables`. Sans réplication, ce qui a changé depuis
  l'instantané est perdu.

Le risque, en cas d'arrêt brutal : un pod tué (OOM, nœud perdu) peut
corrompre une base LMDB d'un seul nœud sans recours. Avec SQLite en WAL et
`metadata_fsync`, la documentation dit le moteur exempt des problèmes de
LMDB, sans détailler davantage ses garanties.
L'instantané ne sert que si la base est perdue. Un arrêt par SIGKILL a été
essayé une fois, avec SQLite : Garage a redémarré sans erreur et l'objet
posé avant était toujours là. Un seul essai ne prouve pas la robustesse. Il
montre seulement que le cas courant passe. `data_fsync`, désactivé par
défaut, est laissé tel quel : la documentation ne lui prête un effet qu'en
cas de coupure de courant simultanée de plusieurs nœuds.

### Un seul nœud, `replication_factor = 1`

La même page de configuration avertit, à `replication_factor` : « `1`:
data stored on Garage is stored on a single node. There is no
redundancy, and data will be unavailable as soon as one node fails or its
network is disconnected. Do not use this for anything else than test
deployments. »

Le GO s'en accommode pour deux raisons :

- le MinIO actuel n'est pas plus redondant. Son StatefulSet sur `deploy`
  compte `replicas: 1`, sur un seul volume : perdre le nœud ou le volume
  rend déjà les pièces jointes indisponibles, ou les perd.
- la perte de la base de métadonnées est couverte par l'instantané
  automatique, et celle du volume entier par une sauvegarde hors du nœud.
  Cette sauvegarde (données et `snapshots/`) reste à prévoir dans l'issue
  du cluster ; cet essai ne l'a pas mise en place.

Ce que Garage ajoute avec un seul nœud, c'est l'avertissement explicite de
sa documentation. La situation de fond est celle d'aujourd'hui.

## Mémoire

Même protocole que le commentaire de `base/minio/statefulset.yaml` sur
`deploy` : limite de 384 Mi sans swap, racine en lecture seule,
utilisateur non root (uid 1000 pour Garage ici, 1001 pour le pod MinIO).
Chaque salve envoie 16 objets de 20 Mio à la fois (`curl --aws-sigv4`,
16 processus en parallèle), et 5 salves s'enchaînent. Les échantillons
sont lus dans le cgroup du conteneur (`memory.stat` `anon`,
`memory.current`) toutes les 25 ms environ. Trois essais, chacun sur un
conteneur et un volume neufs, avec SQLite et `metadata_fsync`.

| | Essai 1 | Essai 2 | Essai 3 |
|---|---|---|---|
| Repos, `anon` | 6 MiB | 6 MiB | 6 MiB |
| Repos, `memory.current` max | 10 MiB | 11 MiB | 11 MiB |
| Salves, `anon` max | 163 MiB | 165 MiB | 161 MiB |
| Salves, `memory.current` max | 263 MiB | 255 MiB | 277 MiB |
| Repos après les salves, `anon` | 10 MiB | 10 MiB | 10 MiB |
| Envois en 200 | 80/80 | 80/80 | 80/80 |
| `oom_kill` | 0 | 0 | 0 |

`memory.current` compte aussi le cache de fichiers, que le noyau reprend à
la limite. Au pire, la mémoire anonyme était à 165 MiB, soit 219 MiB sous
la limite de 384 Mi. Le commentaire du StatefulSet rapporte 66 à 70 MiB au
repos pour MinIO et 228 MiB anonymes au pire. Ces chiffres ont été mesurés
dans la PR de #435, pas reproduits ici.

## Écarts avec MinIO

Aucun n'est bloquant. Chacun est à reprendre dans l'issue qui changera la
CI, le Compose ou le cluster.

1. **Région.** Garage vérifie la région de la signature contre `s3_region`.
   Une signature pour une autre région reçoit un 400
   `AuthorizationHeaderMalformed` (essayé avec `garage` contre
   `us-east-1`). L'API signe en `us-east-1` par défaut (`MINIO_REGION`),
   comme `minio_client` dans les tests. Il faut donc
   `s3_region = "us-east-1"` (ou faire suivre `MINIO_REGION`).
2. **Secret d'au moins 16 caractères.** Garage refuse de démarrer avec
   `--default-bucket` si `GARAGE_DEFAULT_SECRET_KEY` est plus court
   (`Invalid default access key: Secret keys should be at least 16
   characters long`). Le secret factice de `ci.yml`, `ci-dummy-secret`,
   n'en a que 15 : il faudra le changer. L'essai a été fait avec
   l'identifiant `ci-dummy` ; le message ne porte que sur le secret, et un
   identifiant hors du format `GK…` n'a pas été essayé avec un secret
   valide.
3. **Sondes.** `/minio/health/live` et `/minio/health/ready` n'existent
   pas. L'API d'administration (port 3903) répond 200 sur `/health`.
4. **Ports.** S3 sur 3900, RPC entre nœuds sur 3901 (à ne pas exposer pour
   un seul nœud), administration sur 3903. Il faut aussi un `rpc_secret`,
   même pour un seul nœud.
5. **Pas de versioning S3.** L'API ne s'en sert pas.
6. **Lecture anonyme.** Un GET sans signature reçoit 403, comme sur MinIO
   avec un bucket privé.

## Rejouer l'essai

Un réseau Docker, Garage lancé comme plus haut, puis les commandes du
tableau « Cas S3 » et la suite `cargo test` ci-dessus avec les variables
`MINIO_*` pointées sur Garage. Le protocole mémoire se rejoue en lisant
`memory.stat` du cgroup du conteneur pendant les 5 salves de 16 `curl
--aws-sigv4 'aws:amz:us-east-1:s3' -T <fichier de 20 Mio>`.
