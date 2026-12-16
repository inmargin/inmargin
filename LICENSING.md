# Licensing

| Path | License | Why |
|------|---------|-----|
| `apps/api`, `apps/auth`, `apps/worker`, `apps/mcp`, `apps/web`, `apps/site`, `packages/checker`, `packages/db` | AGPL-3.0 (`LICENSE`) | Anyone may self-host or change the server; whoever offers a changed server as a service publishes the changes |
| `apps/desktop` | MIT | The app people install: free to fork or embed |
| `packages/contract`, `packages/sdk`, `packages/cli`, `skills` | MIT | Apps built on InMargin must not inherit the AGPL |

Each MIT path carries its own `LICENSE` file and `"license": "MIT"` in its manifest. A file's license is the one of
the folder it lives in.

**Prompts** (`packages/checker/prompts`) are AGPL like the checker; your own prompts in `PROMPTS_DIR` are yours.
