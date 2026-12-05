---
name: model-change
description: Change or evaluate the LLM that checks text (OpenRouter model list, prompt changes in packages/checker). Use when a correction is wrong, when trying a new model, or before editing packages/checker/prompts.
---

# Changing the checking model or prompt

The checker is `packages/checker` (any OpenAI-compatible API). Default model list: `packages/checker/src/llm.ts`
(`MODELS`) and `.env.development` (`LLM_MODEL`); comma-separated, the next ones are OpenRouter fallbacks.

## Steps

1. Reproduce the bad case first, then add it to `CASES` in `scripts/eval-check.ts` (a slip to `find`, or a correct
   text that must stay `clean`, or words to `keep`). Keep cases realistic, chat shorthand included.
2. Measure: `LLM_MODEL=<model> bun scripts/eval-check.ts` for each candidate (one model per run: the checker reads
   `LLM_MODEL` once). Compare score and ms per check. Run twice: models are not deterministic.
3. Change the default in both `llm.ts` and `.env.development`, `bun run test`, then the hosted env (private ops notes).

## Gotchas

- **Don't hard-code cases into the prompt** ("im means I'm"…). The maintainer rejected that explicitly. Prefer a
  better model, or a rule that is general ("the fix is those same words as they should read, never a description
  of what to do"). If only a special case fixes it, the model is the problem.
- A small/lite model passed short sentences but missed "I'm agree" inside a longer one: always include a long,
  multi-mistake case before concluding.
- Fixes that are descriptions ("(remove)", "delete this") break Apply: the eval flags them.
- Hints must never contain the fix (smoke checks it).
- Tests and offline dev use `LLM_PROVIDER=fake` (`fake.ts`), which ignores the model: don't evaluate with it.
