#!/usr/bin/env bash
#
# jayos-moonlander, the command: every verb against a stand-in
# jayos-moonlander-osd, the package's own way to the board, the real daemon
# client against a fake daemon, and `access` over udev rules written here.
#
#   tests/shell/test-cli.sh
#
# Exit 0 when every case passed, 1 when one failed, 2 when nothing could be
# examined (no jq, or no CLI). Counted skips print `  skip <what> not
# exercised: <why>`, as JayOS's suites do.
#
# WHY THIS EXISTS. These verbs were JayOS's moonlander.sh until 2026-11-12,
# where every kontroll call in it had once stopped matching kontroll and
# nothing said so, since each call's output went to /dev/null. Until 1.2.0
# they went through kontroll wherever the daemon did not hold the board.
# Since 1.2.0 nothing does: every verb is a request to
# `jayos-moonlander-osd ask`, the daemon's socket, and where that says "not
# mine", to `jayos-moonlander-osd once`, which opens the board itself. The
# stand-in below records which of the two each verb asked and what, and
# answers by rules a case writes; tests/shell/test-direct.sh runs the real
# one against a fake board. A kontroll that records any call is on the PATH
# throughout, and the last case holds that it was never run.
#
# JAYOS_MOONLANDER_CLI names the command to run, src/jayos-moonlander unless
# set; the layer names come from a stand-in jayos-keymapp-layers either way,
# since tests/shell/test-layers.sh runs the real one.
#
# EVERY CASE RUNS UNDER A PATH BUILT HERE, never the machine's /usr/bin.
# $SYSBIN is the machine's own commands without kontroll and keymapp, so a
# case answers the same in a container and beside a keyboard, and none
# reaches a real board.

set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
CLI="${JAYOS_MOONLANDER_CLI:-$ROOT/src/jayos-moonlander}"
RULE="$ROOT/share/udev/70-zsa-uaccess.rules"

for f in "$CLI" "$RULE"; do
    [[ -r "$f" ]] || { echo "missing $f" >&2; exit 2; }
done
command -v jq >/dev/null 2>&1 || { echo "jq is required"; exit 2; }

WORK="$(mktemp -d "${TMPDIR:-/tmp}/jayos-moonlander-cli.XXXXXX")" || exit 2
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
has() { if grep -qE -- "$3" <<< "$2"; then pass "$1"; else bad "$1"; printf '%s\n' "$2" | sed 's/^/         | /' | head -8; fi; }
step() { printf '\n\033[1m%s\033[0m\n' "$1"; }
strip_sh() { sed -E '/^[[:space:]]*#/d; s/[[:space:]]+#.*$//' "$1"; }

# ── the verbs, against a stand-in jayos-moonlander-osd ───────────────────────
step "every verb asks the daemon, then opens the board itself, and never kontroll"

FAKE="$WORK/fake"; mkdir -p "$FAKE" "$WORK/home"

# The machine's commands, a link each, from /usr/bin and then /bin, with
# kontroll and keymapp left out. One ln for all of them, since a process a
# link would cost seconds over the thousands of names an Arch /usr/bin
# holds; it makes no link over one it has made, so of a name in both the
# first stays, as PATH would find it, and the refusal it prints for the
# other, every name where /bin is /usr/bin, is no fault.
SYSBIN="$WORK/sysbin"; mkdir -p "$SYSBIN"
LINKS=()
for f in /usr/bin/* /bin/*; do
    case "${f##*/}" in kontroll | keymapp) continue ;; esac
    LINKS+=("$f")
done
(( ${#LINKS[@]} )) && ln -s -t "$SYSBIN" -- "${LINKS[@]}" 2>/dev/null

# jayos-moonlander-osd: records each call as `ask <request>` or
# `once [<board>] <request>` in $OLOG, then answers. A rule in $ORULES is
# `<ask|once><TAB><request prefix><TAB><exit status><TAB><answer>`, and the
# first whose mode and prefix match is the answer; with none, `{"ok":true}`
# and 0. NO_DAEMON makes every `ask` the client's "nothing listening", 3;
# OHANG=ask or OHANG=once makes that mode never answer.
OLOG="$WORK/osd.log"; ORULES="$WORK/osd.rules"; : > "$OLOG"; : > "$ORULES"
cat > "$FAKE/jayos-moonlander-osd" <<STUB
#!/usr/bin/env bash
mode="\${1:-}"; shift
board=""
if [[ "\$mode" == once && "\${1:-}" == --board ]]; then board="\$2"; shift 2; fi
line="\$*"
printf '%s\n' "\$mode\${board:+ [\$board]} \$line" >> "$OLOG"
[[ "\${OHANG:-}" == "\$mode" ]] && exec sleep 60
if [[ "\$mode" == ask && -n "\${NO_DAEMON:-}" ]]; then
    echo "no jayos-moonlander-osd answers at /run/user/0/jayos-moonlander/board.sock" >&2
    exit 3
fi
while IFS=\$'\t' read -r m prefix st answer; do
    [[ "\$m" == "\$mode" ]] || continue
    if [[ "\$line" == "\$prefix" || "\$line" == "\$prefix "* ]]; then
        printf '%s\n' "\$answer"
        exit "\$st"
    fi
done < "$ORULES"
echo '{"ok":true}'
STUB
# kontroll, were the command to look for one: it writes down that it ran.
KLOG="$WORK/kontroll.log"; : > "$KLOG"
printf '#!/usr/bin/env bash\nprintf "%%s\\n" "$*" >> %q\nexit 0\n' "$KLOG" > "$FAKE/kontroll"
# The layer names, by index, as jayos-keymapp-layers' `name` prints them.
cat > "$FAKE/jayos-keymapp-layers" <<'STUB'
#!/usr/bin/env bash
[[ "${1:-}" == name ]] || { echo '{"names":["Base","Symbols","Media"],"error":""}'; exit 0; }
case "$2" in 0) echo Base ;; 1) echo Symbols ;; 2) printf 'Tab\there "q" back\\\n' ;; 3) echo Layer ;; *) echo ;; esac
STUB
chmod +x "$FAKE"/*

check "the PATH every case runs under has bash and jq, and no kontroll or Keymapp of the machine's" \
    "bash jq" \
    "$(env -i PATH="$SYSBIN" bash -c 'for c in bash jq kontroll keymapp; do command -v "$c" >/dev/null && printf "%s\n" "$c"; done' | paste -sd' ')"
check "and no case runs under the machine's own /usr/bin or /bin" "" \
    "$(grep -nE 'PATH="([^"]*[:-])?(/usr)?/bin[:"}]' <<< "$(strip_sh "${BASH_SOURCE[0]}")")"
check "and the command names no kontroll outside its comments" "" \
    "$(grep -n kontroll <<< "$(strip_sh "$CLI")")"

ml() { # ml <verb...> -> stdout and stderr, then [status]
    env -i HOME="$WORK/home" PATH="$FAKE:$SYSBIN" QS_PKG_BIN_DIR="${OSD_DIR:-$FAKE}" JAYOS_MOONLANDER_LIMIT=2 \
        ${NO_DAEMON:+NO_DAEMON=1} ${OHANG:+OHANG=$OHANG} \
        bash "$CLI" "$@" 2>&1
    echo "[$?]"
}
asked() { paste -sd'|' "$OLOG"; : > "$OLOG"; }
rules() { printf '%s\n' "$@" > "$ORULES"; }
kept() { [[ -e "$CHOSEN" ]] && cat "$CHOSEN" || echo none; }
CHOSEN="$WORK/home/.local/state/jayos-moonlander/keyboard"
T=$'\t'
READY='{"ok":true,"transport":"direct","state":"ready","board":"Moonlander Mark I","firmware":"xbJpL/q8Rm2a","protocol":6,"layer":1,"why":""}'
ANSWER='{"available":true,"connected":true,"keyboard":"Moonlander Mark I","layer":1,"layerName":"Symbols","keymappApi":false,"transport":"direct","firmware":"xbJpL/q8Rm2a","protocol":6}'

# status
rules "ask${T}status${T}0${T}$READY"
check "status: the daemon's board, layer and its name, serial and protocol, and the board not opened again" \
    "$ANSWER|[0]|ask status" "$(ml status | paste -sd'|')|$(asked)"
check "and status is what no verb means" "$ANSWER|[0]" "$(ml | paste -sd'|')"
asked >/dev/null
rules "ask${T}status${T}0${T}"'{"ok":true,"transport":"direct","state":"ready","board":"Moon\\lander \"MK1\"","firmware":"xbJpL/q8Rm2a","protocol":6,"layer":2,"why":""}'
OUT=$(ml status | head -1); asked >/dev/null
check "a keyboard name with a backslash and quotes survives the JSON" 'Moon\lander "MK1"' "$(jq -r .keyboard <<< "$OUT")"
check "and a layer name with a tab, quotes and a trailing backslash" $'Tab\there "q" back\\' "$(jq -r .layerName <<< "$OUT")"
rules "ask${T}status${T}0${T}"'{"ok":true,"transport":"direct","state":"ready","board":"Moonlander Mark I","firmware":"x","protocol":6,"layer":3,"why":""}'
check "a layer titled only \"Layer\", Oryx's title for one nobody named, has no name" "3|" \
    "$(ml status | head -1 | jq -r '"\(.layer)|\(.layerName)"')"
rules "ask${T}status${T}0${T}"'{"ok":true,"transport":"direct","state":"ready","board":"Moonlander Mark I","firmware":"x","protocol":4,"layer":null,"why":"the board says its layer when it next changes"}'
check "a board that has not said its layer: null, not layer 0, and no name" "null||4" \
    "$(ml status | head -1 | jq -r '"\(.layer)|\(.layerName)|\(.protocol)"')"
asked >/dev/null
rules "ask${T}status${T}0${T}"'{"ok":true,"transport":"keymapp","state":"ready","board":"Moonlander MK1","firmware":"x","protocol":null,"layer":1,"why":""}'
check "a daemon reading Keymapp's API: Keymapp's board and layer, its API there, and the board not opened" \
    '{"available":true,"connected":true,"keyboard":"Moonlander MK1","layer":1,"layerName":"Symbols","keymappApi":true,"transport":"keymapp","firmware":"x","protocol":null}|[0]|ask status' \
    "$(ml status | paste -sd'|')|$(asked)"
rules "ask${T}status${T}0${T}"'{"ok":true,"transport":"keymapp","state":"down","board":null,"firmware":null,"protocol":null,"layer":null,"why":"Keymapp is connected to no keyboard"}' \
      "once${T}status${T}0${T}$READY"
check "Keymapp with no board: the board asked itself, once" "direct|true|ask status|once status" \
    "$(ml status | head -1 | jq -r '"\(.transport)|\(.available)"')|$(asked)"
rules "ask${T}status${T}0${T}"'{"ok":true,"transport":"direct","state":"down","board":"Moonlander Mark I","firmware":null,"protocol":null,"layer":null,"why":"Keymapp has the board"}'
check "the daemon's own connection down: its reason and its way, and the node it is trying not opened again" \
    '{"available":false,"reason":"Keymapp has the board","transport":"direct"}|[0]|ask status' \
    "$(ml status | paste -sd'|')|$(asked)"
rules "ask${T}status${T}0${T}"'{"ok":true,"transport":"direct","state":"pairing","board":"Moonlander Mark I","firmware":null,"protocol":null,"layer":null,"why":"pairing with the board"}'
check "and still pairing: said, and not paired over" '{"available":false,"reason":"pairing with the board","transport":"direct"}|ask status' \
    "$(ml status | head -1)|$(asked)"
rules "ask${T}status${T}0${T}"'{"ok":true,"transport":null,"state":"idle","board":null,"firmware":null,"protocol":null,"layer":null,"why":"no ZSA keyboard plugged in"}'
check "nothing plugged in: said, with no way named" '{"available":false,"reason":"no ZSA keyboard plugged in"}|[0]' \
    "$(ml status | paste -sd'|')"
asked >/dev/null
rules "once${T}status${T}0${T}$READY"
check "no daemon: the board opened for status alone" "$ANSWER|[0]|ask status|once status" \
    "$(NO_DAEMON=1 ml status | paste -sd'|')|$(asked)"
rules "once${T}status${T}0${T}"'{"ok":true,"transport":"direct","state":"down","board":"Moonlander Mark I","firmware":null,"protocol":null,"layer":null,"why":"no udev rule opens the board to you"}'
check "and the board's node closed to you: why, and the way" \
    '{"available":false,"reason":"no udev rule opens the board to you","transport":"direct"}|[0]' \
    "$(NO_DAEMON=1 ml status | paste -sd'|')"
asked >/dev/null
check "no jayos-moonlander-osd at all: said" \
    "{\"available\":false,\"reason\":\"jayos-moonlander-osd is not installed at $WORK/nowhere/jayos-moonlander-osd\"}|[0]" \
    "$(OSD_DIR="$WORK/nowhere" ml status | paste -sd'|')"
SOCK="$WORK/home/.config/.keymapp/keymapp.sock"
mkdir -p "${SOCK%/*}"
rules "ask${T}status${T}0${T}$READY"
if command -v python3 >/dev/null 2>&1 \
        && python3 -c 'import socket, sys; socket.socket(socket.AF_UNIX).bind(sys.argv[1])' "$SOCK" 2>/dev/null; then
    check "over the board's own connection, Keymapp's API there where its socket is" "true" \
        "$(ml status | head -1 | jq -r .keymappApi)"
    rm -f "$SOCK"
else
    skip "Keymapp's socket beside the board's own connection not exercised: python3 could not make one"
fi
asked >/dev/null

# the verbs that set something
rules
check "layer 3: one request to the daemon, and the board not opened" "[0]|ask layer 3" "$(ml layer 3)|$(asked)"
check "layer 007: in base 10" "ask layer 7" "$(ml layer 007 >/dev/null; asked)"
check "layer --stdin: refused, nothing asked" "[1]|" "$(ml layer --stdin | tail -1)|$(asked)"
rules "ask${T}color${T}1${T}"'{"ok":false,"error":"the board'"'"'s firmware has no RGB lighting to control"}'
check "a command the board refused: its words, 1, and the board not opened again" \
    "the board's firmware has no RGB lighting to control|[1]|ask color #445566" \
    "$(ml color '#445566' | paste -sd'|')|$(asked)"
rules "ask${T}layer${T}3${T}"'{"ok":false,"fallback":true,"error":"this daemon reads the board through Keymapp'"'"'s API"}'
check "a command the daemon says is not its: the board opened for it" "[0]|ask layer 2|once layer 2" \
    "$(ml layer 2)|$(asked)"
rules "once${T}layer${T}1${T}"'{"ok":false,"error":"no udev rule opens the board to you"}'
check "no daemon, and a board that will not open: its reason, and 1" \
    "no udev rule opens the board to you|[1]|ask layer 2|once layer 2" \
    "$(NO_DAEMON=1 ml layer 2 | paste -sd'|')|$(asked)"
rules
check "no daemon: every verb the board's, by the same requests" \
    "ask unset-layer|once unset-layer|ask unset-layer 2|once unset-layer 2|ask brightness up 3|once brightness up 3|ask color restore|once color restore|ask key-color 1=#ff0000 71=#00ff00|once key-color 1=#ff0000 71=#00ff00|ask status-led 2 on|once status-led 2 on" \
    "$(for v in unset-layer 'unset-layer 2' 'brightness up 3' 'color restore' 'key-color 1=#ff0000 71=00ff00' 'status-led 2 on'; do
        # shellcheck disable=SC2086
        NO_DAEMON=1 ml $v >/dev/null; done; asked)"
check "and no jayos-moonlander-osd at all: a failure that says so" \
    "jayos-moonlander-osd is not installed at $WORK/nowhere/jayos-moonlander-osd|[1]" \
    "$(OSD_DIR="$WORK/nowhere" ml layer 2 | paste -sd'|')"
check "unset-layer: the layer the board is on, which the daemon knows" "[0]|ask unset-layer" "$(ml unset-layer)|$(asked)"
check "unset-layer 2: the firmware's layer_off, of layer 2" "[0]|ask unset-layer 2" "$(ml unset-layer 2)|$(asked)"
check "unset-layer x: refused, nothing asked" "[1]|" "$(ml unset-layer x | tail -1)|$(asked)"
check "brightness up 3" "ask brightness up 3" "$(ml brightness up 3 >/dev/null; asked)"
check "brightness down: one step" "ask brightness down 1" "$(ml brightness down >/dev/null; asked)"
check "brightness up 08: eight steps, not an octal error" "ask brightness up 8" "$(ml brightness up 08 >/dev/null; asked)"
for bad_args in "sideways" "up 0" "up 256" "up x"; do
    # shellcheck disable=SC2086
    check "brightness $bad_args: refused, nothing asked" "[1]|" "$(ml brightness $bad_args | tail -1)|$(asked)"
done
check "color restore: the layout's own colours back, and nothing said" "[0]|ask color restore" "$(ml color restore)|$(asked)"
check "color #89b4fa: held, and said" "#89b4fa|[0]|ask color #89b4fa" "$(ml color '#89b4fa' | paste -sd'|')|$(asked)"
check "and without its #" "#cba6f7|[0]|ask color #cba6f7" "$(ml color cba6f7 | paste -sd'|')|$(asked)"
for bad_colour in "" "not-a-colour" "#12345" "#1234567" "--stdin" "#12345g"; do
    check "color '$bad_colour': refused, nothing asked" "[1]|" "$(ml color "$bad_colour" | tail -1)|$(asked)"
done
check "key-color: every key in one request" "[0]|ask key-color 1=#ff0000 71=#00ff00" \
    "$(ml key-color '1=#ff0000' 71=00ff00)|$(asked)"
for bad_pairs in "" "1" "1=#12345g" "x=#ff0000" "1=#ff0000 --stdin" "1000=#ff0000"; do
    # shellcheck disable=SC2086
    check "key-color '$bad_pairs': refused, nothing asked" "[1]|" "$(ml key-color $bad_pairs | tail -1)|$(asked)"
done
check "status-led 2 on, 5 off and restore" "ask status-led 2 on|ask status-led 5 off|ask status-led restore" \
    "$(ml status-led 2 on >/dev/null; ml status-led 5 off >/dev/null; ml status-led restore >/dev/null; asked)"
for bad_led in "6 on" "2" "2 dim" "" "-1 on"; do
    # shellcheck disable=SC2086
    check "status-led '$bad_led': refused, nothing asked" "[1]|" "$(ml status-led $bad_led | tail -1)|$(asked)"
done
check "any other verb: refused, nothing asked" "[1]|" "$(ml sideways | tail -1)|$(asked)"
check "version: VERSION's" "$(cat "$ROOT/VERSION")|[0]" "$(ml version | paste -sd'|')"

# Every call bounded, since JayOS runs `color` in the wallpaper's background
# and `layer` from a keybinding, where a stuck call is a process nobody sees.
# JAYOS_MOONLANDER_LIMIT shortens the bound to two seconds here.
T0=$SECONDS
OUT=$(OHANG=ask ml layer 2); A=$(asked)
check "a daemon that never answers: given up on, and the board opened instead, within the bound" \
    "[0]|ask layer 2|once layer 2|yes" "$OUT|$A|$( (( SECONDS - T0 <= 5 )) && echo yes || echo "no, $(( SECONDS - T0 ))s")"
T0=$SECONDS
OUT=$(NO_DAEMON=1 OHANG=once ml layer 2); asked >/dev/null
check "and a board that never answers: a failure that says so, within the bound" \
    "the board did not answer within 2 seconds|[1]|yes" \
    "$(paste -sd'|' <<< "$OUT")|$( (( SECONDS - T0 <= 5 )) && echo yes || echo "no, $(( SECONDS - T0 ))s")"
check "and every jayos-moonlander-osd the command runs is bounded" "" \
    "$(grep -nE '"\$OSD"' <<< "$(strip_sh "$CLI")" | grep -v 'timeout "\$LIMIT" "\$OSD"' | grep -v -- '-x "\$OSD"')"
check "and it reads nothing of the shell's: no settings.json, palette or session" "" \
    "$(grep -nE 'settings\.json|qs_settings|QS_COLORS|qs_colors|hyprctl|quickshell|SHELL_QML' <<< "$(strip_sh "$CLI")")"

# list, and the board the verbs reach where there are two.
rules "once${T}list${T}0${T}"'[{"index":0,"name":"Moonlander Mark I"},{"index":1,"name":"Voyager"}]'
check "list: the boards sysfs has, the first the one the verbs reach, and no daemon asked" \
    '[{"index":0,"name":"Moonlander Mark I","connected":true},{"index":1,"name":"Voyager","connected":false}]|[0]|once list' \
    "$(ml list | paste -sd'|')|$(asked)"
rules "once${T}list${T}0${T}[]"
check "none plugged in: [] and 0" "[]|[0]" "$(ml list | paste -sd'|')"
rules "once${T}list${T}2${T}"
check "a list that cannot be read: [] and 1, with the reason" "jayos-moonlander-osd could not list the boards|[]|[1]" \
    "$(ml list | paste -sd'|')"
check "and no jayos-moonlander-osd: [] and 1, saying so" \
    "jayos-moonlander-osd is not installed at $WORK/nowhere/jayos-moonlander-osd|[]|[1]" \
    "$(OSD_DIR="$WORK/nowhere" ml list | paste -sd'|')"
asked >/dev/null

rules "once${T}list${T}0${T}"'[{"index":0,"name":"Moonlander Mark I"},{"index":1,"name":"Voyager"}]' \
      "ask${T}status${T}0${T}$READY"
check "connect: any board, and none kept" "[0]|none|" "$(ml connect)|$(kept)|$(asked)"
check "connect 1: the list read, and the board kept by its name, which is said" "Voyager|[0]|once list|Voyager" \
    "$(ml connect 1 | paste -sd'|')|$(asked)|$(kept)"
check "and list marks the kept board, not the first" "false|true" \
    "$(ml list | head -1 | jq -r 'map(.connected) | join("|")')"
asked >/dev/null
check "a verb with Voyager kept and the daemon holding the Moonlander: Voyager opened, by its name" \
    "[0]|ask status|once [Voyager] layer 3" "$(ml layer 3)|$(asked)"
check "and status the same: Voyager's" "ask status|once [Voyager] status" "$(ml status >/dev/null; asked)"
rules "once${T}list${T}0${T}"'[{"index":0,"name":"Moonlander Mark I"},{"index":1,"name":"Voyager"}]' \
      "ask${T}status${T}0${T}"'{"ok":true,"transport":"direct","state":"ready","board":"Voyager","firmware":"a/b","protocol":6,"layer":0,"why":""}'
check "the daemon holding Voyager: the daemon asked, and nothing opened" "[0]|ask status|ask layer 3" \
    "$(ml layer 3)|$(asked)"
rules "once${T}layer${T}1${T}"'{"ok":false,"error":"Voyager, the keyboard chosen with connect, is not plugged in"}'
check "and Voyager unplugged: the failure the board's own way gives, not the other board" \
    "Voyager, the keyboard chosen with connect, is not plugged in|[1]|ask status|once [Voyager] layer 3" \
    "$(ml layer 3 | paste -sd'|')|$(asked)"
rules "once${T}list${T}0${T}"'[{"index":0,"name":"Moonlander Mark I"}]'
check "connect x: refused, nothing asked" "[1]|" "$(ml connect x | tail -1)|$(asked)"
check "connect 5, a keyboard the list does not have: refused, only the list asked, the choice kept" \
    "there is no keyboard 5 (jayos-moonlander list)|[1]|once list|Voyager" "$(ml connect 5 | paste -sd'|')|$(asked)|$(kept)"
check "disconnect: no board kept, and nothing asked" "[0]|none|" "$(ml disconnect)|$(kept)|$(asked)"
rules
check "and with none kept, the daemon alone asked again" "ask layer 1" "$(ml layer 1 >/dev/null; asked)"

# The layer names: through the package's own jayos-keymapp-layers, found
# where the package puts it, and the envelope even where it is missing.
check "layer-names: the helper's envelope" '{"names":["Base","Symbols","Media"],"error":""}' "$(ml layer-names | head -1)"
OUT=$(env -i HOME="$WORK/home" PATH="$FAKE:$SYSBIN" QS_PKG_BIN_DIR="$WORK/nowhere" bash "$CLI" layer-names 2>/dev/null); ST=$?
check "and with the helper missing, the same envelope saying so, and 0" \
    '{"names":[],"error":"jayos-keymapp-layers is not installed"}|0' "$OUT|$ST"
check "and in all of it, kontroll, there on the PATH, never ran" "" "$(cat "$KLOG")"

# ── the daemon's client, the real one ────────────────────────────────────────
step "the built jayos-moonlander-osd's ask and once, behind the command"

# The built daemon's client, `jayos-moonlander-osd ask`, against a fake
# daemon: python3 on the socket the client looks for, writing down each
# request and answering by rules a case writes -- a request that begins as a
# rule's first field gets that rule's answer, and anything else
# {"ok":true}. Where it says "not mine", the real `once` runs over a bus with
# no board, which says so. The real daemon's side is
# tests/shell/test-direct.sh's.
DBIN=$(realpath -m -- "${JAYOS_MOONLANDER_BIN_DIR:-$ROOT/target/release}/jayos-moonlander-osd")
if [[ ! -x "$DBIN" ]] || ! command -v python3 >/dev/null 2>&1; then
    skip "the real client not exercised: no built jayos-moonlander-osd, or no python3, to play the daemon"
else
    DRUN="$WORK/run"; RBIN="$WORK/realbin"; mkdir -p "$RBIN" "$WORK/nobus"
    ln -sf "$DBIN" "$RBIN/jayos-moonlander-osd"
    ln -sf "$FAKE/jayos-keymapp-layers" "$RBIN/jayos-keymapp-layers"
    DLOG="$WORK/daemon.log"; DRULES="$WORK/daemon.rules"; : > "$DLOG"; : > "$DRULES"
    cat > "$WORK/daemon.py" <<'PY'
import os, socket, sys
path, log_path, rules_path = sys.argv[1:4]
os.makedirs(os.path.dirname(path), mode=0o700, exist_ok=True)
if os.path.exists(path):
    os.unlink(path)
server = socket.socket(socket.AF_UNIX)
server.bind(path)
server.listen(8)
while True:
    conn, _ = server.accept()
    try:
        conn.settimeout(2)
        data = b""
        while b"\n" not in data:
            chunk = conn.recv(4096)
            if not chunk:
                break
            data += chunk
        line = data.split(b"\n")[0].decode()
        with open(log_path, "a") as log:
            log.write(line + "\n")
        reply = '{"ok":true}'
        for rule in open(rules_path).read().splitlines():
            prefix, _, answer = rule.partition("\t")
            if line == prefix or line.startswith(prefix + " "):
                reply = answer
                break
        conn.sendall((reply + "\n").encode())
    except Exception:
        pass
    finally:
        conn.close()
PY
    python3 -I "$WORK/daemon.py" "$DRUN/jayos-moonlander/board.sock" "$DLOG" "$DRULES" >/dev/null 2>&1 &
    DAEMON_PID=$!
    for _ in $(seq 30); do [[ -S "$DRUN/jayos-moonlander/board.sock" ]] && break; sleep 0.1; done
    drules() { printf '%s\n' "$@" > "$DRULES"; }
    dasked() { paste -sd'|' "$DLOG"; : > "$DLOG"; }
    dml() {
        env -i HOME="$WORK/home" PATH="$FAKE:$SYSBIN" QS_PKG_BIN_DIR="$RBIN" XDG_RUNTIME_DIR="$DRUN" \
            QS_USB_ROOT="$WORK/nobus" bash "$CLI" "$@" 2>&1
        echo "[$?]"
    }
    drules "status	$READY"
    check "status: the daemon's answer, through the real client" "$ANSWER|[0]|status" \
        "$(dml status | paste -sd'|')|$(dasked)"
    check "layer 2: one request on the socket" "[0]|layer 2" "$(dml layer 2)|$(dasked)"
    drules 'color	{"ok":false,"error":"the board'"'"'s firmware has no RGB lighting to control"}'
    check "a command the board refused: its words and 1" \
        "the board's firmware has no RGB lighting to control|[1]|color #445566" \
        "$(dml color '#445566' | paste -sd'|')|$(dasked)"
    drules 'layer	{"ok":false,"fallback":true,"error":"this daemon reads the board through Keymapp'"'"'s API"}'
    check "a command the daemon says is not its: the real once, which finds no board and says so" \
        "no ZSA keyboard plugged in|[1]|layer 2" "$(dml layer 2 | paste -sd'|')|$(dasked)"
    check "list: the real once's, from a bus with no board" "[]|[0]|" "$(dml list | paste -sd'|')|$(dasked)"
    kill "$DAEMON_PID" 2>/dev/null; wait "$DAEMON_PID" 2>/dev/null
    check "no daemon listening: the real once, saying there is no board" \
        '{"available":false,"reason":"no ZSA keyboard plugged in"}|[0]' "$(dml status | paste -sd'|')"
fi

# ── which udev rule lets you open a ZSA keyboard ─────────────────────────────
step "access says what the udev rules grant, not only that one names 3297"

# JayOS's doctor asked whether any rule named ZSA's vendor id, and so said
# "present" over a rule that grants nothing. The rules below are written here,
# in the shapes such rules take -- a group, a mode, an ENV alone, uaccess --
# and one in the shape of Arch's zsa-udev's 50-oryx.rules: no file of
# zsa-udev's is copied.
UD="$WORK/udev"; mkdir -p "$UD/etc" "$UD/lib" "$WORK/zsabus/sys/bus/usb/devices"
access() {
    env -i HOME="$WORK/home" PATH="${ACCESS_PATH:-$SYSBIN}" \
        ZSA_UDEV_DIRS="$UD/etc $UD/lib" QS_USB_ROOT="$WORK/zsabus" bash "$CLI" access 2>&1
    echo "[$?]"
}
check "no ZSA keyboard and no Keymapp: n/a, and nothing read" \
    "n/a: no ZSA keyboard is plugged in, and Keymapp is not installed|[0]" "$(access | paste -sd'|')"
mkdir -p "$FAKE/km"; printf '#!/usr/bin/env bash\n' > "$FAKE/km/keymapp"; chmod +x "$FAKE/km/keymapp"
check "Keymapp installed, and no rule: no, and why" "no: no udev rule names ZSA's vendor id, 3297|[1]" \
    "$(ACCESS_PATH="$FAKE/km:$SYSBIN" access | paste -sd'|')"
mkdir -p "$WORK/zsabus/sys/bus/usb/devices/1-4"; echo 3297 > "$WORK/zsabus/sys/bus/usb/devices/1-4/idVendor"
NOGROUP="zsa-suite-nogroup-$$"
printf 'SUBSYSTEM=="usb", ATTR{idVendor}=="3297", GROUP="%s"\n' "$NOGROUP" > "$UD/lib/50-oryx.rules"
check "a board plugged in, and a rule giving it to a group this machine lacks: no" \
    "no: 50-oryx.rules gives it to the group $NOGROUP, which this machine does not have|[1]" "$(access | paste -sd'|')"
OTHER=$(getent group | cut -d: -f1 | grep -vxF -f <(id -nG | tr ' ' '\n') | head -1)
if [[ -n "$OTHER" ]]; then
    printf 'SUBSYSTEM=="usb", ATTR{idVendor}=="3297", GROUP="%s"\n' "$OTHER" > "$UD/lib/50-oryx.rules"
    check "to a group that exists and you are not in: no" \
        "no: 50-oryx.rules gives it to the group $OTHER, which you are not in|[1]" "$(access | paste -sd'|')"
else
    skip "a group you are not in not exercised: every group on this machine is one of yours"
fi
printf 'SUBSYSTEM=="usb", ATTR{idVendor}=="3297", GROUP="%s"\n' "$(id -gn)" > "$UD/lib/50-oryx.rules"
check "to a group you are in: ok" "ok: 50-oryx.rules gives it to $(id -gn), which you are in|[0]" "$(access | paste -sd'|')"
printf '# SUBSYSTEM=="usb", ATTR{idVendor}=="3297", TAG+="uaccess"\nSUBSYSTEMS=="usb", ATTRS{idVendor}=="3297", \\\n    ENV{ID_MM_DEVICE_IGNORE}="1"\n' \
    > "$UD/lib/50-oryx.rules"
check "a rule naming 3297 across a continued line, granting nothing, and a comment that would: no" \
    "no: 50-oryx.rules names ZSA's vendor id and opens nothing|[1]" "$(access | paste -sd'|')"
printf 'SUBSYSTEMS=="usb", ATTRS{idVendor}=="3297", MODE:="0666"\n' > "$UD/lib/60-wide.rules"
check "a mode that opens it to every account: ok" "ok: 60-wide.rules opens it to every account on the machine|[0]" \
    "$(access | paste -sd'|')"
rm -f "$UD/lib/60-wide.rules"
# Arch's zsa-udev installs wally's 50-oryx.rules, whose 3297 line tags the
# raw HID node uaccess: a rule that opens the board, whatever this package
# once said of it. The earlier file is put back after, for the rows below.
cp "$UD/lib/50-oryx.rules" "$WORK/50-oryx.rules.kept"
printf '# Rules for Oryx web flashing and live training\nSUBSYSTEM=="hidraw", ATTRS{idVendor}=="3297", TAG+="uaccess"\n' \
    > "$UD/lib/50-oryx.rules"
check "zsa-udev's 50-oryx.rules, in its shape: ok, to whoever is at the machine" \
    "ok: 50-oryx.rules opens it to whoever is at the machine|[0]" "$(access | paste -sd'|')"
mv -f "$WORK/50-oryx.rules.kept" "$UD/lib/50-oryx.rules"
cp "$RULE" "$UD/lib/"
check "the rule this package ships: ok, to whoever is at the machine" \
    "ok: 70-zsa-uaccess.rules opens it to whoever is at the machine|[0]" "$(access | paste -sd'|')"
: > "$UD/etc/70-zsa-uaccess.rules"
check "and an empty file of its name in /etc masks it, as udev reads it" \
    "no: 50-oryx.rules names ZSA's vendor id and opens nothing|[1]" "$(access | paste -sd'|')"
rm -f "$UD/etc/70-zsa-uaccess.rules"
RULE_CODE=$(grep -vE '^[[:space:]]*#' "$RULE" | grep -v '^$')
check "the rule tags ZSA's raw HID node, its USB device and the Moonlander's bootloader, and nothing else" \
    'SUBSYSTEM=="hidraw", ATTRS{idVendor}=="3297", TAG+="uaccess"|SUBSYSTEM=="usb", ATTR{idVendor}=="3297", TAG+="uaccess"|SUBSYSTEM=="usb", ATTR{idVendor}=="0483", ATTR{idProduct}=="df11", TAG+="uaccess"' \
    "$(paste -sd'|' <<< "$RULE_CODE")"
check "and sorts before systemd's 73-seat-late.rules, which acts on the tag" "yes" \
    "$([[ "$(basename "$RULE")" < "73-seat-late.rules" ]] && echo yes || echo no)"

echo
printf '%d passed, %d failed' "$PASS" "$FAIL"
(( SKIP )) && printf ', %d not exercised' "$SKIP"
printf '\n'
(( FAIL == 0 ))
