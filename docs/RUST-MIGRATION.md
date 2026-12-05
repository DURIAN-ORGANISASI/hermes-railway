# Rust runtime migration

The default branch now uses one Rust launcher binary for repository-owned Railway orchestration. Both Docker images compile the same dependency-free Rust crate with a locked Cargo build.

## Implemented in Rust

- Dashboard and Variables mode selection.
- Dashboard credential validation and environment configuration.
- Provider configuration generation for Groq, Mistral, NVIDIA, and Gemini, including fallback order and atomic private config writes.
- Ubuntu terminal credential and port validation.
- Persistent-volume preparation and relocation of rebuildable Hermes caches/tools.
- Symlink-preserving directory relocation, with errors surfaced instead of silently dropping links.
- Gateway auto-start supervision and configuration-change monitoring.
- Browser terminal process lifecycle management: the Rust parent remains alive while ttyd runs, so its Gateway supervisor and config watcher remain active.
- ttyd stderr forwarding with Base64 credential and plain-password redaction.
- Start, banner, and network troubleshooting commands.

## Compatibility boundary

- Hermes Agent itself remains the official upstream application. Its agent, tools, memory, providers, and messaging implementation are upstream; this repository does not claim to have rewritten those internals in Rust.
- Root Docker modes hand execution to the upstream `docker/entrypoint-dispatch.sh`, preserving its stage2 bootstrap and its PID-1 / wrapped-runtime fallback behavior.
- Bash remains the interactive login shell presented inside ttyd. Small shell files are compatibility shims that delegate to the Rust binary.
- Python remains in the repository for static checks and black-box smoke tests. It is development/test tooling, not the runtime orchestrator.

## Build and test

From `rust/`:

```sh
cargo test --locked
cargo build --release --locked
```

The CI workflow also runs repository validation, documentation checks, Rust launcher smoke tests, and builds both Docker images.

No RAM or CPU reduction is claimed without measurements. The upstream Hermes runtime and model/provider workloads remain present. The Rust launcher primarily centralizes and supervises deployment-specific behavior.

## Rollout

Build and test both images before deploying. Use a separate Railway service or non-production environment first. Verify Dashboard login, Variables provider configuration, fallback behavior, persistent data, Gateway auto-start/restart, terminal authentication, and secret redaction in logs.

A successful GitHub Actions build does not prove a live Railway deployment or provider credentials work.