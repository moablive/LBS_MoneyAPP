//! `moneyapp-backend --migrate`: aplica `db/migrations/*.sql` em ordem de nome (substitui o `drizzle-kit migrate`).
//! Controle na tabela `_migracoes`. Banco que já existia antes desta tabela (tem `categories`) tem as migrações
//! atuais marcadas como aplicadas sem rodar de novo.
use std::path::Path;

use sqlx::PgPool;

pub async fn rodar(db: &PgPool, pasta: &Path) -> anyhow::Result<()> {
    sqlx::query("create table if not exists _migracoes (nome text primary key, aplicada_em timestamptz not null default now())")
        .execute(db)
        .await?;
    let mut arquivos: Vec<_> = std::fs::read_dir(pasta)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "sql").unwrap_or(false))
        .collect();
    arquivos.sort();

    let (ja,): (i64,) = sqlx::query_as("select count(*) from _migracoes").fetch_one(db).await?;
    let (legado,): (bool,) = sqlx::query_as("select to_regclass('public.categories') is not null").fetch_one(db).await?;
    let marcar_existentes = ja == 0 && legado;

    for p in arquivos {
        let nome = p.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
        let feita: Option<(String,)> = sqlx::query_as("select nome from _migracoes where nome = $1").bind(&nome).fetch_optional(db).await?;
        if feita.is_some() {
            continue;
        }
        if marcar_existentes {
            println!("== {nome}: banco já existente, marcada como aplicada");
        } else {
            println!("== aplicando {nome}");
            let sql = std::fs::read_to_string(&p)?.replace("--> statement-breakpoint", "");
            let mut tx = db.begin().await?;
            sqlx::raw_sql(sqlx::AssertSqlSafe(sql)).execute(&mut *tx).await?;
            sqlx::query("insert into _migracoes (nome) values ($1)").bind(&nome).execute(&mut *tx).await?;
            tx.commit().await?;
            continue;
        }
        sqlx::query("insert into _migracoes (nome) values ($1)").bind(&nome).execute(db).await?;
    }
    println!("Migrações em dia.");
    Ok(())
}
