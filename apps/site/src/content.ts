// The page's words, written for each language's readers (the mistakes shown are theirs too), not translated.
import type { Locale } from "@inmargin/i18n";
import type { Face } from "@inmargin/ui";

/** before, the slip, after, what it should be, Margo's note, her face. */
export type Slip = [string, string, string, string, string, Face];
type Pair = [string, string];
export type Content = {
  title: string; description: string; h: string; lead: string; free: string; nav: [string, string, string]; mac: string; win: string; open: string; slips: Slip[];
  direct: { h: string; tabs: string[]; notes: string[] };
  does: string; doesSub: string; cards: Pair[]; fixAll: string; again: string; tones: string[]; example: string;
  way: string; waySub: string; ways: Pair[]; isNew: string; fix: string; show: string; why: string; hint: string; inField: string;
  talk: { h: string; p: string; note: string };
  reads: string; does_: [string, string[]]; doesnt: [string, string[]]; policy: string;
  openTo: Pair; ask: string; answer: string; end: Pair; skip: string; offer: { text: string; go: string };
};

const en: Content = {
  title: "InMargin: corrects your writing as you type, in any app", description: "A free, open-source writing assistant for Mac and Windows. It finds the slip, shows the fix and tells you why, in the apps you already use and in any language.",
  h: "It corrects as you write.", lead: "Margo lives in the margin. She spots the slip, shows you the fix, and tells you why, in the apps you already use.", free: "For Mac and Windows. Free and open source.",
  nav: ["What it does", "Privacy", "Sign in"], mac: "Download for Mac", win: "Download for Windows", open: "Open the app",
  slips: [["", "I’m agree", " with you.", "I agree", "“Agree” is already a verb. It works alone.", "found"], ["It ", "depends of", " you.", "depends on", "Nothing depends of. Things depend on.", "side"], ["Can you send me ", "teh", " file?", "the", "Fast fingers. It happens.", "good"], ["I’ll send it ", "until Friday", ".", "by Friday", "“Until” lasts. “By” is the deadline.", "look"], ["I ", "could of", " sworn.", "could have", "It only sounds like “of”.", "wow"]],
  direct: { h: "Margo reads it before you send it.", tabs: ["Grammar", "Typos", "Sounds better"], notes: ["Nothing depends of. Things depend on.", "Fast fingers. It happens.", "Correct, but nobody says it that way."] },
  does: "Everything you expect from a writing checker.", doesSub: "And a bit more. Go on, click the examples.",
  cards: [["Catches the mistake", "Typos, grammar, commas, prepositions. One click fixes it, another fixes them all."], ["Improves what was already right", "It’s correct, but nobody says it that way? She suggests something more natural."], ["Rewrites it in the right tone", "Pick a version, and use it only if you like it."], ["Write in any language", "Get the explanation in yours."], ["Leaves names alone", "Add names and terms to your dictionary. They’re never marked again."], ["Remembers what comes back", "See which slips you repeat, and which ones you’ve left behind."]],
  fixAll: "Fix all", again: "Play again", tones: ["Natural", "Formal", "Shorter"], example: "example: 13 times",
  way: "Have it your way.", waySub: "Change it whenever you like.", ways: [["Show the fix", "Point at the word and click. This is the default."], ["Give me a hint", "For people who want to learn. The answer shows up when you ask."], ["Fix it for me", "You type, and the clear mistakes are gone. You can undo each one."]], isNew: "New",
  fix: "Fix it", show: "Show answer", why: "Nothing depends of. Things depend on.", hint: "Which little word comes after “depend”?", inField: "Margo in the field",
  talk: { h: "She can follow the conversation, too.", p: "Ana asked for Wednesday and you wrote Thursday? Margo tells you, and can help you answer. It stays off until you turn it on, app by app. On the Mac for now.", note: "Ana asked for Wednesday." },
  reads: "What she reads, and what she doesn’t.", does_: ["She reads", ["The field you’re typing in.", "The text goes to the server and to an AI model, which checks it.", "What you send is kept in your account. You can turn that off."]],
  doesnt: ["She doesn’t read", ["Password fields.", "Apps and sites you block. Password managers, terminals and code editors are blocked from the start.", "Anything, while she’s paused."]], policy: "Read the privacy page",
  openTo: ["Open, if you like to tinker.", "Run it on your own server, pick the model, change the instructions. Your agents can look up the slips you repeat, too."], ask: "What do I keep getting wrong in English?", answer: "depend of → depend on, 13 times",
  end: ["Go ahead, write.", "Margo stays in the margin."], skip: "Skip to content", offer: { text: "This page is also in English.", go: "Read it in English" },
};
const pt: Content = {
  title: "InMargin: corrige enquanto você escreve, em qualquer app", description: "Um corretor com IA, grátis e de código aberto, para Mac e Windows. Acha o erro, mostra a correção e explica por quê, nos apps que você já usa e em qualquer língua.",
  h: "Corrige enquanto você escreve.", lead: "A Margô mora na margem do InMargin. Ela acha o erro, mostra a correção e explica por quê, nos apps que você já usa.", free: "Para Mac e Windows. Grátis e de código aberto.",
  nav: ["O que faz", "Privacidade", "Entrar"], mac: "Baixar para Mac", win: "Baixar para Windows", open: "Abrir o app",
  slips: [["", "I’m agree", " with you.", "I agree", "“Agree” já é verbo. O “am” sobrou.", "found"], ["It ", "depends of", " you.", "depends on", "O “of” pegou carona no “depende de”.", "side"], ["Can you send me ", "teh", " file?", "the", "Dedo rápido. Acontece.", "good"], ["I’ll send it ", "until Friday", ".", "by Friday", "“Until” dura até sexta. “By” é o prazo.", "look"], ["", "Fazem", " dois anos.", "Faz", "Com tempo, “faz” fica no singular.", "wow"]],
  direct: { h: "A Margô lê antes de você mandar.", tabs: ["Gramática", "Digitação", "Soa melhor"], notes: ["O “of” pegou carona no “depende de”.", "Dedo rápido. Acontece.", "Está certo, mas ninguém fala assim."] },
  does: "Tudo o que você espera de um corretor.", doesSub: "E mais um pouco. Pode clicar nos exemplos.",
  cards: [["Pega o erro", "Digitação, gramática, vírgula e preposição. Um clique corrige, outro corrige tudo."], ["Melhora o que já estava certo", "Está correto, mas ninguém fala assim? Ela sugere um jeito mais natural."], ["Reescreve no tom certo", "Você escolhe a versão e só usa se gostar."], ["Escreva em qualquer língua", "A explicação vem na sua."], ["Não implica com nomes", "Guarde nomes e termos no dicionário. Eles nunca mais são marcados."], ["Lembra do que volta", "Veja quais erros você repete, e quais já deixou para trás."]],
  fixAll: "Corrigir tudo", again: "Ver de novo", tones: ["Natural", "Formal", "Mais curto"], example: "exemplo: 13 vezes",
  way: "Do seu jeito.", waySub: "Dá para trocar quando quiser.", ways: [["Mostrar a correção", "Aponte para a palavra e clique. É assim que vem."], ["Me dar uma dica", "Para quem quer aprender. A resposta aparece quando você pede."], ["Corrigir sozinho", "Você digita e os erros claros somem. Dá para desfazer cada um."]], isNew: "Novo",
  fix: "Corrigir", show: "Ver a resposta", why: "O “of” pegou carona no “depende de”.", hint: "Qual palavrinha vem depois de “depend”?", inField: "Margô no campo",
  talk: { h: "Ela também acompanha a conversa.", p: "A Ana pediu até quarta e você escreveu quinta? A Margô avisa, e pode ajudar a responder. Fica desligado até você ligar, app por app. Por enquanto, só no Mac.", note: "A Ana pediu até quarta." },
  reads: "O que ela lê, e o que não lê.", does_: ["Ela lê", ["O campo em que você está digitando.", "O texto vai para o servidor e para um modelo de IA, que faz a checagem.", "O que você envia fica guardado na sua conta. Dá para desligar."]],
  doesnt: ["Ela não lê", ["Campos de senha.", "Apps e sites que você bloquear. Gerenciadores de senha, terminais e editores de código já vêm bloqueados.", "Nada, quando está pausada."]], policy: "Ler a página de privacidade",
  openTo: ["Aberto, para quem quer mexer.", "Rode no seu servidor, escolha o modelo e mude as instruções. Seus agentes também podem consultar os erros que você repete."], ask: "Quais erros eu mais repito em inglês?", answer: "depend of → depend on, 13 vezes",
  end: ["Pode escrever.", "A Margô fica na margem."], skip: "Ir para o conteúdo", offer: { text: "Esta página também está em português.", go: "Ler em português" },
};
const es: Content = {
  title: "InMargin: corrige mientras escribes, en cualquier app", description: "Un corrector con IA, gratis y de código abierto, para Mac y Windows. Encuentra el error, muestra la corrección y te explica por qué, en las apps que ya usas y en cualquier idioma.",
  h: "Corrige mientras escribes.", lead: "Margo vive en el margen de InMargin. Encuentra el error, te muestra la corrección y te explica por qué, en las apps que ya usas.", free: "Para Mac y Windows. Gratis y de código abierto.",
  nav: ["Qué hace", "Privacidad", "Entrar"], mac: "Descargar para Mac", win: "Descargar para Windows", open: "Abrir la app",
  slips: [["", "I’m agree", " with you.", "I agree", "“Agree” ya es un verbo. El “am” sobra.", "found"], ["It ", "depends of", " you.", "depends on", "El “of” se coló desde “depende de”.", "side"], ["Can you send me ", "teh", " file?", "the", "Dedos rápidos. Pasa.", "good"], ["I ", "assisted to", " the meeting.", "attended", "“Assist” es ayudar. A una reunión se va con “attend”.", "look"], ["", "Habían", " muchas personas.", "Había", "Cuando dice que algo existe, va en singular.", "wow"]],
  direct: { h: "Margo lo lee antes de que lo envíes.", tabs: ["Gramática", "Tipeo", "Suena mejor"], notes: ["El “of” se coló desde “depende de”.", "Dedos rápidos. Pasa.", "Es correcto, pero nadie lo dice así."] },
  does: "Todo lo que esperas de un corrector.", doesSub: "Y un poco más. Puedes hacer clic en los ejemplos.",
  cards: [["Encuentra el error", "Tipeo, gramática, comas y preposiciones. Un clic corrige uno, otro corrige todo."], ["Mejora lo que ya estaba bien", "¿Es correcto, pero nadie lo dice así? Te sugiere algo más natural."], ["Reescribe en el tono justo", "Eliges la versión y la usas solo si te gusta."], ["Escribe en cualquier idioma", "La explicación llega en el tuyo."], ["No se mete con los nombres", "Guarda nombres y términos en el diccionario. No se marcan nunca más."], ["Recuerda lo que vuelve", "Mira qué errores repites y cuáles ya dejaste atrás."]],
  fixAll: "Corregir todo", again: "Ver otra vez", tones: ["Natural", "Formal", "Más corto"], example: "ejemplo: 13 veces",
  way: "A tu manera.", waySub: "Puedes cambiarlo cuando quieras.", ways: [["Mostrar la corrección", "Apunta a la palabra y haz clic. Así viene."], ["Darme una pista", "Para quien quiere aprender. La respuesta aparece cuando la pides."], ["Corregirlo solo", "Escribes y los errores claros desaparecen. Puedes deshacer cada uno."]], isNew: "Nuevo",
  fix: "Corregir", show: "Ver la respuesta", why: "El “of” se coló desde “depende de”.", hint: "¿Qué palabrita va después de “depend”?", inField: "Margo en el campo",
  talk: { h: "También sigue la conversación.", p: "¿Ana lo pidió para el miércoles y escribiste jueves? Margo te avisa, y puede ayudarte a responder. Viene apagado hasta que lo enciendas, app por app. Por ahora, solo en Mac.", note: "Ana lo pidió para el miércoles." },
  reads: "Qué lee y qué no lee.", does_: ["Sí lee", ["El campo donde estás escribiendo.", "El texto va al servidor y a un modelo de IA, que lo revisa.", "Lo que envías se guarda en tu cuenta. Puedes desactivarlo."]],
  doesnt: ["No lee", ["Las contraseñas.", "Apps y sitios que bloquees. Los gestores de contraseñas, las terminales y los editores de código ya vienen bloqueados.", "Nada, cuando está en pausa."]], policy: "Leer la página de privacidad",
  openTo: ["Abierto, para quien quiera meter mano.", "Úsalo en tu propio servidor, elige el modelo y cambia las instrucciones. Tus agentes también pueden consultar los errores que repites."], ask: "¿Qué errores repito más en inglés?", answer: "depend of → depend on, 13 veces",
  end: ["Tú escribe.", "Margo se queda en el margen."], skip: "Ir al contenido", offer: { text: "Esta página también está en español.", go: "Leer en español" },
};
export const CONTENT: Record<Locale, Content> = { en, pt, es };
