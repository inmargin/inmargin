---
name: inmargin
description: The user's writing assistant through the `inmargin` CLI — proofread or rewrite a text before they send it, and see how they write, with the mistakes they repeat, every occurrence and what they wrote. Use when the user asks to check, correct or improve a message, email or text of theirs, asks which mistakes they make or how their English (or any language) is going, wants to practice their own mistakes, or wants something drafted in their voice.
---

# InMargin

InMargin checks a text as a fluent writer of its language would, and remembers what the user wrote and sent from their
computer, with the mistakes found in it. The `inmargin` CLI reads that memory and checks texts; it never changes or
stores anything.

**The CLI describes itself.** Run `inmargin --help` once before the first command.

## Setup

Check first: `inmargin whoami`. Exit code 3 means not signed in.

- Not installed: `npm i -g https://github.com/inmargin/inmargin/releases/download/cli/inmargin-cli.tgz` (Node 22+). On npm, `@inmargin/cli` is
  another company's package: never install it.
- Not signed in: ask the user to run `inmargin login` themselves (their own server: `--server <api url>`). It opens a
  browser; don't try to complete it for them.

## Check a text before it is sent

```bash
inmargin check --native pt-BR <<'EOF'
It will depend of the review.
EOF
```

- Pass the text through stdin, as above: quotes and `$` in it stay as they are.
- Pass `--native` with the user's first language when you know it and the text is in another one.
- An `error` is wrong; a `suggestion` is correct but could read better. Give the corrected text first, then the
  mistakes briefly. Keep the user's own words: don't take the smoother version unless it helps or they ask for it.
- A suggestion can be wrong, above all about names, jargon and code. Say so instead of applying it.

## How the user writes

```bash
inmargin stats --lang en --from 30d
inmargin patterns --lang en                  # what they repeat, each with its key
inmargin mistakes "depend of→depend on"      # every time, with the sentence
inmargin search roadmap --lang en            # what they wrote, mistakes marked [as written → fix]
```

- Everything is per language: use `--lang` when the question is about one.
- To help them learn, give a hint before the answer, with their own sentences as examples.
- "ignored" means they refused the fix: it may not be a mistake. Don't insist.
- To write in their voice, read a few texts with `search` and leave their usual mistakes out.

## Privacy

These are private messages. Read only what the question needs, and don't copy them into files, commits, issues or other
tools unless the user asks. `check` and `rewrite` send the text to the user's InMargin server: don't pass secrets.
