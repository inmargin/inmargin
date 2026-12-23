// inmargin Lab: the reference target of the end-to-end tests. One window with the three kinds of text field apps have:
// a native one (NSTextView), a <textarea> and a contenteditable <div> (what Slack and Gmail use), in a web view.
// Enter sends, like a chat app: the text is logged and the field emptied. A small HTTP door on 127.0.0.1:41717 lets the
// tests focus a field and read what was sent:
//   GET /focus?f=native|textarea|editable   GET /active   GET /type?f=…&text=…   GET /enter?f=…   GET /text?f=…
//   GET /sent   GET /reset
// Build: swiftc -O -o "inmargin Lab" Lab.swift -framework AppKit -framework WebKit -framework Network (scripts/lab.sh)
import AppKit
import Network
import WebKit

final class ChatTextView: NSTextView {
    var onSend: ((String) -> Void)?
    override func keyDown(with event: NSEvent) {
        if event.keyCode == 36 && !event.modifierFlags.contains(.shift) {
            let t = string
            if !t.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { onSend?(t) }
            string = ""
            return
        }
        super.keyDown(with: event)
    }
}

final class Lab: NSObject, NSApplicationDelegate, WKScriptMessageHandler {
    var window: NSWindow!
    var native: ChatTextView!
    var web: WKWebView!
    var sent: [[String: String]] = []
    var listener: NWListener?
    // The same fields in a real Chromium: a Chrome of its own (temporary profile) opened on /page, driven through a
    // queue the page polls; the page reports its fields' text and which has focus.
    var chrome: Process?
    var chromeQueue: [[String: String]] = []
    var chromeState: [String: String] = [:]

    let page = """
    <!doctype html><html><head><meta charset=utf-8><style>
      body { font: 14px -apple-system, system-ui; margin: 12px; color: #1c2024; }
      h4 { margin: 10px 0 4px; font-size: 11px; color: #60646c; text-transform: uppercase; letter-spacing: .04em; }
      textarea, [contenteditable] { box-sizing: border-box; width: 100%; height: 70px; font: 14px -apple-system, system-ui; padding: 8px;
        border: 1px solid #d0d1d6; border-radius: 8px; outline: none; resize: none; overflow: auto; }
      textarea:focus, [contenteditable]:focus { border-color: #c2410c; }
    </style></head><body>
      <div id=talk></div>
      <h4>textarea</h4><textarea id=textarea placeholder="Type a message"></textarea>
      <h4>contenteditable</h4><div id=editable contenteditable=true role=textbox aria-multiline=true></div>
      <button id=send><span>Send</span></button>
      <script>
        document.getElementById("send").addEventListener("click", () => {
          const el = document.getElementById("editable");
          if (el.innerText.trim()) webkit.messageHandlers.sent.postMessage({ field: "editable", text: el.innerText });
          el.innerHTML = "";
        });
        for (const id of ["textarea", "editable"]) {
          const el = document.getElementById(id);
          el.addEventListener("keydown", (e) => {
            if (e.key !== "Enter" || e.shiftKey) return;
            e.preventDefault();
            const t = id === "textarea" ? el.value : el.innerText;
            if (t.trim()) webkit.messageHandlers.sent.postMessage({ field: id, text: t });
            if (id === "textarea") el.value = ""; else el.innerHTML = "";
          });
        }
      </script></body></html>
    """

    var sendButton: NSButton!

    @objc func sendClicked() { enter("native") }

    /// The Send button's frame on screen, in the Accessibility API's coordinates (top-left origin, main screen).
    func sendButtonFrame() -> [String: Double] {
        let r = window.convertToScreen(sendButton.convert(sendButton.bounds, to: nil))
        let h = NSScreen.screens.first?.frame.height ?? 0
        return ["x": r.minX, "y": h - r.maxY, "w": r.width, "h": r.height]
    }

    /// The web page's Send button on screen, in the Accessibility API's coordinates.
    func webSendButtonFrame(_ done: @escaping ([String: Double]) -> Void) {
        web.evaluateJavaScript("(() => { const r = document.getElementById('send').getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; })()") { v, _ in
            guard let a = v as? [Double], a.count == 4 else { return done([:]) }
            let r = self.window.convertToScreen(self.web.convert(self.web.bounds, to: nil))
            let h = NSScreen.screens.first?.frame.height ?? 0
            done(["x": r.minX + a[0], "y": h - r.maxY + a[1], "w": a[2], "h": a[3]])
        }
    }

    func applicationWillTerminate(_ n: Notification) {
        chrome?.terminate()
    }

    func applicationDidFinishLaunching(_ n: Notification) {
        window = NSWindow(contentRect: NSRect(x: 200, y: 200, width: 560, height: 420), styleMask: [.titled, .closable, .miniaturizable],
                          backing: .buffered, defer: false)
        window.title = "InMargin Lab"
        let content = NSView(frame: window.contentRect(forFrameRect: window.frame))
        window.contentView = content

        let label = NSTextField(labelWithString: "NATIVE (NSTextView)")
        label.font = .systemFont(ofSize: 11, weight: .medium)
        label.textColor = .secondaryLabelColor
        label.frame = NSRect(x: 12, y: 390, width: 300, height: 16)
        content.addSubview(label)
        let scroll = NSScrollView(frame: NSRect(x: 12, y: 310, width: 456, height: 76))
        scroll.borderType = .bezelBorder
        native = ChatTextView(frame: scroll.contentView.bounds)
        native.font = .systemFont(ofSize: 14)
        native.isRichText = false
        native.autoresizingMask = [.width]
        native.isAutomaticSpellingCorrectionEnabled = false
        native.isAutomaticTextReplacementEnabled = false
        native.isContinuousSpellCheckingEnabled = false
        native.onSend = { [weak self] t in self?.log("native", t) }
        scroll.documentView = native
        content.addSubview(scroll)
        // A Send button, as chat apps have: sending with the mouse, not Return.
        sendButton = NSButton(title: "Send", target: self, action: #selector(sendClicked))
        sendButton.bezelStyle = .rounded
        sendButton.frame = NSRect(x: 476, y: 330, width: 72, height: 32)
        content.addSubview(sendButton)

        let cfg = WKWebViewConfiguration()
        cfg.userContentController.add(self, name: "sent")
        web = WKWebView(frame: NSRect(x: 0, y: 0, width: 560, height: 300), configuration: cfg)
        web.loadHTMLString(page, baseURL: nil)
        content.addSubview(web)

        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        window.makeFirstResponder(native)
        serve()
    }

    func log(_ field: String, _ text: String) {
        sent.append(["field": field, "text": text])
    }

    func userContentController(_ c: WKUserContentController, didReceive m: WKScriptMessage) {
        if let b = m.body as? [String: String] { log(b["field"] ?? "?", b["text"] ?? "") }
    }

    func focus(_ f: String) {
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        if f == "native" {
            window.makeFirstResponder(native)
        } else {
            window.makeFirstResponder(web)
            web.evaluateJavaScript("document.getElementById('\(f)').focus()")
        }
    }

    func text(_ f: String, _ done: @escaping (String) -> Void) {
        if f == "native" { return done(native.string) }
        let js = f == "textarea" ? "document.getElementById('textarea').value" : "document.getElementById('editable').innerText"
        web.evaluateJavaScript(js) { v, _ in done((v as? String) ?? "") }
    }

    /// Types into a field through its own input path, a character every 15 ms, as typing would: NSTextView's
    /// insertText, the web's insertText command. No keyboard events: nothing can land in another app.
    func type(_ f: String, _ text: String, _ done: @escaping () -> Void) {
        let chars = Array(text)
        var i = 0
        func next() {
            guard i < chars.count else { return done() }
            let ch = String(chars[i]); i += 1
            if f == "native" {
                native.insertText(ch, replacementRange: native.selectedRange())
            } else {
                let js = "document.execCommand('insertText', false, \(String(data: try! JSONSerialization.data(withJSONObject: ch, options: [.fragmentsAllowed]), encoding: .utf8)!))"
                web.evaluateJavaScript(js)
            }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.015, execute: next)
        }
        next()
    }

    /// Enter in a field: what a chat app does with it (send, empty the field).
    func enter(_ f: String) {
        if f == "native" {
            let t = native.string
            if !t.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { log("native", t) }
            native.string = ""
        } else {
            web.evaluateJavaScript("document.getElementById('\(f)').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))")
        }
    }

    /// Opens (once) a Chrome of its own on the page; its process id, for the tests to bring it to the front. It is the
    /// same app as the person's Chrome: while it runs, clicking Chrome in the Dock brings this one. The tests close it
    /// (/chrome/close) when they end.
    func openChrome() -> Int {
        if let c = chrome, c.isRunning { return Int(c.processIdentifier) }
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
        p.arguments = ["--user-data-dir=/tmp/inmargin-lab-chrome", "--no-first-run", "--no-default-browser-check",
                       "--disable-features=Translate", "--window-size=620,560", "--window-position=240,160",
                       "--new-window", "http://127.0.0.1:41717/page"]
        try? p.run()
        chrome = p
        return Int(p.processIdentifier)
    }

    let chromePage = """
    <!doctype html><html><head><meta charset=utf-8><title>InMargin Lab (Chrome)</title><style>
      body { font: 14px -apple-system, system-ui; margin: 12px; color: #1c2024; }
      h4 { margin: 10px 0 4px; font-size: 11px; color: #60646c; }
      textarea, [contenteditable] { box-sizing: border-box; width: 100%; height: 70px; font: 14px -apple-system, system-ui; padding: 8px;
        border: 1px solid #d0d1d6; border-radius: 8px; outline: none; resize: none; overflow: auto; }
      #slack { white-space: pre-wrap; } #prompt { height: 44px; } #prompt p { margin: 0; }
      #prompt .placeholder::before { content: attr(data-placeholder); color: #999; float: left; height: 0; pointer-events: none; }
    </style></head><body>
      <h4>Chrome textarea</h4><textarea id=textarea></textarea>
      <h4>Chrome contenteditable</h4><div id=editable contenteditable=true role=textbox aria-multiline=true></div>
      <h4>Chrome rich editor, with a placeholder drawn in CSS (ProseMirror: ChatGPT, Codex)</h4>
      <div id=prompt class=ProseMirror contenteditable=true role=textbox aria-multiline=true></div>
      <button id=send onclick="send('editable')"><span>Send</span></button>
      <h4>Chrome chat editor (Quill: Slack): mentions and emoji are objects, spaces become no-break, a paste lands late</h4>
      <div id=slack class=ql-editor contenteditable=true role=textbox aria-multiline=true><p><br></p></div>
      <script>
        const el = (f) => document.getElementById(f);
        // The Send button on screen (points, top-left of the main screen), for the hit test.
        const btn = () => { const r = el("send").getBoundingClientRect(); return [screenX + r.left, screenY + (outerHeight - innerHeight) + r.top, r.width, r.height].map(Math.round).join(","); };
        const told = (n) => n.nodeType === 3 ? n.data : n.alt ?? [...n.childNodes].map(told).join("");
        const text = (f) => f === "textarea" ? el(f).value : f === "slack" ? [...el(f).children].map(told).join("\\n") : f === "prompt" ? [...el(f).children].map((p) => p.textContent).join("\\n") : el(f).innerText;
        // As ProseMirror does: an empty editor keeps one paragraph, marked while it shows the placeholder.
        const emptyPrompt = () => { el("prompt").innerHTML = '<p class=placeholder data-placeholder="Ask for informations"><br class=ProseMirror-trailingBreak></p>'; };
        el("prompt").addEventListener("input", () => { if (text("prompt").trim()) el("prompt").querySelectorAll(".placeholder").forEach((p) => p.classList.remove("placeholder")); else emptyPrompt(); });
        // A paragraph per pasted line.
        el("prompt").addEventListener("paste", (e) => {
          e.preventDefault();
          e.clipboardData.getData("text/plain").split(/\\r?\\n/).forEach((line, n) => { if (n) document.execCommand("insertParagraph"); document.execCommand("insertText", false, line); });
        });
        emptyPrompt();
        // As Slack does: "@Ana" and ":tada:" turn into objects once typed, and the space after them can't break.
        el("slack").addEventListener("input", () => {
          const n = getSelection().anchorNode;
          if (n?.nodeType !== 3) return;
          const m = /(@Ana|:tada:)\\s$/.exec(n.data);
          if (!m) return;
          const o = document.createElement(m[1] === "@Ana" ? "span" : "img");
          if (m[1] === "@Ana") { o.textContent = "@Ana"; o.contentEditable = "false"; o.style.background = "#e8f0fe"; }
          else { o.alt = ":tada:"; o.width = o.height = 16; o.src = "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7"; }
          const rest = document.createTextNode(String.fromCharCode(160));
          n.data = n.data.slice(0, m.index);
          n.after(o, rest);
          getSelection().collapse(rest, 1);
        });
        el("slack").addEventListener("paste", (e) => { e.preventDefault(); const t = e.clipboardData.getData("text/plain"); setTimeout(() => {
          document.execCommand("insertText", false, t);
          // Drawn again from its own model, where a space is a space.
          const w = document.createTreeWalker(el("slack"), NodeFilter.SHOW_TEXT);
          while (w.nextNode()) if (/\\xa0/.test(w.currentNode.data)) w.currentNode.data = w.currentNode.data.replace(/\\xa0/g, " ");
        }, 250); });
        // A message with what its text alone doesn't tell (Quill's shapes): a link, mentions with an invisible character on
        // each side, an empty line; `t` is its last line.
        function note(t) {
          const at = (n) => `\\ufeff<span class=mention contenteditable=false>@${n}</span>\\ufeff`, s = el("slack");
          s.innerHTML = `<p><a href="https://example.com/doc?a=b">https://example.com/doc?a=b</a></p><p>${at("Ana Lima")} ${at("Rui Costa")} </p><p><br></p><p></p>`;
          s.lastChild.textContent = t; s.focus(); getSelection().selectAllChildren(s.lastChild); getSelection().collapseToEnd();
        }
        const kept = () => ["a", ".mention", "p"].map((q) => el("slack").querySelectorAll(q).length).join();
        function clear(f) { if (f === "slack") el(f).innerHTML = "<p><br></p>"; else if (f === "prompt") emptyPrompt(); else if (f === "textarea") el(f).value = ""; else el(f).innerHTML = ""; }
        function send(f) {
          const t = text(f);
          if (t.trim()) fetch(`/chrome/sent?f=${f}&text=${encodeURIComponent(t)}`);
          clear(f);
        }
        for (const f of ["textarea", "editable", "prompt", "slack"]) el(f).addEventListener("keydown", (e) => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); send(f); } });
        async function typeInto(f, t) { el(f).focus(); for (const ch of t) { document.execCommand("insertText", false, ch); await new Promise((r) => setTimeout(r, 15)); } }
        async function loop() {
          for (;;) {
            try {
              const c = await (await fetch("/chrome/next")).json();
              if (c.cmd === "focus") el(c.f).focus();
              else if (c.cmd === "type" && c.f === "slack" && c.text.startsWith("note:")) note(c.text.slice(5));
              else if (c.cmd === "type") await typeInto(c.f, c.text);
              else if (c.cmd === "enter") send(c.f);
              else if (c.cmd === "reset") for (const f of ["textarea", "editable", "prompt", "slack"]) clear(f);
              const active = document.hasFocus() ? (document.activeElement?.id ?? "") : "";
              await fetch(`/chrome/report?textarea=${encodeURIComponent(text("textarea"))}&editable=${encodeURIComponent(text("editable"))}&prompt=${encodeURIComponent(text("prompt"))}&slack=${encodeURIComponent(text("slack"))}&kept=${kept()}&active=${active}&btn=${btn()}`);
            } catch {}
            await new Promise((r) => setTimeout(r, 120));
          }
        }
        loop();
      </script></body></html>
    """

    /// Which field has the keyboard: "native", "textarea", "editable", or "" (none).
    func active(_ done: @escaping (String) -> Void) {
        guard NSApp.isActive, window.isKeyWindow else { return done("") }
        if window.firstResponder === native { return done("native") }
        web.evaluateJavaScript("document.hasFocus() ? (document.activeElement?.id ?? '') : ''") { v, _ in done((v as? String) ?? "") }
    }

    // A minimal HTTP door: one request per connection, GET only.
    func serve() {
        listener = try? NWListener(using: .tcp, on: 41717)
        listener?.newConnectionHandler = { [weak self] conn in
            conn.start(queue: .main)
            conn.receive(minimumIncompleteLength: 1, maximumLength: 8192) { data, _, _, _ in
                guard let self, let data, let req = String(data: data, encoding: .utf8),
                      let line = req.split(separator: "\r\n").first else { conn.cancel(); return }
                let parts = line.split(separator: " ")
                let url = URLComponents(string: parts.count > 1 ? String(parts[1]) : "/")
                let f = url?.queryItems?.first(where: { $0.name == "f" })?.value ?? "native"
                let reply: (Any) -> Void = { body in
                    let json = (try? JSONSerialization.data(withJSONObject: body, options: [.fragmentsAllowed])) ?? Data()
                    let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: \(json.count)\r\nConnection: close\r\n\r\n"
                    conn.send(content: head.data(using: .utf8)! + json, completion: .contentProcessed { _ in conn.cancel() })
                }
                let item = { (n: String) in url?.queryItems?.first(where: { $0.name == n })?.value ?? "" }
                let path = url?.path ?? "/"
                // chrome-textarea / chrome-editable: the fields of the Chrome page.
                if f.hasPrefix("chrome-") && ["/focus", "/type", "/enter", "/text", "/active"].contains(path) {
                    let field = String(f.dropFirst(7))
                    switch path {
                    case "/text": reply(self.chromeState[field] ?? "")
                    case "/active": reply(self.chromeState["active"].map { $0.isEmpty ? "" : "chrome-" + $0 } ?? "")
                    default: self.chromeQueue.append(["cmd": String(path.dropFirst()), "f": field, "text": item("text")]); reply("ok")
                    }
                    return
                }
                switch path {
                case "/page":
                    let body = self.chromePage.data(using: .utf8)!
                    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: \(body.count)\r\nConnection: close\r\n\r\n"
                    conn.send(content: head.data(using: .utf8)! + body, completion: .contentProcessed { _ in conn.cancel() })
                case "/chrome/open": reply(self.openChrome())
                case "/chrome/kept": reply(self.chromeState["kept"] ?? "")
                case "/chrome/close": self.chrome?.terminate(); self.chrome = nil; reply("ok")
                case "/chrome/next": reply(self.chromeQueue.isEmpty ? [:] : self.chromeQueue.removeFirst())
                case "/chrome/report":
                    for k in ["textarea", "editable", "prompt", "slack", "kept", "active", "btn"] { self.chromeState[k] = item(k) }
                    reply("ok")
                case "/chrome/sent": self.log("chrome-" + item("f"), item("text")); reply("ok")
                case "/focus": self.focus(f); reply("ok")
                case "/text": self.text(f) { reply($0) }
                case "/active": self.active { reply($0) }
                case "/type":
                    let text = url?.queryItems?.first(where: { $0.name == "text" })?.value ?? ""
                    self.type(f, text) { reply("ok") }
                case "/enter": self.enter(f); reply("ok")
                case "/send-button":
                    if f == "chrome" {
                        let v = (self.chromeState["btn"] ?? "").split(separator: ",").compactMap { Double($0) }
                        reply(v.count == 4 ? ["x": v[0], "y": v[1], "w": v[2], "h": v[3]] : [:])
                    } else if f == "web" {
                        self.webSendButtonFrame { reply($0) }
                    } else { reply(self.sendButtonFrame()) }
                case "/move":
                    // to=bottom: the window's bottom on its screen's bottom (above the Dock); to=top: under the menu bar.
                    if let scr = self.window.screen ?? NSScreen.main {
                        let v = scr.visibleFrame
                        let to = url?.queryItems?.first(where: { $0.name == "to" })?.value ?? "top"
                        // bottom: the native field (top of the window) ~60 pt above the screen's end; the rest of the
                        // window hangs below it.
                        let y = to == "bottom" ? v.minY + 90 - self.window.frame.height : v.maxY - self.window.frame.height
                        self.window.setFrameOrigin(NSPoint(x: v.minX + 80, y: y))
                    }
                    reply("ok")
                case "/sent": reply(self.sent)
                case "/talk":
                    // A conversation above the web fields, as a chat app has.
                    let t = String(data: try! JSONSerialization.data(withJSONObject: item("text"), options: [.fragmentsAllowed]), encoding: .utf8)!
                    self.web.evaluateJavaScript("document.getElementById('talk').innerText = \(t)")
                    reply("ok")
                case "/reset":
                    self.sent = []; self.native.string = ""
                    self.chromeQueue.append(["cmd": "reset", "f": "", "text": ""])
                    self.web.evaluateJavaScript("document.getElementById('textarea').value='';document.getElementById('editable').innerHTML=''")
                    reply("ok")
                default: reply("unknown")
                }
            }
        }
        listener?.start(queue: .main)
    }
}

let app = NSApplication.shared
let lab = Lab()
app.delegate = lab
app.setActivationPolicy(.regular)
app.run()
