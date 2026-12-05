#!/usr/bin/env bash
# Bootstraps the platform on the cluster of the current kube context — the
# k3d cluster of .github/workflows/deploy.yml, its node capped at 4 GB like
# the staging server — and lets Argo CD deploy staging, as on the real
# cluster (#432). Then checks that:
#   - every Application of the platform, staging's Postgres (#433) and the
#     application's are Synced and Healthy;
#   - the Secrets arrive sealed: sealed here with the cluster's own
#     controller, and only the SealedSecrets are applied;
#   - the migration Job ran as a PreSync hook and succeeded, api and web
#     are Available and answer /readyz with 200, as the non-root,
#     read-only containers the manifests describe (#431);
#   - Kyverno refuses an image of the application referenced by tag, and
#     one that is not signed, and admits a signed one; it refuses an image
#     off the namespace's closed list, MinIO's own by tag alone (#435);
#   - nothing restarts, nothing is OOM-killed, over SOAK_SECONDS (600 s);
# and prints what every pod uses (`kubectl top pods -A`).
#
#   ci/staging-smoke.sh <path to infra/postgres/init/01-roles.sh of main> <git revision>
#
# <git revision> is the commit Argo CD reads this branch at: the one under
# test, which must be on GitHub. Needs kustomize, kubectl, helm, kubeseal,
# yq, openssl and curl. Every credential is generated here, for this run
# only: none is in the branch.
#
# Staging's Postgres is the CloudNativePG Cluster of the overlay, with one
# change (ci/postgres-backup-patch.yaml): it backs up to a throwaway MinIO
# (ci/minio.yaml) rather than to Scaleway. A reference Postgres, initialised
# by 01-roles.sh, is left running for ci/postgres-test.sh, which the job
# runs next.
#
# The application is rendered as is, but for its certificate's issuer:
# staging's, `letsencrypt-dns01` (#683), needs the sealed Scaleway key
# this cluster cannot unseal, and a public zone to write its challenge
# into. Here the Certificate names ci/ci-issuer.yaml's self-signed issuer
# instead, a patch of the root's render like Postgres's below. What the
# ingress does is ci/ingress-test.sh's, which the job runs next.

set -euo pipefail

roles_script=$1
revision=$2
root=$(cd "$(dirname "$0")/.." && pwd)
ns=manage-our-home
app=manage-our-home-staging
work=$(mktemp -d)
pf_pids=()

cleanup() {
  for p in "${pf_pids[@]}"; do kill "$p" 2> /dev/null || true; done
  rm -rf "$work"
}
dump() {
  echo "::group::diagnostics"
  kubectl get applications -n argocd -o wide || true
  for a in $(kubectl -n argocd get applications -o name 2> /dev/null); do
    echo "--- $a"
    kubectl -n argocd get "$a" -o yaml | yq e '.status | {"sync": .sync, "health": .health, "outOfSync": [.resources[]? | select(.status == "OutOfSync") | .kind + "/" + .name], "operationState": .operationState, "conditions": .conditions}' - || true
  done
  kubectl get pods -A -o wide || true
  kubectl get events -A --sort-by=.lastTimestamp | tail -n 80 || true
  kubectl -n "$ns" describe pods || true
  for p in $(kubectl -n "$ns" get pods -o name 2> /dev/null); do
    echo "--- logs $p"
    kubectl -n "$ns" logs "$p" --all-containers --tail=100 || true
    kubectl -n "$ns" logs "$p" --all-containers --previous --tail=50 2> /dev/null || true
  done
  kubectl -n kyverno logs deploy/kyverno-admission-controller --tail=80 || true
  kubectl -n argocd logs statefulset/argocd-application-controller --tail=80 || true
  kubectl -n ci-postgres logs deploy/postgres --tail=50 || true
  kubectl -n "$ns" get clusters.postgresql.cnpg.io,backups.postgresql.cnpg.io -o yaml || true
  kubectl -n cnpg-system logs deploy/cnpg-cloudnative-pg --tail=80 || true
  kubectl -n ci-minio logs deploy/minio --tail=30 || true
  echo "::endgroup::"
}
on_exit() {
  local status=$?
  [ "$status" = 0 ] || dump
  cleanup
  exit "$status"
}
trap on_exit EXIT

# For Kyverno's refusals: the tag images.yml gave the staging api image of
# the overlays when #431 pinned it (commit 10aabde of main), and the
# digest of a manifest of that repository nobody signed — one of the
# Sigstore bundles attached to that image (OCI referrer). Neither moves
# when the overlays' digests do.
API_TAG=sha-10aabdead035b61f4071cffc7e91413c22814c2d
API_UNSIGNED_DIGEST=sha256:706ed61cc9d7a1dce88285ddd52f52cd2aff0a104b926c8c7d5a0fc80e0ce169

pw() { openssl rand -hex 24; }
key() { openssl rand -base64 32; }

# Waits until Argo CD reports the Application Synced and Healthy.
wait_app() { # name timeout-seconds
  local state=""
  for _ in $(seq 1 $(($2 / 5))); do
    state=$(kubectl -n argocd get application "$1" -o jsonpath='{.status.sync.status} {.status.health.status}' 2> /dev/null || true)
    if [ "$state" = "Synced Healthy" ]; then
      echo "$1: $state"
      return 0
    fi
    sleep 5
  done
  echo "::error::Application $1 is '$state' after $2 s, expected 'Synced Healthy'"
  return 1
}

echo "== reference Postgres (01-roles.sh of main)"
pg_password=$(pw); app_pw=$(pw); migration_pw=$(pw); admin_pw=$(pw)
kubectl apply -f - <<< "$(yq e 'select(.kind == "Namespace")' "$root/ci/postgres.yaml")"
kubectl -n ci-postgres create secret generic postgres \
  --from-literal=POSTGRES_PASSWORD="$pg_password" \
  --from-literal=APP_ROLE_PASSWORD="$app_pw" \
  --from-literal=MIGRATION_ROLE_PASSWORD="$migration_pw" \
  --from-literal=ADMIN_ROLE_PASSWORD="$admin_pw"
kubectl -n ci-postgres create configmap postgres-init --from-file=01-roles.sh="$roles_script"
kubectl apply -f "$root/ci/postgres.yaml"
kubectl -n ci-postgres rollout status deploy/postgres --timeout=180s

echo "== throwaway MinIO, for the backups"
minio_user=ci-$(openssl rand -hex 4); minio_pw=$(pw)
kubectl apply -f - <<< "$(yq e 'select(.kind == "Namespace")' "$root/ci/minio.yaml")"
kubectl -n ci-minio create secret generic minio \
  --from-literal=MINIO_ROOT_USER="$minio_user" \
  --from-literal=MINIO_ROOT_PASSWORD="$minio_pw"
kubectl apply -f "$root/ci/minio.yaml"
kubectl -n ci-minio rollout status deploy/minio --timeout=180s
# Bitnami's entrypoint runs a setup instance first, which creates the
# bucket, then the final one (ci.yml of main, "Start MinIO").
for i in $(seq 1 60); do
  kubectl -n ci-minio logs deploy/minio 2> /dev/null | grep -q 'MinIO setup finished' && break
  [ "$i" = 60 ] && { echo "::error::MinIO setup did not finish"; exit 1; }
  sleep 2
done

# The staging root Application, at the commit under test instead of the
# branch it names — the application's and Postgres's Applications included,
# through patches the root applies to its own render. Postgres's also
# carries ci/postgres-backup-patch.yaml down to the Cluster.
#
# The root's render keeps everything but the SealedSecrets of
# platform/clusters/staging/secrets/ and cert-manager-secrets/ (#682):
# those are sealed for the real staging server, whose key this cluster's
# controller does not hold (#514). The job seals its own for the
# application, below, whether that directory is empty or not; the DNS-01
# key it does without, the application's Certificate naming the CI's
# self-signed issuer (CERT_PATCH), and no other asking those issuers.
echo "== bootstrap (root Application at $revision)"
CERT_PATCH='[{"op": "replace", "path": "/spec/issuerRef/name", "value": "ci-selfsigned"}]'
# shellcheck disable=SC2016 # $patch is kustomize's, not the shell's
REVISION=$revision APP=$app CERT_PATCH=$CERT_PATCH PG_PATCH=$(cat "$root/ci/postgres-backup-patch.yaml") yq e '
  .spec.source.targetRevision = strenv(REVISION) |
  .spec.source.kustomize.patches = [
    {"target": {"kind": "SealedSecret"},
     "patch": ({"$patch": "delete", "apiVersion": "bitnami.com/v1alpha1", "kind": "SealedSecret",
                "metadata": {"name": "any"}} | to_yaml)},
    {"target": {"kind": "Application", "name": strenv(APP)},
     "patch": ([{"op": "replace", "path": "/spec/source/targetRevision", "value": strenv(REVISION)},
                {"op": "add", "path": "/spec/source/kustomize",
                 "value": {"patches": [{"target": {"kind": "Certificate", "name": "manage-our-home-tls"}, "patch": strenv(CERT_PATCH)}]}}] | to_yaml)},
    {"target": {"kind": "Application", "name": "postgres-staging"},
     "patch": ([{"op": "replace", "path": "/spec/source/targetRevision", "value": strenv(REVISION)},
                {"op": "add", "path": "/spec/source/kustomize",
                 "value": {"patches": [{"target": {"kind": "Cluster", "name": "postgres"}, "patch": strenv(PG_PATCH)}]}}] | to_yaml)}
  ]
' "$root/platform/clusters/staging/root.yaml" > "$work/root.yaml"
"$root/platform/bootstrap.sh" staging "$work/root.yaml"

echo "== platform"
wait_app platform 900 &
root_wait=$!
for a in argocd sealed-secrets cert-manager scaleway-certmanager-webhook cloudnative-pg kyverno; do
  wait_app "$a" 900
done
# The application's certificate issuer here (see the bootstrap above),
# once cert-manager's CRDs are in.
kubectl apply -f "$root/ci/ci-issuer.yaml"

# Sealed with the certificate of this cluster's controller, as the user
# does for a real one (platform/README.md); the Secret in clear only goes
# through a pipe.
#
# As on a real first boot, where they are sealed once the controller runs
# and committed afterwards (platform/README.md, "Amorcer un cluster"), they
# arrive after the Postgres Cluster: the root's render here has no
# SealedSecret (see the bootstrap above), so its wave of the Secrets is
# empty and the root goes on to Postgres without them. The job waits for
# the Cluster to exist first, so that this order is the one tested, not a
# race (#433).
echo "== sealed Secrets, after the Cluster"
# The namespace comes with the root's wave -5, after the DNS-01 webhook's
# (-9): on a slow runner it does not exist yet, and `wait` on a missing
# resource fails at once instead of waiting.
kubectl wait --for=create "namespace/$ns" --timeout=600s
kubectl wait --for=jsonpath='{.status.phase}'=Active "namespace/$ns" --timeout=300s
kubectl -n "$ns" wait --for=create clusters.postgresql.cnpg.io/postgres --timeout=600s
db=postgres-rw.$ns.svc.cluster.local:5432/manage_our_home
seal() { kubeseal --format yaml > "$work/$1.sealed.yaml"; }
# The roles' passwords, read by the Cluster's managed roles (#433); the
# same ones go in the URLs below.
role_secret() { # secret role password
  kubectl -n "$ns" create secret generic "$1" --type=kubernetes.io/basic-auth --dry-run=client -o yaml \
    --from-literal=username="$2" --from-literal=password="$3" | seal "$1"
}
role_secret postgres-app-role app_role "$app_pw"
role_secret postgres-migration-role migration_role "$migration_pw"
role_secret postgres-admin-role admin_role "$admin_pw"
kubectl -n "$ns" create secret generic postgres-backup --dry-run=client -o yaml \
  --from-literal=ACCESS_KEY_ID="$minio_user" \
  --from-literal=ACCESS_SECRET_KEY="$minio_pw" \
  --from-literal=REGION=us-east-1 \
  | seal postgres-backup
kubectl -n "$ns" create secret generic migrate-secrets --dry-run=client -o yaml \
  --from-literal=MIGRATION_DATABASE_URL="postgres://migration_role:${migration_pw}@${db}" \
  | seal migrate-secrets
kubectl -n "$ns" create secret generic api-secrets --dry-run=client -o yaml \
  --from-literal=DATABASE_URL="postgres://app_role:${app_pw}@${db}" \
  --from-literal=ADMIN_DATABASE_URL="postgres://admin_role:${admin_pw}@${db}" \
  --from-literal=GOOGLE_CLIENT_ID=ci-client-id \
  --from-literal=GOOGLE_CLIENT_SECRET="$(pw)" \
  --from-literal=OAUTH_ENCRYPTION_KEY="$(key)" \
  --from-literal=MESSAGE_ENCRYPTION_KEY="$(key)" \
  --from-literal=CALENDAR_FEED_ENCRYPTION_KEY="$(key)" \
  --from-literal=LOGIN_THROTTLE_KEY="$(key)" \
  --from-literal=SMTP_USERNAME=ci \
  --from-literal=SMTP_PASSWORD="$(pw)" \
  | seal api-secrets
# MinIO's, which api reads too (#435).
kubectl -n "$ns" create secret generic minio --dry-run=client -o yaml \
  --from-literal=MINIO_ROOT_USER="ci-$(openssl rand -hex 4)" \
  --from-literal=MINIO_ROOT_PASSWORD="$(pw)" \
  | seal minio
secrets="postgres-app-role postgres-migration-role postgres-admin-role postgres-backup migrate-secrets api-secrets minio"
for s in $secrets; do
  kind=$(yq e '.kind' "$work/$s.sealed.yaml")
  [ "$kind" = SealedSecret ] || { echo "::error::$s: kubeseal gave a $kind"; exit 1; }
  kubectl apply -f "$work/$s.sealed.yaml"
done
for s in $secrets; do
  kubectl -n "$ns" wait --for=create "secret/$s" --timeout=120s
done
# The SealedSecrets of the namespace are the job's, and only them: the root
# rendered none, each one carries what the job sealed, the controller
# unsealed it, and nothing failed to unseal — what a SealedSecret of the
# branch, sealed for another cluster, would do (#514).
ci_sealed_only() {
  local rendered names want got synced failed
  rendered=$(kubectl -n argocd get application platform -o yaml \
    | yq e '[.status.resources[]? | select(.kind == "SealedSecret") | .namespace + "/" + .name] | join(" ")' -)
  [ -z "$rendered" ] || { echo "::error::the root Application rendered SealedSecrets of the branch: $rendered"; return 1; }
  names=$(kubectl -n "$ns" get sealedsecrets -o yaml | yq e '[.items[].metadata.name] | sort | join(" ")' -)
  want=$(tr ' ' '\n' <<< "$secrets" | LC_ALL=C sort | paste -sd ' ' -)
  [ "$names" = "$want" ] || { echo "::error::SealedSecrets in $ns: '$names', expected the job's: '$want'"; return 1; }
  for s in $secrets; do
    want=$(yq e -o json -I0 '.spec.encryptedData' "$work/$s.sealed.yaml")
    got=$(kubectl -n "$ns" get sealedsecret "$s" -o yaml | yq e -o json -I0 '.spec.encryptedData' -)
    [ "$got" = "$want" ] || { echo "::error::SealedSecret $s is not the one the job sealed"; return 1; }
    synced=$(kubectl -n "$ns" get sealedsecret "$s" -o yaml | yq e '.status.conditions[]? | select(.type == "Synced") | .status' -)
    [ "$synced" = True ] || { echo "::error::SealedSecret $s is not unsealed (Synced: '$synced')"; return 1; }
  done
  failed=$(kubectl -n "$ns" get events --field-selector reason=ErrUnsealFailed -o name)
  [ -z "$failed" ] || { echo "::error::ErrUnsealFailed in $ns: $failed"; return 1; }
  echo "SealedSecrets of $ns: the job's only, all unsealed"
}
# A Cluster started before its backup key keeps failing to archive ("failed
# to get envs: cache miss") until the Cluster object changes: the step the
# procedure prescribes once the Secrets are in (platform/README.md,
# "Amorcer un cluster").
kubectl -n "$ns" annotate clusters.postgresql.cnpg.io/postgres \
  manage-our-home/secrets-sealed-at="$(date -u +%Y-%m-%dT%H:%M:%SZ)" --overwrite
kubectl -n "$ns" wait clusters.postgresql.cnpg.io/postgres --for=condition=ContinuousArchiving --timeout=300s

echo "== postgres-staging (Argo CD)"
wait_app postgres-staging 900
kubectl -n "$ns" get clusters.postgresql.cnpg.io -o wide

echo "== $app (Argo CD)"
wait_app "$app" 900
wait "$root_wait"
ci_sealed_only
kubectl -n "$ns" get job/migrate -o jsonpath='{.metadata.annotations.argocd\.argoproj\.io/hook}{"\n"}'
kubectl -n "$ns" wait --for=condition=Complete job/migrate --timeout=0
kubectl -n "$ns" logs job/migrate
# Complete at its first pod: the race with the migration role's password
# is waited out inside it (#520, migrate-job.yaml), not left to a retry.
failed=$(kubectl -n "$ns" get job/migrate -o jsonpath='{.status.failed}')
[ "${failed:-0}" -eq 0 ] || { kubectl -n "$ns" get pods -l app.kubernetes.io/name=migrate; echo "::error::job/migrate: $failed pod(s) failed before it completed"; exit 1; }
kubectl -n "$ns" wait --for=condition=Available deploy/api deploy/web --timeout=60s
kubectl -n "$ns" get pods -o wide

echo "== /readyz"
probe() { # service port local-port
  kubectl -n "$ns" port-forward "svc/$1" "$3:$2" > "$work/pf-$1.log" 2>&1 &
  pf_pids+=($!)
  local code=000
  for _ in $(seq 1 30); do
    code=$(curl --silent --output /dev/null --write-out '%{http_code}' "http://127.0.0.1:$3/readyz" || true)
    [ "$code" = 200 ] && break
    sleep 1
  done
  echo "$1 /readyz: $code"
  [ "$code" = 200 ]
}
probe api 8080 18080
probe web 3000 13000

echo "== pods as described"
pods=$(kubectl -n "$ns" get pods -l 'app.kubernetes.io/name in (api,web)' -o yaml)
# Running read-only, as a non-root UID, on the pod network the API
# trusts (TRUSTED_PROXY_CIDRS=10.42.0.0/16).
ro=$(yq e '[.items[].spec.containers[].securityContext.readOnlyRootFilesystem] | all' <<< "$pods")
[ "$ro" = true ] || { echo "::error::a container is not read-only"; exit 1; }
nonroot=$(yq e '[.items[].spec.securityContext.runAsUser != 0] | all' <<< "$pods")
[ "$nonroot" = true ] || { echo "::error::a pod runs as root"; exit 1; }
for ip in $(yq e '.items[].status.podIP' <<< "$pods"); do
  case "$ip" in
    10.42.*) ;;
    *) echo "::error::pod IP $ip is outside 10.42.0.0/16, which TRUSTED_PROXY_CIDRS trusts"; exit 1 ;;
  esac
done
# No restart: a container that died once (OOM, a crash on a read-only
# filesystem) and came back would still be Available.
# shellcheck disable=SC2016 # $n is yq's, not the shell's
restarts=$(yq e '[.items[].status.containerStatuses[].restartCount] | .[] as $n ireduce (0; . + $n)' <<< "$pods")
[ "$restarts" = 0 ] || { echo "::error::$restarts container restart(s)"; exit 1; }

# A pod that passes Pod Security `restricted`, so that a refusal can only
# be Kyverno's; the signed image of the running api is admitted with the
# same spec, which proves it.
echo "== Kyverno"
api_image=$(kubectl -n "$ns" get deploy/api -o jsonpath='{.spec.template.spec.containers[0].image}')
api_repo=${api_image%@*}
try_pod() { # name image
  kubectl create -f - 2>&1 << EOF
apiVersion: v1
kind: Pod
metadata:
  name: $1
  namespace: $ns
spec:
  automountServiceAccountToken: false
  securityContext:
    runAsNonRoot: true
    runAsUser: 10001
    seccompProfile: {type: RuntimeDefault}
  containers:
    - name: probe
      image: $2
      command: ["sleep", "1"]
      securityContext:
        allowPrivilegeEscalation: false
        readOnlyRootFilesystem: true
        capabilities: {drop: ["ALL"]}
      resources:
        limits: {memory: 32Mi}
EOF
}
refused() { # name image what [policy]
  local out policy=${4:-manage-our-home-signed-images}
  if out=$(try_pod "$1" "$2"); then
    echo "::error::Kyverno admitted $3 ($2)"
    kubectl -n "$ns" delete pod "$1" --wait=false || true
    return 1
  fi
  echo "$out"
  grep -q "$policy" <<< "$out" \
    || { echo "::error::$3 refused, but not by the policy $policy"; return 1; }
  echo "refused, as expected: $3"
}
out=$(try_pod kyverno-signed "$api_image") || { echo "$out"; echo "::error::Kyverno refused the signed image $api_image"; exit 1; }
echo "admitted, as expected: the signed image by digest"
kubectl -n "$ns" delete pod kyverno-signed --wait=false
refused kyverno-tag "$api_repo:$API_TAG" "a signed image of the application, by tag"
refused kyverno-unsigned "$api_repo@$API_UNSIGNED_DIGEST" "an unsigned manifest of the application's repository"
# The closed list (#435): MinIO's image, the one the StatefulSet runs, by
# its tag alone — the list names it by tag and digest.
minio_image=$(kubectl -n "$ns" get statefulset/minio -o jsonpath='{.spec.template.spec.containers[0].image}')
refused kyverno-unlisted "${minio_image%@*}" "an image off the closed list (MinIO's, by tag alone)" manage-our-home-allowed-images

# Restarts before and after: any container that restarts in the window,
# or was ever OOM-killed, fails the run.
restart_counts() {
  kubectl get pods -A -o yaml \
    | yq e '.items[] | .metadata.namespace + "/" + .metadata.name + " " + ([.status.containerStatuses[]?.restartCount] | .[] as $n ireduce (0; . + $n) | tostring)' - \
    | LC_ALL=C sort
}
oom_killed() {
  kubectl get pods -A -o yaml \
    | yq e '.items[] | .metadata.namespace + "/" + .metadata.name as $p | .status.containerStatuses[]? | select(.lastState.terminated.reason == "OOMKilled" or .state.terminated.reason == "OOMKilled") | $p + "/" + .name' -
}
soak=${SOAK_SECONDS:-600}
echo "== ${soak} s at rest, 4 GB node"
restart_counts > "$work/restarts.before"
sleep "$soak"
restart_counts > "$work/restarts.after"
# Only the pods present in both samples: one that goes away in between
# (the Kyverno probe pods deleted above, a finished Job reaped by its TTL)
# has not restarted.
restarted=$(LC_ALL=C join "$work/restarts.before" "$work/restarts.after" | awk '$2 != $3')
if [ -n "$restarted" ]; then
  echo "$restarted"
  echo "::error::a container restarted during the ${soak} s (pod, restarts before, after)"
  exit 1
fi
oom=$(oom_killed)
[ -z "$oom" ] || { echo "::error::OOM-killed: $oom"; exit 1; }
# Not Ready: every pod with a container not ready, but those that ran to
# their end — Succeeded, or Failed in a Job whose retry then completed it
# (#520). A Failed pod outside a Job, or in a Job failed or still running,
# still counts — even with no container status (an evicted pod), which
# `all` of an empty list would pass.
not_ready() { # pods.yaml jobs.yaml
  yq e '.items[] | select([.status.conditions[]? | select(.type == "Complete" and .status == "True")] | length > 0) | .metadata.namespace + "/" + .metadata.name' "$2" \
    > "$work/jobs.complete"
  yq e '.items[] | select(.status.phase != "Succeeded") | select(.status.phase == "Failed" or ([.status.containerStatuses[]?.ready] | all | not)) | .metadata.namespace + "/" + .metadata.name + " " + .status.phase + " " + .metadata.namespace + "/" + ([.metadata.ownerReferences[]? | select(.kind == "Job") | .name] | .[0] // "")' "$1" \
    | awk 'FILENAME != "-" { complete[$1] = 1; next } !($2 == "Failed" && $3 in complete) { print $1 }' "$work/jobs.complete" -
}
kubectl get pods -A -o yaml > "$work/pods.yaml"
kubectl get jobs -A -o yaml > "$work/jobs.yaml"
notready=$(not_ready "$work/pods.yaml" "$work/jobs.yaml")
[ -z "$notready" ] || { echo "::error::pods not Ready: $notready"; exit 1; }
for a in platform argocd sealed-secrets cert-manager scaleway-certmanager-webhook cloudnative-pg kyverno postgres-staging "$app"; do
  wait_app "$a" 5
done
ci_sealed_only
cat "$work/restarts.after"

echo "== memory and CPU at rest"
for _ in $(seq 1 30); do
  if kubectl top pods -A --sort-by=memory 2> /dev/null > "$work/top"; then
    break
  fi
  sleep 5
done
[ -s "$work/top" ] || { echo "::error::kubectl top returned no sample"; exit 1; }
cat "$work/top"
# Working set per namespace, then the platform's (everything but the
# application, the test Postgres and k3s's own kube-system pods).
awk 'NR > 1 {
    sub(/Mi$/, "", $4); total[$1] += $4; all += $4
    if ($1 ~ /^(argocd|cert-manager|cnpg-system|kyverno)$/ || $2 ~ /^sealed-secrets-controller-/) platform += $4
  }
  END {
    for (n in total) printf "%-20s %6d Mi\n", n, total[n]
    printf "%-20s %6d Mi (Argo CD, Sealed Secrets, cert-manager, CloudNativePG, Kyverno)\n", "platform", platform
    printf "%-20s %6d Mi\n", "all pods", all
  }' "$work/top"
kubectl top nodes

echo "platform and staging smoke: OK"
