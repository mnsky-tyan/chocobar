#!/usr/bin/env bash
set -euo pipefail

# Tracked Xvfb smoke & behaviour suite for the unified Slint Linux build.
# Usage: bash slint/tests/behaviour.sh [path/to/chocobar-slint]
# Optional env:
#   CHOCOBAR_TEST_OUT=/dir   Save PNG captures (requires python3-pil).
#   CHOCOBAR_TEST_FONT=...   Override bar.fontFamily (default: Segoe Print).
#   CHOCOBAR_TEST_DISPLAY=:98 Override Xvfb display number.
#   CHOCOBAR_TEST_FONT_DIR=... Optional font dir symlinked into test HOME/.local/share/fonts.

BIN="${1:-$(cd "$(dirname "$0")/.." && pwd)/target/release/chocobar-slint}"
[ -x "$BIN" ] || { echo "FAIL: binary not executable: $BIN"; exit 1; }

DISP="${CHOCOBAR_TEST_DISPLAY:-:98}"
FONT="${CHOCOBAR_TEST_FONT:-Segoe Print}"
OUT_DIR="${CHOCOBAR_TEST_OUT:-}"
if [ -n "$OUT_DIR" ]; then
  mkdir -p "$OUT_DIR"
fi

WORK=$(mktemp -d "${TMPDIR:-/tmp}/cb-slint-beh.XXXXXX")
mkdir -p "$WORK/home/.wizbar" "$WORK/home/store/pi" "$WORK/home/store/zai" "$WORK/home/store/opencode"
if [ -n "${CHOCOBAR_TEST_FONT_DIR:-}" ] && [ -d "$CHOCOBAR_TEST_FONT_DIR" ]; then
  mkdir -p "$WORK/home/.local/share"
  ln -s "$CHOCOBAR_TEST_FONT_DIR" "$WORK/home/.local/share/fonts"
fi

# Seed synthetic 15-model JSONL store:
#   d == 2: sparse (1 app, 2 models) to test shrinking
#   d == 3: empty (0 records) to test empty-day shrink + full restore
python3 - "$WORK/home/store" <<'PY'
import json, os, sys, time
root = sys.argv[1]
now = int(time.time())
apps_models = [
    ("pi", ["step-5-preview", "gemini-3.8-flash", "claude-opus-4.5", "o3-mini"]),
    ("zai", ["GLM-5.3-Flash", "GLM-5.3", "glm-4.9-air", "glm-4.5-flash"]),
    ("opencode", ["qwen-3.6-coder", "deepseek-v3.2", "hy3-free", "mimo-v2", "kimi-k2", "llama-4-scout", "mistral-large"]),
]
for app, models in apps_models:
    with open(os.path.join(root, app, "session.jsonl"), "w", encoding="utf-8") as f:
        for d in range(0, 120):
            if d == 3:
                continue
            if d == 2 and app != "pi":
                continue
            if d > 28 and (d % 3 == 0):
                continue
            mult = 1.0 if d > 18 else (2.4 if d > 6 else 4.2)
            for mi, mdl in enumerate(models):
                if d == 2 and mi >= 2:
                    continue
                base = int((12_000_000 // (mi + 1)) * mult)
                if d == 0 and app == "pi" and mi == 0:
                    base = 180_000_000
                rec = {
                    "type": "message",
                    "message": {
                        "role": "assistant",
                        "model": mdl,
                        "usage": {
                            "input": base,
                            "output": base // 6,
                            "cacheRead": base * 3,
                            "cacheWrite": 0,
                        },
                    },
                    "timestamp": (now - d * 86400 - mi * 60) * 1000,
                }
                f.write(json.dumps(rec) + "\n")
PY

PORT_FILE="$WORK/port.txt"
python3 - "$PORT_FILE" <<'PY' &
import http.server, json, socketserver, sys, time
now = int(time.time())
def iso(dt):
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(now + dt))
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/chatgpt":
            body = {"data": {
                "five_hour": {"used": 0, "total": 100, "reset": iso(4 * 3600 + 59 * 60)},
                "week": {"used": 18, "total": 100, "reset": iso(6 * 86400 + 7 * 3600)},
            }}
        elif self.path == "/zai":
            body = {"data": {
                "five_hour": {"used": 1212, "total": 2000, "reset": iso(23 * 60)},
                "week": {"used": 1200, "total": 10000, "reset": iso(6 * 86400 + 19 * 3600)},
            }}
        elif self.path == "/ag":
            body = {"data": {
                "g5": {"used": 0, "total": 100, "reset": iso(4 * 3600 + 12 * 60)},
                "gw": {"used": 35, "total": 100, "reset": iso(4 * 86400 + 3 * 3600)},
                "c5": {"used": 95, "total": 100, "reset": iso(1 * 3600 + 5 * 60)},
                "cw": {"used": 20, "total": 100, "reset": iso(5 * 86400)},
            }}
        elif self.path == "/capped":
            body = {"data": {
                "five_hour": {"used": 100, "total": 100, "reset": iso(55 * 60)},
            }}
        else:
            body = {"data": {}}
        data = json.dumps(body).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)
    def log_message(self, *args):
        pass
class FastHTTP(socketserver.TCPServer):
    allow_reuse_address = True
srv = FastHTTP(("127.0.0.1", 0), H)
with open(sys.argv[1], "w", encoding="utf-8") as f:
    f.write(str(srv.server_address[1]))
srv.serve_forever()
PY
MOCK_PID=$!

for _ in $(seq 1 50); do [ -s "$PORT_FILE" ] && break; sleep 0.1; done
[ -s "$PORT_FILE" ] || { echo "FAIL: mock server did not bind"; exit 1; }
PORT=$(cat "$PORT_FILE")

cat > "$WORK/home/.wizbar/config.json" <<EOF
{
  "bar": {
    "height": 30, "gap": 12, "follow": false, "width": 1280,
    "fontSize": 10, "fontFamily": "$FONT",
    "backgroundTint": "#FFC0CB", "backgroundAlpha": 70,
    "backdrop": "acrylic", "radius": 8
  },
  "theme": {
    "fg": "#080808", "fgDim": "#5a5245", "pink": "#F0DEE4", "pinkDeep": "#D493AA", "pinkBg": "#FEF7F9",
    "yellow": "#D8C77A", "warn": "#A00000", "good": "#006400", "divider": "#D9CCB2",
    "iconColor": "#D493AA", "iconOpacity": 90,
    "heatmap": ["#F1ECD8", "#F6D8E0", "#EFB7C7", "#E28FB0", "#C95E8F"]
  },
  "dashboard": { "width": 900, "height": 560 },
  "tokens": {
    "enabled": true, "rescanMinutes": 1,
    "labels": { "pi": "pi", "zai": "Z.ai", "opencode": "OpenCode" },
    "sources": [
      { "app": "pi", "path": "~/store/pi", "enabled": true, "recursive": true },
      { "app": "zai", "path": "~/store/zai", "enabled": true, "recursive": true },
      { "app": "opencode", "path": "~/store/opencode", "enabled": true, "recursive": true }
    ]
  },
  "subs": {
    "enabled": true, "intervalMinutes": 5, "width": 880, "height": 680,
    "providers": [
      {
        "type": "generic", "enabled": true, "label": "ChatGPT", "plan": "plus", "insecure": true,
        "url": "http://127.0.0.1:$PORT/chatgpt", "method": "GET",
        "windows": [
          { "label": "5h", "used": "\$.data.five_hour.used", "total": "\$.data.five_hour.total", "reset": "\$.data.five_hour.reset" },
          { "label": "week", "used": "\$.data.week.used", "total": "\$.data.week.total", "reset": "\$.data.week.reset" }
        ]
      },
      {
        "type": "generic", "enabled": true, "label": "Z.ai", "plan": "lite", "insecure": true,
        "url": "http://127.0.0.1:$PORT/zai", "method": "GET",
        "windows": [
          { "label": "5h", "used": "\$.data.five_hour.used", "total": "\$.data.five_hour.total", "reset": "\$.data.five_hour.reset" },
          { "label": "week", "used": "\$.data.week.used", "total": "\$.data.week.total", "reset": "\$.data.week.reset" }
        ]
      },
      {
        "type": "generic", "enabled": true, "label": "Antigravity", "plan": "Google AI Pro", "insecure": true,
        "url": "http://127.0.0.1:$PORT/ag", "method": "GET",
        "windows": [
          { "label": "gemini 5h", "used": "\$.data.g5.used", "total": "\$.data.g5.total", "reset": "\$.data.g5.reset" },
          { "label": "gemini week", "used": "\$.data.gw.used", "total": "\$.data.gw.total", "reset": "\$.data.gw.reset" },
          { "label": "claude/gpt 5h", "used": "\$.data.c5.used", "total": "\$.data.c5.total", "reset": "\$.data.c5.reset" },
          { "label": "claude/gpt week", "used": "\$.data.cw.used", "total": "\$.data.cw.total", "reset": "\$.data.cw.reset" }
        ]
      },
      {
        "type": "generic", "enabled": true, "label": "DemoCap", "plan": "trial", "insecure": true,
        "url": "http://127.0.0.1:$PORT/capped", "method": "GET",
        "windows": [
          { "label": "5h", "used": "\$.data.five_hour.used", "total": "\$.data.five_hour.total", "reset": "\$.data.five_hour.reset" }
        ]
      }
    ]
  },
  "modules": {
    "gpu": { "enabled": true }, "cpu": { "enabled": true }, "cputemp": { "enabled": true },
    "ram": { "enabled": true }, "volume": { "enabled": true }, "battery": { "enabled": true },
    "clock": { "enabled": true }, "pet": { "enabled": false }
  }
}
EOF

BUS_SOCK="$WORK/bus"
dbus-daemon --session --address="unix:path=$BUS_SOCK" --nopidfile --nofork >"$WORK/dbus.log" 2>&1 &
DBUS_PID=$!
Xvfb "$DISP" -noreset -screen 0 2200x1400x24 -nolisten tcp >"$WORK/xvfb.log" 2>&1 &
XVFB_PID=$!
BAR_PID=""

PASS=0
ok() { echo "PASS: $1"; PASS=$((PASS + 1)); }
fail() { echo "FAIL: $1"; exit 1; }

cleanup() {
  for p in "$BAR_PID" "$XVFB_PID" "$DBUS_PID" "$MOCK_PID"; do
    if [ -n "$p" ] && [ -r "/proc/$p/cmdline" ]; then
      kill "$p" 2>/dev/null || true
      wait "$p" 2>/dev/null || true
    fi
  done
  rm -rf "$WORK"
}
trap cleanup EXIT

for _ in $(seq 1 50); do
  [ -S "$BUS_SOCK" ] && DISPLAY="$DISP" xwininfo -root >/dev/null 2>&1 && break
  sleep 0.1
done
DISPLAY="$DISP" xwininfo -root >/dev/null 2>&1 || fail "Xvfb did not start on $DISP"
printf "Xft.dpi: 153\n" | DISPLAY="$DISP" xrdb -merge

get_h() { DISPLAY="$DISP" xwininfo -id "$1" | awk '/Height:/ {print $2; exit}'; }

cell_xy() {
  python3 - "$1" <<'PY'
import sys, time
days_back = int(sys.argv[1])
end_dow = (time.localtime().tm_wday + 1) % 7
scale = 1.59375  # 153 / 96
for wk in range(26):
    for dow in range(7):
        if (25 - wk) * 7 + end_dow - dow == days_back:
            cx = int((18 + 38 + wk * 19 + 8) * scale)
            cy = int((12 + 33 + 11 + 62 + 11 + 44 + dow * 19 + 8) * scale)
            print(cx, cy)
            raise SystemExit(0)
raise SystemExit("cell not found")
PY
}

capture_win() {
  local wid="$1" out="$2"
  [ -n "$OUT_DIR" ] || return 0
  python3 - "$DISP" "$wid" "$out" <<'PY'
import ctypes, sys
from PIL import Image
disp, whex, out = sys.argv[1:]
wid = int(whex, 16)
x11 = ctypes.CDLL("libX11.so.6")
class WA(ctypes.Structure):
    _fields_ = [("x",ctypes.c_int),("y",ctypes.c_int),("w",ctypes.c_int),("h",ctypes.c_int),("b",ctypes.c_int),("d",ctypes.c_int),("v",ctypes.c_void_p),("r",ctypes.c_ulong),("c",ctypes.c_int),("bg",ctypes.c_int),("wg",ctypes.c_int),("bs",ctypes.c_int),("bp",ctypes.c_ulong),("bpx",ctypes.c_ulong),("su",ctypes.c_int),("cm",ctypes.c_ulong),("mi",ctypes.c_int),("ms",ctypes.c_int),("aem",ctypes.c_long),("yem",ctypes.c_long),("dnp",ctypes.c_long),("or_",ctypes.c_int),("sc",ctypes.c_void_p)]
class XI(ctypes.Structure):
    _fields_ = [("w",ctypes.c_int),("h",ctypes.c_int),("xo",ctypes.c_int),("fmt",ctypes.c_int),("data",ctypes.POINTER(ctypes.c_ubyte)),("bo",ctypes.c_int),("bu",ctypes.c_int),("bbo",ctypes.c_int),("bp",ctypes.c_int),("d",ctypes.c_int),("bpl",ctypes.c_int),("bpp",ctypes.c_int),("rm",ctypes.c_ulong),("gm",ctypes.c_ulong),("bm",ctypes.c_ulong),("ob",ctypes.c_void_p)]
x11.XOpenDisplay.restype = ctypes.c_void_p
x11.XGetImage.restype = ctypes.POINTER(XI)
dpy = x11.XOpenDisplay(disp.encode())
wa = WA()
x11.XGetWindowAttributes(dpy, wid, ctypes.byref(wa))
xi = x11.XGetImage(dpy, wid, 0, 0, wa.w, wa.h, 0xFFFFFFFF, 2).contents
raw = ctypes.string_at(xi.data, xi.bpl * wa.h)
rgba = bytearray(wa.w * wa.h * 4)
for y in range(wa.h):
    for x in range(wa.w):
        o = y * xi.bpl + x * 4
        b, g, r, a = raw[o], raw[o+1], raw[o+2], raw[o+3]
        if 0 < a < 255:
            r, g, b = min(255, int(r*255/a)), min(255, int(g*255/a)), min(255, int(b*255/a))
        p = (y * wa.w + x) * 4
        rgba[p:p+4] = bytes((r, g, b, a))
im = Image.frombytes("RGBA", (wa.w, wa.h), bytes(rgba))
pad = 24
bg = Image.new("RGBA", (wa.w + pad*2, wa.h + pad*2), (225, 215, 212, 255))
bg.alpha_composite(im, (pad, pad))
bg.save(out)
print(f"CAPTURED {out} ({wa.w}x{wa.h})")
PY
}

# ---- Test 1: Bar launch, single-instance lock, blur-behind policy, Token Usage ----
env -i PATH="$PATH" HOME="$WORK/home" DISPLAY="$DISP" \
  DBUS_SESSION_BUS_ADDRESS="unix:path=$BUS_SOCK" \
  WIZBAR_CONFIG="$WORK/home/.wizbar/config.json" \
  CHOCOBAR_NO_SELFHEAL=1 LC_ALL=C.UTF-8 \
  "$BIN" --open-dash >"$WORK/dash.log" 2>&1 &
BAR_PID=$!

DASH_ID=""
for _ in $(seq 1 40); do
  DASH_ID=$(DISPLAY="$DISP" xwininfo -root -tree | awk '/"Token Usage":/ {print $1; exit}')
  [ -n "$DASH_ID" ] && break
  sleep 0.2
done
[ -n "$DASH_ID" ] || { cat "$WORK/dash.log" || true; fail "Token Usage board did not open"; }
ok "Token Usage window opened ($DASH_ID)"

# Bar must NOT carry _KDE_NET_WM_BLUR_BEHIND_REGION.
BAR_ID=$(DISPLAY="$DISP" xwininfo -root -tree | awk '/\("chocobar" "Chocobar"\)/ {print $1; exit}')
if [ -n "$BAR_ID" ]; then
  if DISPLAY="$DISP" xprop -id "$BAR_ID" _KDE_NET_WM_BLUR_BEHIND_REGION 2>/dev/null | grep -q "CARDINAL"; then
    fail "Bar must not set _KDE_NET_WM_BLUR_BEHIND_REGION"
  fi
  ok "Bar omits _KDE_NET_WM_BLUR_BEHIND_REGION ($BAR_ID)"
fi

# Single-instance lock: second launch must refuse immediately and print "already running".
DUP_OUT=$(env -i PATH="$PATH" HOME="$WORK/home" DISPLAY="$DISP" \
  DBUS_SESSION_BUS_ADDRESS="unix:path=$BUS_SOCK" \
  WIZBAR_CONFIG="$WORK/home/.wizbar/config.json" \
  CHOCOBAR_NO_SELFHEAL=1 LC_ALL=C.UTF-8 \
  timeout 5 "$BIN" 2>&1) || true
echo "$DUP_OUT" | grep -q "already running" \
  || fail "Second instance did not hit single-instance lock (output: $DUP_OUT)"
ok "Single-instance lock rejected duplicate launch"

sleep 0.6
H_INIT=$(get_h "$DASH_ID")
capture_win "$DASH_ID" "$OUT_DIR/dash_all.png"

# Sparse day narrows height; clicking neutral background restores exact initial height.
read -r SX SY < <(cell_xy 2)
DISPLAY="$DISP" xdotool mousemove --window "$DASH_ID" "$SX" "$SY" click 1
sleep 0.6
H_SPARSE=$(get_h "$DASH_ID")
capture_win "$DASH_ID" "$OUT_DIR/dash_scoped.png"
[ "$H_SPARSE" -lt "$H_INIT" ] || fail "expected H_SPARSE ($H_SPARSE) < H_INIT ($H_INIT)"
ok "Sparse day shrunk Token Usage height ($H_INIT -> $H_SPARSE)"

DISPLAY="$DISP" xdotool mousemove --window "$DASH_ID" 80 120 click 1
sleep 0.6
H_RESTORED=$(get_h "$DASH_ID")
[ "$H_RESTORED" -eq "$H_INIT" ] || fail "expected H_RESTORED ($H_RESTORED) == H_INIT ($H_INIT)"
ok "Background click restored exact Token Usage height ($H_RESTORED)"

# Empty day narrows further and restores cleanly.
read -r EX EY < <(cell_xy 3)
DISPLAY="$DISP" xdotool mousemove --window "$DASH_ID" "$EX" "$EY" click 1
sleep 0.6
H_EMPTY=$(get_h "$DASH_ID")
[ "$H_EMPTY" -lt "$H_INIT" ] || fail "expected H_EMPTY ($H_EMPTY) < H_INIT ($H_INIT)"
DISPLAY="$DISP" xdotool mousemove --window "$DASH_ID" 80 120 click 1
sleep 0.6
H_RESTORED2=$(get_h "$DASH_ID")
[ "$H_RESTORED2" -eq "$H_INIT" ] || fail "expected H_RESTORED2 ($H_RESTORED2) == H_INIT ($H_INIT)"
ok "Empty day shrunk ($H_EMPTY) and restored ($H_RESTORED2)"

# Title-band drag moves the board.
BEFORE_XY=$(DISPLAY="$DISP" xwininfo -id "$DASH_ID" | awk '/Absolute upper-left X:/ {x=$4} /Absolute upper-left Y:/ {y=$4} END {print x","y}')
DISPLAY="$DISP" xdotool mousemove --window "$DASH_ID" 300 28 mousedown 1 mousemove --window "$DASH_ID" 380 68 mouseup 1
sleep 0.35
AFTER_XY=$(DISPLAY="$DISP" xwininfo -id "$DASH_ID" | awk '/Absolute upper-left X:/ {x=$4} /Absolute upper-left Y:/ {y=$4} END {print x","y}')
[ "$BEFORE_XY" != "$AFTER_XY" ] || fail "Title-band drag did not move board ($BEFORE_XY)"
ok "Title-band drag moved Token Usage ($BEFORE_XY -> $AFTER_XY)"

# Escape closes board while bar stays alive.
DISPLAY="$DISP" xdotool key Escape
sleep 0.4
STILL=$(DISPLAY="$DISP" xwininfo -root -tree | awk '/"Token Usage":/ {c++} END {print c+0}')
[ "$STILL" -eq 0 ] || fail "Escape did not close Token Usage board"
kill -0 "$BAR_PID" 2>/dev/null || fail "Closing board killed bar process"
ok "Escape closed Token Usage without killing bar"

# Right-click menu opens with blur-behind region on menu window.
if [ -n "$BAR_ID" ]; then
  DISPLAY="$DISP" xdotool mousemove --window "$BAR_ID" 200 20 click 3
  MENU_ID=""
  for _ in $(seq 1 15); do
    MENU_ID=$(DISPLAY="$DISP" xwininfo -root -tree | awk '/\("chocobar-menu" "ChocobarMenu"\)/ {print $1; exit}')
    [ -n "$MENU_ID" ] && break
    sleep 0.1
  done
  [ -n "$MENU_ID" ] || fail "Right-click popup menu did not open"
  DISPLAY="$DISP" xprop -id "$MENU_ID" _KDE_NET_WM_BLUR_BEHIND_REGION 2>/dev/null | grep -q "CARDINAL" \
    || fail "Popup menu missing _KDE_NET_WM_BLUR_BEHIND_REGION"
  capture_win "$MENU_ID" "$OUT_DIR/menu.png"
  ok "Popup menu carries _KDE_NET_WM_BLUR_BEHIND_REGION ($MENU_ID)"
  DISPLAY="$DISP" xdotool key Escape
  sleep 0.2
fi

kill "$BAR_PID" 2>/dev/null || true
wait "$BAR_PID" 2>/dev/null || true
BAR_PID=""

# ---- Test 2: Subscriptions board (2-win + 4-win Antigravity + CAPPED) ----
env -i PATH="$PATH" HOME="$WORK/home" DISPLAY="$DISP" \
  DBUS_SESSION_BUS_ADDRESS="unix:path=$BUS_SOCK" \
  WIZBAR_CONFIG="$WORK/home/.wizbar/config.json" \
  CHOCOBAR_NO_SELFHEAL=1 LC_ALL=C.UTF-8 \
  "$BIN" --open-subs >"$WORK/subs.log" 2>&1 &
BAR_PID=$!

SUBS_ID=""
for _ in $(seq 1 50); do
  SUBS_ID=$(DISPLAY="$DISP" xwininfo -root -tree | awk '/"Subscriptions":/ {print $1; exit}')
  [ -n "$SUBS_ID" ] && break
  sleep 0.2
done
[ -n "$SUBS_ID" ] || { cat "$WORK/subs.log" || true; fail "Subscriptions board did not open"; }
sleep 1.2
capture_win "$SUBS_ID" "$OUT_DIR/subs.png"
kill -0 "$BAR_PID" 2>/dev/null || fail "Subscriptions board crashed"
ok "Subscriptions board rendered ($SUBS_ID)"

echo "--- slint behaviour: $PASS passed, 0 failed"
