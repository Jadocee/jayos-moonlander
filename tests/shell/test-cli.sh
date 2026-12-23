#!/usr/bin/env bash
#
# jayos-moonlander, the command: every verb against a stand-in kontroll, and
# `access` over udev rules written here.
#
#   tests/shell/test-cli.sh
#
# Exit 0 when every case passed, 1 when one failed, 2 when nothing could be
# examined (no jq, or no CLI). Counted skips print `  skip <what> not
# exercised: <why>`, as JayOS's suites do.
#
# WHY THIS EXISTS. These verbs were JayOS's moonlander.sh until 2026-11-12,
# and every kontroll call in it had once stopped matching kontroll:
# `set-layer 2`, `set-rgb-all r g b 0`, `unset-layer` and `set-brightness` are
# usage errors to 1.0.x, and each call's output went to /dev/null, so nothing
# changed and nothing said so. And `status` tested for a TCP port kontroll
# 1.0.1 and later never use on Linux. Each row below is a call as kontroll
# 1.0.4 takes it, run once against the real kontroll and a stand-in Keymapp
# (docs/MOONLANDER.md) and held here against a stand-in kontroll that records
# what it is asked. The cases came from JayOS's tools/test-moonlander.sh at
# fdde9c4, with the shell's verbs -- theme, panel, watch, qwerty -- left there.
# The rows for kontroll 2, which opens the board itself, are its calls as its
# source at v2.0.0 takes them and its sentences as that source says them:
# read, since no kontroll 2 has run here.
#
# JAYOS_MOONLANDER_CLI names the command to run, src/jayos-moonlander unless
# set; the layer names come from a stand-in jayos-keymapp-layers either way,
# since tests/shell/test-layers.sh runs the real one.
#
# EVERY CASE RUNS UNDER A PATH BUILT HERE, never the machine's /usr/bin. The
# cases that say kontroll or Keymapp is missing ran under PATH=/usr/bin:/bin,
# so they held only where neither is installed: where the Moonlander is set
# up, as on the machine that cuts a release, three fail, tools/release.sh
# refuses, and the command runs that machine's kontroll -- status, set-layer
# --index 2 and list -- which kontroll 2 sends to the board itself. $SYSBIN
# is the machine's own commands without those two, so a case answers the
# same in a container and beside a keyboard, and none reaches a real
# kontroll.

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

# ── the verbs, against a stand-in kontroll ───────────────────────────────────
step "jayos-moonlander asks kontroll 1.0.4 what it takes"

# kontroll: records its argv, one call a line, then answers. `--version` says
# $KVERSION, 1.0.4 unless set, and is recorded apart, in $VLOG, so that the
# calls a verb makes read the same under either kontroll. `status --json`
# prints $KANSWER and `list` $KLIST, or fails with its words when it starts
# `fail:`; anything kontroll would refuse as a usage error is refused here
# too, with its status 2 -- `--keyboard` among it under 1.x, which has no
# such flag -- so a call in the old spelling fails the way it failed on a
# real machine. KFAIL makes every other call fail as a Keymapp that does not
# answer would, and KHANG makes it, and `list`, hang.
FAKE="$WORK/fake"; mkdir -p "$FAKE" "$WORK/home"

# The machine's commands, a link each, from /usr/bin and then /bin, with
# kontroll and keymapp, the two names the command looks up, left out. One ln
# for all of them, since a process a link would cost seconds over the
# thousands of names an Arch /usr/bin holds; it makes no link over one it has
# made, so of a name in both the first stays, as PATH would find it, and the
# refusal it prints for the other, every name where /bin is /usr/bin, is no
# fault.
SYSBIN="$WORK/sysbin"; mkdir -p "$SYSBIN"
LINKS=()
for f in /usr/bin/* /bin/*; do
    case "${f##*/}" in kontroll | keymapp) continue ;; esac
    LINKS+=("$f")
done
(( ${#LINKS[@]} )) && ln -s -t "$SYSBIN" -- "${LINKS[@]}" 2>/dev/null
KLOG="$WORK/kontroll.log"
VLOG="$WORK/kontroll-version.log"
KANSWER="$WORK/kontroll-answer"
KLIST="$WORK/kontroll-list"
: > "$VLOG"; : > "$KLIST"
cat > "$FAKE/kontroll" <<STUB
#!/usr/bin/env bash
v="\${KVERSION:-1.0.4}"
if [[ "\$*" == --version ]]; then
    printf '%s\n' "\$*" >> "$VLOG"
    echo "Kontroll \$v"; exit 0
fi
printf '%s\n' "\$*" >> "$KLOG"
args="\$*"
if [[ "\${1:-}" == --keyboard ]]; then
    [[ "\$v" == 1.* ]] && { echo "error: unexpected argument '--keyboard' found" >&2; exit 2; }
    [[ "\${2:-}" =~ ^[0-9]+\$ ]] || { echo "error: invalid value for '--keyboard <INDEX>'" >&2; exit 2; }
    args="\${*:3}"
fi
case "\$args" in
    "status --json")
        a=\$(cat "$KANSWER")
        [[ "\$a" == fail:* ]] && { echo "\${a#fail:}" >&2; exit 1; }
        [[ "\$a" == old ]] && { echo "error: unexpected argument '--json' found" >&2; exit 2; }
        printf '%s\n' "\$a"; exit 0 ;;
    list)
        [[ -n "\${KHANG:-}" ]] && exec sleep 60
        a=\$(cat "$KLIST")
        [[ "\$a" == fail:* ]] && { echo "\${a#fail:}" >&2; exit 1; }
        [[ -n "\$a" ]] && printf '%s\n' "\$a"
        exit 0 ;;
    "set-layer --index "[0-9]*|"set-rgb-all --color #"??????" --sustain 0"|restore-rgb-leds|connect-any|"connect --index "[0-9]*|disconnect|\
"set-rgb --led "[0-9]*" --color #"??????" --sustain 0"|"set-status-led --led "[0-5]" --sustain 0"|"set-status-led --led "[0-5]" --off --sustain 0"|restore-status-leds|\
"increase-brightness --steps "[0-9]*|"decrease-brightness --steps "[0-9]*)
        [[ -n "\${KFAIL:-}" ]] && { echo "Keymapp socket not found" >&2; exit 1; }
        [[ -n "\${KHANG:-}" ]] && exec sleep 60
        exit 0 ;;
    *) echo "error: unexpected argument" >&2; exit 2 ;;
esac
STUB
# Keymapp's process, by name: present unless NO_KEYMAPP is set.
cat > "$FAKE/pgrep" <<'STUB'
#!/usr/bin/env bash
case "$*" in
    "-xi keymapp") [[ -z "${NO_KEYMAPP:-}" ]] ;;
    *) exit 1 ;;
esac
STUB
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

KVERSION=""
ml() { # ml <verb...> -> stdout, with $? the command's
    env -i HOME="$WORK/home" PATH="$FAKE:$SYSBIN" QS_PKG_BIN_DIR="$FAKE" \
        ${NO_KEYMAPP:+NO_KEYMAPP=1} ${KFAIL:+KFAIL=1} ${KHANG:+KHANG=1} ${KVERSION:+KVERSION=$KVERSION} \
        bash "$CLI" "$@" 2>/dev/null
}
ml_err() { # ml_err <verb...> -> stderr alone, with $? the command's
    # stderr alone, on purpose: 2>&1 first sends it where stdout goes, and
    # stdout is then sent away.
    # shellcheck disable=SC2069
    env -i HOME="$WORK/home" PATH="$FAKE:$SYSBIN" QS_PKG_BIN_DIR="$FAKE" \
        ${NO_KEYMAPP:+NO_KEYMAPP=1} ${KFAIL:+KFAIL=1} ${KHANG:+KHANG=1} ${KVERSION:+KVERSION=$KVERSION} \
        bash "$CLI" "$@" 2>&1 >/dev/null
}
calls() { cat "$KLOG" 2>/dev/null; : > "$KLOG"; }
# How many times kontroll was asked its version since the last call of this.
asked_version() { grep -c . "$VLOG"; : > "$VLOG"; }
kept() { [[ -e "$CHOSEN" ]] && cat "$CHOSEN" || echo none; }
CHOSEN="$WORK/home/.local/state/jayos-moonlander/keyboard"
kb() { printf '{"keymapp_version":"1.3.4","kontroll_version":"1.0.3","keyboard":%s}' "$1"; }

printf '%s' "$(kb '{"friendly_name":"Moonlander MK1","firmware_version":"x","current_layer":1}')" > "$KANSWER"
# 1.0.1's keys first, in 1.0.1's order, since JayOS reads them; then the
# transport, the serial and the protocol, which 1.1.0 adds.
check "status: the live layer and its name, Keymapp's API, which answered, and kontroll 1's way and serial" \
    '{"available":true,"connected":true,"keyboard":"Moonlander MK1","layer":1,"layerName":"Symbols","keymappApi":true,"transport":"keymapp","firmware":"x","protocol":null}' "$(ml status)"
check "asked as status --json, once" "status --json" "$(calls)"
check "and status is what no verb means" '{"available":true,"connected":true,"keyboard":"Moonlander MK1","layer":1,"layerName":"Symbols","keymappApi":true,"transport":"keymapp","firmware":"x","protocol":null}' "$(ml)"
calls >/dev/null
ml layer 2 >/dev/null; ml color '#89b4fa' >/dev/null; calls >/dev/null
check "with no board chosen, an answered status and a set ask kontroll nothing more, its version included" \
    "0" "$(asked_version)"

printf '%s' "$(kb '{"friendly_name":"Moon\\lander \"MK1\"","firmware_version":"x","current_layer":2}')" > "$KANSWER"
OUT=$(ml status); calls >/dev/null
check "a keyboard name with a backslash and quotes survives the JSON" 'Moon\lander "MK1"' "$(jq -r .keyboard <<< "$OUT")"
check "and a layer name with a tab, quotes and a trailing backslash" $'Tab\there "q" back\\' "$(jq -r .layerName <<< "$OUT")"

printf '%s' "$(kb '{"friendly_name":"Moonlander MK1","firmware_version":"x","current_layer":-1}')" > "$KANSWER"
check "a layer that is not a number reads 0" "0" "$(ml status | jq -r .layer)"
calls >/dev/null

printf '%s' "$(kb '{"friendly_name":"Moonlander MK1","firmware_version":"x","current_layer":3}')" > "$KANSWER"
check "a layer titled only \"Layer\", Oryx's title for one nobody named, has no name" "3|" \
    "$(ml status | jq -r '"\(.layer)|\(.layerName)"')"
calls >/dev/null

printf '%s' "$(kb null)" > "$KANSWER"
OUT=$(ml status); calls >/dev/null
check "Keymapp with no keyboard: unavailable" "false" "$(jq -r .available <<< "$OUT")"
has   "and says so" "$(jq -r .reason <<< "$OUT")" 'connected to no keyboard'

printf 'fail:Keymapp socket not found at /s/keymapp.sock, make sure Keymapp is running and the API is started.' > "$KANSWER"
OUT=$(NO_KEYMAPP=1 ml status); calls >/dev/null
check "no Keymapp process: Keymapp is not running" "Keymapp is not running" "$(jq -r .reason <<< "$OUT")"
OUT=$(ml status); calls >/dev/null
has   "Keymapp running, no answer: the API, with kontroll's own words" "$(jq -r .reason <<< "$OUT")" \
      "^Keymapp's API did not answer: start it in Keymapp's settings \(Keymapp socket not found at /s/keymapp\.sock"

printf 'old' > "$KANSWER"
OUT=$(ml status); calls >/dev/null
has   "a kontroll without status --json is named as too old" "$(jq -r .reason <<< "$OUT")" 'older than 1\.0\.3'

printf 'Keymapp version: 1.3.4' > "$KANSWER"
OUT=$(ml status); calls >/dev/null
check "an answer that is not JSON is no answer, not a keyboard" "false" "$(jq -r .available <<< "$OUT")"

OUT=$(env -i HOME="$WORK/home" PATH="$SYSBIN" bash "$CLI" status 2>/dev/null)
check "no kontroll: says so" '{"available":false,"reason":"kontroll not installed"}' "$OUT"
OUT=$(env -i HOME="$WORK/home" PATH="$SYSBIN" bash "$CLI" layer 2 2>&1); ST=$?
check "and a verb that sets something fails, saying why" "1|kontroll is not installed" "$ST|$OUT"

ml layer 3 >/dev/null; check "layer 3: set-layer --index 3" "set-layer --index 3" "$(calls)"
ml layer --stdin >/dev/null; ST=$?
check "layer --stdin: refused" "1" "$ST"
check "and kontroll never asked" "" "$(calls)"
KFAIL=1 ml layer 2 >/dev/null; ST=$?; calls >/dev/null
check "a set-layer kontroll fails is a failure, not a quiet success" "1" "$ST"
ml unset-layer >/dev/null; check "unset-layer: back to layer 0" "set-layer --index 0" "$(calls)"
ml brightness up 3 >/dev/null; check "brightness up 3" "increase-brightness --steps 3" "$(calls)"
ml brightness down >/dev/null; check "brightness down: one step" "decrease-brightness --steps 1" "$(calls)"
ml brightness up 08 >/dev/null; check "brightness up 08: eight steps, not an octal error" "increase-brightness --steps 8" "$(calls)"
for bad_args in "sideways" "up 0" "up 256" "up x"; do
    # shellcheck disable=SC2086
    ml brightness $bad_args >/dev/null; ST=$?
    check "brightness $bad_args: refused, nothing asked" "1|" "$ST|$(calls)"
done
# list, and the board the verbs reach where there are two.
printf '0: Moonlander MK1 (connected)\n1: Voyager \n' > "$KLIST"
: > "$VLOG"
OUT=$(ml list); ST=$?
check "list: kontroll's list as JSON, the board Keymapp is connected to marked" \
    '[{"index":0,"name":"Moonlander MK1","connected":true},{"index":1,"name":"Voyager","connected":false}]|0|list' \
    "$OUT|$ST|$(calls)"
check "and kontroll asked which it is, once" "1" "$(asked_version)"
printf 'fail:Keymapp socket not found at /s/keymapp.sock, make sure Keymapp is running and the API is started.' > "$KLIST"
OUT=$(ml list); ST=$?; ERR=$(ml_err list); calls >/dev/null
check "a list kontroll cannot give: [] and 1" "[]|1" "$OUT|$ST"
has   "and kontroll's reason on stderr" "$ERR" '^Keymapp socket not found at /s/keymapp\.sock'
: > "$KLIST"
OUT=$(ml list); ST=$?; calls >/dev/null
check "a Keymapp that sees no keyboard: [] and 0" "[]|0" "$OUT|$ST"
OUT=$(env -i HOME="$WORK/home" PATH="$SYSBIN" bash "$CLI" list 2>/dev/null); ST=$?
check "no kontroll: [] and 1" "[]|1" "$OUT|$ST"

printf '0: Moonlander MK1 (connected)\n1: Voyager \n' > "$KLIST"
ml connect >/dev/null; check "connect: connect-any, and no board kept" "connect-any|none" "$(calls)|$(kept)"
OUT=$(ml connect 1); ST=$?
check "connect 1: the list read, then connect --index 1, and the board's name said" \
    "Voyager|0|list connect --index 1" "$OUT|$ST|$(calls | paste -sd' ')"
check "and the board kept by its name, not its place in the list" "Voyager" "$(kept)"
ml layer 3 >/dev/null
check "a verb with Voyager kept and Keymapp connected to the Moonlander: Voyager connected first" \
    "list|connect --index 1|set-layer --index 3" "$(calls | paste -sd'|')"
printf '0: Voyager (connected)\n1: Moonlander MK1 \n' > "$KLIST"
ml layer 3 >/dev/null
check "and Keymapp back, connected to it at another place: the list read, nothing else" \
    "list|set-layer --index 3" "$(calls | paste -sd'|')"
printf '0: Moonlander MK1 (connected)\n' > "$KLIST"
ERR=$(ml_err layer 3); ST=$?
check "and Voyager unplugged: a failure that says so, the Moonlander left alone" \
    "1|Voyager, the keyboard chosen with connect, is not plugged in|list" "$ST|$ERR|$(calls | paste -sd'|')"
OUT=$(ml status); calls >/dev/null
check "and status says the same" \
    '{"available":false,"reason":"Voyager, the keyboard chosen with connect, is not plugged in"}' "$OUT"
printf '0: Moonlander MK1 \n1: Voyager \n' > "$KLIST"
ERR=$(KFAIL=1 ml_err layer 3); ST=$?
check "and a Keymapp that will not connect to it: a failure that says so, nothing set" \
    "1|Keymapp would not connect to Voyager: Keymapp socket not found|list connect --index 1" \
    "$ST|$ERR|$(calls | paste -sd' ')"
ml connect x >/dev/null; ST=$?; check "connect x: refused, nothing asked" "1|" "$ST|$(calls)"
ERR=$(ml_err connect 5); ST=$?
check "connect 5, a keyboard the list does not have: refused, only the list asked" \
    "1|there is no keyboard 5 (jayos-moonlander list)|list|Voyager" "$ST|$ERR|$(calls | paste -sd'|')|$(kept)"
ml disconnect >/dev/null
check "disconnect: Keymapp's connection ended, and no board kept" "disconnect|none" "$(calls)|$(kept)"
: > "$VLOG"

OUT=$(ml color restore); ST=$?
check "color restore: the layout's own colours back, and nothing said" "|0|restore-rgb-leds" "$OUT|$ST|$(calls)"
KFAIL=1 ml color restore >/dev/null; ST=$?; calls >/dev/null
check "and a restore kontroll fails is a failure" "1" "$ST"

check "color #89b4fa: held, and said" "#89b4fa|set-rgb-all --color #89b4fa --sustain 0" "$(ml color '#89b4fa')|$(calls)"
check "and without its #" "#cba6f7|set-rgb-all --color #cba6f7 --sustain 0" "$(ml color cba6f7)|$(calls)"
for bad_colour in "" "not-a-colour" "#12345" "#1234567" "--stdin" "#12345g"; do
    ml color "$bad_colour" >/dev/null; ST=$?
    check "color '$bad_colour': refused, nothing asked" "1|" "$ST|$(calls)"
done
KFAIL=1 ml color '#89b4fa' >/dev/null; ST=$?; calls >/dev/null
check "a colour kontroll fails to set is a failure" "1" "$ST"

# The verbs 1.1.0 adds, with no daemon to ask: kontroll's own commands.
check "key-color: a set-rgb a key, by kontroll's index, which is Oryx's" \
    "0|set-rgb --led 1 --color #ff0000 --sustain 0|set-rgb --led 71 --color #00ff00 --sustain 0" \
    "$(ml key-color '1=#ff0000' 71=00ff00; echo $?)|$(calls | paste -sd'|')"
for bad_pairs in "" "1" "1=#12345g" "x=#ff0000" "1=#ff0000 --stdin" "1000=#ff0000"; do
    # shellcheck disable=SC2086
    ml key-color $bad_pairs >/dev/null; ST=$?
    check "key-color '$bad_pairs': refused, nothing asked" "1|" "$ST|$(calls)"
done
check "status-led 2 on, held" "0|set-status-led --led 2 --sustain 0" "$(ml status-led 2 on; echo $?)|$(calls)"
check "status-led 5 off" "0|set-status-led --led 5 --off --sustain 0" "$(ml status-led 5 off; echo $?)|$(calls)"
check "status-led restore: kontroll's restore-status-leds" "0|restore-status-leds" "$(ml status-led restore; echo $?)|$(calls)"
for bad_led in "6 on" "2" "2 dim" "" "-1 on"; do
    # shellcheck disable=SC2086
    ml status-led $bad_led >/dev/null; ST=$?
    check "status-led '$bad_led': refused, nothing asked" "1|" "$ST|$(calls)"
done
ERR=$(ml_err unset-layer 2); ST=$?
check "unset-layer 2 with no daemon: refused, since kontroll has no command for it, and kontroll not asked" \
    "1|unset-layer 2 needs jayos-moonlander-osd's own connection to the board: kontroll has no command for it|" \
    "$ST|$ERR|$(calls)"

ml sideways >/dev/null; ST=$?
check "any other verb: refused, nothing asked" "1|" "$ST|$(calls)"
check "version: VERSION's" "$(cat "$ROOT/VERSION")" "$(ml version)"

# A Keymapp that takes the connection and never answers: every call bounded,
# since JayOS runs `color` in the wallpaper's background and `layer` from a
# keybinding, where a stuck call is a process nobody sees.
T0=$SECONDS
ERR=$(KHANG=1 ml_err layer 2); ST=$?; calls >/dev/null
check "a kontroll that never answers: given up on, as a failure that says so, within its five seconds" \
    "1|kontroll did not answer within 5 seconds|yes" \
    "$ST|$ERR|$( (( SECONDS - T0 <= 8 )) && echo yes || echo "no, $(( SECONDS - T0 ))s")"
T0=$SECONDS
OUT=$(KHANG=1 ml list); ST=$?; calls >/dev/null
check "and a list it never gives: [] and 1, within the same" "[]|1|yes" \
    "$OUT|$ST|$( (( SECONDS - T0 <= 8 )) && echo yes || echo "no, $(( SECONDS - T0 ))s")"
check "and every kontroll the command runs is bounded" "" \
    "$(grep -nE '(^|[;&|({]|\$\(|(then|do|else)[[:space:]])[[:space:]]*kontroll([[:space:]]|$)' <<< "$(strip_sh "$CLI")")"
check "and it reads nothing of the shell's: no settings.json, palette or session" "" \
    "$(grep -nE 'settings\.json|qs_settings|QS_COLORS|qs_colors|hyprctl|quickshell|SHELL_QML' <<< "$(strip_sh "$CLI")")"

# ── kontroll 2 ───────────────────────────────────────────────────────────────
step "and kontroll 2, which opens the board itself and needs no Keymapp"

KVERSION=2.0.0
v2kb() { printf '{\n  "kontroll_version": "2.0.0",\n  "keyboard": %s\n}' "$1"; }
printf '%s' "$(v2kb '{"friendly_name":"Moonlander MK1","transport":"Usb","firmware_version":"x","current_layer":1,"protocol_version":1}')" > "$KANSWER"
: > "$VLOG"
check "status: the layer and its name, no Keymapp API where its socket is not, and kontroll 2's protocol" \
    '{"available":true,"connected":true,"keyboard":"Moonlander MK1","layer":1,"layerName":"Symbols","keymappApi":false,"transport":"kontroll","firmware":"x","protocol":1}' \
    "$(ml status)"
check "asked as status --json, once, and its version not asked" "status --json|0" "$(calls)|$(asked_version)"
printf '%s' "$(v2kb '{"friendly_name":"Moonlander MK1","transport":"Usb","firmware_version":"x","current_layer":null,"protocol_version":null}')" > "$KANSWER"
check "a board that did not say its layer: null, not layer 0, and no name" "null|" \
    "$(ml status | jq -r '"\(.layer)|\(.layerName)"')"
calls >/dev/null
SOCK="$WORK/home/.config/.keymapp/keymapp.sock"
mkdir -p "${SOCK%/*}"
if command -v python3 >/dev/null 2>&1 \
        && python3 -c 'import socket, sys; socket.socket(socket.AF_UNIX).bind(sys.argv[1])' "$SOCK" 2>/dev/null; then
    check "and Keymapp's API there where its socket is" "true" "$(ml status | jq -r .keymappApi)"
    calls >/dev/null
    rm -f "$SOCK"
else
    skip "Keymapp's socket under kontroll 2 not exercised: python3 could not make one"
fi
printf 'fail:No ZSA keyboard found. Plug one in, or bond a Wireless Voyager over Bluetooth.' > "$KANSWER"
check "no board: said in this command's words" "kontroll finds no ZSA keyboard" "$(ml status | jq -r .reason)"
printf "fail:No permission to open the keyboard (Permission denied). Install ZSA's udev rules." > "$KANSWER"
check "a board nothing opens to you: said as that" \
    "kontroll may not open the keyboard: no udev rule opens it to you" "$(ml status | jq -r .reason)"
printf 'fail:The keyboard did not answer.' > "$KANSWER"
check "anything else: kontroll's own words, and nothing of Keymapp's" \
    "kontroll could not reach the keyboard: The keyboard did not answer." "$(NO_KEYMAPP=1 ml status | jq -r .reason)"
calls >/dev/null

printf '0: Moonlander MK1 (USB)\n1: Voyager (Bluetooth, not bonded)\n' > "$KLIST"
OUT=$(ml list); ST=$?
check "list: the boards, the first the one kontroll opens when named none" \
    '[{"index":0,"name":"Moonlander MK1","connected":true},{"index":1,"name":"Voyager","connected":false}]|0|list' \
    "$OUT|$ST|$(calls)"
printf 'fail:No ZSA keyboard found. Plug one in, or bond a Wireless Voyager over Bluetooth.' > "$KLIST"
OUT=$(ml list); ST=$?; calls >/dev/null
check "and none found: [] and 0, since kontroll was asked and answered" "[]|0" "$OUT|$ST"

printf '0: Moonlander MK1 (USB)\n1: Voyager (USB)\n' > "$KLIST"
OUT=$(ml connect 1); ST=$?
check "connect 1: only the list read, and the board kept by its name" "Voyager|0|list|Voyager" \
    "$OUT|$ST|$(calls)|$(kept)"
check "and list marks the kept board, not the first" "false|true" "$(ml list | jq -r 'map(.connected) | join("|")')"
calls >/dev/null
ml layer 3 >/dev/null
check "layer 3: --keyboard 1, the kept board" "list|--keyboard 1 set-layer --index 3" "$(calls | paste -sd'|')"
ml color restore >/dev/null
check "color restore: the same board" "list|--keyboard 1 restore-rgb-leds" "$(calls | paste -sd'|')"
ml brightness up 2 >/dev/null
check "brightness: the same board" "list|--keyboard 1 increase-brightness --steps 2" "$(calls | paste -sd'|')"
ml key-color '3=#010203' >/dev/null
check "key-color: the same board" "list|--keyboard 1 set-rgb --led 3 --color #010203 --sustain 0" "$(calls | paste -sd'|')"
ml status-led 0 off >/dev/null
check "status-led: the same board" "list|--keyboard 1 set-status-led --led 0 --off --sustain 0" "$(calls | paste -sd'|')"
ml status >/dev/null
check "status: the same board" "list|--keyboard 1 status --json" "$(calls | paste -sd'|')"
printf '0: Voyager (USB)\n1: Moonlander MK1 (USB)\n' > "$KLIST"
ml layer 3 >/dev/null
check "and the boards back in another order: still the kept one" "list|--keyboard 0 set-layer --index 3" \
    "$(calls | paste -sd'|')"
printf '0: Moonlander MK1 (USB)\n' > "$KLIST"
ERR=$(ml_err layer 3); ST=$?
check "and it unplugged: a failure that says so, not the other board" \
    "1|Voyager, the keyboard chosen with connect, is not plugged in|list" "$ST|$ERR|$(calls | paste -sd'|')"
ml connect >/dev/null; ST=$?
check "connect with no index: any board, the choice forgotten, kontroll not asked" "0||none" "$ST|$(calls)|$(kept)"
ml connect 0 >/dev/null; calls >/dev/null
ml disconnect >/dev/null; ST=$?
check "disconnect: the choice forgotten, and kontroll, which keeps no connection, not asked" "0||none" \
    "$ST|$(calls)|$(kept)"
KVERSION=""

# The layer names: through the package's own jayos-keymapp-layers, found
# where the package puts it, and the envelope even where it is missing.
check "layer-names: the helper's envelope" '{"names":["Base","Symbols","Media"],"error":""}' "$(ml layer-names)"
OUT=$(env -i HOME="$WORK/home" PATH="$FAKE:$SYSBIN" QS_PKG_BIN_DIR="$WORK/nowhere" bash "$CLI" layer-names 2>/dev/null); ST=$?
check "and with the helper missing, the same envelope saying so, and 0" \
    '{"names":[],"error":"jayos-keymapp-layers is not installed"}|0' "$OUT|$ST"

# ── the daemon's connection, first ───────────────────────────────────────────
step "every verb that sets something asks jayos-moonlander-osd first, and kontroll only where it says not mine"

# The built daemon's client, `jayos-moonlander-osd ask`, which the command
# runs, against a fake daemon: python3 on the socket the client looks for,
# writing down each request and answering by rules a case writes -- a request
# that begins as a rule's first field gets that rule's answer, and anything
# else {"ok":true}. The real daemon's side is tests/shell/test-direct.sh's.
DBIN="${JAYOS_MOONLANDER_BIN_DIR:-$ROOT/target/release}/jayos-moonlander-osd"
if [[ ! -x "$DBIN" ]] || ! command -v python3 >/dev/null 2>&1; then
    skip "the verbs over the daemon's socket not exercised: no built jayos-moonlander-osd, or no python3, to play it"
else
    DRUN="$WORK/run"
    DLOG="$WORK/daemon.log"; RULES="$WORK/daemon.rules"; : > "$DLOG"; : > "$RULES"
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
    python3 -I "$WORK/daemon.py" "$DRUN/jayos-moonlander/board.sock" "$DLOG" "$RULES" >/dev/null 2>&1 &
    DAEMON_PID=$!
    for _ in $(seq 30); do [[ -S "$DRUN/jayos-moonlander/board.sock" ]] && break; sleep 0.1; done
    ln -sf "$DBIN" "$FAKE/jayos-moonlander-osd"
    rules() { printf '%s\n' "$@" > "$RULES"; }
    asked() { cat "$DLOG"; : > "$DLOG"; }
    dml() {
        env -i HOME="$WORK/home" PATH="$FAKE:$SYSBIN" QS_PKG_BIN_DIR="$FAKE" XDG_RUNTIME_DIR="$DRUN" \
            ${NO_KONTROLL:+PATH=$FAKE/nokontroll:$SYSBIN} bash "$CLI" "$@" 2>&1
        echo "[$?]"
    }
    READY='{"ok":true,"transport":"direct","state":"ready","board":"Moonlander Mark I","firmware":"xbJpL/q8Rm2a","protocol":6,"layer":1,"why":""}'
    printf '%s' "$(kb '{"friendly_name":"Moonlander MK1","firmware_version":"x","current_layer":1}')" > "$KANSWER"
    calls >/dev/null; : > "$DLOG"

    rules "status	$READY"
    check "status: the daemon's board, layer, serial and protocol, and kontroll not asked" \
        '{"available":true,"connected":true,"keyboard":"Moonlander Mark I","layer":1,"layerName":"Symbols","keymappApi":false,"transport":"direct","firmware":"xbJpL/q8Rm2a","protocol":6}|[0]|status|' \
        "$(dml status | paste -sd'|')|$(asked)|$(calls)"
    rules 'status	{"ok":true,"transport":"direct","state":"ready","board":"Moonlander Mark I","firmware":"xbJpL/q8Rm2a","protocol":4,"layer":null,"why":"the board says its layer when it next changes"}'
    check "a board that has not said its layer: null, and no name" "null||4" \
        "$(dml status | head -1 | jq -r '"\(.layer)|\(.layerName)|\(.protocol)"')"
    asked >/dev/null
    mkdir -p "$FAKE/nokontroll"
    rules 'status	{"ok":true,"transport":"direct","state":"down","board":null,"firmware":null,"protocol":null,"layer":null,"why":"Keymapp has the board"}'
    check "the daemon's connection down and no kontroll: its reason, and its way" \
        '{"available":false,"reason":"Keymapp has the board","transport":"direct"}|[0]' \
        "$(NO_KONTROLL=1 dml status | paste -sd'|')"
    check "the same with kontroll there: kontroll asked, as before" "keymapp|status --json" \
        "$(dml status | head -1 | jq -r .transport)|$(calls)"
    rules 'status	{"ok":true,"transport":"keymapp","state":"ready","board":"Moonlander MK1","firmware":"x","protocol":null,"layer":1,"why":""}'
    check "a daemon reading Keymapp's API: kontroll asked, as before" "keymapp|status --json" \
        "$(dml status | head -1 | jq -r .transport)|$(calls)"
    asked >/dev/null

    rules "status	$READY"
    check "list with no kontroll: the daemon's board" '[{"index":0,"name":"Moonlander Mark I","connected":true}]|[0]' \
        "$(NO_KONTROLL=1 dml list | paste -sd'|')"
    asked >/dev/null
    check "layer 2: one request, and kontroll not asked" "[0]|layer 2|" "$(dml layer 2 | tail -1)|$(asked)|$(calls)"
    check "layer 007: in base 10" "layer 7" "$(dml layer 007 >/dev/null; asked)"
    check "unset-layer 2: the firmware's layer_off, by the daemon" "[0]|unset-layer 2|" \
        "$(dml unset-layer 2 | tail -1)|$(asked)|$(calls)"
    check "unset-layer: the layer the board is on, which the daemon knows" "[0]|unset-layer" \
        "$(dml unset-layer | tail -1)|$(asked)"
    check "color: said as ever" "#112233|[0]|color #112233|" "$(dml color 112233 | paste -sd'|')|$(asked)|$(calls)"
    check "color restore" "[0]|color restore" "$(dml color restore | tail -1)|$(asked)"
    check "key-color: every key in one request" "[0]|key-color 1=#ff0000 71=#00ff00|" \
        "$(dml key-color '1=#ff0000' 71=00ff00 | tail -1)|$(asked)|$(calls)"
    check "status-led 2 on, and restore" "[0]|[0]|status-led 2 on|status-led restore" \
        "$(dml status-led 2 on | tail -1)|$(dml status-led restore | tail -1)|$(asked | paste -sd'|')"
    check "brightness down 3" "[0]|brightness down 3" "$(dml brightness down 3 | tail -1)|$(asked)"
    rules 'color	{"ok":false,"error":"the board'"'"'s firmware has no RGB lighting to control"}'
    check "a command the board refused: its words, 1, and kontroll not asked" \
        "the board's firmware has no RGB lighting to control|[1]|color #445566|" \
        "$(dml color '#445566' | paste -sd'|')|$(asked)|$(calls)"
    rules 'layer	{"ok":false,"fallback":true,"error":"this daemon reads the board through Keymapp'"'"'s API"}'
    check "a command the daemon says is not its: kontroll's, as before" "[0]|layer 2|set-layer --index 2" \
        "$(dml layer 2 | tail -1)|$(asked)|$(calls)"
    rules
    printf '0: Moonlander MK1 (connected)\n1: Voyager \n' > "$KLIST"
    dml connect 1 >/dev/null; calls >/dev/null; asked >/dev/null
    check "a board chosen with connect: kontroll, and the daemon not asked" "[0]||list|connect --index 1|set-layer --index 3" \
        "$(dml layer 3 | tail -1)|$(asked)|$(calls | paste -sd'|')"
    dml connect >/dev/null; calls >/dev/null
    kill "$DAEMON_PID" 2>/dev/null; wait "$DAEMON_PID" 2>/dev/null
    check "no daemon listening: kontroll, as before" "[0]|set-layer --index 2" "$(dml layer 2 | tail -1)|$(calls)"
    rm -f "$FAKE/jayos-moonlander-osd"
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
