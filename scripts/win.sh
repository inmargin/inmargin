#!/usr/bin/env bash
# The Windows test host (WIN=user@host in .env.local; OpenSSH with PowerShell as its shell): sync the desktop app, build
# it, run it on the signed-in desktop, tunnel its test door here.
#   scripts/win.sh setup     once: Rust (MSVC) and the Visual Studio C++ build tools, from their official installers
#   scripts/win.sh sync      copy apps/desktop to C:\inmargin\apps\desktop
#   scripts/win.sh build     sync + cargo build (a dev build, "inmargin Dev", test door on 127.0.0.1:41718)
#   scripts/win.sh run       (re)start the dev build on the desktop of the user signed in at the console
#   scripts/win.sh lab       sync + build the lab (lab/Lab.cs, with the .NET Framework's own compiler) and open it
#   scripts/win.sh open <cmd>  start a program on that desktop (notepad.exe; chrome.exe <url>…)
#   scripts/win.sh tunnel    forward the app's door to 127.0.0.1:41728 here, in the background
#   scripts/win.sh shot [file]  a screenshot of that desktop, copied here
#   scripts/win.sh logs      the dev build's output
#   scripts/win.sh ps <script>  run PowerShell there
#   scripts/win.sh e2e       tunnel + bun scripts/e2e.ts against the Windows lab (backend must be up: scripts/dev.sh up)
#
# Programs started over SSH can't see the desktop (another session): `run` and `open` go through a scheduled task
# that runs in the console user's session ("\inmargin\" in Task Scheduler). Nothing there is sent keyboard input by
# the tests: they type through the app's door, which posts to one window.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
from_files() { { cat "$ROOT/.env.development" "$ROOT/.env" "$ROOT/.env.local" 2>/dev/null || true; } | sed -n "s/^$1=//p" | tail -1; }
[ -z "${WIN:-}" ] && WIN=$(from_files WIN)
: "${WIN:?set WIN=user@host (the Windows test host) in .env.local}"
HOST=${DEV_HOST:-$(from_files DEV_HOST)}
DIR='C:\inmargin'
PORT=41728
LABPORT=41727

# PowerShell over SSH: as -EncodedCommand (inline -Command gets mangled), every stream back as text.
ps() {
  local s="\$ProgressPreference='SilentlyContinue'; & { $1
} *>&1 | Out-String -Width 220"
  ssh -o BatchMode=yes -o ConnectTimeout=10 "$WIN" \
    "powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand $(printf '%s' "$s" | iconv -t UTF-16LE | base64 -w0)" \
    2>&1 | grep -v '^#< CLIXML\|<Objs Version' | tr -d '\r'
}

# Starts a command on the console user's desktop (hidden PowerShell around it).
task() {
  ps "
\$a = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument '-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -Command \"$1\"'
\$p = New-ScheduledTaskPrincipal -UserId ([Security.Principal.WindowsIdentity]::GetCurrent().Name) -LogonType Interactive -RunLevel Limited
\$s = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero)
Register-ScheduledTask -TaskName '$2' -TaskPath '\\inmargin\\' -Action \$a -Principal \$p -Settings \$s -Force | Out-Null
Start-ScheduledTask -TaskName '$2' -TaskPath '\\inmargin\\'"
}

sync() {
  local t; t=$(mktemp -d)
  tar czf "$t/desktop.tgz" -C "$ROOT/apps" --exclude=target --exclude=node_modules --exclude=desktop/src-tauri/gen desktop
  scp -q "$t/desktop.tgz" "$WIN:inmargin-desktop.tgz" && rm -rf "$t"
  ps "New-Item -ItemType Directory -Force $DIR\\apps | Out-Null; tar -xzf \$HOME\\inmargin-desktop.tgz -C $DIR\\apps"
}

case "${1:-}" in
  setup)
    ps "
\$d = \"\$env:TEMP\\inmargin-setup\"; New-Item -ItemType Directory -Force \$d | Out-Null
if (-not (Test-Path \"\${env:ProgramFiles(x86)}\\Microsoft Visual Studio\\2022\\BuildTools\\VC\\Tools\\MSVC\")) {
  Invoke-WebRequest https://aka.ms/vs/17/release/vs_buildtools.exe -OutFile \"\$d\\vs_buildtools.exe\"
  Start-Process \"\$d\\vs_buildtools.exe\" -ArgumentList '--quiet --wait --norestart --nocache --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended' -Wait
}
if (-not (Test-Path \"\$HOME\\.cargo\\bin\\cargo.exe\")) {
  Invoke-WebRequest https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe -OutFile \"\$d\\rustup-init.exe\"
  & \"\$d\\rustup-init.exe\" -y --default-toolchain stable --profile minimal
}
& \"\$HOME\\.cargo\\bin\\cargo.exe\" --version" ;;
  sync) sync ;;
  build)
    sync
    ps "
\$env:Path = \"\$HOME\\.cargo\\bin;\" + \$env:Path
\$env:INMARGIN_APP = 'inmargin Dev'; \$env:INMARGIN_API_URL = 'http://$HOST:41711'; \$env:INMARGIN_AUTH_URL = 'http://$HOST:41710'
Get-Process inmargin -ErrorAction SilentlyContinue | Stop-Process -Force
cd $DIR\\apps\\desktop
cargo build -p inmargin 2>&1 | Out-File -Encoding utf8 $DIR\\build.log
if (\$LASTEXITCODE) { Get-Content $DIR\\build.log | Select-String -Pattern '^error' -Context 0,12 | Select-Object -First 8; exit 1 }
Get-Content $DIR\\build.log -Tail 1" ;;
  run)
    ps "Get-Process inmargin -ErrorAction SilentlyContinue | Stop-Process -Force" >/dev/null
    task "& $DIR\\apps\\desktop\\target\\debug\\inmargin.exe *> $DIR\\app.log" inmargin-dev
    sleep 4; ps "Get-Process inmargin | Select-Object Id,SessionId | Format-Table -AutoSize" ;;
  lab)
    sync
    ps "Get-Process inmargin-lab -ErrorAction SilentlyContinue | Stop-Process -Force
cd $DIR\apps\desktop\lab
& \"\$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe\" /nologo /target:winexe /out:inmargin-lab.exe /r:System.Web.Extensions.dll Lab.cs"
    task "& $DIR\apps\desktop\lab\inmargin-lab.exe" inmargin-lab
    sleep 3; ps "Get-Process inmargin-lab | Select-Object Id,SessionId | Format-Table -AutoSize" ;;
  open) shift; task "Start-Process $1 $([ $# -gt 1 ] && printf -- "-ArgumentList '%s'" "${*:2}")" "open-$(n=${1##*\\}; n=${n##*/}; echo "${n%.exe}")" ;;
  tunnel)
    curl -s -m 2 "http://127.0.0.1:$PORT/state" >/dev/null || ssh -fN -o ExitOnForwardFailure=yes -L "$PORT:127.0.0.1:41718" -L "$LABPORT:127.0.0.1:41717" "$WIN"
    echo "▶ tunnel: 127.0.0.1:$PORT (app), 127.0.0.1:$LABPORT (lab)" ;;
  shot)
    out=${2:-/tmp/inmargin-win.png}
    ps "Remove-Item $DIR\\shot.png -ErrorAction SilentlyContinue" >/dev/null
    if curl -s -m 2 "http://127.0.0.1:$PORT/state" >/dev/null; then
      curl -s -XPOST "http://127.0.0.1:$PORT/screenshot" -d "{\"path\":\"C:\\\\inmargin\\\\shot.png\"}" >/dev/null
    else
      # No dev app to ask: a DPI-aware capture of its own, on the desktop (a release build has no test door).
      ps "Set-Content $DIR\\shot.ps1 -Value @'
Add-Type -MemberDefinition '[DllImport(\"user32.dll\")] public static extern bool SetProcessDPIAware();' -Name U -Namespace W
[W.U]::SetProcessDPIAware() | Out-Null
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
\$b = [System.Windows.Forms.SystemInformation]::VirtualScreen
\$i = New-Object System.Drawing.Bitmap \$b.Width,\$b.Height
[System.Drawing.Graphics]::FromImage(\$i).CopyFromScreen(\$b.Location, [System.Drawing.Point]::Empty, \$b.Size)
\$i.Save('$DIR\\shot.png')
'@" >/dev/null
      task "& $DIR\\shot.ps1" shot >/dev/null; sleep 5
    fi
    scp -q "$WIN:C:/inmargin/shot.png" "$out" && echo "$out" ;;
  logs) ps "Get-Content $DIR\\app.log -Tail 80" ;;
  ps) shift; ps "$*" ;;
  e2e) "$0" tunnel >/dev/null; shift; cd "$ROOT" && APP_DOOR="http://127.0.0.1:$PORT" LAB_DOOR="http://127.0.0.1:$LABPORT" \
    LAB_APP=inmargin-lab.exe CHROME_APP=chrome.exe LAB_FIELDS="native rich chrome-textarea chrome-editable" TARGET=windows bun scripts/e2e.ts "$@" ;;
  *) sed -n '2,13p' "$0"; exit 1 ;;
esac
