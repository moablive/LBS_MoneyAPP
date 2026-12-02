# Porte do back-end Node → Rust (MoneyAPP)

Pedido do dono (02/12/2026): reescrever back-end e bot em Rust e, depois de completo e com paridade
comprovada, apagar o projeto Node. Este crate (`apps/backend-rs`) é o back-end novo; o Node vive em
`apps/backend` (referência, será apagado no fim).

## Regras do porte
1. **Mesmo contrato HTTP**: mesmos caminhos, métodos, status, códigos de erro (`{"error":"..."}`) e formato do
   JSON (camelCase, números `numeric` como **string**, timestamps no formato do JS `toISOString()` —
   use `#[serde(serialize_with = "crate::util::ts")]`). O front Vue e o bot não mudam.
2. **Comportamento idêntico**, inclusive efeitos colaterais (saldos, transações, categorias, notificações).
   Leia a rota Node inteira, o schema (`packages/db/src/schema.ts`) e os schemas zod (`packages/models/src/*.ts`).
3. Uma rota = um arquivo `src/routes/<nome>.rs` com `pub fn router() -> Router<AppState>`; o `routes/mod.rs` já
   monta tudo (`.nest`). **Não edite** `main.rs`, `auth.rs`, `error.rs`, `state.rs`, `routes/mod.rs` nem o
   `empresas.rs`/`auth.rs` de referência, salvo bug comprovado (avise no relatório). Helpers novos vão em
   `src/services/<assunto>.rs` (declare em `services/mod.rs`, uma linha) — **não** em `util.rs`.
4. Dependências novas: `cargo add` no `Cargo.toml` do crate (liste no relatório).
5. SQL com `sqlx` em runtime (`query`/`query_as` + `FromRow`), nunca macros `query!`. Texto de SQL montado com
   `format!` precisa de `sqlx::AssertSqlSafe(...)` (veja `empresas.rs`) e **nunca** com valor vindo do cliente
   (só nomes de coluna fixos). Enums do Postgres: leia com `col::text`, grave com `$n::tipo_enum`.
   `numeric` → `::text` (String). `timestamptz` → `chrono::DateTime<Utc>`. `jsonb` → `serde_json::Value`.
6. Validação: structs `serde` com `#[serde(deny_unknown_fields)]` onde o zod era `.strict()`; erros de
   validação viram `AppError::validation(..)` (400 `validation_error`). Campo opcional que aceita `null`
   (zod `.nullish()`/`.partial()`) distingue ausente × null — veja `dupla` em `empresas.rs`.
7. Autenticação: extratores em `auth.rs` — `AuthUser` (= `requireAuth`), `BotKey` (= `requireBotKey`),
   `auth_or_consumer`/`somente_consumidor` (impl `FromRequestParts` próprio na sua rota, veja o doc de `auth.rs`).
8. Transação de banco onde o Node usava `db.transaction`: `let mut tx = st.db.begin().await?; ... tx.commit()`.
9. Português nos comentários (como o resto do projeto); sem `unwrap()` em caminho de requisição.
10. Rust idiomático: `cargo clippy` sem erros novos no que você escreveu; funções pequenas.

## Teste de paridade (obrigatório)
Ambiente já no ar (script `~/sh/moneyapp-rust-ambiente-teste.sh`, `# omega: manter`):
- Banco de teste **`moneyapp_rs`** (cópia do de produção; Postgres em `172.18.0.36:5432`) — **nunca** use o banco `moneyapp`.
- Node de referência em `http://127.0.0.1:3999` apontando para `moneyapp_rs`.
- Ferramentas em `/tmp/claude-1000/-home-awlsrv/c3d70b0f-5631-4d38-9ca7-9f4b792afbe7/scratchpad/tools/`
  (`TOOLS` abaixo): `token.py <loginhub_id>` gera JWT; `run-rs.sh <porta> <binario>` sobe o Rust no banco de teste;
  `cmp.sh <uid> <porta> <METODO> <caminho> [json]` chama Node e Rust e compara (JSON normalizado).
- Porta do Rust: use a **sua** (faixa dada no seu briefing) — outras portas são de outros agentes.
- **Leitura**: compare com usuários reais do banco de teste (ids `12`, `6`, `32`).
- **Escrita**: use SÓ ids de teste exclusivos (faixa dada no seu briefing, ex. `990101`), crie conta/categoria
  pela própria API, execute a mesma sequência no Node e no Rust (cada um num uid diferente: Node com `uid`,
  Rust com `uid+1`) e compare as respostas e o estado final no banco (`docker exec server_db_postgres psql -U admin_root -d moneyapp_rs`).
  Limpe o que criou no fim.
- Corpo inválido, id inexistente, sem token, token de outro app: compare status e código de erro também.

## Build
`cd <seu worktree> && cargo build -p moneyapp-backend` (dev). Copie o `target/` do repo principal antes do
primeiro build para não recompilar as dependências (`cp -r /mnt/nvme2tb/docker-services/projects/LifeBusinessSuit/LBS_MoneyAPP/target .`).
