// The desktop app's part, for tests in the browser: `await sent("text")` on a signed-in page is a message this person
// sent from another app. Resolves with what the server found in it. `more` overrides the sample's fields (captured_at…).
window.sent = async (text, more = {}) => {
  const url = "http://localhost:41711/v1/samples", id = crypto.randomUUID();
  const headers = { "content-type": "application/json", authorization: `Bearer ${JSON.parse(localStorage.getItem("inmargin.tokens")).access}` };
  const read = async (res) => { if (!res.ok) throw new Error(await res.text()); return res.json(); };
  let sample = await read(await fetch(url, { method: "POST", headers, body: JSON.stringify({ id, text, source: "typing", captured_at: new Date().toISOString(), issues: null, ...more }) }));
  for (let i = 0; !sample.checked; i++) {
    if (i === 100) throw new Error("not checked after 10 s (each person has 5 checks a day here)");
    await new Promise((r) => setTimeout(r, 100));
    sample = await read(await fetch(`${url}/${id}`, { headers }));
  }
  return sample;
};

// `await life()`: 90 days of writing for this person, a message a day, in two languages, fewer mistakes lately. Returns what
// the screens should say about it, counted here and not by the app.
window.life = async () => {
  const wrong = (original, fix, category, severity, hint, explanation) => ({ original, fix, category, severity, hint, explanation, action: "none" });
  const TEXTS = [
    ["en", "The release will depend of the last review.", wrong("depend of", "depend on", "preposition", "error", "Check the preposition.", "In English you depend on something.")],
    ["en", "I'm agree with moving the Meeting to Thursday.", wrong("I'm agree", "I agree", "grammar", "error", "\"Agree\" is already a verb.", "\"Agree\" needs no \"to be\".")],
    ["pt", "Já fazem dois anos que não mudamos isso.", wrong("fazem dois anos", "faz dois anos", "grammar", "error", "Esse verbo concorda com o quê?", "Com sentido de tempo, \"fazer\" é impessoal.")],
    ["en", "I actually work in the payments team.", wrong("actually", "currently", "false_friend", "suggestion", "Does this word mean \"atualmente\"?", "\"Actually\" means \"na verdade\".")],
    ["pt", "Amanhã eu te mando o relatório completo."],
    ["en", "Deploy finished, everything looks fine."],
  ];
  const says = { last30: { messages: 0, words: 0, mistakes: 0 }, before30: { messages: 0, words: 0, mistakes: 0 }, all: { messages: 0, words: 0, mistakes: 0 } };
  for (let day = 89; day >= 0; day--) {
    const [language, written, issue] = TEXTS[day % TEXTS.length];
    const slip = issue && (day >= 30 || day % 4 === 0);
    const text = issue && !slip ? written.replace(issue.original, issue.fix) : written;
    const kept = slip ? [{ ...issue, start: text.indexOf(issue.original), end: text.indexOf(issue.original) + issue.original.length }] : [];
    await window.sent(text, { language, issues: kept, captured_at: new Date(Date.now() - day * 86_400_000 - 3_600_000).toISOString() });
    for (const k of ["all", day < 30 ? "last30" : day < 60 ? "before30" : null]) {
      if (k) { says[k].messages++; says[k].words += text.split(" ").length; says[k].mistakes += kept.length; }
    }
  }
  return says;
};
