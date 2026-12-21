# One image for the server: auth (identity provider), api, worker, mcp, and the static web app (apps/web/serve.ts)
# and landing page (apps/site/serve.ts). Each Deployment runs its own command; migrations run as initContainers.
# The web app is built in a first stage with the public addresses baked in (Vite); the final stage installs on its
# own, since bun's isolated linker leaves symlinks a multi-stage COPY would break.
FROM oven/bun:1.3.11 AS web
WORKDIR /app
ARG AUTH_URL=https://auth.inmargin.dev
ARG API_URL=https://api.inmargin.dev
ARG MCP_URL=https://mcp.inmargin.dev
COPY package.json bun.lock tsconfig.base.json ./
COPY packages/contract/package.json packages/contract/
COPY packages/db/package.json packages/db/
COPY packages/sdk/package.json packages/sdk/
COPY packages/cli/package.json packages/cli/
COPY packages/checker/package.json packages/checker/
COPY packages/ui/package.json packages/ui/
COPY packages/i18n/package.json packages/i18n/
COPY apps/auth/package.json apps/auth/
COPY apps/api/package.json apps/api/
COPY apps/worker/package.json apps/worker/
COPY apps/mcp/package.json apps/mcp/
COPY apps/web/package.json apps/web/
COPY apps/site/package.json apps/site/
RUN bun install --frozen-lockfile
COPY packages packages
COPY apps/web apps/web
COPY apps/site apps/site
# Umami for inmargin.dev: empty website id = no tracker (the default for self-hosting).
ARG UMAMI_WEBSITE_ID=
ARG UMAMI_SRC=https://analytics.rklosowski.com/umami
ARG WEB_URL=https://app.inmargin.dev
RUN cd apps/site && UMAMI_WEBSITE_ID=$UMAMI_WEBSITE_ID UMAMI_SRC=$UMAMI_SRC AUTH_URL=$AUTH_URL WEB_URL=$WEB_URL bun run build
RUN cd apps/web && AUTH_URL=$AUTH_URL API_URL=$API_URL MCP_URL=$MCP_URL VITE_API_BASE=$API_URL \
    VITE_TOKEN_URL=$AUTH_URL/api/auth/oauth2/token bunx vite build

FROM oven/bun:1.3.11
WORKDIR /app
COPY package.json bun.lock tsconfig.base.json ./
COPY packages/contract/package.json packages/contract/
COPY packages/db/package.json packages/db/
COPY packages/sdk/package.json packages/sdk/
COPY packages/cli/package.json packages/cli/
COPY packages/checker/package.json packages/checker/
COPY packages/ui/package.json packages/ui/
COPY packages/i18n/package.json packages/i18n/
COPY apps/auth/package.json apps/auth/
COPY apps/api/package.json apps/api/
COPY apps/worker/package.json apps/worker/
COPY apps/mcp/package.json apps/mcp/
COPY apps/web/package.json apps/web/
COPY apps/site/package.json apps/site/
RUN bun install --frozen-lockfile
COPY packages packages
COPY apps/auth apps/auth
COPY apps/api apps/api
COPY apps/worker apps/worker
COPY apps/mcp apps/mcp
COPY apps/web/serve.ts apps/web/
COPY --from=web /app/apps/web/dist apps/web/dist
COPY apps/site/serve.ts apps/site/
COPY --from=web /app/apps/site/dist apps/site/dist
ENV NODE_ENV=production
# The commit this image is built from, reported by the API's GET /healthz as `version` (deploy.yml passes its image tag).
ARG BUILD_SHA=dev
ENV BUILD_SHA=$BUILD_SHA
USER bun
CMD ["bun", "apps/api/src/index.ts"]
