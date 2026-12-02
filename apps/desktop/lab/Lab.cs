// InMargin Lab for Windows: the reference target of the end-to-end tests there, with the same door as the Mac's
// (lab/Lab.swift), so scripts/e2e.ts drives both. One window with the kinds of text field Windows apps have: a classic
// Edit control (Notepad's, a dialog's) and a RichEdit (WordPad's, many chat apps'), and a Send button; Enter sends,
// like a chat app. The web fields are a Chrome of its own the lab opens on its /page.
//   GET /focus?f=native|rich   GET /active   GET /type?f=…&text=…   GET /enter?f=…   GET /text?f=…   GET /sent   GET /reset
//   GET /send-button?f=native|chrome   GET /move?to=top|bottom   GET /chrome/open   GET /chrome/close
// Coordinates are logical pixels (the app's): the lab is DPI-unaware on purpose, so Windows hands it a scaled space
// (and the app meets an app whose UI Automation rects come scaled, as old apps' do).
// Build: csc /target:winexe /out:inmargin-lab.exe /r:System.Web.Extensions.dll Lab.cs (scripts/win.sh lab)
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows.Forms;

class ChatBox : TextBox {
    public Action Send;
    protected override bool IsInputKey(Keys k) { return k == Keys.Enter || base.IsInputKey(k); }
    protected override void OnKeyDown(KeyEventArgs e) {
        if (e.KeyCode == Keys.Enter && !e.Shift) { e.SuppressKeyPress = true; Send(); return; }
        base.OnKeyDown(e);
    }
}

class ChatRich : RichTextBox {
    public Action Send;
    protected override void OnKeyDown(KeyEventArgs e) {
        if (e.KeyCode == Keys.Enter && !e.Shift) { e.SuppressKeyPress = true; Send(); return; }
        base.OnKeyDown(e);
    }
}

class Lab : Form {
    ChatBox native;
    ChatRich rich;
    Button sendButton;
    List<Dictionary<string, string>> sent = new List<Dictionary<string, string>>();
    Process chrome;
    Queue<Dictionary<string, string>> chromeQueue = new Queue<Dictionary<string, string>>();
    Dictionary<string, string> chromeState = new Dictionary<string, string>();
    JavaScriptSerializer json = new JavaScriptSerializer();
    string lastActive = "native";

    const string Page = @"<!doctype html><html><head><meta charset=utf-8><title>InMargin Lab (Chrome)</title><style>
  body { font: 14px system-ui; margin: 12px; color: #1c2024; }
  h4 { margin: 10px 0 4px; font-size: 11px; color: #60646c; }
  textarea, [contenteditable] { box-sizing: border-box; width: 100%; height: 70px; font: 14px system-ui; padding: 8px;
    border: 1px solid #d0d1d6; border-radius: 8px; outline: none; resize: none; overflow: auto; }
</style></head><body>
  <h4>Chrome textarea</h4><textarea id=textarea></textarea>
  <h4>Chrome contenteditable</h4><div id=editable contenteditable=true role=textbox aria-multiline=true></div>
  <button id=send onclick=""send('editable')""><span>Send</span></button>
  <script>
    const el = (f) => document.getElementById(f);
    const btn = () => { const r = el('send').getBoundingClientRect(); return [screenX + r.left, screenY + (outerHeight - innerHeight) + r.top, r.width, r.height].map(Math.round).join(','); };
    const text = (f) => f === 'textarea' ? el(f).value : el(f).innerText;
    function send(f) {
      const t = text(f);
      if (t.trim()) fetch(`/chrome/sent?f=${f}&text=${encodeURIComponent(t)}`);
      if (f === 'textarea') el(f).value = ''; else el(f).innerHTML = '';
    }
    for (const f of ['textarea', 'editable']) el(f).addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); send(f); } });
    async function typeInto(f, t) { el(f).focus(); for (const ch of t) { document.execCommand('insertText', false, ch); await new Promise((r) => setTimeout(r, 15)); } }
    async function loop() {
      for (;;) {
        try {
          const c = await (await fetch('/chrome/next')).json();
          if (c.cmd === 'focus') el(c.f).focus();
          else if (c.cmd === 'type') await typeInto(c.f, c.text);
          else if (c.cmd === 'enter') send(c.f);
          else if (c.cmd === 'reset') { el('textarea').value = ''; el('editable').innerHTML = ''; }
          const active = document.hasFocus() ? (document.activeElement?.id ?? '') : '';
          await fetch(`/chrome/report?textarea=${encodeURIComponent(text('textarea'))}&editable=${encodeURIComponent(text('editable'))}&active=${active}&btn=${btn()}`);
        } catch {}
        await new Promise((r) => setTimeout(r, 120));
      }
    }
    loop();
  </script></body></html>";

    Lab() {
        Text = "InMargin Lab";
        FormBorderStyle = FormBorderStyle.FixedSingle;
        MaximizeBox = false;
        ClientSize = new Size(560, 260);
        StartPosition = FormStartPosition.Manual;
        Location = new Point(200, 120);
        Font = new Font("Segoe UI", 9f);
        Controls.Add(new Label { Text = "NATIVE (Edit)", Location = new Point(12, 8), AutoSize = true, ForeColor = Color.DimGray });
        native = new ChatBox { Multiline = true, Location = new Point(12, 28), Size = new Size(456, 76), Font = new Font("Segoe UI", 10.5f), ScrollBars = ScrollBars.Vertical };
        native.Send = () => SendField("native");
        Controls.Add(native);
        // A Send button, as chat apps have: sending with the mouse, not Return.
        sendButton = new Button { Text = "Send", Location = new Point(476, 48), Size = new Size(72, 32) };
        sendButton.Click += (s, e) => SendField(lastActive == "rich" ? "rich" : "native");
        Controls.Add(sendButton);
        Controls.Add(new Label { Text = "RICH (RichEdit)", Location = new Point(12, 120), AutoSize = true, ForeColor = Color.DimGray });
        rich = new ChatRich { Location = new Point(12, 140), Size = new Size(456, 76), Font = new Font("Segoe UI", 10.5f), DetectUrls = false };
        rich.Send = () => SendField("rich");
        Controls.Add(rich);
        native.GotFocus += (s, e) => lastActive = "native";
        rich.GotFocus += (s, e) => lastActive = "rich";
        FormClosed += (s, e) => { try { if (chrome != null && !chrome.HasExited) chrome.Kill(); } catch { } };
        new Thread(Serve) { IsBackground = true }.Start();
    }

    TextBoxBase Field(string f) { return f == "rich" ? (TextBoxBase)rich : native; }

    void Log(string field, string text) { sent.Add(new Dictionary<string, string> { { "field", field }, { "text", text } }); }

    void SendField(string f) {
        var box = Field(f);
        var t = box.Text.Replace("\r\n", "\n").Replace('\r', '\n');
        if (t.Trim().Length > 0) Log(f, t);
        box.Text = "";
    }

    string Active() {
        if (Form.ActiveForm != this) return "";
        if (ActiveControl == native) return "native";
        if (ActiveControl == rich) return "rich";
        return "";
    }

    void FocusField(string f) {
        if (WindowState == FormWindowState.Minimized) WindowState = FormWindowState.Normal;
        Activate();
        Field(f).Focus();
    }

    /// Types into a field through its own input path (the control's selection), a character every 15 ms, as typing
    /// would. No keyboard events: nothing can land in another app.
    void Type(string f, string text) {
        var box = Field(f);
        foreach (var ch in text) {
            Invoke((Action)(() => { box.SelectedText = ch == '\n' ? Environment.NewLine : ch.ToString(); }));
            Thread.Sleep(15);
        }
    }

    Dictionary<string, object> Frame(Control c) {
        var r = c.RectangleToScreen(c.ClientRectangle);
        if (c is Button) r = c.Parent.RectangleToScreen(c.Bounds);
        return new Dictionary<string, object> { { "x", (double)r.X }, { "y", (double)r.Y }, { "w", (double)r.Width }, { "h", (double)r.Height } };
    }

    int OpenChrome() {
        if (chrome != null && !chrome.HasExited) return chrome.Id;
        string[] places = {
            Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles) + @"\Google\Chrome\Application\chrome.exe",
            Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86) + @"\Google\Chrome\Application\chrome.exe",
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData) + @"\Google\Chrome\Application\chrome.exe",
        };
        string exe = Array.Find(places, File.Exists);
        if (exe == null) return 0;
        var dir = Path.Combine(Path.GetTempPath(), "inmargin-lab-chrome");
        chrome = Process.Start(exe, "--user-data-dir=\"" + dir + "\" --no-first-run --no-default-browser-check --hide-crash-restore-bubble --disable-backgrounding-occluded-windows --disable-renderer-backgrounding --disable-background-timer-throttling --disable-features=Translate " +
            "--window-size=620,420 --window-position=240,160 --new-window http://127.0.0.1:41717/page");
        return chrome.Id;
    }

    // A minimal HTTP door: one request per connection, GET only.
    void Serve() {
        var l = new TcpListener(IPAddress.Loopback, 41717);
        l.Start();
        for (;;) {
            var c = l.AcceptTcpClient();
            ThreadPool.QueueUserWorkItem(_ => { try { Respond(c); } catch { } finally { c.Close(); } });
        }
    }

    void Respond(TcpClient c) {
        var s = c.GetStream();
        var buf = new byte[16384];
        int n = s.Read(buf, 0, buf.Length);
        var line = Encoding.UTF8.GetString(buf, 0, n).Split(new[] { "\r\n" }, StringSplitOptions.None)[0];
        var parts = line.Split(' ');
        var uri = new Uri("http://127.0.0.1" + (parts.Length > 1 ? parts[1] : "/"));
        var q = new Dictionary<string, string>();
        foreach (var kv in uri.Query.TrimStart('?').Split('&')) {
            if (kv.Length == 0) continue;
            int i = kv.IndexOf('=');
            q[Uri.UnescapeDataString(i < 0 ? kv : kv.Substring(0, i))] = i < 0 ? "" : Uri.UnescapeDataString(kv.Substring(i + 1).Replace('+', ' '));
        }
        Func<string, string> item = k => q.ContainsKey(k) ? q[k] : "";
        string f = item("f"); if (f == "") f = "native";
        string path = uri.AbsolutePath;
        object reply = "ok";
        string html = null;

        if (f.StartsWith("chrome-") && Array.IndexOf(new[] { "/focus", "/type", "/enter", "/text", "/active" }, path) >= 0) {
            var field = f.Substring(7);
            lock (chromeState) {
                if (path == "/text") reply = chromeState.ContainsKey(field) ? chromeState[field] : "";
                else if (path == "/active") reply = chromeState.ContainsKey("active") && chromeState["active"] != "" ? "chrome-" + chromeState["active"] : "";
                else chromeQueue.Enqueue(new Dictionary<string, string> { { "cmd", path.Substring(1) }, { "f", field }, { "text", item("text") } });
            }
        } else switch (path) {
            case "/page": html = Page; break;
            case "/chrome/open": reply = (int)Invoke((Func<int>)OpenChrome); break;
            case "/chrome/close": Invoke((Action)(() => { try { if (chrome != null && !chrome.HasExited) chrome.Kill(); } catch { } chrome = null; })); break;
            case "/chrome/next": lock (chromeState) reply = chromeQueue.Count == 0 ? new Dictionary<string, string>() : chromeQueue.Dequeue(); break;
            case "/chrome/report": lock (chromeState) foreach (var k in new[] { "textarea", "editable", "active", "btn" }) chromeState[k] = item(k); break;
            case "/chrome/sent": lock (sent) Log("chrome-" + item("f"), item("text")); break;
            case "/focus": Invoke((Action)(() => FocusField(f))); break;
            case "/text": reply = (string)Invoke((Func<string>)(() => Field(f).Text.Replace("\r\n", "\n").Replace('\r', '\n'))); break;
            case "/active": reply = (string)Invoke((Func<string>)Active); break;
            case "/type": Type(f, item("text")); break;
            case "/enter": Invoke((Action)(() => SendField(f))); break;
            case "/send-button":
                if (f == "chrome") {
                    string b; lock (chromeState) b = chromeState.ContainsKey("btn") ? chromeState["btn"] : "";
                    var v = Array.ConvertAll(b.Split(new[] { ',' }, StringSplitOptions.RemoveEmptyEntries), double.Parse);
                    reply = v.Length == 4 ? new Dictionary<string, object> { { "x", v[0] }, { "y", v[1] }, { "w", v[2] }, { "h", v[3] } } : new Dictionary<string, object>();
                } else if (f == "web") {
                    reply = new Dictionary<string, object>();
                } else reply = Invoke((Func<Dictionary<string, object>>)(() => Frame(sendButton)));
                break;
            case "/move":
                Invoke((Action)(() => {
                    var wa = Screen.FromControl(this).WorkingArea;
                    // bottom: the native field ~30 px above the taskbar; the rest of the window hangs below it.
                    int y = item("to") == "bottom" ? wa.Bottom - 30 - PointToScreen(native.Location).Y + Top - native.Height : wa.Top;
                    Location = new Point(wa.Left + 80, y);
                }));
                break;
            case "/sent": lock (sent) reply = sent.ToArray(); break;
            case "/reset":
                Invoke((Action)(() => { lock (sent) sent.Clear(); native.Text = ""; rich.Text = ""; }));
                lock (chromeState) chromeQueue.Enqueue(new Dictionary<string, string> { { "cmd", "reset" }, { "f", "" }, { "text", "" } });
                break;
            default: reply = "unknown"; break;
        }
        var body = Encoding.UTF8.GetBytes(html ?? json.Serialize(reply));
        var head = Encoding.ASCII.GetBytes("HTTP/1.1 200 OK\r\nContent-Type: " + (html != null ? "text/html; charset=utf-8" : "application/json") +
            "\r\nContent-Length: " + body.Length + "\r\nConnection: close\r\n\r\n");
        s.Write(head, 0, head.Length);
        s.Write(body, 0, body.Length);
    }

    [STAThread]
    static void Main() {
        Application.EnableVisualStyles();
        Application.Run(new Lab());
    }
}
