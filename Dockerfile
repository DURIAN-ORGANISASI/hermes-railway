# Compile the lightweight Railway launcher with Rust, then keep the official Hermes runtime.
FROM rust:1-bookworm AS rust-builder
WORKDIR /build
COPY rust/Cargo.toml ./Cargo.toml
COPY rust/Cargo.lock ./Cargo.lock
COPY rust/src ./src
RUN cargo build --locked --release

FROM nousresearch/hermes-agent:v0.23.6

USER root
COPY --from=rust-builder /build/target/release/hermes-railway /usr/local/bin/hermes-railway
# Retain the legacy shell helpers for manual compatibility; the container starts through Rust.
COPY railway-entrypoint.sh /usr/local/bin/hermes-railway-entrypoint.sh
COPY dashboard-entrypoint.sh /usr/local/bin/hermes-railway-dashboard-entrypoint.sh
COPY variables/railway-entrypoint.sh /usr/local/bin/hermes-railway-variables-entrypoint.sh
COPY variables/generate-config.sh /usr/local/bin/hermes-railway-generate-config.sh
RUN chmod 0755 \
    /usr/local/bin/hermes-railway \
    /usr/local/bin/hermes-railway-entrypoint.sh \
    /usr/local/bin/hermes-railway-dashboard-entrypoint.sh \
    /usr/local/bin/hermes-railway-variables-entrypoint.sh \
    /usr/local/bin/hermes-railway-generate-config.sh

ENV HERMES_HOME=/opt/data \
    TZ=Asia/Jakarta

ENTRYPOINT ["/usr/local/bin/hermes-railway"]
CMD ["gateway", "run"]
