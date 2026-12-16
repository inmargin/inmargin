import { eq } from "drizzle-orm";
import { drizzle } from "drizzle-orm/postgres-js";
import postgres from "postgres";
import * as schema from "./schema";

export * from "./schema";
export const connect = (url: string) => drizzle(postgres(url), { schema });
export type Db = ReturnType<typeof connect>;

/** A workspace's dictionary, as the checker takes it. */
export const dictionaryOf = async (db: Db, workspace: string) =>
  (await db.select({ term: schema.dictionaryTerms.term }).from(schema.dictionaryTerms).where(eq(schema.dictionaryTerms.workspaceId, workspace))).map((r) => r.term);
