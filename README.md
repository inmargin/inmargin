# InMargin

Open-source writing assistant for the Mac and Windows, in any app and any language, with the model you choose. It underlines
what is wrong as you type, shows the fix and tells you why; a hint first, or plain mistakes fixed by themselves, if you prefer.
What you send becomes a writing memory you can review and search, and that agents and other apps reach through an API, an SDK
and MCP.

## How it works

1. **Capture**: a desktop app (Tauri 2, Rust) reads the focused text field through the system's accessibility API
   (macOS Accessibility, Windows UI Automation) and draws underlines in a transparent overlay. It works in Slack, the
   browser, Mail and native apps.
2. **Check**: when you pause typing (~1 s), the text goes to `/v1/check` with its language, detected on the device. A
   language model checks it as a fluent writer of that language (in your own language: slips and clarity; in another
   one: also what a learner gets wrong) and returns issues with their offsets, a category, a hint and a fix, how the text
   sounds, and a smoother version of it; the system's spell checker adds the typos it let through. Point at an underline
   and fix it in one click.
3. **The conversation, if you want** (Mac): for the apps you switch on, the messages above the field go along with the check,
   so a wrong day or name is noticed, and `/v1/reply` can draft an answer. Off to start with, and never stored.
4. **Remember**: when you send (Enter, and the field empties), the final text, its issues, and what you did with
   them (revealed, accepted, dismissed) go to `/v1/samples`; a sample sent before its check came back is checked by the
   worker. The same mistake across samples is a pattern: "depend of → depend on, 7× this week".
5. **Build on it**: everything is per language (samples, issues, patterns, stats), and other apps (a study app, a
   dashboard, an agent) read it through the SDK or MCP.

## Layout

```
apps/desktop      the desktop app (Tauri 2 / Rust): core (a field's issues, edits, checks, sends; no OS), ax (the focused
                  text field: mac.rs through Accessibility, win.rs through UI Automation), src-tauri (overlay, badge,
                  card, window, welcome; `ui/gen` is made from packages/ui and packages/i18n by `scripts/ui.ts`), lab (the test target app: Lab.swift on a Mac, Lab.cs on Windows)
apps/auth         identity provider: better-auth, OAuth 2.1 + PKCE, JWKS
apps/api          Hono + zod-openapi: check, rewrite, samples, issues, patterns, stats
apps/worker       BullMQ: checks samples sent without issues; facts and key moments for whoever runs the server (off by default)
apps/web          the web app (Vite + React): what comes back most, what you wrote with its notes in the margin, recurring
                  mistakes, connecting agents
apps/site         the landing page (inmargin.dev; Vite + React, prerendered)
apps/mcp          MCP server (streamable HTTP, OAuth protected resource): check, rewrite and the memory, for agents
packages/contract zod routes → openapi.json → packages/sdk (generated TypeScript client)
packages/checker  the language model call, shared by api and worker (any OpenAI-compatible API)
packages/db       Drizzle schema + migrations
packages/ui       the design system: tokens, components, the mark, Margo
packages/i18n     every text of the interface, in English, Portuguese and Spanish
packages/cli      the `inmargin` command: check, rewrite and the memory from a terminal (a client of packages/sdk)
skills            agent skills: how to use the CLI
```

Studying is another app, built on
the SDK.

## Develop

```bash
bun install                  # defaults in .env.development; your LLM_API_KEY and hosts in .env.local
scripts/dev.sh up            # Postgres + Redis, migrations, auth/api/worker/mcp/web in tmux; logs in /tmp/inmargin-dev/
scripts/dev.sh status        # what runs where;  scripts/dev.sh logs api [-f];  scripts/dev.sh errors
bun scripts/smoke.ts         # the API end to end: OAuth sign-up, check, samples, worker, patterns, isolation
bun scripts/agents.ts        # the MCP server: its OAuth challenge, a self-registered client, every tool
LLM_PROVIDER=fake scripts/dev.sh restart api worker   # fixed answers, no model needed
```

The Mac app, from a Mac (or through `scripts/mac.sh` from a dev box: `MAC` and `DEV_HOST` in `.env.local`):

```bash
scripts/mac.sh build         # build, sign with a local dev certificate, install "InMargin Dev"
scripts/mac.sh lab           # the lab app: a native field, a <textarea>, a contenteditable
scripts/mac.sh e2e           # type in each lab field; check what is read, drawn, applied, sent and remembered
```

Once per Mac: `apps/desktop/scripts/dev-build.sh --setup` (the signing certificate), then allow "InMargin Dev" in
Accessibility and Local Network.

Windows, through `scripts/win.sh` from a dev box (`WIN=user@host` in `.env.local`, OpenSSH on the PC, someone signed in at
its console): the same e2e runs against the Windows lab (an Edit, a RichEdit, the same Chrome page).

```bash
scripts/win.sh setup         # once: Rust and the Visual Studio C++ build tools
scripts/win.sh build         # sync and build the dev app; scripts/win.sh run starts it on the PC's desktop
scripts/win.sh lab           # the Windows lab (Lab.cs, built with the .NET Framework's compiler)
scripts/win.sh e2e           # the same end-to-end test as the Mac's
```

The checker's model is chosen with `bun scripts/eval-check.ts` (a fixed set of chat messages: known slips to find,
correct ones to leave alone).

## Agents

Any MCP client reaches InMargin at `${MCP_URL}/mcp` and signs in through OAuth on its own (e.g.
`claude mcp add --transport http inmargin https://your-host/mcp`). Tools: `check_text`, `rewrite_text`,
`writing_profile` (totals per language and the most frequent mistakes), `list_patterns`, `list_mistakes`,
`search_writing`, `get_sample`. A tool shows up only when the token has its scope (`check`, `memory:read`).

From a terminal, the `inmargin` CLI ([`packages/cli`](packages/cli)) checks, rewrites and reads the same memory. Install or update
it with `npm i -g https://github.com/inmargin/inmargin/releases/download/cli/inmargin-cli.tgz` (Node 22+), then `inmargin login`.
[`skills/inmargin`](skills/inmargin) teaches a coding agent to use it: `npx skills add inmargin/inmargin`.

## Make it yours

The model is any OpenAI-compatible API (`LLM_BASE_URL`, `LLM_MODEL`, a comma-separated list for fallbacks). What it is
told lives in text files, [`packages/checker/prompts`](packages/checker/prompts): put your own versions in a folder and
point `PROMPTS_DIR` there to change how strict it is, what it flags, or the voice of its hints, without forking.

"Forgot your password?" emails a link through Cloudflare Email Sending: `CLOUDFLARE_API_TOKEN`, `CLOUDFLARE_ACCOUNT_ID`
and `EMAIL_FROM` (an address on a domain onboarded there) on the identity provider. Without them nothing is sent: a dev
server prints the link in its log, a production one says the email couldn't be sent.

## Know how it is going

All off unless you set it, on the worker. What leaves names nobody: a person is a number or a code, and never a word they wrote.

- **Key moments on Telegram** (someone new, their first text, round numbers, a new version, the day in numbers):
  `TELEGRAM_BOT_TOKEN`, `TELEGRAM_CHAT_ID`, `TEAM_LANGUAGE` (en, pt, es), `TEAM_TIMEZONE`.
- **Facts for a measurement service** (sign-up and its campaign, first text, first fix, days active; Segment's batch format):
  `MEASUREMENT_URL`, `MEASUREMENT_KEY`.
- Both ask the identity provider who signed up: the same `INTERNAL_SECRET` on both, and `AUTH_INTERNAL_URL` on the worker
  (its port 41716, never public).

## Privacy

Before anything in a field is read, the app checks, in this order: paused (nothing is asked at all), an excluded app
or InMargin itself (its focused element isn't even asked for), and a password field (`AXSecureTextField` on a Mac, UI
Automation's `IsPassword` on Windows), or one the app couldn't tell apart from one (not read either). Any language is
checked. What goes to the memory is your choice: everything you send, only the
sentences with a mistake, or nothing; and only from message boxes (never a search, an address bar or a form field),
never the same text twice. Messages wait on the device until the server has them, each tied to the account, workspace
and server it was written under: switching any of them never sends one person's text to another. Signed out, nothing
is kept. Text sent to
`/v1/check` reaches an LLM: self-hosters should point it at a local model or a provider with zero data retention.

## License

Server AGPL-3.0; the desktop app and the SDK MIT. See [LICENSING.md](LICENSING.md).

## Status

Early. Writing, checking, hints, fixes and the memory work end to end on a Mac and on Windows; agents reach them through MCP, and the web app shows them.
