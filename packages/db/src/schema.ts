// The memory database. Workspaces and users live in the identity provider: here they are only ids (text, as issued).
import { index, integer, jsonb, pgTable, text, timestamp, uuid } from "drizzle-orm/pg-core";

/** A text that was sent (a message, an email), as it was sent. The client picks the id, so a retry is the same sample. */
export const samples = pgTable("samples", {
  id: uuid("id").primaryKey(),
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
}, (t) => [index("samples_workspace_captured").on(t.workspaceId, t.capturedAt.desc(), t.id.desc())]);

/** One mistake in one sample. `patternKey` groups the same mistake across samples. */
export const sampleIssues = pgTable("sample_issues", {
  id: uuid("id").primaryKey().defaultRandom(),
  workspaceId: text("workspace_id").notNull(),
  sampleId: uuid("sample_id").notNull().references(() => samples.id, { onDelete: "cascade" }),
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
