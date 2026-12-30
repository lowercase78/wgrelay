# syntax=docker/dockerfile:1
FROM --platform=$BUILDPLATFORM rust:1-bookworm AS builder
ARG TARGETARCH
ARG TARGETVARIANT
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src/ src/
RUN set -eu; \
    case "$TARGETARCH/$TARGETVARIANT" in \
      amd64/*) target=x86_64-unknown-linux-musl ;; \
      arm64/*) target=aarch64-unknown-linux-musl ;; \
      arm/v7) target=armv7-unknown-linux-musleabihf ;; \
      arm/v5) target=armv5te-unknown-linux-musleabi ;; \
      *) echo 'unsupported target' >&2; exit 1 ;; \
    esac; \
    rustup target add "$target"; \
    cargo build --locked --release --target "$target" --config "target.$target.linker='rust-lld'"; \
    cp "target/$target/release/wgrelay" /wgrelay
FROM scratch
LABEL org.opencontainers.image.source="https://github.com/lowercase78/wgrelay" \
      org.opencontainers.image.description="Rust UDP relay for a WireGuard peer"
COPY --from=builder /wgrelay /wgrelay
USER 65532:65532
ENTRYPOINT ["/wgrelay"]
