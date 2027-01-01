#!/usr/bin/env bash
#
# jayos-keymapp-layers, the built program, over a Keymapp database written
# here and a fake USB bus; then jayos-moonlander status through it.
#
#   tests/shell/test-layers.sh
#
# Exit 0 when every case passed, 1 when one failed, 2 when nothing could be
# examined: no jq, or no built program. A missing python3, which writes the
# database, is a counted skip of every case, printed as
# `  skip <what> not exercised: <why>`.
#
# The program's unit tests cover each function and none of main(); this runs
# main(), as JayOS's shell runs it. The cases came from JayOS's
# tools/test-moonlander.sh at fdde9c4. One case stayed there, as read
# evidence only: JayOS's panel model over this program's real `layout`,
# which needs JayOS's built MoonlanderLayers.js and this build at once.
#
# JAYOS_MOONLANDER_BIN_DIR is where the build is, target/release unless set
# (tools/check.sh points it at target/debug).

set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BIN_DIR="${JAYOS_MOONLANDER_BIN_DIR:-$ROOT/target/release}"
# Absolute, since the suite links the programs into directories of its own,
# and a relative target would dangle there.
BIN_DIR=$(realpath -m -- "$BIN_DIR")
HELPER="$BIN_DIR/jayos-keymapp-layers"
CLI="$ROOT/src/jayos-moonlander"

command -v jq >/dev/null 2>&1 || { echo "jq is required"; exit 2; }
[[ -x "$HELPER" ]] || { echo "no built $HELPER (cargo build --release)"; exit 2; }
[[ -r "$CLI" ]] || { echo "missing $CLI" >&2; exit 2; }

WORK="$(mktemp -d "${TMPDIR:-/tmp}/jayos-moonlander-layers.XXXXXX")" || exit 2
trap 'rm -rf "$WORK"' EXIT

PASS=0
FAIL=0
SKIP=0
pass() { printf '  \033[32mok\033[0m   %s\n' "$1"; PASS=$((PASS + 1)); }
bad()  { printf '  \033[31mfail\033[0m %s\n' "$1"; FAIL=$((FAIL + 1)); }
skip() { printf '  skip %s\n' "$1"; SKIP=$((SKIP + 1)); }
check() {
    if [[ "$2" == "$3" ]]; then pass "$1"; else
        bad "$1"
        printf '         want: %s\n         got:  %s\n' "$2" "$3"
    fi
}
step() { printf '\n\033[1m%s\033[0m\n' "$1"; }

step "jayos-keymapp-layers reads the revision on the keyboard, and its layers' titles"

# A database in the schema third-party readers of Keymapp's show
# (jayos-keymapp-layers.rs says which), written by python3's sqlite3: three
# revisions whose hashes sort the wrong way, written in neither date nor hash
# order, each a BLOB as the schema declares, with its layers listed backwards
# so that only `position` puts them right. The helper used to take the hash
# that sorts last, the oldest here, and look for the names at the top of the
# document, so over this file it answered no names at all.
KDB="$WORK/keymapp/keymapp.sqlite3"
if ! command -v python3 >/dev/null 2>&1; then
    skip "the layer-name helper over a database not exercised: python3, which writes Keymapp's database here, is not installed"
else
    mkdir -p "$WORK/keymapp" "$WORK/home"
    python3 -I - "$KDB" <<'PY'
import json, sqlite3, sys
def document(hash_id, created, titles):
    # 72 keys a layer, for `layout`: the base all KC_A but a layer-tap on
    # key 27 that carries a label and a field the helper must drop, a
    # modified key at 28, the rest transparent,
    # and the second layer coloured in upper case.
    layers = []
    for i, t in enumerate(titles):
        keys = [{"tap": {"code": "KC_A" if i == 0 else "KC_TRANSPARENT"}} for _ in range(72)]
        if i == 0:
            keys[27] = {"tap": {"code": "KC_GRAVE"}, "hold": {"code": "MO", "layer": 1}, "customLabel": "Ticks",
                        "glowColor": "#ffffff"}
            keys[28] = {"tap": {"code": "KC_C", "modifiers": {"leftAlt": False, "leftCtrl": True}}}
        layers.append({"title": t, "position": i, "color": "#B30000" if i == 1 else None, "keys": keys})
    layers.reverse()
    revision = {"hashId": hash_id, "title": "Edited", "model": "mk1", "createdAt": created, "layers": layers}
    layout = {"hashId": "xbJpL", "title": "Moonlander", "geometry": "moonlander", "revision": revision}
    return json.dumps({"layout": layout}).encode()
db = sqlite3.connect(sys.argv[1])
db.execute("CREATE TABLE revision (revisionId TEXT NOT NULL UNIQUE, data BLOB)")
for hash_id, created, second in [("Lz4bXo", "2026-03-02 09:15:00 UTC", "Newest"),
                                 ("q8Rm2a", "2026-01-05 18:40:12 UTC", "Oldest"),
                                 ("cW9nTe", "2026-02-11 07:02:59 UTC", "Middle")]:
    db.execute("INSERT INTO revision VALUES (?, ?)", (hash_id, document(hash_id, created, ["Base", second, "Layer"])))
db.commit()
db.close()
PY
    KROOT="$WORK/kbus"; KDEV="$KROOT/sys/bus/usb/devices"; mkdir -p "$KDEV"
    helper() {
        env -i HOME="$WORK/home" PATH="/usr/bin:/bin" QS_KEYMAPP_DB="$KDB" QS_USB_ROOT="$KROOT" \
            "$HELPER" "$@" 2>/dev/null </dev/null
    }
    # The newest revision, which no board names: not a board's own.
    NEWEST='{"names":["Base","Newest","Layer"],"error":"","revision":"Lz4bXo","matched":false,"source":"keymapp"}'
    check "no ZSA keyboard: the newest revision, in position order, not the hash that sorts last" \
        "$NEWEST" "$(helper names)"
    check "and no verb is names" "$NEWEST" "$(helper)"
    mkdir -p "$KDEV/1-5"; echo 046d > "$KDEV/1-5/idVendor"; echo "xbJpL/q8Rm2a" > "$KDEV/1-5/serial"
    check "another vendor's device names no revision, whatever its serial" "$NEWEST" "$(helper names)"
    mkdir -p "$KDEV/1-4"; echo 3297 > "$KDEV/1-4/idVendor"; echo "xbJpL/q8Rm2a" > "$KDEV/1-4/serial"
    check "a Moonlander flashed back to the oldest revision: that one, by its serial" \
        '{"names":["Base","Oldest","Layer"],"error":"","revision":"q8Rm2a","matched":true,"source":"keymapp"}' "$(helper names)"
    check "and name looks layer 1 up in it" "Oldest" "$(helper name 1)"

    # `layout`, which JayOS's held-Super panel runs on each show: the same
    # revision, every layer's keys reduced to their steps, and whether a ZSA
    # keyboard is on the bus at all.
    OUT=$(helper layout)
    check "layout: plugged, the Moonlander's geometry, its layers in position order, no error" \
        "true|moonlander|Base,Oldest,Layer|" "$(jq -r '"\(.plugged)|\(.geometry)|\([.layers[].title] | join(","))|\(.error)"' <<< "$OUT")"
    check "72 keys a layer, a layer-tap as its two steps and its label, and nothing else of the key" \
        '72|{"tap":{"code":"KC_GRAVE"},"hold":{"code":"MO","layer":1},"customLabel":"Ticks"}|{"tap":{"code":"KC_A"}}' \
        "$(jq -r '.layers[0].keys | length' <<< "$OUT")|$(jq -c '.layers[0].keys[27]' <<< "$OUT")|$(jq -c '.layers[0].keys[0]' <<< "$OUT")"
    check "a modified key: the modifiers held with it, by name" '{"tap":{"code":"KC_C","modifiers":["leftCtrl"]}}' \
        "$(jq -c '.layers[0].keys[28]' <<< "$OUT")"
    check "a colour lower-cased, and none where Oryx gave none" "#b30000|null" \
        "$(jq -r '"\(.layers[1].color)|\(.layers[0].color)"' <<< "$OUT")"
    echo 0 > "$KDEV/1-4/authorized"
    check "a board USBGuard has not allowed is not plugged in" "false" "$(helper layout | jq -r .plugged)"
    rm -f "$KDEV/1-4/authorized"
    OUT=$(env -i HOME="$WORK/home" PATH="/usr/bin:/bin" QS_KEYMAPP_DB="$WORK/keymapp/none.sqlite3" \
        QS_USB_ROOT="$KROOT" "$HELPER" layout 2>/dev/null </dev/null); ST=$?
    check "no database: exit 0, plugged as the bus says, no layers, and why" "0|true|0|yes" \
        "$ST|$(jq -r '"\(.plugged)|\(.layers | length)|\(if .error != "" then "yes" else "no" end)"' <<< "$OUT")"
    echo "xbJpL/zzzzzz" > "$KDEV/1-4/serial"
    check "a revision Keymapp does not hold: the newest again" "$NEWEST" "$(helper names)"
    OUT=$(helper sideways); ST=$?
    check "a verb contract/layers-verbs.txt does not list: refused as a usage error, 2" "2" "$ST"

    # jayos-moonlander, which runs the helper where the package puts it
    # (QS_PKG_BIN_DIR here), beside a stand-in daemon that says layer 1.
    HBIN="$WORK/helperbin"; mkdir -p "$HBIN"; ln -sf "$HELPER" "$HBIN/jayos-keymapp-layers"
    printf '#!/usr/bin/env bash\n[[ "$*" == "ask status" ]] || exit 3\n%s\n' \
        "echo '{\"ok\":true,\"transport\":\"direct\",\"state\":\"ready\",\"board\":\"Moonlander Mark I\",\"firmware\":null,\"protocol\":6,\"layer\":1,\"why\":\"\"}'" \
        > "$HBIN/jayos-moonlander-osd"
    chmod +x "$HBIN/jayos-moonlander-osd"
    echo "xbJpL/cW9nTe" > "$KDEV/1-4/serial"
    OUT=$(env -i HOME="$WORK/home" PATH="/usr/bin:/bin" QS_PKG_BIN_DIR="$HBIN" \
        QS_KEYMAPP_DB="$KDB" QS_USB_ROOT="$KROOT" bash "$CLI" status 2>/dev/null </dev/null)
    check "jayos-moonlander status: layer 1's title, from the revision on the keyboard" "Middle" "$(jq -r .layerName <<< "$OUT")"

    # The provenance 1.1.0 adds, after the keys there always were.
    echo "xbJpL/q8Rm2a" > "$KDEV/1-4/serial"
    check "names say the revision read and that it is the board's own, from Keymapp" \
        '{"names":["Base","Oldest","Layer"],"error":"","revision":"q8Rm2a","matched":true,"source":"keymapp"}' "$(helper names)"
    echo "xbJpL/zzzzzz" > "$KDEV/1-4/serial"
    check "and the newest, for a board that runs another, is not the board's" "Lz4bXo|false|keymapp" \
        "$(helper names | jq -r '"\(.revision)|\(.matched)|\(.source)"')"
    check "and layout says the same" "Lz4bXo|false|keymapp" \
        "$(helper layout | jq -r '"\(.revision)|\(.matched)|\(.source)"')"
fi

# ── names from Oryx ──────────────────────────────────────────────────────────
step "names from Oryx's public API, where asked, kept by revision, and Keymapp's after"

# A fake Oryx: python3 answering POST /graphql on the loopback as Oryx
# answered for ZSA's own stock layout, for the one layout and revision it
# has, and with a null layout for any other, as a private one is expected to
# be; every request written down. curl asks it, as the helper asks Oryx.
if ! command -v python3 >/dev/null 2>&1 || ! command -v curl >/dev/null 2>&1; then
    skip "names from Oryx not exercised: python3, which plays Oryx, or curl, which asks it, is not installed"
else
    OLOG="$WORK/oryx.log"; : > "$OLOG"
    cat > "$WORK/oryx.py" <<'PY'
import json, sys
from http.server import BaseHTTPRequestHandler, HTTPServer
log_path, port_path = sys.argv[1:3]
LAYOUTS = {("xbJpL", "n3wR3v"): ["Home", "Arrows", "Layer"]}

class Oryx(BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length", "0")))
        with open(log_path, "a") as log:
            log.write(self.path + " " + body.decode() + "\n")
        asked = json.loads(body)["variables"]
        titles = LAYOUTS.get((asked["hashId"], asked["revisionId"]))
        layout = None
        if titles:
            layers = [{"title": t, "position": i, "color": "#00AA00" if i == 1 else None,
                       "keys": [{"tap": {"code": "KC_B", "layer": None}}] * 72} for i, t in enumerate(titles)]
            layout = {"hashId": asked["hashId"], "title": "Mine", "geometry": asked["geometry"],
                      "revision": {"hashId": asked["revisionId"], "title": "x",
                                   "createdAt": "2026-12-01 10:00:00 UTC", "layers": layers}}
        out = json.dumps({"data": {"layout": layout}}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(out)))
        self.end_headers()
        self.wfile.write(out)

    def log_message(self, *args):
        pass

server = HTTPServer(("127.0.0.1", 0), Oryx)
with open(port_path, "w") as f:
    f.write(str(server.server_port))
server.serve_forever()
PY
    oryx_start() {
        rm -f "$WORK/oryx.port"
        python3 -I "$WORK/oryx.py" "$OLOG" "$WORK/oryx.port" >/dev/null 2>&1 & ORYX_PID=$!
        for _ in $(seq 50); do [[ -s "$WORK/oryx.port" ]] && break; sleep 0.1; done
        PORT=$(cat "$WORK/oryx.port" 2>/dev/null)
    }
    oryx_stop() { kill "$ORYX_PID" 2>/dev/null; wait "$ORYX_PID" 2>/dev/null; }
    oryx_start
    CACHE="$WORK/cache"
    # oryx [variable=value...] <verb...>: the helper with the fake Oryx named
    # and the cache under the suite's own XDG_CACHE_HOME; asking Oryx is the
    # caller's to turn on.
    oryx() {
        local vars=()
        while [[ "${1:-}" == *=* ]]; do vars+=("$1"); shift; done
        env -i HOME="$WORK/home" PATH="/usr/bin:/bin" QS_KEYMAPP_DB="${DB:-$KDB}" QS_USB_ROOT="$KROOT" \
            XDG_CACHE_HOME="$CACHE" JAYOS_MOONLANDER_ORYX_URL="http://127.0.0.1:$PORT" ${vars[@]+"${vars[@]}"} \
            "$HELPER" "$@" 2>/dev/null </dev/null
    }
    requests() { grep -c . "$OLOG"; }
    echo "xbJpL/n3wR3v" > "$KDEV/1-4/serial"; echo 1969 > "$KDEV/1-4/idProduct"

    check "not asked for: Keymapp's newest, and Oryx asked nothing" "Base,Newest,Layer|false|keymapp|0" \
        "$(oryx names | jq -r '"\(.names | join(","))|\(.matched)|\(.source)"')|$(requests)"
    check "asked for, by JAYOS_MOONLANDER_ORYX: the board's revision, from Oryx" \
        '{"names":["Home","Arrows","Layer"],"error":"","revision":"n3wR3v","matched":true,"source":"oryx"}' \
        "$(oryx JAYOS_MOONLANDER_ORYX=1 names)"
    check "one POST to /graphql, with the layout, the revision and the geometry, and nothing else" \
        '1|/graphql|{"geometry":"moonlander","hashId":"xbJpL","revisionId":"n3wR3v"}' \
        "$(requests)|$(cut -d' ' -f1 "$OLOG")|$(cut -d' ' -f2- "$OLOG" | jq -cS .variables)"
    check "kept by revision under the XDG cache, 0600 in a directory of 0700" "600|700" \
        "$(stat -c %a "$CACHE/jayos-moonlander/oryx/xbJpL/n3wR3v.json" 2>/dev/null)|$(stat -c %a "$CACHE/jayos-moonlander/oryx/xbJpL" 2>/dev/null)"
    oryx_stop
    check "Oryx gone, --oryx: the kept answer, and nothing asked" "Home,Arrows,Layer|oryx|1" \
        "$(oryx names --oryx | jq -r '"\(.names | join(","))|\(.source)"')|$(requests)"
    check "name 1 --oryx: the name in it" "Arrows" "$(oryx name 1 --oryx)"
    OUT=$(oryx layout --oryx)
    check "layout --oryx: the board's keys from Oryx, and where from" "3|72|#00aa00|n3wR3v|true|oryx|true" \
        "$(jq -r '"\(.layers | length)|\(.layers[0].keys | length)|\(.layers[1].color)|\(.revision)|\(.matched)|\(.source)|\(.plugged)"' <<< "$OUT")"
    OUT=$(oryx layout --oryx --stdin); ST=$?
    check "a flag layout does not take: refused, as ever" "2" "$ST"

    oryx_start
    echo "pr1vT/r3v1s1" > "$KDEV/1-4/serial"; : > "$OLOG"
    check "a layout Oryx has no public copy of: Keymapp's newest, not the board's" "Lz4bXo|false|keymapp|1" \
        "$(oryx JAYOS_MOONLANDER_ORYX=1 names | jq -r '"\(.revision)|\(.matched)|\(.source)"')|$(requests)"
    check "and that answer is kept, so the next is not asked" "1|present" \
        "$(oryx JAYOS_MOONLANDER_ORYX=1 names >/dev/null; requests)|$([[ -f "$CACHE/jayos-moonlander/oryx/pr1vT/r3v1s1.miss" ]] && echo present || echo absent)"
    OUT=$(DB="$WORK/none.sqlite3" oryx JAYOS_MOONLANDER_ORYX=1 names)
    check "no database either: no names, and both reasons" \
        "0|no Keymapp database; flash a layout from Keymapp first; and Oryx: Oryx has no public layout pr1vT at revision r3v1s1" \
        "$(jq -r '"\(.names | length)|\(.error)"' <<< "$OUT")"
    echo "x-y/z" > "$KDEV/1-4/serial"; : > "$OLOG"
    oryx JAYOS_MOONLANDER_ORYX=1 names >/dev/null
    check "a serial whose ids are not Oryx's: never asked, never written" "0|absent" \
        "$(requests)|$([[ -e "$CACHE/jayos-moonlander/oryx/x-y" ]] && echo present || echo absent)"
    oryx_stop
    echo "xbJpL/unr3ach" > "$KDEV/1-4/serial"
    check "Oryx not answering: Keymapp's newest, and the miss kept for a while" "Lz4bXo|keymapp|unreachable" \
        "$(oryx JAYOS_MOONLANDER_ORYX=1 names | jq -r '"\(.revision)|\(.source)"')|$(head -1 "$CACHE/jayos-moonlander/oryx/xbJpL/unr3ach.miss" 2>/dev/null)"
fi

echo
printf '%d passed, %d failed' "$PASS" "$FAIL"
(( SKIP )) && printf ', %d not exercised' "$SKIP"
printf '\n'
(( FAIL == 0 ))
