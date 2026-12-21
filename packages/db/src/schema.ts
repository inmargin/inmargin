// The memory database. Workspaces and users live in the identity provider: here they are only ids (text, as issued).
import { foreignKey, index, integer, jsonb, pgTable, text, timestamp, unique, uuid } from "drizzle-orm/pg-core";

/** A text that was sent (a message, an email), as it was sent. The client picks the id, so a retry is the same sample. */
export const samples = pgTable("samples", {
  id: uuid("id").primaryKey(),
  // This row's version: a sample deleted and sent again with the same id is another row. A background check is
  // for one version, and writes nothing to another.
  revision: uuid("revision").notNull().defaultRandom(),
  workspaceId: text("workspace_id").notNull(),
  owner: text("owner").notNull(),                     // subject of the token that sent it
  client: text("client"),                             // OAuth client that sent it (the desktop app…)
  text: text("text").notNull(),
  original: text("original"),                         // a rewrite's text before it
  app: text("app"),                                   // bundle id or site it was written in
  language: text("language"),                         // ISO 639-1, as detected (device or model)
  source: text("source").$type<"typing" | "rewrite" | "manual">().notNull(),
  words: integer("words").notNull(),
  capturedAt: timestamp("captured_at", { withTimezone: true }).notNull(),
  checkedAt: timestamp("checked_at", { withTimezone: true }),   // null while the server still has to check it
  createdAt: timestamp("created_at", { withTimezone: true }).notNull().defaultNow(),
}, (t) => [
  index("samples_workspace_captured").on(t.workspaceId, t.capturedAt.desc(), t.id.desc()),
  unique("samples_workspace_id").on(t.workspaceId, t.id),   // the target of sample_issues' workspace-bound key
]);

/** One mistake in one sample. `patternKey` groups the same mistake across samples. The key to its sample includes the
 * workspace: the database itself refuses an issue pointing at another workspace's sample. */
export const sampleIssues = pgTable("sample_issues", {
  id: uuid("id").primaryKey().defaultRandom(),
  workspaceId: text("workspace_id").notNull(),
  sampleId: uuid("sample_id").notNull(),
  start: integer("start").notNull(),
  end: integer("end").notNull(),
  original: text("original").notNull(),
  fix: text("fix").notNull(),
  category: text("category").notNull(),
  severity: text("severity").$type<"error" | "suggestion">().notNull(),
  hint: text("hint").notNull(),
  explanation: text("explanation").notNull(),
  action: text("action").$type<"none" | "revealed" | "accepted" | "dismissed">().notNull(),
  patternKey: text("pattern_key").notNull(),
  language: text("language"),                         // the sample's, to filter without a join
  capturedAt: timestamp("captured_at", { withTimezone: true }).notNull(),   // the sample's, to filter without a join
}, (t) => [
  foreignKey({ name: "sample_issues_sample_fk", columns: [t.workspaceId, t.sampleId], foreignColumns: [samples.workspaceId, samples.id] }).onDelete("cascade"),
  index("sample_issues_sample").on(t.sampleId),
  index("sample_issues_workspace_captured").on(t.workspaceId, t.capturedAt.desc(), t.id.desc()),
  index("sample_issues_workspace_pattern").on(t.workspaceId, t.patternKey),
  index("sample_issues_workspace_language").on(t.workspaceId, t.language),
]);

/** A suggestion the writer said was wrong (or didn't help): what was checked, what was said, by which model. */
export const feedback = pgTable("feedback", {
  id: uuid("id").primaryKey().defaultRandom(),
  workspaceId: text("workspace_id").notNull(),
  owner: text("owner").notNull(),
  client: text("client"),
  kind: text("kind").$type<"wrong" | "unhelpful">().notNull(),
  text: text("text").notNull(),
  issue: jsonb("issue").notNull(),
  note: text("note"),
  language: text("language"),
  app: text("app"),
  model: text("model"),
  createdAt: timestamp("created_at", { withTimezone: true }).notNull().defaultNow(),
}, (t) => [index("feedback_created").on(t.createdAt.desc())]);

/** The writer's dictionary: names and terms that are right as written, in any language. `key` is the term without its
 * capitals and quote styles (checker's termKey): the same term is there once. */
export const dictionaryTerms = pgTable("dictionary_terms", {
  id: uuid("id").primaryKey().defaultRandom(),
  workspaceId: text("workspace_id").notNull(),
  owner: text("owner").notNull(),
  term: text("term").notNull(),
  key: text("key").notNull(),
  createdAt: timestamp("created_at", { withTimezone: true }).notNull().defaultNow(),
}, (t) => [unique("dictionary_terms_workspace_key").on(t.workspaceId, t.key)]);
