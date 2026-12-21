# Prompts

What the language model is told. Change them without touching code: copy a file to a folder of your own, edit it, and
point `PROMPTS_DIR` there (a file missing there falls back to this one). Read once at start: restart after a change.

- `check.md`: finding mistakes (`POST /v1/check`, and the worker for samples sent unchecked).
- `rewrite.md`: rewriting a text in a tone (`POST /v1/rewrite`).
- `reply.md`: drafting an answer to a conversation (`POST /v1/reply`).

The answer's shape (issues, categories, severities) is not here: it is the API's contract, in `src/index.ts`.

Templates: `{{name}}` is a value; `{{#name}}…{{/name}}` is kept when it has one, `{{^name}}…{{/name}}` when it hasn't.

| Value | In | What |
|---|---|---|
| `language` | check | The text's language (ISO 639-1) when the device detected it |
| `native_language` | check | The writer's first language ("pt-BR") |
| `own_language` | check | Set when the text is in the writer's first language |
| `hint_language` | check | The language of hints and explanations |
| `app` | check | Where it is being written (a bundle id or a site) |
| `terms` | check, rewrite | The terms of the writer's dictionary that are in this text, quoted |
| `context` | check | Set when the check came with the conversation around the text |
| `intent` | reply | Set when the writer said what they want to answer |
| `own` | reply | Set when texts the writer sent come along, to sound like them |
| `tone` | rewrite | neutral, formal, casual, concise or friendly |
