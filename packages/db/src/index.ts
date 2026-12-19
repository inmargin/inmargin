import { and, desc, eq, lte } from "drizzle-orm";
import { drizzle } from "drizzle-orm/postgres-js";
import postgres from "postgres";
import * as schema from "./schema";

export * from "./schema";
export const connect = (url: string) => drizzle(postgres(url), { schema });
export type Db = ReturnType<typeof connect>;

/** A workspace's dictionary, as the checker takes it. */
export const dictionaryOf = async (db: Db, workspace: string) =>
  (await db.select({ term: schema.dictionaryTerms.term }).from(schema.dictionaryTerms).where(eq(schema.dictionaryTerms.workspaceId, workspace))).map((r) => r.term);

/** The last short texts a person sent, newest first: how they write, for an answer that should sound like them. */
export const ownTexts = async (db: Db, workspace: string, owner: string, limit = 8) =>
  (await db.select({ text: schema.samples.text }).from(schema.samples)
    .where(and(eq(schema.samples.workspaceId, workspace), eq(schema.samples.owner, owner), eq(schema.samples.source, "typing"), lte(schema.samples.words, 60)))
    .orderBy(desc(schema.samples.capturedAt)).limit(limit)).map((r) => r.text);
