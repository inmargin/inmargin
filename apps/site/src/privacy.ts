// What InMargin reads, where it goes and what stays, on inmargin.dev's server. Only what the code does: change both
// together (apps/desktop/src-tauri/src/engine.rs `capture`, packages/checker/src/llm.ts, packages/db/src/schema.ts).
import type { Locale } from "@inmargin/i18n";

type Policy = { title: string; lead: string; updated: string; sections: [string, string[]][]; contact: [string, string] };
export const PRIVACY: Record<Locale, Policy> = {
  en: {
    title: "Privacy", lead: "What InMargin reads on your computer, where it goes, and what is kept on inmargin.dev.", updated: "December 24, 2026",
    sections: [
      ["What the app reads", ["Only the text field you are typing in, in the app in front of you.", "Never password fields, nor a field it can’t tell apart from one.", "Never in the apps and sites you block. Password managers, terminals and code editors are blocked from the start.", "Nothing while it is paused.", "In a browser, the address of the page, on your computer, to know whether you blocked the site."]],
      ["The conversation above the field", ["Off until you turn it on, app by app. On the Mac only.", "With it on, the messages on screen above the field are read while you write there, sent with your text to be checked, and not stored.", "“Help me reply” uses them the same way, when you open it. It never sends anything for you."]],
      ["Where your text goes", ["To inmargin.dev, when you pause typing. From there to a language model, through OpenRouter, using only providers that state they don’t store or train on it.", "A check is not stored. Neither is a rewrite, or a drafted reply."]],
      ["What is kept in your account", ["The messages you send, with their mistakes and what you did about each one, so you can see what comes back. In Settings you can keep everything, only sentences with a mistake, or nothing.", "Your dictionary, your name and your email.", "If you say a suggestion is wrong, that text and suggestion, to improve the checker.", "A drafted reply is written to sound like your last few kept messages."]],
      ["Deleting", ["“Forget” deletes a message and its mistakes, at once.", "To close your account and delete everything in it, write to us."]],
      ["What we count", ["How many people sign up, keep a first text, and come back, with a code in place of the person. With a sign-up go the campaign it came from, or how you said you heard about us, and whether it was on a Mac, on Windows or on the web. Never a word of what was written.", "Visits to this site and clicks on the downloads, with no cookies.", "The only cookies are the ones that keep you signed in and remember your language."]],
      ["Assistants you connect", ["An assistant reads your writing only after you sign in and allow it, and only what you allowed."]],
      ["Your own server", ["InMargin is open source. On a server of your own, none of this reaches us."]],
    ],
    contact: ["Questions, or an account to close:", "open an issue on GitHub"],
  },
  pt: {
    title: "Privacidade", lead: "O que o InMargin lê no seu computador, para onde vai, e o que fica guardado no inmargin.dev.", updated: "24 de dezembro de 2026",
    sections: [
      ["O que o app lê", ["Só o campo de texto em que você está digitando, no app que está na frente.", "Nunca campos de senha, nem um campo que ele não consiga distinguir de um.", "Nunca nos apps e sites que você bloquear. Gerenciadores de senha, terminais e editores de código já vêm bloqueados.", "Nada, enquanto está pausado.", "No navegador, o endereço da página, no seu computador, para saber se você bloqueou o site."]],
      ["A conversa acima do campo", ["Desligada até você ligar, app por app. Só no Mac.", "Ligada, as mensagens que estão na tela acima do campo são lidas enquanto você escreve ali, enviadas com o seu texto para a checagem, e não são guardadas.", "“Ajuda para responder” usa do mesmo jeito, quando você abre. Nada é enviado sozinho."]],
      ["Para onde vai o seu texto", ["Para o inmargin.dev, quando você para de digitar. De lá, para um modelo de linguagem, pela OpenRouter, usando só provedores que declaram não guardar nem treinar com ele.", "Uma checagem não é guardada. Uma reescrita ou um rascunho de resposta também não."]],
      ["O que fica na sua conta", ["As mensagens que você envia, com os erros e o que você fez com cada um, para você ver o que volta. Nos Ajustes dá para guardar tudo, só frases com erro, ou nada.", "Seu dicionário, seu nome e seu e-mail.", "Se você disser que uma sugestão está errada, aquele texto e a sugestão, para melhorar o corretor.", "Um rascunho de resposta é escrito para soar como as suas últimas mensagens guardadas."]],
      ["Apagar", ["“Esquecer” apaga na hora uma mensagem e os erros dela.", "Para encerrar a conta e apagar tudo, fale com a gente."]],
      ["O que a gente conta", ["Quantas pessoas se cadastram, guardam o primeiro texto e voltam, com um código no lugar da pessoa. Junto do cadastro vão a campanha de onde ele veio, ou como você disse que conheceu o InMargin, e se foi num Mac, no Windows ou na web. Nunca uma palavra do que foi escrito.", "Visitas a este site e cliques nos downloads, sem cookies.", "Os únicos cookies são os que mantêm você na sua conta e lembram a sua língua."]],
      ["Assistentes que você conecta", ["Um assistente só lê a sua escrita depois que você entra e permite, e só o que você permitiu."]],
      ["No seu servidor", ["O InMargin é de código aberto. Em um servidor seu, nada disso chega até nós."]],
    ],
    contact: ["Dúvidas, ou uma conta para encerrar:", "abra uma issue no GitHub"],
  },
  es: {
    title: "Privacidad", lead: "Qué lee InMargin en tu computadora, a dónde va y qué se guarda en inmargin.dev.", updated: "24 de diciembre de 2026",
    sections: [
      ["Qué lee la app", ["Solo el campo de texto donde estás escribiendo, en la app que está al frente.", "Nunca las contraseñas, ni un campo que no pueda distinguir de uno de contraseña.", "Nunca en las apps y sitios que bloquees. Los gestores de contraseñas, las terminales y los editores de código ya vienen bloqueados.", "Nada, mientras está en pausa.", "En el navegador, la dirección de la página, en tu computadora, para saber si bloqueaste el sitio."]],
      ["La conversación de arriba del campo", ["Apagada hasta que la enciendas, app por app. Solo en Mac.", "Encendida, los mensajes que están en pantalla arriba del campo se leen mientras escribes ahí, se envían con tu texto para la revisión y no se guardan.", "“Ayúdame a responder” los usa igual, cuando lo abres. Nada se envía solo."]],
      ["A dónde va tu texto", ["A inmargin.dev, cuando dejas de escribir. De ahí, a un modelo de lenguaje, por medio de OpenRouter, usando solo proveedores que declaran no guardarlo ni entrenar con él.", "Una revisión no se guarda. Tampoco una reescritura ni un borrador de respuesta."]],
      ["Qué se guarda en tu cuenta", ["Los mensajes que envías, con sus errores y lo que hiciste con cada uno, para que veas qué vuelve. En Ajustes puedes guardar todo, solo las frases con error, o nada.", "Tu diccionario, tu nombre y tu correo.", "Si dices que una sugerencia está mal, ese texto y la sugerencia, para mejorar el corrector.", "Un borrador de respuesta se escribe para sonar como tus últimos mensajes guardados."]],
      ["Borrar", ["“Olvidar” borra al instante un mensaje y sus errores.", "Para cerrar tu cuenta y borrar todo, escríbenos."]],
      ["Qué contamos", ["Cuántas personas se registran, guardan su primer texto y vuelven, con un código en lugar de la persona. Con el registro van la campaña de la que vino, o cómo dijiste que conociste InMargin, y si fue en una Mac, en Windows o en la web. Nunca una palabra de lo escrito.", "Visitas a este sitio y clics en las descargas, sin cookies.", "Las únicas cookies son las que mantienen tu sesión y recuerdan tu idioma."]],
      ["Asistentes que conectas", ["Un asistente lee tu escritura solo después de que entras y lo permites, y solo lo que permitiste."]],
      ["En tu servidor", ["InMargin es de código abierto. En un servidor tuyo, nada de esto nos llega."]],
    ],
    contact: ["Preguntas, o una cuenta para cerrar:", "abre un issue en GitHub"],
  },
};
