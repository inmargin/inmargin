---
name: api-change
description: Add or change an API route or a database table in InMargin (contract → SDK → API → migration → smoke). Use whenever apps/api, packages/contract or packages/db/src/schema.ts changes.
---

# Route or schema change

## Steps

1. **Contract first**: schemas and route in `packages/contract` (routes carry `x-scopes`). `/v1` only grows: add,
   never break.
2. `bun run generate` → `openapi.json` + the SDK (`@inmargin/sdk`). Clients use the SDK only.
3. Implement in `apps/api` (`app.openapi(routes.x, …)`). Every query is scoped by `workspace_id` from the actor.
4. Schema: edit `packages/db/src/schema.ts`, then `bun run db:generate` → a new `packages/db/drizzle/000N_*.sql`.
   Read the SQL: drizzle can't express everything (composite FKs, data fixes) — hand-edit the file and keep the
   snapshot/journal consistent.
5. Migrate dev: `scripts/dev.sh up` applies pending migrations; or `set -a; . ./.env; set +a; bun run db:migrate`.
6. Verify: `bun run typecheck`, `bun run test`, and `bun scripts/smoke.ts` against dev with
   `LLM_PROVIDER=fake scripts/dev.sh restart api worker`. Extend `scripts/smoke.ts` for the new route, including a
   second user who must see nothing.

## Gotchas

- `bun run db:migrate` at the root fails with no `DATABASE_URL` in the environment: load `.env` first (direnv does it
  in an interactive shell, not in every tool call).
- Hosted deployments apply migrations in an init container before the api starts: a migration that fails there blocks
  the release. Check existing rows before adding a constraint (`NOT VALID` + a separate `VALIDATE` is the safe path).
- Browser clients need CORS: api uses `WEB_ORIGINS`, auth's `/session` uses `SITE_ORIGINS`.
- Smoke uses only synthetic data and fresh sign-ups (`scripts/signup.ts`).
