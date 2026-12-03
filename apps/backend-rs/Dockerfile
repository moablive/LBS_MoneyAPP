# syntax=docker/dockerfile:1.7
# MoneyAPP back-end em Rust (axum + sqlx). Contexto de build = raiz do monorepo (workspace Cargo).
FROM rust:1-bookworm AS build
WORKDIR /repo
# O workspace declara os dois membros; o bot entra só com o manifesto e um main vazio (não é compilado aqui).
COPY Cargo.toml Cargo.lock ./
COPY apps/bot-rs/Cargo.toml apps/bot-rs/Cargo.toml
RUN mkdir -p apps/bot-rs/src && echo 'fn main() {}' > apps/bot-rs/src/main.rs
COPY apps/backend-rs apps/backend-rs
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/repo/target \
    cargo build --release -p moneyapp-backend \
 && cp target/release/moneyapp-backend /moneyapp-backend

FROM debian:bookworm-slim AS runtime
ENV RUST_LOG=info
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates tzdata \
 && rm -rf /var/lib/apt/lists/*
COPY --from=build /moneyapp-backend /usr/local/bin/moneyapp-backend
COPY db/migrations /app/migrations
EXPOSE 3000
USER nobody
CMD ["moneyapp-backend"]
