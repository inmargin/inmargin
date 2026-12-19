// LLM_PROVIDER=fake: a handful of fixed mistakes, so every test and an offline dev box get the same answers.
import { plain, type Found } from "./locate";

const RULES: Found[] = [
  { original: "depend of", fix: "depend on", category: "preposition", severity: "error", hint: "Check the preposition that goes with this verb.", explanation: "In English you depend *on* something; \"depender de\" does not translate word for word." },
  { original: "depends of", fix: "depends on", category: "preposition", severity: "error", hint: "Check the preposition that goes with this verb.", explanation: "In English something depends *on* something else." },
  { original: "I'm agree", fix: "I agree", category: "grammar", severity: "error", hint: "\"Agree\" is already a verb.", explanation: "\"Agree\" is a verb, so it needs no \"to be\": I agree." },
  { original: "until Friday", fix: "by Friday", category: "preposition", severity: "error", hint: "Is this a deadline or something that lasts?", explanation: "\"By\" is a deadline (done no later than); \"until\" is something that continues up to that time." },
  { original: "explain me", fix: "explain to me", category: "grammar", severity: "error", hint: "This verb needs a preposition before the person.", explanation: "You explain something *to* someone." },
  { original: "informations", fix: "information", category: "grammar", severity: "error", hint: "Can this noun be counted?", explanation: "\"Information\" is uncountable: it has no plural." },
  { original: "teh", fix: "the", category: "spelling", severity: "error", hint: "Look at the letters.", explanation: "Typo." },
  { original: "tomorow", fix: "tomorrow", category: "spelling", severity: "error", hint: "Look at the letters.", explanation: "Typo." },
  // A name the model doesn't know, flagged whatever the dictionary says: leaving it alone is the checker's job.
  { original: "hompp", fix: "homepage", category: "spelling", severity: "error", hint: "Look at the letters.", explanation: "\"Hompp\" isn't a word." },
  { original: "fazem dois anos", fix: "faz dois anos", category: "grammar", severity: "error", hint: "Esse verbo concorda com o quê?", explanation: "Com sentido de tempo decorrido, \"fazer\" é impessoal: faz dois anos." },
  { original: "actually", fix: "currently", category: "false_friend", severity: "suggestion", hint: "Does this word mean what \"atualmente\" means?", explanation: "\"Actually\" means \"na verdade\"; \"atualmente\" is \"currently\"." },
];

/** A guess good enough for tests: Portuguese by a few common words, else English. */
const fakeLanguage = (t: string) => (/\b(que|não|você|vocês|para|fazem|amanhã|está)\b/i.test(t) ? "pt" : "en");

/** Only with a conversation: the day it asked for, against the day the text says. */
const CONTEXT: Found = { original: "on Thursday", fix: "by Wednesday", category: "context", severity: "error", hint: "Which day did they ask for?", explanation: "They asked for Wednesday." };
const TONE: Found = { original: "Where is it?", fix: "Could you take a look?", category: "tone", severity: "suggestion", hint: "How could this read to someone else?", explanation: "It could sound impatient." };

export function fakeCheck(text: string, terms: string[] = [], context?: string): { issues: Found[]; rewrite: string | null; language: string; tone: string } {
  text = plain(text);
  const lower = text.toLowerCase();
  const rules = [...RULES, TONE, ...(context && /wednesday/i.test(context) ? [CONTEXT] : [])];
  const issues = rules.filter((r) => lower.includes(r.original.toLowerCase()));
  let rewrite: string | null = null;
  // The rewrite does as told about the dictionary's terms.
  const rewritten = issues.filter((i) => !terms.some((t) => t.toLowerCase() === i.original));
  if (rewritten.length) {
    rewrite = text;
    for (const i of rewritten) rewrite = rewrite.replace(new RegExp(i.original.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "i"), i.fix);
  }
  return { issues, rewrite, language: fakeLanguage(text), tone: lower.includes("where is it?") ? "Direct, a little impatient" : "Friendly and clear" };
}

export const fakeRewrite = (text: string, tone: string, terms: string[] = []) => `${fakeCheck(text, terms).rewrite ?? text}${tone === "formal" ? " Kind regards." : ""}`;

export const fakeReply = (conversation: string, intent?: string) => ({
  replies: intent ? [{ intent, text: `About "${conversation.trim().split("\n").at(-1)!.slice(0, 60)}": ${intent}` }]
    : [{ intent: "Sim, mando na quarta", text: "Sure, I'll send it by Wednesday." }, { intent: "Preciso de mais um dia", text: "Can I have one more day?" }, { intent: "Pode ser outra pessoa?", text: "Could someone else take this one?" }],
});
