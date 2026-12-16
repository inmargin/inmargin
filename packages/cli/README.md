# inmargin

[InMargin](https://inmargin.dev) from the terminal: check and rewrite a text, and see how you write.

```bash
npm i -g https://github.com/inmargin/inmargin/releases/download/cli/inmargin-cli.tgz   # Node 22+; the same line updates it
inmargin login                                   # opens the browser
inmargin check "It will depend of the review."
pbpaste | inmargin rewrite --tone concise
inmargin patterns --from 30d                     # the mistakes you repeat
```

`inmargin --help` lists every command. Your own server: `inmargin login --server https://api.example.com`.
