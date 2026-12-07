# Minimal build image for the whole Cargo workspace (apps/api depends on
# apps/shared as a path dependency, so the workspace root — not just
# apps/api/ — needs to be in the build context). See
# infra/docker-compose.yml, which sets `context: ..` and
# `dockerfile: apps/api/Dockerfile` for this reason.
# Base images pinned by digest (#430): a bare `rust:1-slim-bookworm` or
# `debian:bookworm-slim` moves with no commit, so nothing in the repository
# said which base a published image was built on. The tag stays readable in
# the diff; Renovate (renovate.json) opens a PR when the digest behind it
# is republished.
FROM rust:1-slim-bookworm@sha256:e7e97f5b70b6b2ddad4aa07a235d2cf56863618ea254483aebf9e93fbac6f3bc AS builder
WORKDIR /workspace
COPY . .
RUN cargo build --release -p manage_our_home

FROM debian:bookworm-slim@sha256:7ff6ba31527b9e336162fa061746c366c4b2032f4d2cff2078bea43f78efe3f8
# `apt-get upgrade`: a pinned digest freezes the Debian packages it was
# built with, and Debian's security fixes land in bookworm-security
# before the image is republished — on 2026-10-10 the pinned base carried
# three fixable CRITICAL CVEs in perl-base, enough to fail the Trivy gate of
# .github/workflows/image-build.yml. Upgrading here takes them at build time;
# the cost is that two builds of one commit can differ by those fixes.
#
# The readers of a till receipt (#1039, src/receipts/ocr.rs): Tesseract
# with its French and English models (and the script detection model it
# depends on), and poppler's pdfinfo, pdftotext and pdftoppm. Pinned to
# the versions the module's tests and bounds were measured on (arbitrage
# of 2026-11-28): a security update that supersedes one of them makes this
# build fail until the pin is moved, rather than changing the readers
# unseen. The API runs them as confined subprocesses.
RUN apt-get update && apt-get upgrade -y --no-install-recommends \
    && apt-get install -y --no-install-recommends ca-certificates \
        tesseract-ocr=5.3.0-2 \
        tesseract-ocr-eng=1:4.1.0-2 \
        tesseract-ocr-fra=1:4.1.0-2 \
        tesseract-ocr-osd=1:4.1.0-2 \
        poppler-utils=22.12.0-2+deb12u3 \
    && rm -rf /var/lib/apt/lists/*
COPY --from=builder /workspace/target/release/manage_our_home /usr/local/bin/manage_our_home
# The orphaned-attachment reconciliation pass (#58) ships alongside the
# server so it can be run against a deployed stack — `docker compose run
# --rm api reconcile-attachments` — rather than needing a Rust toolchain
# next to production. It is a manual pass, not part of CMD.
COPY --from=builder /workspace/target/release/reconcile-attachments /usr/local/bin/reconcile-attachments
# The server no longer migrates on boot (#425): this command does, then
# exits — the compose stack's one-shot `migrate` service runs the same
# image with `command: ["migrate"]`, and so would a Kubernetes Job.
COPY --from=builder /workspace/target/release/migrate /usr/local/bin/migrate
COPY --from=builder /workspace/apps/api/migrations /migrations
EXPOSE 8080
# Unprivileged, and fine with a read-only root filesystem (#430): the
# server writes nothing to disk (attachments go to MinIO), so it runs as a
# numeric UID — numeric so that Kubernetes' runAsNonRoot can check it
# without an /etc/passwd entry. The files copied above stay root-owned and
# not writable by this user.
USER 10001:10001
CMD ["manage_our_home"]
