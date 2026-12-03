# Rust launcher migration

The `rust-migration` branch introduces a small Rust executable for the root Railway service (Dashboard and Variables/Gateway modes).

## What runs in Rust

- Selects the Dashboard or Variables deployment mode.
- Validates Dashboard credentials and sets the Hermes Dashboard environment.
- Normalizes the `GOOGLE_API_KEY` alias to `GEMINI_API_KEY`.
- Builds the Hermes provider configuration for Groq, Mistral, NVIDIA, and Gemini.
- Writes `config.yaml` through a private temporary file and atomic rename.
- Replaces itself with the official Hermes `/init` process so the upstream supervisor remains in charge.

## What intentionally remains unchanged

- Hermes Agent itself remains the upstream Python application. This repository wraps and deploys it; it does not reimplement the agent.
- The Ubuntu Terminal image still uses Bash for OS setup, storage relocation, Gateway supervision, and ttyd process management.
- Python repository validation and documentation checks remain development/CI tools, not production services.
- The existing shell helpers are retained temporarily for compatibility and comparison while the Rust launcher is validated.

## Build and test

From the `rust/` directory:

```sh
cargo test
cargo build --release
```

The root Dockerfile uses a multi-stage build: Rust is compiled in a builder stage, and only the launcher binary is copied into the official Hermes runtime image. Railway continues to detect the root `Dockerfile`.

This migration does not claim a measured RAM reduction yet. The Rust launcher replaces a small amount of shell orchestration; Hermes' Python runtime and its model/provider workloads remain the main runtime components. Compare Railway memory metrics before and after deployment to measure the actual effect.

## Rollout

This work is isolated on the `rust-migration` branch. Run CI and deploy it to a separate Railway service first. Do not replace the currently working production service until Dashboard login, Variables mode, provider fallback generation, persistent storage, and Gateway startup have all been verified.
