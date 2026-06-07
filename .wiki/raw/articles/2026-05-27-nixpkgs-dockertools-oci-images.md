---
title: "pkgs.dockerTools — building OCI images from Nix (nixpkgs manual)"
source: "https://github.com/NixOS/nixpkgs/blob/master/doc/build-helpers/images/dockertools.section.md"
type: articles
ingested: 2026-05-27
tags: [nix, oci-images, docker, packaging, reproducible-builds, dockertools]
summary: "Official nixpkgs reference for building reproducible, minimal OCI/Docker images directly from Nix without a Dockerfile. Covers buildImage, buildLayeredImage, and streamLayeredImage trade-offs."
credibility: high
---

# pkgs.dockerTools — building OCI images from Nix

Official nixpkgs documentation. Lets e#'s existing flake emit container images with no Dockerfile.

## Key findings

- **Three builders, clear trade-offs:**
  - `buildImage` — single layer, can run `runAsRoot` (needs KVM), materializes a tarball in the Nix store.
  - `buildLayeredImage` — auto multi-layer for sharing/caching, still materializes a tarball.
  - `streamLayeredImage` — emits a *script* that streams the image to stdout; does **not** write the image to the Nix store (saves IO/disk), best for large images and CI.
- `streamLayeredImage` creates roughly one layer per Nix store object, capped by `maxLayers` (default 100); less-popular deps are grouped while frequently-referenced paths stay isolated for cache reuse.
- **Reproducible by construction:** static timestamp `1970-01-01T00:00:01Z` by default; setting `created`/`mtime` to `"now"` deliberately breaks reproducibility.
- Nix images contain **only the dependency closure** — no base OS. You must explicitly add `pkgs.cacert`/`dockerTools.caCertificates` (TLS), `dockerTools.binSh`, or `pkgs.iana-etc` when the workload needs them.
- Entrypoint/runtime configured via the `config` attribute (`Cmd`, `WorkingDir`, `Volumes`, `ExposedPorts`).

## Relevance to e#

e# already builds via a Nix flake (`buildRustPackage`). A `streamLayeredImage` gives a minimal, reproducible image for `ehash-mint` that reuses the flake as the single source of truth. Remember to add `cacert` (the mint serves/uses TLS-bearing endpoints) and a writable volume for the SQLite DB.
