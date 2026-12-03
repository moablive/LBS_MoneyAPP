# syntax=docker/dockerfile:1.7
# MoneyAPP bot (Rust). Contexto de build = RAIZ do repositório:
#   docker build -f apps/bot-rs/Dockerfile -t moneyapp-bot .
# Compila só o bot dentro do workspace de dois membros (o back-end entra como stub vazio,
# só para o cargo achar o manifesto; o Cargo.lock real garante as mesmas versões).

FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY apps/backend-rs/Cargo.toml apps/backend-rs/Cargo.toml
RUN mkdir -p apps/backend-rs/src && echo 'fn main() {}' > apps/backend-rs/src/main.rs
COPY apps/bot-rs/Cargo.toml apps/bot-rs/Cargo.toml
# Camada de dependências: compila com um main vazio para aproveitar o cache.
RUN mkdir -p apps/bot-rs/src && echo 'fn main() {}' > apps/bot-rs/src/main.rs \
 && cargo build --release --locked -p moneyapp-bot \
 && rm -rf apps/bot-rs/src
COPY apps/bot-rs/src apps/bot-rs/src
RUN touch apps/bot-rs/src/main.rs && cargo build --release --locked -p moneyapp-bot

# fonts-dejavu-core: o resvg desenha o texto dos gráficos com a DejaVu Sans (como o sharp no Node).
FROM debian:bookworm-slim AS runtime
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates fonts-dejavu-core fontconfig tzdata \
 && rm -rf /var/lib/apt/lists/* \
 && fc-cache -f
ENV TZ=America/Sao_Paulo RUST_LOG=info
WORKDIR /app
COPY --from=build /src/target/release/moneyapp-bot /usr/local/bin/moneyapp-bot
# disabled-notifications.json é gravado no diretório de trabalho (/app), como no bot Node.
CMD ["moneyapp-bot"]
