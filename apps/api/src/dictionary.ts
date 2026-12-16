// The writer's dictionary: the checks (index.ts, the worker) read it whole, by workspace.
import type { OpenAPIHono } from "@hono/zod-openapi";
import { cleanTerm, termKey } from "@inmargin/checker";
import { routes } from "@inmargin/contract";
import { dictionaryTerms, type Db } from "@inmargin/db";
import { and, asc, eq } from "drizzle-orm";
import type { Env } from "./auth";

const view = (r: typeof dictionaryTerms.$inferSelect) => ({ id: r.id, term: r.term, created_at: r.createdAt.toISOString() });

export function mountDictionary(app: OpenAPIHono<Env>, db: Db) {
  app.openapi(routes.listDictionary, async (c) => {
    const rows = await db.select().from(dictionaryTerms).where(eq(dictionaryTerms.workspaceId, c.get("actor").workspace)).orderBy(asc(dictionaryTerms.key));
    return c.json({ items: rows.map(view) }, 200);
  });

  app.openapi(routes.addDictionary, async (c) => {
    const a = c.get("actor");
    const term = cleanTerm(c.req.valid("json").term), key = termKey(term);
    // An update that changes nothing, so a term already there is returned too.
    const [row] = await db.insert(dictionaryTerms).values({ workspaceId: a.workspace, owner: a.subject, term, key })
      .onConflictDoUpdate({ target: [dictionaryTerms.workspaceId, dictionaryTerms.key], set: { key } }).returning();
    return c.json(view(row!), 200);
  });

  app.openapi(routes.deleteDictionary, async (c) => {
    const { id } = c.req.valid("param");
    const gone = await db.delete(dictionaryTerms).where(and(eq(dictionaryTerms.id, id), eq(dictionaryTerms.workspaceId, c.get("actor").workspace))).returning({ id: dictionaryTerms.id });
    return gone.length ? c.body(null, 204) : c.json({ error: "not_found", message: "no such term" }, 404);
  });
}
