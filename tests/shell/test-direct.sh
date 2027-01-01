#!/usr/bin/env bash
#
# jayos-moonlander-osd over the board's own connection: the built daemon
# against a fake board, from the handshake to the commands on its socket,
# through a replug, a sleep's pairing again, firmware that says no layer at
# pairing, a board Keymapp holds, and auto between Keymapp's API and the
# board. And the guarantee: keystrokes leave nothing behind. And
# jayos-moonlander, the command, the whole way to the board with no kontroll
# anywhere: through the daemon, and with no daemon through
# `jayos-moonlander-osd once`, which opens the board itself.
#
#   tests/shell/test-direct.sh
#
# Exit 0 when every case passed, 1 when one failed, 2 when nothing could be
# examined: no jq, no python3 (which plays the board), no pty to play it on,
# or no built daemon. Counted skips print `  skip <what> not exercised: <why>`.
#
# THE FAKE BOARD. A pty, whose slave end stands at $ROOT/dev/hidraw3 for the
# daemon to open as it opens a hidraw node, beside a sysfs laid out as the
# kernel lays one out: the USB device under /sys/bus/usb/devices, and two
# HID interfaces under /sys/class/hidraw, a keyboard's and the raw one, each
# with its uevent and report descriptor. python3 plays the board's side of
# the protocol as ZSA's firmware does (src/oryx.rs has where that was read):
# it answers the handshake, pairs, sends its layer at pairing unless told it
# is firmware23, takes SET_LAYER only while paired, answers RGB and LED
# control, refuses a status LED past five, and writes down every report it
# is sent. Its control FIFO tells it to change layer, to send keystrokes, to
# be unplugged and plugged back in, and to stop pairing. A pty may split a
# report, where hidraw never does, so this also runs the link's gathering.
#
# READ, NOT RUN: a real Moonlander, a real hidraw node and usbhid behind it,
# and what a real board does with any of it. This is the protocol as read,
# against itself.
#
# JAYOS_MOONLANDER_BIN_DIR is where the build is, target/release unless set
# (tools/check.sh points it at target/debug).

set -uo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BIN_DIR="${JAYOS_MOONLANDER_BIN_DIR:-$REPO/target/release}"
BIN_DIR=$(realpath -m -- "$BIN_DIR")
REAL="$BIN_DIR/jayos-moonlander-osd"

command -v jq >/dev/null 2>&1 || { echo "jq is required"; exit 2; }
command -v python3 >/dev/null 2>&1 || { echo "python3, which plays the board here, is required"; exit 2; }
[[ -x "$REAL" ]] || { echo "no built $REAL (cargo build --release)"; exit 2; }
python3 -I -c 'import os; os.close(os.openpty()[0])' 2>/dev/null \
    || { echo "no pty to play the board on"; exit 2; }

WORK="$(mktemp -d "${TMPDIR:-/tmp}/jayos-moonlander-direct.XXXXXX")" || exit 2
mkdir -p "$WORK/home" "$WORK/run"
RUN="$WORK/run/quickshell/moonlander-osd"
KIDS=()
cleanup() {
    local p
    exec 2>/dev/null
    for p in "${KIDS[@]:-}"; do [[ -n "$p" ]] && kill -9 "$p"; done
    [[ -s "$RUN/pid" ]] && kill -9 "$(cat "$RUN/pid")"
    wait
    rm -rf "$WORK"
}
trap cleanup EXIT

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
has() { if grep -qE -- "$3" <<< "$2"; then pass "$1"; else bad "$1"; printf '%s\n' "$2" | sed 's/^/         | /' | head -8; fi; }
step() { printf '\n\033[1m%s\033[0m\n' "$1"; }
wait_for() {
    local tries=$(( $1 * 10 )); shift
    while (( tries-- > 0 )); do "$@" && return 0; sleep 0.1; done
    return 1
}
# waits <what> <seconds> <command...>: pass once the command succeeds.
waits() {
    local what=$1; shift
    if wait_for "$@"; then pass "$what"; else
        bad "$what"
        printf '         status: %s\n         layer:  %s\n' "$(cat "$RUN/status" 2>/dev/null)" "$(cat "$RUN/layer" 2>/dev/null)"
    fi
}

# ── the machine: a bus, two HID interfaces, and the board ────────────────────
ROOT="$WORK/usb"
DEV="$ROOT/sys/bus/usb/devices"
CLASS="$ROOT/sys/class/hidraw"
mkdir -p "$ROOT/dev/bus/usb/001" "$DEV" "$CLASS"
# The USB device, its serial an Oryx build's layout/revision.
bus_plug() {
    mkdir -p "$DEV/1-4"
    echo 3297 > "$DEV/1-4/idVendor"; echo 1969 > "$DEV/1-4/idProduct"
    echo "Moonlander Mark I" > "$DEV/1-4/product"; echo "xbJpL/q8Rm2a" > "$DEV/1-4/serial"
    : > "$ROOT/dev/bus/usb/001/005"
}
bus_unplug() { rm -rf "$DEV/1-4" "$CLASS/hidraw2" "$CLASS/hidraw3"; rm -f "$ROOT/dev/bus/usb/001/005"; }
# The interfaces: hidraw2 the keyboard's, Generic Desktop, which is never
# opened, and hidraw3 the raw one, usage page 0xFF60, as QMK's raw HID
# descriptor opens. A report descriptor is binary, so printf writes it.
hid_plug() {
    mkdir -p "$CLASS/hidraw2/device" "$CLASS/hidraw3/device"
    printf 'DRIVER=hid-generic\nHID_ID=0003:00003297:00001969\nHID_NAME=ZSA Technology Labs Moonlander Mark I\nHID_UNIQ=xbJpL/q8Rm2a\n' \
        | tee "$CLASS/hidraw2/device/uevent" > "$CLASS/hidraw3/device/uevent"
    printf '\x05\x01\x09\x06\xa1\x01\xc0' > "$CLASS/hidraw2/device/report_descriptor"
    printf '\x06\x60\xff\x09\x61\xa1\x01\x09\x62\x15\x00\xc0' > "$CLASS/hidraw3/device/report_descriptor"
}
bus_plug; hid_plug

cat > "$WORK/board.py" <<'PY'
import os, pty, select, sys, tty
root, name, control_path, log_path, acks_path = sys.argv[1:6]
link = os.path.join(root, "dev", name)
state = {"paired": False, "layer": 0, "protocol": 6, "at_pairing": True,
         "pair": True, "answer": True, "rgb_error": False}
log = open(log_path, "a", buffering=1)
acks = open(acks_path, "a", buffering=1)
master = slave = None

def plug():
    global master, slave
    master, slave = pty.openpty()
    tty.setraw(slave)
    tmp = link + ".new"
    if os.path.lexists(tmp):
        os.unlink(tmp)
    os.symlink(os.ttyname(slave), tmp)
    os.replace(tmp, link)

def unplug():
    global master, slave
    if os.path.lexists(link):
        os.unlink(link)
    for fd in (master, slave):
        if fd is not None:
            os.close(fd)
    master = slave = None
    state["paired"] = False

def report(*data):
    os.write(master, bytes(data) + bytes(32 - len(data)))

def layer_event():
    report(0x05, state["layer"], 0xFE)

def handle(packet):
    code, p = packet[1], packet[2:]
    log.write(" ".join(f"{b:02x}" for b in packet[1:6]) + "\n")
    if not state["answer"]:
        return
    if code == 0x00:
        report(0x00, *b"xbJpL/q8Rm2a", 0xFE)
    elif code == 0x01:
        if state["pair"]:
            state["paired"] = True
            report(0x04, 0xFE)
            if state["at_pairing"]:
                layer_event()
    elif code == 0xFE:
        report(0xFE, state["protocol"], 0xFE)
    elif code == 0x04:
        if state["paired"]:
            before = state["layer"]
            if p[0]:
                state["layer"] = p[1]
            elif state["layer"] == p[1]:
                state["layer"] = 0
            if state["layer"] != before:
                layer_event()
    elif code in (0x05, 0x06, 0x08, 0x09) and state["rgb_error"]:
        report(0xFF, 0x04)
    elif code == 0x05:
        report(0x08, p[0])
    elif code in (0x06, 0x08, 0x09):
        pass
    elif code == 0x07:
        if p[0] > 5:
            report(0xFF, 0x05)
    elif code == 0x0A:
        report(0x0B, p[0])
    else:
        report(0xFF, 0xFF)

def control(words):
    if words[0] == "layer":
        state["layer"] = int(words[1])
        if state["paired"] and master is not None:
            layer_event()
    elif words[0] == "keys":
        # Keystrokes as the firmware reports them while paired, each down
        # and up, at column 0x2B and row 0x3F -- and one split across two
        # writes, as a pty may deliver it.
        if state["paired"] and master is not None:
            for _ in range(int(words[1])):
                report(0x06, 0x2B, 0x3F, 0xFE)
                report(0x07, 0x2B, 0x3F, 0xFE)
            whole = bytes([0x06, 0x2B, 0x3F, 0xFE]) + bytes(28)
            os.write(master, whole[:5])
            os.write(master, whole[5:])
    elif words[0] == "unplug":
        unplug()
    elif words[0] == "replug":
        state["layer"] = 0
        plug()
    elif words[0] == "mode":
        for word in words[1:]:
            if word.startswith("protocol="):
                state["protocol"] = int(word.split("=")[1])
            else:
                key, value = {"no-layer-at-pairing": ("at_pairing", False), "layer-at-pairing": ("at_pairing", True),
                              "no-pair": ("pair", False), "pair": ("pair", True),
                              "rgb-error": ("rgb_error", True), "rgb-ok": ("rgb_error", False)}[word]
                state[key] = value

ctl = os.open(control_path, os.O_RDWR | os.O_NONBLOCK)
plug()
buf = b""
cbuf = b""
while True:
    fds = [ctl] + ([master] if master is not None else [])
    ready, _, _ = select.select(fds, [], [], 0.5)
    if ctl in ready:
        cbuf += os.read(ctl, 4096)
        while b"\n" in cbuf:
            line, cbuf = cbuf.split(b"\n", 1)
            words = line.decode().split()
            if words:
                control(words)
                acks.write(" ".join(words) + "\n")
    if master is not None and master in ready:
        try:
            buf += os.read(master, 4096)
        except OSError:
            pass
        while len(buf) >= 33:
            packet, buf = buf[:33], buf[33:]
            handle(packet)
PY
CTL="$WORK/board.ctl"; mkfifo "$CTL"
SENT="$WORK/board.log"; ACKS="$WORK/board.acks"; : > "$SENT"; : > "$ACKS"
python3 -I "$WORK/board.py" "$ROOT" hidraw3 "$CTL" "$SENT" "$ACKS" >/dev/null 2>"$WORK/board.err" &
KIDS+=("$!")
wait_for 5 test -L "$ROOT/dev/hidraw3" || { echo "the fake board did not start: $(cat "$WORK/board.err")"; exit 2; }
# board <words>: tell the fake board something, and wait for it to have done it.
acked_past() { (( $(grep -c . "$ACKS") > $1 )); }
board() {
    local n
    n=$(grep -c . "$ACKS")
    printf '%s\n' "$*" > "$CTL"
    wait_for 3 acked_past "$n"
}
# What the board was sent since the last call, one report a line, the code
# and the first parameters in hex.
sent() { cat "$SENT"; : > "$SENT"; }
codes() { sent | cut -d' ' -f1 | paste -sd' '; }

# osd.sh, as the daemon finds it: what it was asked to show.
SCR="$WORK/scripts"; mkdir -p "$SCR"
POPUPS="$WORK/popups.log"; : > "$POPUPS"
printf '#!/usr/bin/env bash\nshift\nIFS="|"; printf "%%s\\n" "$*" >> %q\n' "$POPUPS" > "$SCR/osd.sh"
popup_is() { grep -qxF -- "$1" "$POPUPS"; }
# The layer names' helper, a stand-in, beside the daemon as the package puts it.
RBIN="$WORK/bin"; mkdir -p "$RBIN"
ln -sf "$REAL" "$RBIN/jayos-moonlander-osd"
# `name <n>` answers one name, as the real helper does; anything else, the
# envelope the daemon reads, having written down whether it was asked to read
# Oryx too.
ORYX_SEEN="$WORK/oryx-seen"
printf '#!/usr/bin/env bash\nif [[ "${1:-}" == name ]]; then case "${2:-}" in 0) echo Base ;; 1) echo Symbols ;; 2) echo Media ;; *) echo ;; esac; exit 0; fi\necho "${JAYOS_MOONLANDER_ORYX:-unset}" > %q\necho %q\n' \
    "$ORYX_SEEN" '{"names":["Base","Symbols","Media"],"error":""}' > "$RBIN/jayos-keymapp-layers"
chmod +x "$RBIN/jayos-keymapp-layers"

daemon_env() {
    env -i HOME="$WORK/home" PATH="/usr/bin:/bin" XDG_RUNTIME_DIR="$WORK/run" QS_PKG_BIN_DIR="$RBIN" \
        QS_SCRIPTS_DIR="$SCR" QS_USB_ROOT="$ROOT" KEYMAPP_SOCKET="$WORK/keymapp.sock" \
        JAYOS_MOONLANDER_TRANSPORT="${TRANSPORT:-direct}" "$@"
}
start() {
    rm -f "$RUN/status" "$RUN/pid" "$RUN/layer"
    daemon_env "$RBIN/jayos-moonlander-osd" "$@" >/dev/null 2>"$WORK/daemon.err" </dev/null &
    KIDS+=("$!")
    wait_for 3 test -s "$RUN/pid"
}
stop() {
    local pid
    pid=$(cat "$RUN/pid" 2>/dev/null)
    [[ -n "$pid" ]] && kill "$pid" 2>/dev/null
    [[ -n "$pid" ]] && wait_for 3 eval '! kill -0 "$pid" 2>/dev/null'
    rm -f "$RUN/pid"
}
# ask <request...>: the daemon's client, as the command runs it; prints the
# answer and `[status]`.
ask() { daemon_env "$RBIN/jayos-moonlander-osd" ask "$@" 2>&1; echo "[$?]"; }
status_is() { [[ "$(cat "$RUN/status" 2>/dev/null)" == "$1" ]]; }
status_has() { grep -qF -- "$1" "$RUN/status" 2>/dev/null; }
layer_is() { [[ "$(cat "$RUN/layer" 2>/dev/null)" == "$1" ]]; }
UP="running: Moonlander Mark I plugged in; layers from the board's own connection"

# ── found, opened, paired ────────────────────────────────────────────────────
step "the board's own connection: found through sysfs, opened, paired"

TRANSPORT=direct
check "the daemon starts" "0" "$(start; echo $?)"
waits "it pairs with the board and says so" 4 status_is "$UP"
check "the handshake: the serial asked, then pairing and the protocol, and nothing before the serial's answer" \
    "00 01 fe" "$(codes)"
check "the layer the board said at pairing is in the layer file" '{"arrivals":1,"layer":0,"plugged":true,"why":""}' \
    "$(cat "$RUN/layer" 2>/dev/null)"
sleep 0.7
check "and is not announced: it was there before anyone changed it" "" "$(cat "$POPUPS")"
check "the socket: 0600, in a directory of 0700" "700|600" \
    "$(stat -c %a "$WORK/run/jayos-moonlander")|$(stat -c %a "$WORK/run/jayos-moonlander/board.sock")"
SERVES=$(sed -n 's/^serves \$RUNTIME\///p' "$REPO/contract/runtime.txt")
check "and where contract/runtime.txt says it is" "jayos-moonlander/board.sock|socket" \
    "$SERVES|$([[ -S "$WORK/run/$SERVES" ]] && echo socket || echo absent)"
OUT=$(ask status)
check "status: the board, its serial, its protocol and its layer, over the board's own connection" \
    'direct|ready|Moonlander Mark I|xbJpL/q8Rm2a|6|0|[0]' \
    "$(head -1 <<< "$OUT" | jq -r '"\(.transport)|\(.state)|\(.board)|\(.firmware)|\(.protocol)|\(.layer)"')|$(tail -1 <<< "$OUT")"

# ── layers ───────────────────────────────────────────────────────────────────
step "the board says its layer as it changes, and nothing is polled"

: > "$SENT"
board layer 1
if wait_for 3 popup_is "moonlander-layer|Symbols layer|||1200"; then
    pass "a layer that stays: announced by its name"
else
    bad "a layer that stays: announced by its name"; sed 's/^/         | /' "$POPUPS"
fi
check "the layer file follows it" '{"arrivals":1,"layer":1,"plugged":true,"why":""}' "$(cat "$RUN/layer")"
: > "$POPUPS"
board layer 2; sleep 0.15; board layer 1
sleep 1.2
check "a layer gone again within 150 ms: never announced" "" "$(cat "$POPUPS")"
sleep 2
check "and in all that, the board was asked nothing: its events came by themselves" "" "$(codes)"

# ── keystrokes ───────────────────────────────────────────────────────────────
step "keystrokes are dropped unread: they change nothing anyone can see"

snapshot() {
    printf '%s\n' "$(cat "$RUN/status")" "$(cat "$RUN/layer")" "$(ask status | head -1)" "$(cat "$POPUPS")"
}
BEFORE=$(snapshot)
: > "$WORK/daemon.err"
board keys 40
sleep 1.2
check "eighty keystroke reports and one split across two writes later: the status, the layer file, status on the socket and the popups are byte for byte what they were" \
    "$BEFORE" "$(snapshot)"
check "and the daemon said nothing of them on stderr" "" "$(cat "$WORK/daemon.err")"
check "and asked the board nothing in answer" "" "$(codes)"
: > "$POPUPS"
board layer 2
if wait_for 3 popup_is "moonlander-layer|Media layer|||1200"; then
    pass "and the layer after them is read as ever"
else
    bad "and the layer after them is read as ever"; sed 's/^/         | /' "$POPUPS"
fi

# ── commands ─────────────────────────────────────────────────────────────────
step "the board's commands, over the daemon's socket"

: > "$SENT"
OUT=$(ask layer 0)
check "layer 0: done" '{"ok":true}|[0]' "$(paste -sd'|' <<< "$OUT")"
check "paired first, then SET_LAYER on 0, then the barrier" "01 00 00 00 00|04 01 00 00 00|fe 00 00 00 00" \
    "$(sent | paste -sd'|')"
wait_for 3 layer_is '{"arrivals":1,"layer":0,"plugged":true,"why":""}' && pass "and the layer the board moved to is read" \
    || bad "and the layer the board moved to is read ($(cat "$RUN/layer"))"
ask layer 2 >/dev/null; sent >/dev/null
check "unset-layer 2: the firmware's layer_off, the layer below back" "[0]|04 00 02" \
    "$(ask unset-layer 2 | tail -1)|$(sent | sed -n 2p | cut -d' ' -f1-3)"
ask layer 1 >/dev/null; sent >/dev/null
wait_for 3 layer_is '{"arrivals":1,"layer":1,"plugged":true,"why":""}' || true
check "unset-layer: the layer the board is on, turned off" "[0]|04 00 01" \
    "$(ask unset-layer | tail -1)|$(sent | sed -n 2p | cut -d' ' -f1-3)"
check "color: every key one colour" "[0]|09 11 22 33" "$(ask color '#112233' | tail -1)|$(sent | cut -d' ' -f1-4 | head -1)"
check "color restore: the layout's own lighting back" "[0]|05 00" "$(ask color restore | tail -1)|$(sent | cut -d' ' -f1-2 | head -1)"
check "key-color: many keys in one request, each by the firmware's LED for it" \
    "[0]|06 05 ff 00 00|06 44 00 ff 00|fe 00 00 00 00" \
    "$(ask key-color '1=#ff0000' '71=#00ff00' | tail -1)|$(sent | paste -sd'|')"
OUT=$(ask key-color '72=#ff0000')
check "a key the Moonlander does not have: refused, and nothing sent" \
    '{"ok":false,"error":"there is no key 72: the Moonlander has keys 0 to 71"}|[1]|' \
    "$(paste -sd'|' <<< "$OUT")|$(codes)"
check "status-led 2 on" "[0]|07 02 01" "$(ask status-led 2 on | tail -1)|$(sent | cut -d' ' -f1-3 | head -1)"
check "status-led restore: all six off, then handed back" \
    "[0]|07 00 00|07 01 00|07 02 00|07 03 00|07 04 00|07 05 00|0a 00|fe" \
    "$(ask status-led restore | tail -1)|$(sent | awk '{print ($1 == "07") ? $1" "$2" "$3 : ($1 == "0a") ? $1" "$2 : $1}' | paste -sd'|')"
check "brightness up 3: three steps" "[0]|08 01|08 01|08 01|fe" \
    "$(ask brightness up 3 | tail -1)|$(sent | awk '{print ($1 == "08") ? $1" "$2 : $1}' | paste -sd'|')"
check "brightness down 0: refused, nothing sent" "[1]|" "$(ask brightness down 0 | tail -1)|$(codes)"
board mode rgb-error
OUT=$(ask color '#445566')
check "a board whose firmware has no RGB lighting: said in words" \
    '{"ok":false,"error":"the board'"'"'s firmware has no RGB lighting to control"}|[1]' "$(paste -sd'|' <<< "$OUT")"
board mode rgb-ok
check "a request that is none: refused" "[1]" "$(ask sideways | tail -1)"
sent >/dev/null

# ── the command, the whole way ───────────────────────────────────────────────
step "jayos-moonlander, the command, through the daemon to the board"

# The command as JayOS runs it, from beside the daemon: what it does here,
# the daemon did, since a handshake of its own would be on the board's log.
# The command names no kontroll (tests/shell/test-cli.sh holds that), so a
# kontroll on this machine is never reached.
cli() {
    env -i HOME="$WORK/home" PATH="/usr/bin:/bin" XDG_RUNTIME_DIR="$WORK/run" QS_PKG_BIN_DIR="$RBIN" \
        QS_USB_ROOT="$ROOT" KEYMAPP_SOCKET="$WORK/keymapp.sock" bash "$REPO/src/jayos-moonlander" "$@" 2>&1
    echo "[$?]"
}
{
    sent >/dev/null
    OUT=$(cli status)
    check "status: from the daemon, the layer named by the package's helper" \
        "direct|true|0|Base|xbJpL/q8Rm2a|6|[0]" \
        "$(head -1 <<< "$OUT" | jq -r '"\(.transport)|\(.available)|\(.layer)|\(.layerName)|\(.firmware)|\(.protocol)"')|$(tail -1 <<< "$OUT")"
    check "key-color: one request, the keys at their LEDs" "[0]|06 05 ff 00 00|06 44 00 ff 00" \
        "$(cli key-color '1=#ff0000' '71=#00ff00' | tail -1)|$(sent | grep '^06' | paste -sd'|')"
    check "unset-layer 1: the layer the board is on, off" "[0]|04 00 01" \
        "$(cli unset-layer 1 | tail -1)|$(sent | grep '^04' | cut -d' ' -f1-3)"
    check "status-led 4 on" "[0]|07 04 01" "$(cli status-led 4 on | tail -1)|$(sent | grep '^07' | cut -d' ' -f1-3)"
    check "color, said as ever" "#abcdef|[0]|09 ab cd ef" \
        "$(cli color abcdef | paste -sd'|')|$(sent | grep '^09' | cut -d' ' -f1-4)"
    check "list: the board sysfs has, which is the daemon's, and nothing sent for it" \
        '[{"index":0,"name":"Moonlander Mark I","connected":true}]|[0]|' "$(cli list | paste -sd'|')|$(codes)"
    check "connect 0: the board kept by the name it gives itself" "Moonlander Mark I|[0]" "$(cli connect 0 | paste -sd'|')"
    check "and kept, the daemon that holds it is still the way: no handshake of the command's own" \
        "[0]|09 01 02 03|fe" "$(cli color 010203 | tail -1)|$(sent | cut -d' ' -f1-4 | sed 's/^fe .*/fe/' | paste -sd'|')"
    cli disconnect >/dev/null
    sent >/dev/null
}

# ── pairing again ────────────────────────────────────────────────────────────
step "pairing again, as after the machine slept"

check "pair: done" "[0]" "$(ask pair | tail -1)"
wait_for 3 status_is "$UP" && pass "and paired again" || bad "and paired again ($(cat "$RUN/status"))"
check "the second half of the handshake, the serial kept" "01 fe" "$(codes)"

# ── replug ───────────────────────────────────────────────────────────────────
step "unplugged and plugged back in: the board is paired again"

: > "$POPUPS"
board unplug; bus_unplug
if wait_for 3 popup_is "moonlander-off|Moonlander Mark I disconnected|||2000"; then
    pass "unplugged: said"
else
    bad "unplugged: said"; sed 's/^/         | /' "$POPUPS"
fi
waits "and nothing plugged in, to the status" 3 status_is "running: no ZSA keyboard plugged in"
check "a command with no board: sent on, for the command to open the board itself" "[3]" "$(ask layer 1 | tail -1)"
sent >/dev/null; : > "$POPUPS"
bus_plug; hid_plug; board replug
waits "plugged back in: paired again" 5 status_is "$UP"
check "with a whole handshake" "00 01 fe" "$(codes)"
check "and the layer it came up on, adopted silently" '{"arrivals":2,"layer":0,"plugged":true,"why":""}|moonlander|Moonlander Mark I connected|||2000' \
    "$(cat "$RUN/layer")|$(paste -sd'|' "$POPUPS")"
stop

# ── no daemon: the board opened for each verb ────────────────────────────────
step "no daemon running: jayos-moonlander opens the board for each verb, through once"

sent >/dev/null
OUT=$(cli status)
check "status: the board paired for it, the layer it said at pairing named" \
    "direct|true|0|Base|xbJpL/q8Rm2a|6|[0]" \
    "$(head -1 <<< "$OUT" | jq -r '"\(.transport)|\(.available)|\(.layer)|\(.layerName)|\(.firmware)|\(.protocol)"')|$(tail -1 <<< "$OUT")"
check "with a whole handshake, and nothing else sent" "00 01 fe" "$(codes)"
check "layer 2: a handshake, then paired again, SET_LAYER on 2 and the barrier" "[0]|00|01|fe|01|04 01 02|fe" \
    "$(cli layer 2 | tail -1)|$(sent | cut -d' ' -f1-3 | sed -E 's/^(00|01|fe) .*/\1/' | paste -sd'|')"
check "unset-layer: the layer the board said at pairing, turned off" "[0]|04 00 02" \
    "$(cli unset-layer | tail -1)|$(sent | grep '^04' | cut -d' ' -f1-3)"
check "key-color: one connection for every key, each at its LED" "[0]|06 05 ff 00 00|06 44 00 ff 00|1" \
    "$(cli key-color '1=#ff0000' '71=#00ff00' | tail -1)|$(sent | tee "$WORK/kc" | grep '^06' | paste -sd'|')|$(grep -c '^00' "$WORK/kc")"
check "brightness down 2" "[0]|08 00|08 00" "$(cli brightness down 2 | tail -1)|$(sent | grep '^08' | cut -d' ' -f1-2 | paste -sd'|')"
check "status-led restore: all six off, then handed back" "[0]|6|0a 00" \
    "$(cli status-led restore | tail -1)|$(sent | tee "$WORK/sl" | grep -c '^07 0[0-5] 00')|$(grep '^0a' "$WORK/sl" | cut -d' ' -f1-2)"
board mode rgb-error
check "a board that refuses a colour: its words, and 1" \
    "the board's firmware has no RGB lighting to control|[1]" "$(cli color 445566 | paste -sd'|')"
board mode rgb-ok
sent >/dev/null
check "list: sysfs's board, and the board sent nothing" '[{"index":0,"name":"Moonlander Mark I","connected":true}]|[0]|' \
    "$(cli list | paste -sd'|')|$(codes)"
check "connect 0, then a colour: the board it names, opened by that name" "Moonlander Mark I|[0]|[0]|00 01 fe 09 fe" \
    "$(cli connect 0 | paste -sd'|')|$(cli color 123456 | tail -1)|$(codes)"
mkdir -p "$WORK/home/.local/state/jayos-moonlander"
echo Voyager > "$WORK/home/.local/state/jayos-moonlander/keyboard"
check "a chosen board that is not plugged in: said, and the board that is sent nothing" \
    "Voyager, the keyboard chosen with connect, is not plugged in|[1]|" "$(cli layer 1 | paste -sd'|')|$(codes)"
check "and status says the same" '{"available":false,"reason":"Voyager, the keyboard chosen with connect, is not plugged in"}|[0]' \
    "$(cli status | paste -sd'|')"
check "disconnect: the choice forgotten, and the board reached again" "[0]|[0]" \
    "$(cli disconnect)|$(cli color restore | tail -1)"
sent >/dev/null
board mode no-pair
check "a board that will not pair: said, and 1" "the board did not pair|[1]" "$(cli layer 1 | paste -sd'|')"
OUT=$(cli status)
check "and status says why, over the board's own way" '{"available":false,"reason":"the board did not pair","transport":"direct"}|[0]' \
    "$(paste -sd'|' <<< "$OUT")"
board mode pair
sent >/dev/null

# ── firmware that says no layer at pairing ───────────────────────────────────
step "firmware23 and 24: no layer at pairing, so its first is a change"

board mode no-layer-at-pairing protocol=4
: > "$POPUPS"; sent >/dev/null
start
waits "paired, and the status says the layer comes at its next change" 4 \
    status_is "$UP, which says its layer when it next changes"
check "the layer file: none, and why" '{"arrivals":1,"layer":null,"plugged":true,"why":"the board says its layer when it next changes"}' \
    "$(cat "$RUN/layer")"
board layer 1
if wait_for 3 popup_is "moonlander-layer|Symbols layer|||1200"; then
    pass "its first layer is somebody's key, and announced"
else
    bad "its first layer is somebody's key, and announced"; sed 's/^/         | /' "$POPUPS"
fi
check "commands still go: protocol 4 is the oldest this drives" "[0]" "$(ask color restore | tail -1)"
stop
board mode layer-at-pairing protocol=6

# ── a board Keymapp holds ────────────────────────────────────────────────────
step "a board that will not pair while Keymapp runs: Keymapp has the board, and it is not asked every second"

# A process the kernel names keymapp, as Keymapp's own is: sleep, by another
# name. Only for as long as these cases need it.
mkdir -p "$WORK/kbin"; cp "$(command -v sleep)" "$WORK/kbin/keymapp"
"$WORK/kbin/keymapp" 60 & KM=$!; KIDS+=("$KM")
board mode no-pair
sent >/dev/null
start
waits "the status says Keymapp has the board" 5 status_is "running: Moonlander Mark I plugged in; no layer popups: Keymapp has the board"
check "and the layer file" '{"arrivals":1,"layer":null,"plugged":true,"why":"Keymapp has the board"}' "$(cat "$RUN/layer")"
check "and a command is sent on, for the command to open the board itself" "[3]" "$(ask color restore | tail -1)"
sleep 8
TRIES=$(sent | grep -c '^01 ')
if (( TRIES >= 2 && TRIES <= 3 )); then
    pass "in about eleven seconds, $TRIES pairings tried: two seconds after the first failure, four after the second"
else
    bad "in about eleven seconds, $TRIES pairings tried, where two or three back off"
fi
kill "$KM" 2>/dev/null; wait "$KM" 2>/dev/null
stop
sent >/dev/null
start
waits "with no Keymapp running, the same board did not pair, and says that" 5 \
    status_is "running: Moonlander Mark I plugged in; no layer popups: the board did not pair"
stop
board mode pair

# ── auto: Keymapp's API where it answers, the board where it does not ───────
step "auto: Keymapp's API where it answers with the board, the board's own connection where it stops"

cat > "$WORK/keymapp.py" <<'PY'
import os, socket, struct, sys
path = sys.argv[1]
if os.path.exists(path):
    os.unlink(path)
server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
server.bind(path)
server.listen(8)

def frame(kind, flags, stream, payload):
    return len(payload).to_bytes(3, "big") + bytes([kind, flags]) + stream.to_bytes(4, "big") + payload

def field(n, b):
    return bytes([n << 3 | 2, len(b)]) + b

def exact(conn, n):
    buf = b""
    while len(buf) < n:
        chunk = conn.recv(n - len(buf))
        if not chunk:
            raise EOFError
        buf += chunk
    return buf

while True:
    conn, _ = server.accept()
    try:
        conn.settimeout(2)
        exact(conn, 24)
        conn.sendall(frame(4, 0, 0, b""))
        while True:
            head = exact(conn, 9)
            exact(conn, int.from_bytes(head[:3], "big"))
            if head[3] == 0 and head[4] & 1:
                break
        board = field(1, b"Moonlander MK1") + field(2, b"suite") + bytes([3 << 3, 1])
        message = field(1, b"9.9.9-suite") + field(2, board)
        body = b"\x00" + struct.pack(">I", len(message)) + message
        conn.sendall(frame(1, 4, 1, b"\x88") + frame(0, 0, 1, body) + frame(1, 5, 1, b"\x88"))
    except Exception:
        pass
    finally:
        conn.close()
PY
python3 -I "$WORK/keymapp.py" "$WORK/keymapp.sock" >/dev/null 2>&1 & KMAPI=$!; KIDS+=("$KMAPI")
wait_for 3 test -S "$WORK/keymapp.sock"
TRANSPORT=auto
sent >/dev/null
start
waits "Keymapp's API answers with the board: the layer from Keymapp, as before 1.1.0" 4 \
    status_is "running: Moonlander Mark I plugged in; layers from Keymapp"
sleep 1
check "and the board was never opened: nothing sent to it" "" "$(codes)"
check "a command is sent on, for the command to open the board itself" "[3]" "$(ask layer 1 | tail -1)"
kill "$KMAPI" 2>/dev/null; wait "$KMAPI" 2>/dev/null; rm -f "$WORK/keymapp.sock"
waits "Keymapp gone: the board's own connection takes the layer" 6 status_is "$UP"
check "with the handshake" "00 01 fe" "$(codes)"
check "and the commands" "[0]" "$(ask layer 1 | tail -1)"
stop
TRANSPORT=direct

# ── Oryx, asked for ──────────────────────────────────────────────────────────
step "--oryx: the daemon hands the opt-in to the names' helper"

rm -f "$ORYX_SEEN"
start
wait_for 4 test -s "$ORYX_SEEN" || true
check "without it, the helper is not asked to read Oryx" "unset" "$(cat "$ORYX_SEEN" 2>/dev/null)"
stop
rm -f "$ORYX_SEEN"
start --oryx
wait_for 4 test -s "$ORYX_SEEN" || true
check "with it, the helper is asked to, as JAYOS_MOONLANDER_ORYX asks it" "1" "$(cat "$ORYX_SEEN" 2>/dev/null)"
stop

# ── quiet ────────────────────────────────────────────────────────────────────
step "--no-popups: the connection, the files and the socket, and no popup"

: > "$POPUPS"
start --no-popups
waits "paired, quiet" 4 status_is "$UP"
board layer 2
wait_for 3 layer_is '{"arrivals":1,"layer":2,"plugged":true,"why":""}' && pass "the layer still read, into the layer file" \
    || bad "the layer still read, into the layer file ($(cat "$RUN/layer"))"
sleep 1
check "and nothing shown" "" "$(cat "$POPUPS")"
check "and the socket still served" "[0]" "$(ask color restore | tail -1)"
board layer 0
wait_for 3 layer_is '{"arrivals":1,"layer":0,"plugged":true,"why":""}' || true
stop
sent >/dev/null

# ── the probe ────────────────────────────────────────────────────────────────
step "the probe says what it hears, and nothing of a keystroke"

sent >/dev/null
( sleep 1.5; board keys 20; sleep 0.5; board layer 2 ) &
OUT=$(daemon_env timeout 3.5 "$REAL" --probe 2>&1 </dev/null)
has "probe: the transport" "$OUT" '^transport: direct$'
has "and the pairing, with the serial and the protocol" "$OUT" \
    "^  paired with Moonlander Mark I \(xbJpL/q8Rm2a, protocol 6\), on layer [0-9]$"
has "and the layer the board moved to" "$OUT" '^  Media layer$'
check "and no line that is not one of those: the keystrokes between them said nothing" "" \
    "$(grep -vE '^(watching .* for hotplug|transport: direct|  pairing with the board|  paired with Moonlander Mark I .*|  Media layer)$' <<< "$OUT")"
check "and it served no socket of its own: the daemon's is not there" "" \
    "$(find "$WORK/run/jayos-moonlander" -mindepth 1 ! -name board.sock 2>/dev/null)"

# ── no access ────────────────────────────────────────────────────────────────
step "a node nobody opened to you"

if (( EUID == 0 )); then
    skip "a node closed to you not exercised: root opens any node"
else
    chmod 000 "$(readlink "$ROOT/dev/hidraw3")"
    start
    waits "the status says no udev rule opens it" 4 \
        status_is "running: Moonlander Mark I plugged in; no layer popups: no udev rule opens the board to you"
    stop
    chmod 600 "$(readlink "$ROOT/dev/hidraw3")"
fi

echo
printf '%d passed, %d failed' "$PASS" "$FAIL"
(( SKIP )) && printf ', %d not exercised' "$SKIP"
printf '\n'
(( FAIL == 0 ))
