# Rust migration

The `rust-migration` branch moves repository-owned deployment orchestration into a Rust executable. Both Railway images compile the same Rust crate; the Ubuntu image uses the Rust runtime for storage preparation, Gateway supervision, terminal startup, and utility commands.

## Implemented in Rust

- Root service mode selection (Dashboard and Variables).
- Dashboard credential validation and environment setup.
- Provider configuration generation for Groq, Mistral, NVIDIA, and Gemini, including fallback priority and atomic private config writes.
- Ubuntu Terminal credential validation.
- Persistent-volume preparation and relocation of rebuildable Hermes caches/tools.
- Gateway auto-start supervision, lock handling, and configuration-change monitoring.
- ttyd startup with terminal credentials passed as an argument.
- Start, banner, and basic connectivity troubleshooting commands.

## Compatibility boundary

- Hermes Agent itself is still the upstream Python application installed from the official image/installer. This repository does not contain the agent's implementation, so replacing its internal Python runtime would require a separate upstream fork and a full reimplementation of its features.
- Bash remains the interactive login shell presented inside ttyd. Small shell files are compatibility shims only; they delegate to the Rust binary.
- The Python repository-check scripts remain in the source tree as legacy development utilities. The active CI workflow now prioritizes Rust tests/builds and Docker image builds.

## Build and test

From `rust/`:

```sh
cargo test
cargo build --release
```

Both Dockerfiles compile the Rust executable in a multi-stage build. CI also builds the Dashboard/Variables image and the Ubuntu Terminal image.

No RAM reduction is claimed without measurements. The upstream Hermes Python runtime and its model/provider workloads remain present.

## Rollout

All changes are isolated on `rust-migration`; `main` is not modified. Deploy to a separate Railway service first and verify Dashboard login, provider selection/fallbacks, persistent data, Gateway restart behavior, and terminal access before switching production.
