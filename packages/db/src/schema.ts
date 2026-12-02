import { relations } from "drizzle-orm";
import {
  boolean,
  index,
  numeric,
  text,
  timestamp,
  uniqueIndex,
  uuid,
  varchar,
  pgEnum,
  pgTable,
  jsonb,
  integer,
} from "drizzle-orm/pg-core";

export const transactionTypeEnum = pgEnum("transaction_type", [
  "expense",
  "income",
]);
export const transactionStatusEnum = pgEnum("transaction_status", [
  "paid",
  "pending",
]);
export const categoryTypeEnum = pgEnum("category_type", ["expense", "income"]);
export const accountTypeEnum = pgEnum("account_type", [
  "checking",
  "savings",
  "credit_card",
  "wallet",
  "investment",
  "other",
  "cash", // dinheiro em espécie (0002_conta_dinheiro)
]);
export const investmentTypeEnum = pgEnum("investment_type", [
  "stock",
  "crypto",
  "fixed_income",
  "fund",
  "other",
]);

// -------- userSettings --------------------------------------------------------------
export const userSettings = pgTable("user_settings", {
  loginhubId: integer("loginhub_id").primaryKey(),
  telegramId: varchar("telegram_id", { length: 50 }).unique(),
  settings: jsonb("settings").default({ requireReceipts: true }).notNull(),
});

// -------- empresas -----------------------------------------------------------
// Empresas do dono (Moab Corp, Astral Wave, Conselho Ômega…). Conta e
// lançamento sem empresa = finanças pessoais. `parentId` monta o grupo: a
// holding soma a si mesma e às filhas. Ver "Projeto - MoneyAPP ／ Empresas e
// agente financeiro" na pasta awldocs do Drive.
export const empresas = pgTable(
  "empresas",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    loginhubId: integer("loginhub_id").notNull(),
    nome: varchar("nome", { length: 120 }).notNull(),
    cnpj: varchar("cnpj", { length: 18 }),
    cor: varchar("cor", { length: 9 }),
    // Logo da empresa: data URL de imagem (reduzida no navegador). Nulo = só a bolinha da cor.
    logo: text("logo"),
    parentId: uuid("parent_id"),
    createdAt: timestamp("created_at", { withTimezone: true })
      .defaultNow()
      .notNull(),
  },
  (t) => ({
    userIdx: index("empresas_loginhub_idx").on(t.loginhubId),
    uniqueUserNome: uniqueIndex("empresas_loginhub_nome_uq").on(t.loginhubId, t.nome),
  }),
);

// -------- categories ---------------------------------------------------------
export const categories = pgTable(
  "categories",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    loginhubId: integer("loginhub_id").notNull(),
        name: varchar("name", { length: 120 }).notNull(),
    type: categoryTypeEnum("type").notNull(),
    color: varchar("color", { length: 9 }),
    createdAt: timestamp("created_at", { withTimezone: true })
      .defaultNow()
      .notNull(),
  },
  (t) => ({
    userIdx: index("categories_loginhub_idx").on(t.loginhubId),
    uniqueUserNameType: uniqueIndex("categories_loginhub_name_type_uq").on(
      t.loginhubId,
      t.name,
      t.type,
    ),
  }),
);

// -------- accounts -----------------------------------------------------------
export const accounts = pgTable(
  "accounts",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    loginhubId: integer("loginhub_id").notNull(),
        name: varchar("name", { length: 120 }).notNull(),
    type: accountTypeEnum("type").notNull(),
    // Identifier into the static bank registry on the frontend
    // (e.g. "itau", "nubank", "picpay"). Nullable for cash/wallet/other.
    bankCode: varchar("bank_code", { length: 32 }),
    // Optional user-provided icon (base64 data URL or external URL) when the
    // bank is not in the registry yet.
    customIconUrl: text("custom_icon_url"),
    currentBalance: numeric("current_balance", { precision: 14, scale: 2 })
      .default("0")
      .notNull(),
    // When true the account is "frozen": paid transactions/loans linked to it
    // never mutate `currentBalance`. Used for closed/cancelled accounts whose
    // balance is kept only as historical reference (e.g. cancelled Mercado Pago).
    freezeBalance: boolean("freeze_balance").default(false).notNull(),
    creditLimit: numeric("credit_limit", { precision: 14, scale: 2 }),
    closingDay: numeric("closing_day"), // 1-31
    dueDay: numeric("due_day"), // 1-31
    empresaId: uuid("empresa_id").references(() => empresas.id, {
      onDelete: "set null",
    }),
    createdAt: timestamp("created_at", { withTimezone: true })
      .defaultNow()
      .notNull(),
  },
  (t) => ({
    userIdx: index("accounts_loginhub_idx").on(t.loginhubId),
    empresaIdx: index("accounts_empresa_idx").on(t.empresaId),
  }),
);

// -------- subscriptions ------------------------------------------------------
export const subscriptionStatusEnum = pgEnum("subscription_status", [
  "active",
  "inactive",
]);

export const subscriptions = pgTable(
  "subscriptions",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    loginhubId: integer("loginhub_id").notNull(),
        description: varchar("description", { length: 255 }).notNull(),
    amount: numeric("amount", { precision: 14, scale: 2 }).notNull(),
    type: transactionTypeEnum("type").notNull(),
    categoryId: uuid("category_id")
      .notNull()
      .references(() => categories.id, { onDelete: "restrict" }),
    accountId: uuid("account_id").references(() => accounts.id, {
      onDelete: "set null",
    }),
    status: subscriptionStatusEnum("status").default("active").notNull(),
    billingDay: numeric("billing_day"), // 1-31
    createdAt: timestamp("created_at", { withTimezone: true })
      .defaultNow()
      .notNull(),
    updatedAt: timestamp("updated_at", { withTimezone: true })
      .defaultNow()
      .notNull(),
  },
  (t) => ({
    userIdx: index("subscriptions_loginhub_idx").on(t.loginhubId),
  }),
);

// -------- transactions -------------------------------------------------------
export const transactions = pgTable(
  "transactions",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    loginhubId: integer("loginhub_id").notNull(),
        description: varchar("description", { length: 255 }).notNull(),
    // Signed: negative = expense, positive = income. `type` is denormalized
    // for fast filtering and to keep the UI's filter chips O(1).
    amount: numeric("amount", { precision: 14, scale: 2 }).notNull(),
    type: transactionTypeEnum("type").notNull(),
    status: transactionStatusEnum("status").default("paid").notNull(),
    occurredAt: timestamp("occurred_at", { withTimezone: true }).notNull(),
    categoryId: uuid("category_id")
      .notNull()
      .references(() => categories.id, { onDelete: "restrict" }),
    accountId: uuid("account_id").references(() => accounts.id, {
      onDelete: "set null",
    }),
    subscriptionId: uuid("subscription_id").references(() => subscriptions.id, {
      onDelete: "set null",
    }),
    investmentId: uuid("investment_id").references(() => investments.id, {
      onDelete: "set null",
    }),
    loanId: uuid("loan_id").references(() => loans.id, {
      onDelete: "set null",
    }),
    // Set when this cash-book entry settles a credit card invoice: points at
    // the card whose debt it paid off. Filled either by the card's counterpart
    // row (`accountId` === `invoiceCardId`) or by an existing entry the user
    // linked through `POST /accounts/:id/link-invoice-payment`.
    invoiceCardId: uuid("invoice_card_id").references(() => accounts.id, {
      onDelete: "set null",
    }),
    receiptBase64: text("receipt_base64"),
    receiptMimeType: varchar("receipt_mime_type", { length: 80 }),
    // Empresa do lançamento. Nulo = vale a empresa da conta (e, sem conta ou
    // conta sem empresa, é pessoal). Ver `empresaEfetiva` em routes/empresas.ts.
    empresaId: uuid("empresa_id").references(() => empresas.id, {
      onDelete: "set null",
    }),
    createdAt: timestamp("created_at", { withTimezone: true })
      .defaultNow()
      .notNull(),
    updatedAt: timestamp("updated_at", { withTimezone: true })
      .defaultNow()
      .notNull(),
  },
  (t) => ({
    userOccurredIdx: index("transactions_loginhub_occurred_idx").on(
      t.loginhubId,
      t.occurredAt,
    ),
    userTypeOccurredIdx: index("transactions_user_type_occurred_idx").on(
      t.loginhubId,
      t.type,
      t.occurredAt,
    ),
    categoryIdx: index("transactions_category_idx").on(t.categoryId),
    accountIdx: index("transactions_account_idx").on(t.accountId),
    empresaIdx: index("transactions_empresa_idx").on(t.empresaId),
    subscriptionIdx: index("transactions_subscription_idx").on(
      t.subscriptionId,
    ),
  }),
);

// -------- loans --------------------------------------------------------------
export const loanStatusEnum = pgEnum("loan_status", ["active", "paid"]);
export const loanTypeEnum = pgEnum("loan_type", ["given", "received", "fgts"]);

export const loans = pgTable(
  "loans",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    loginhubId: integer("loginhub_id").notNull(),
        accountId: uuid("account_id").references(() => accounts.id, {
      onDelete: "set null",
    }),
    categoryId: uuid("category_id").references(() => categories.id, {
      onDelete: "set null",
    }),
    description: varchar("description", { length: 255 }).notNull(),
    amount: numeric("amount", { precision: 14, scale: 2 }).notNull(),
    expectedAmount: numeric("expected_amount", { precision: 14, scale: 2 }),
    date: timestamp("date", { withTimezone: true }).notNull(),
    type: loanTypeEnum("type").notNull(),
    status: loanStatusEnum("status").default("active").notNull(),
    receiptBase64: text("receipt_base64"),
    receiptMimeType: varchar("receipt_mime_type", { length: 255 }),
    paymentReceiptBase64: text("payment_receipt_base64"),
    paymentReceiptMimeType: varchar("payment_receipt_mime_type", { length: 255 }),
    createdAt: timestamp("created_at", { withTimezone: true })
      .defaultNow()
      .notNull(),
    updatedAt: timestamp("updated_at", { withTimezone: true })
      .defaultNow()
      .notNull(),
  },
  (t) => ({
    userIdx: index("loans_loginhub_idx").on(t.loginhubId),
  }),
);

// -------- shared links -----------------------------------------------------
export const sharedLinks = pgTable(
  "shared_links",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    loginhubId: integer("loginhub_id").notNull(),
        categoryId: uuid("category_id").references(() => categories.id, {
      onDelete: "set null",
    }),
    token: varchar("token", { length: 128 }).notNull().unique(),
    passwordHash: text("password_hash").notNull(),
    expiresAt: timestamp("expires_at", { withTimezone: true }).notNull(),
    createdAt: timestamp("created_at", { withTimezone: true })
      .defaultNow()
      .notNull(),
  },
  (t) => ({
    userIdx: index("shared_links_loginhub_idx").on(t.loginhubId),
    tokenIdx: uniqueIndex("shared_links_token_idx").on(t.token),
  }),
);

// -------- clientes (venda do MoneyAPP) ----------------------------------------
// Quem preencheu o formulário de assinatura da página /assine. A assinatura e o
// pagamento são do LoginHUB (`pedido` é a referência de lá); aqui fica o
// cadastro: nome, e-mail, WhatsApp e CPF ou CNPJ. Migration 0003.
export const clientes = pgTable(
  "clientes",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    nome: varchar("nome", { length: 255 }).notNull(),
    // Sempre em minúsculas: é a chave do cadastro.
    email: varchar("email", { length: 255 }).notNull(),
    telefone: varchar("telefone", { length: 20 }),
    // Só dígitos: 11 (CPF) ou 14 (CNPJ).
    documento: varchar("documento", { length: 14 }).notNull(),
    tipoDocumento: varchar("tipo_documento", { length: 4 }).notNull(),
    // Código do afiliado que veio no link, se houve.
    afiliado: varchar("afiliado", { length: 40 }),
    // Referência da assinatura no LoginHUB (LH-3-…), quando o checkout abriu.
    pedido: varchar("pedido", { length: 64 }),
    createdAt: timestamp("created_at", { withTimezone: true })
      .defaultNow()
      .notNull(),
    updatedAt: timestamp("updated_at", { withTimezone: true })
      .defaultNow()
      .notNull(),
  },
  (t) => ({
    emailUq: uniqueIndex("clientes_email_uq").on(t.email),
    documentoIdx: index("clientes_documento_idx").on(t.documento),
  }),
);

// Registro por voz (25/11/2026): contas ditas ao bot do Telegram. Não é lançamento:
// fica aqui, sem categoria obrigatória e sem tocar no saldo, até o dono confirmar no
// app (aí nasce a transação e `transactionId` aponta para ela). `amount` é sempre
// positivo; o sinal vem de `type`. As sugestões da IA ficam à parte do que o dono escolhe.
export const voiceEntries = pgTable(
  "voice_entries",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    loginhubId: integer("loginhub_id").notNull(),
    transcription: text("transcription").notNull(),
    description: varchar("description", { length: 255 }).notNull(),
    amount: numeric("amount", { precision: 14, scale: 2 }).notNull(),
    type: transactionTypeEnum("type").notNull(),
    occurredAt: timestamp("occurred_at", { withTimezone: true }).notNull(),
    suggestedCategoryId: uuid("suggested_category_id").references(
      () => categories.id,
      { onDelete: "set null" },
    ),
    suggestedAccountId: uuid("suggested_account_id").references(
      () => accounts.id,
      { onDelete: "set null" },
    ),
    categoryId: uuid("category_id").references(() => categories.id, {
      onDelete: "set null",
    }),
    accountId: uuid("account_id").references(() => accounts.id, {
      onDelete: "set null",
    }),
    empresaId: uuid("empresa_id").references(() => empresas.id, {
      onDelete: "set null",
    }),
    // pending | confirmed
    status: varchar("status", { length: 12 }).default("pending").notNull(),
    transactionId: uuid("transaction_id").references(() => transactions.id, {
      onDelete: "set null",
    }),
    source: varchar("source", { length: 20 }).default("telegram").notNull(),
    // `<chat>:<mensagem>:<item>` do Telegram: o mesmo áudio não grava duas vezes.
    externalKey: varchar("external_key", { length: 80 }),
    createdAt: timestamp("created_at", { withTimezone: true })
      .defaultNow()
      .notNull(),
    confirmedAt: timestamp("confirmed_at", { withTimezone: true }),
  },
  (t) => ({
    externalUq: uniqueIndex("voice_entries_external_uq").on(
      t.loginhubId,
      t.externalKey,
    ),
    userStatusIdx: index("voice_entries_user_status_idx").on(
      t.loginhubId,
      t.status,
      t.occurredAt,
    ),
  }),
);

// -------- relations ----------------------------------------------------------

// -------- investments --------------------------------------------------------
export const investments = pgTable(
  "investments",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    loginhubId: integer("loginhub_id").notNull(),
    accountId: uuid("account_id").references(() => accounts.id, {
      onDelete: "set null",
    }),
    name: varchar("name", { length: 120 }).notNull(),
    type: investmentTypeEnum("type").notNull(),
    quantity: numeric("quantity", { precision: 14, scale: 6 }).notNull(),
    buyPrice: numeric("buy_price", { precision: 14, scale: 2 }).notNull(),
    currentPrice: numeric("current_price", { precision: 14, scale: 2 })
      .default("0")
      .notNull(),
    buyDate: timestamp("buy_date", { withTimezone: true }).notNull(),
    goalAmount: numeric("goal_amount", { precision: 14, scale: 2 }),
    yieldRate: numeric("yield_rate", { precision: 14, scale: 2 }),
    yieldIndex: varchar("yield_index", { length: 32 }),
    notes: text("notes"),
    createdAt: timestamp("created_at", { withTimezone: true })
      .defaultNow()
      .notNull(),
    updatedAt: timestamp("updated_at", { withTimezone: true })
      .defaultNow()
      .notNull(),
  },
  (t) => ({
    userIdx: index("investments_loginhub_idx").on(t.loginhubId),
    accountIdx: index("investments_account_idx").on(t.accountId),
  }),
);
export const userSettingsRelations = relations(userSettings, ({ many }) => ({
  categories: many(categories),
  accounts: many(accounts),
  transactions: many(transactions),
  subscriptions: many(subscriptions),
  investments: many(investments),
  loans: many(loans),
  sharedLinks: many(sharedLinks),
}));

export const categoriesRelations = relations(categories, ({ many }) => ({
  transactions: many(transactions),
  subscriptions: many(subscriptions),
  loans: many(loans),
  sharedLinks: many(sharedLinks),
}));

export const accountsRelations = relations(accounts, ({ many }) => ({
  transactions: many(transactions),
  subscriptions: many(subscriptions),
  investments: many(investments),
  loans: many(loans),
}));

export const subscriptionsRelations = relations(
  subscriptions,
  ({ one, many }) => ({
    category: one(categories, {
      fields: [subscriptions.categoryId],
      references: [categories.id],
    }),
    account: one(accounts, {
      fields: [subscriptions.accountId],
      references: [accounts.id],
    }),
    transactions: many(transactions),
  }),
);

export const transactionsRelations = relations(transactions, ({ one }) => ({
  category: one(categories, {
    fields: [transactions.categoryId],
    references: [categories.id],
  }),
  account: one(accounts, {
    fields: [transactions.accountId],
    references: [accounts.id],
  }),
  subscription: one(subscriptions, {
    fields: [transactions.subscriptionId],
    references: [subscriptions.id],
  }),
  investment: one(investments, {
    fields: [transactions.investmentId],
    references: [investments.id],
  }),
  loan: one(loans, { fields: [transactions.loanId], references: [loans.id] }),
}));

export const investmentsRelations = relations(investments, ({ one, many }) => ({
  account: one(accounts, {
    fields: [investments.accountId],
    references: [accounts.id],
  }),
  transactions: many(transactions),
}));

export const loansRelations = relations(loans, ({ one }) => ({
  account: one(accounts, {
    fields: [loans.accountId],
    references: [accounts.id],
  }),
  category: one(categories, {
    fields: [loans.categoryId],
    references: [categories.id],
  }),
}));

export const sharedLinksRelations = relations(sharedLinks, ({ one }) => ({
  category: one(categories, {
    fields: [sharedLinks.categoryId],
    references: [categories.id],
  }),
}));

export type UserSettingsType = typeof userSettings.$inferSelect;
export type NewUserSettings = typeof userSettings.$inferInsert;
export type Category = typeof categories.$inferSelect;
export type Account = typeof accounts.$inferSelect;
export type Transaction = typeof transactions.$inferSelect;
export type NewTransaction = typeof transactions.$inferInsert;
export type Subscription = typeof subscriptions.$inferSelect;
export type NewSubscription = typeof subscriptions.$inferInsert;
export type Investment = typeof investments.$inferSelect;
export type NewInvestment = typeof investments.$inferInsert;
export type Loan = typeof loans.$inferSelect;
export type NewLoan = typeof loans.$inferInsert;
export type SharedLink = typeof sharedLinks.$inferSelect;
export type NewSharedLink = typeof sharedLinks.$inferInsert;

// -------- pushSubscriptions --------------------------------------------------
export const pushSubscriptions = pgTable(
  "push_subscriptions",
  {
    id: varchar("id", { length: 36 }).primaryKey(),
    loginhubId: integer("loginhub_id").notNull(),
    endpoint: text("endpoint").notNull().unique(),
    p256dh: text("p256dh").notNull(),
    auth: text("auth").notNull(),
    createdAt: timestamp("created_at", { withTimezone: true })
      .defaultNow()
      .notNull(),
  },
  (t) => ({ userIdx: index("push_subscriptions_loginhub_idx").on(t.loginhubId) })
);

/**
 * Passes de uso único que vinculam um Telegram a uma conta já autenticada.
 *
 * O vínculo era feito digitando e-mail, senha e o código do 2FA DENTRO do chat.
 * A senha fica no histórico do Telegram — nos servidores deles, no aparelho e em
 * qualquer backup —, o código do autenticador também, e o bot precisava
 * reimplementar o login do hub inteiro.
 *
 * Aqui a ordem se inverte: a pessoa já entrou no app pelo PC, com 2FA, e de lá
 * emite um passe. O passe atravessa o chat e é inofensivo — vale poucos minutos,
 * serve uma vez, e não abre nada além de gravar o vínculo.
 *
 * Guardamos o SHA-256 e não o passe: vazamento do banco não entrega passe
 * utilizável, do mesmo jeito que não se guarda senha em texto.
 */
export const telegramLinkTokens = pgTable(
  "telegram_link_tokens",
  {
    tokenHash: varchar("token_hash", { length: 64 }).primaryKey(),
    loginhubId: integer("loginhub_id").notNull(),
    criadoEm: timestamp("criado_em", { withTimezone: true }).defaultNow().notNull(),
    expiraEm: timestamp("expira_em", { withTimezone: true }).notNull(),
    /** Carimbo do consumo. Não-nulo = já usado, e não serve de novo. */
    usadoEm: timestamp("usado_em", { withTimezone: true }),
  },
  // O índice existia em produção e não estava declarado aqui — foi criado à mão
  // e o schema nunca soube dele. A varredura de tokens vencidos filtra por
  // expira_em; sem o índice ela vira seq scan na tabela inteira.
  (t) => ({ expiraIdx: index("telegram_link_tokens_expira_idx").on(t.expiraEm) }),
);

export type PushSubscription = typeof pushSubscriptions.$inferSelect;
export type NewPushSubscription = typeof pushSubscriptions.$inferInsert;
export type TelegramLinkToken = typeof telegramLinkTokens.$inferSelect;
export type NewTelegramLinkToken = typeof telegramLinkTokens.$inferInsert;
