# The Moonlander, from below the shell

What this package does, why each piece is the way it is, and what each claim
stands on. How the shell uses it -- the held-Super panel, the overlay, the
setup, the layer that follows the focused window -- is JayOS's
`docs/features/CONTROLLER.md`, *ZSA Moonlander*.

## What moved, and what stayed

On 2026-11-12 everything of the Moonlander's keyboard moved out of JayOS
into this package, with releases of its own (`docs/RELEASES.md`), on the line
JayOS's Bluetooth move of the same day drew: everything but the UI and QML.
The package reaches a machine only through JayOS's Moonlander setup, as
everything of the Moonlander's has since 2026-10-26, when JayOS stopped
installing any of it until somebody opts in from the control room.

| Here, from JayOS at fdde9c4 | Was there |
|---|---|
| `src/bin/jayos-keymapp-layers.rs` | `rust/crates/jayos-hw/src/bin/jayos-keymapp-layers.rs`, whole |
| `src/bin/jayos-moonlander-osd.rs` | `rust/crates/jayos-hw/src/bin/jayos-moonlander-osd.rs`, whole but where it finds its helper |
| `src/support/` | six files of `rust/crates/jayos-core/src/`, copied |
| `src/jayos-moonlander` | the keyboard's verbs of `config/common/scripts/hypr/moonlander.sh` |
| `share/udev/70-zsa-uaccess.rules` | `system/udev/70-zsa-uaccess.rules`, written by the root helper's `zsa-rule` verb |
| `packaging/arch/jayos-moonlander.install` | that verb's udev reload and trigger |
| `tests/shell/test-cli.sh`, `test-layers.sh`, `test-osd.sh` | the matching sections of `tools/test-moonlander.sh` |

What stayed in JayOS is what draws, and what reads the shell: the settings,
the panel, the overlay, the setup wizard and its state, the lock screen's
chip, the doctor's section, and the parts of `moonlander.sh` that need the
shell -- `theme`, which takes the colour from the wallpaper's palette and the
control room's row and hands it to `jayos-moonlander color`; `watch`, which
follows Hyprland's focus; `qwerty`; `panel` and `overlay`, which call the
shell's IPC; and `setup` and `setup-state`. It hands every verb listed in
`contract/verbs.txt` on to `/usr/bin/jayos-moonlander`, and starts
`/usr/bin/jayos-moonlander-osd` through its own daemon lifecycle.

1.1.0 added what was never JayOS's: the board's own connection,
`src/oryx.rs`, `src/hidraw.rs`, `src/session.rs` and `src/control.rs`, and
names from Oryx's public API, `src/oryx_api.rs`. The next section and *Names
without Keymapp* are their account. 1.2.0 took kontroll out: where no daemon
holds the board, the command opens it itself through
`jayos-moonlander-osd once`, the daemon's own code run for one request, and
nothing in the package runs, installs or asks for kontroll (*The command*).

## The board's own connection

Until 1.1.0 the layer came from Keymapp's API alone, which is off until it is
switched on in Keymapp's settings, and every command went through kontroll.
A board run without Keymapp had no layer popups at all. Now
`jayos-moonlander-osd` speaks to the board itself, over the raw HID interface
Keymapp and kontroll 2 speak, wherever Keymapp's API does not answer, and the
command's verbs go through it -- or, since 1.2.0, through
`jayos-moonlander-osd once`, the same connection made for one request,
wherever the daemon does not hold it.

### Which one

`JAYOS_MOONLANDER_TRANSPORT`, or `--transport=`, which wins:

| Value | The layer from | The command's verbs through |
|---|---|---|
| `auto`, the default | Keymapp's API where it answers with the board, else the board itself | the daemon where it holds the board's connection, else `once` |
| `keymapp` | Keymapp's API alone, as before 1.1.0 | `once` |
| `direct` | the board itself alone | the daemon where it holds the board's connection, else `once` |

Under `auto`, while the board's own connection is up, Keymapp is asked again
every 30 seconds and taken back to where it answers with the board, the path
every earlier release took. An unknown value is `auto`, said on stderr: a
daemon that refused to start over a typo would leave the popups off for the
session.

### The protocol, as read

Every byte of it was read from ZSA's sources and none of it seen on a wire:
the Oryx module of ZSA's QMK fork at firmware21 to firmware25 and its
`qmk_modules` repository, kontroll 2's client and zapp's. `src/oryx.rs` names
the source of each command and event beside it. Nothing here has met a real
board.

- A report is 32 bytes, on the HID interface whose usage page is 0xFF60,
  found through `/sys/class/hidraw`, and written as 33 with report id 0. Its
  first byte is the command or the event.
- The handshake is kontroll 2's: GET_FW_VERSION; on its answer, PAIRING_INIT
  and GET_PROTOCOL_VERSION. The board is ready once it has said its serial,
  `layout/revision`, paired, and said its protocol version or that it has no
  such command, within two seconds.
- Commands go only to a board that says protocol 4 or later, which is
  firmware23 onward: firmware21 and 22 spell SET_LAYER in one byte, and do
  something else with the two this sends. A board that says less is listened
  to and sent nothing.
- firmware25's module says the board's layer as it pairs; firmware23 and 24
  do not, so until such a board changes layer its layer is not known, and its
  first change is said.
- Each command is followed by GET_PROTOCOL_VERSION as a barrier, as kontroll
  2 sends it: the board answers in order, so an error before the barrier's
  answer is the command's.

### Keystrokes are never read

While paired, the board reports every key pressed and released to every
reader of its node. The package drops each such report at its first byte,
before any other byte of it is looked at, and clears the buffer it was read
into. No key is logged, kept, forwarded, counted or said, on the socket or
anywhere else. The decoder's `Event::Keystroke` carries nothing, so no code
after the decoder could read a key if it tried. PAIRING_KEY_INPUT, a key
typed while the board pairs by code, is dropped the same way.

That is held by tests at three levels: the codec's, over every keystroke code
with every byte after it; the link's, which reads a buffer of them and checks
what it hands over and what it leaves behind; and
`tests/shell/test-direct.sh`, which types eighty keystroke reports on the
fake board while the daemon runs, and one more split across two writes, and
holds the status, the layer file, the socket's status and the popups byte
for byte to what they were, the daemon's stderr empty, the board asked
nothing in answer, and `--probe`'s output to lines that are not a key's.
Mutated, each failed: a key-down taken for something else, a key-up read as
a layer, the pairing key input let through, the buffer left uncleared, and
the daemon printing what it read.

### One session, and Keymapp's live view

kontroll's README says the board keeps one live session, on the connection
of the last app that opened it, takes layer changes only from it, and sends
live key and layer events only to it. Keymapp's live view is such an app.
Where Keymapp is running and the board will not open, answer or pair, the
daemon's reason is "Keymapp has the board", and it tries again after 2
seconds, then 4, 8, 16 and 32, then every minute, rather than take the
session back every second; a change on the bus tries at once. That Keymapp's
live view holds the session on Linux is inferred from that README, not
seen.

### After a replug or a sleep

A board plugged back in is a new node, and the handshake runs again. A
machine that slept may come back to a board that reset, or whose pairing
lapsed when a report it sent went unread, and nothing says so: the daemon
reads the boot clock beside the monotonic one, which stops while the machine
sleeps, and pairs again where they have parted by more than two seconds.
Before each SET_LAYER, which the board ignores unpaired, a PAIRING_INIT goes
first, as kontroll 2 sends one before every command.

The firmware keeps the last layer it said, and on firmware24 and 25 updates
it only while paired, so a board that changed layer while unpaired and
changes back may not say the change back. Read in the firmware; not seen.

### The socket

`$XDG_RUNTIME_DIR/jayos-moonlander/board.sock`, served by the daemon and
listed in `contract/runtime.txt`: 0600, in a directory of 0700 that is
refused where it is a link or another account's, and each connection's peer
asked for its uid, one that is not the daemon's closed unanswered. One line
in, at most 4096 bytes within a second; one line of JSON out:
`{"ok":true}`, `{"ok":false,"error":...}`, or
`{"ok":false,"fallback":true,"error":...}` where the daemon is not the one to
do it -- it reads the board through Keymapp, or holds no session -- and the
verb opens the board itself through `once` instead. A session the daemon
holds that cannot take a command, one still pairing or a board whose
firmware is too old, refuses it rather than send it on, since `once` would
open the same node and pair over the daemon's handshake.
`jayos-moonlander-osd ask <request>` is the client, and exits 0 for a
command done, 1 for one refused, 3 where the daemon is not the one or not
there, and 2 for a usage error.

| Request | What the board is sent |
|---|---|
| `status` | nothing: `{"ok":true,"transport":...,"state":...,"board":...,"firmware":...,"protocol":...,"layer":...,"why":...}`, `state` idle, pairing, ready or down |
| `pair` | the handshake's pairing again |
| `layer <n>` | PAIRING_INIT, then SET_LAYER on: the firmware's `layer_move` |
| `unset-layer [<n>]` | PAIRING_INIT, then SET_LAYER off: the firmware's `layer_off`, of `n` or of the layer the board is on; where it has said none, SET_LAYER on 0, as `unset-layer` always was |
| `color <#rrggbb>`, `color restore` | SET_RGB_LED_ALL; RGB_CONTROL 0 |
| `key-color <key>=<#rrggbb> ...` | SET_RGB_LED for each, at most 128 |
| `status-led <0-5> on\|off`, `status-led restore` | SET_STATUS_LED; all six off, then STATUS_LED_CONTROL 0 |
| `brightness up\|down <1-255>` | UPDATE_BRIGHTNESS, that many times |

### Keys and status LEDs

`key-color` names a key as Oryx lists a layout's keys, which is how JayOS
draws them: on the Moonlander each half row by row from its outer edge, then
its red thumb key, then its three thumb keys, the left half first, 72 in all.
The firmware numbers its LEDs otherwise, and stores a SET_RGB_LED's index
without checking it, so each key goes to its LED by a table derived from
QMK's `keyboard.json` for the Moonlander and equal to kontroll 2's. A
Voyager's keys are its LEDs, up to 52, as kontroll 2 takes them; an ErgoDox
or a Planck gets no per-key colour rather than a guess.

`status-led restore` turns all six off before it hands them back: firmware23
and 24 leave the LEDs as the host set them, and draw their own display again
only at the next layer change, so a light left on would say nothing true
until then.

## The command

`jayos-moonlander` asks the daemon first and opens the board itself
otherwise, and both ways are this package's code. Where the daemon holds the
board's own connection, a verb that sets something is one line on the socket
and the board's answer back, over a session already paired. Where the daemon
reads the board through Keymapp, holds no connection or is not running, the
verb runs `jayos-moonlander-osd once`, which finds the board through sysfs,
opens its raw HID node, runs the whole handshake, sends the request the
socket would have taken, waits for its barrier and closes the node: the same
reports, by the same code, in up to two seconds of handshake and two of
command. Every call is bounded at twelve seconds, and one that runs out says
so.

### No kontroll

Until 1.2.0 the second way was ZSA's kontroll: kontroll 1, a client of
Keymapp's gRPC API, which is off until it is started in Keymapp's settings,
and kontroll 2, which opens the board over raw HID as `once` does. The two
said different things -- 2's `status --json` had no `keymapp_version`, its
`list` said `(USB)` where 1's said `(connected)`, and its `connect` did
nothing -- so the command asked `kontroll --version` to tell them apart; it
was an AUR package JayOS's setup installed and vetted; and it opened, paired
and closed the board once for every key of a `key-color`. Everything it did
for the command, the daemon's code already did: the handshake, the requests
and the barrier. So `once` runs that code for one request, and the command
names no kontroll at all, which `tests/shell/test-cli.sh` holds over its
code with comments stripped, beside a kontroll on the PATH that records any
call and is never run. What changes for a person: a board Keymapp holds,
with no daemon, is reached as kontroll 2 reached it, by pairing, which takes
the board's one live session from Keymapp's live view for as long as the
request lasts, where kontroll 1 asked Keymapp to send it. A Keymapp whose
API answers is still read, for the layer, by the daemon, and its database
for the layers' names; neither needs kontroll.

- **`status` says which way it asked.** `transport` is `direct` where the
  board's own connection answered, the daemon's or `once`'s, and `keymapp`
  where the daemon reads Keymapp's API and Keymapp answered with the board;
  `firmware` is the board's serial, `layout/revision`, and `protocol` its
  protocol version, each null where nothing said one. Every key the answer
  had before 1.1.0 is where it was:
  `{"available":true,"connected":true,"keyboard":"Moonlander Mark I","layer":2,"layerName":"Symbols","keymappApi":false,"transport":"direct","firmware":"xbJpL/q8Rm2a","protocol":6}`.
  A failure is `{"available":false,"reason":...}`, with `"transport":"direct"`
  where the reason is the board's own connection's.
- **`status` asks the daemon first, and opens the board only where the
  daemon cannot say.** The daemon's answer stands where it holds the board's
  own connection, whether that is ready, pairing or down -- `once` would only
  try the same node again, over the daemon's handshake -- and where nothing
  is plugged in. Where it reads Keymapp's API and Keymapp has no board, or
  where no daemon answers, `once status` pairs and says what it found: the
  board, or a reason -- none plugged in, a node no udev rule opens to you, a
  board that did not answer or pair, Keymapp having it, or firmware not
  built by Oryx. `layer` is null where the board said none, firmware23 and
  24 until their first change, rather than 0, a layer JayOS's switching
  would take for one it can go back to. `keymappApi` says whether Keymapp's
  API is there, which the daemon reads the layer from: true where Keymapp
  answered, and otherwise where its socket is.
- **`list` is sysfs's list as JSON**, `once list`, which opens nothing:
  `[{"index":0,"name":"Moonlander Mark I","connected":true}]`, each board by
  the name it gives itself, `connected` the board the verbs reach -- the kept
  board, else the first, which the daemon and `once` take when named none.
  `[]` and 0 where there is none; `[]` and 1, with the reason on stderr,
  where the list could not be read.
- **`connect <index>` keeps the board by its name**, in
  `$XDG_STATE_HOME/jayos-moonlander/keyboard`: an index is a place in a list
  that changes as boards come and go. The daemon reaches the first board it
  finds, so with a board kept it is asked only where its `status` names that
  board, and `once` is otherwise given the name with `--board`. A kept board
  that is not plugged in is a failure, never the other board. `connect` with
  no index, and `disconnect`, forget it; neither has a connection to end.
  Two boards of one model share a name, and `once` reaches only the first of
  those. With none kept, the usual case of one board, no verb asks for more
  than its own request. A board kept before 1.2.0 was kept by kontroll's
  name for it, which need not be the name the board gives sysfs, and where
  the two differ it is said as not plugged in until it is chosen again.
- **`unset-layer` is the firmware's `layer_off`**, either way. With a
  layer, that layer is turned off; with none, the layer the board is on, and
  the layer below it comes back. Where the board has said no layer, it is a
  move to layer 0, as `unset-layer` always was.
- **`key-color` and `status-led`** take keys by Oryx's index,
  `<key>=<#rrggbb>` up to 128 of them in one request, and the six status
  LEDs by number, `on`, `off` or `restore`.
- **`color` takes a colour and chooses none.** JayOS chooses it, from the
  wallpaper's palette; this checks its shape, six hexadecimal digits, and
  the board holds it until something else changes it. `color restore` gives
  the layout's own colours back, the firmware's RGB control off, which JayOS
  asks for when the shell stops colouring the board.
- **`access` counts a rule for what it grants**, not for naming ZSA's vendor
  id: uaccess, a mode that opens the node to every account, or a group that
  exists and the person is in. A rule can name ZSA's vendor id and grant
  nothing -- an ENV alone, or a group the machine lacks or the person is not
  in -- and JayOS's doctor once called such a board reachable. udev's four
  directories are read in its order, a file masking one of the same basename
  later, as udev does. This page and the rule's comment said until 1.1.0 that
  Arch's zsa-udev gave the board to a plugdev group; its rules, wally's at
  bceec97, tag it uaccess (*The rule*, below).

## Names without Keymapp

`jayos-keymapp-layers` read the layers' names and keys from Keymapp's
database alone, so a board flashed with zapp, or from another machine, had
none. With `JAYOS_MOONLANDER_ORYX` set to 1, or `--oryx` after `names`,
`name` or `layout`, it may ask Oryx's public API for the revision the board's
serial names. It looks, in order, at:

1. Keymapp's copy of the board's own revision, which is local and the same
   document.
2. Oryx's, where asked for: kept for good under
   `$XDG_CACHE_HOME/jayos-moonlander/oryx/<layout>/<revision>.json`, 0600 in
   directories of 0700, since Oryx never changes a revision.
3. Keymapp's newest revision, as before.
4. None, and the layers are numbers.

**It is off unless asked for, since it sends something off the machine.**
What is sent, to `https://oryx.zsa.io/graphql` alone, through curl, is one
POST whose variables are the layout id, the revision id and the geometry --
the ids the board's own USB serial says to anything that reads the bus, and
the model's name -- and nothing else: no key, no name, no account. Oryx
sees the request come from the machine's network address, as it would any
request. An id that is not 1 to 32 letters and digits is never sent, nor
written to the disk. A layout Oryx has no public copy of answers with none,
and that answer is kept for a day; a question Oryx did not answer is kept
for ten minutes; so neither is asked again each time. An answer is
bounded at 8 MiB and six seconds, over https alone:
`JAYOS_MOONLANDER_ORYX_URL` names another server, for the tests' fake Oryx,
and is the only way plain http is allowed. The daemon hands its own
`--oryx` on to the helper it runs. That a private layout answers with no
layout is expected and not seen: Oryx was asked here only for ZSA's own
stock layout.

**Where the names came from.** `names` and `layout` say so after the keys
they always had: `revision`, the revision read; `matched`, true where it is
the one the board runs; and `source`, `keymapp` or `oryx`, empty with the
revision where nothing was read --
`{"names":["Base","Symbols"],"error":"","revision":"q8Rm2a","matched":true,"source":"keymapp"}`.
A board running a revision Keymapp does not hold, with Oryx not asked,
answers with Keymapp's newest and `matched` false, so JayOS can say the
names may not be the board's.

**Each key's modifiers and its owner's label**, since 1.3.0. A step carries
`modifiers`, the names of the modifiers held with it, and a key carries
`customLabel`, each cut to 24 characters as a layer's title is, eight
modifiers at most, and each left out where the layout has none:
`{"tap":{"code":"KC_C","modifiers":["leftCtrl"]},"customLabel":"Copy"}`.
Until then a key made as C with Ctrl printed as a bare C, and JayOS drew it
and found it as one. What a filled `modifiers` looks like is read and not
seen: every key of ZSA's default layout has null there, so an object of
booleans by name and a list of names are both taken, and anything else is
none. Macros, icons, emoji and glow colours are left out as they were.

## Reset mode

To be flashed a ZSA keyboard restarts into its bootloader -- ZSA's own, by
the product ids zapp lists, 3297:2003 for the Moonlander, or the STM32 DFU,
0483:df11 -- which neither types nor has layers. Every 3297 device was
counted as a keyboard, so a flash was "disconnected" and then "connected",
both untrue, and the held-Super panel could come up over a bootloader. Now:

- a keyboard's leaving is said a second and a half late, and where a
  bootloader comes in that time the popup is "Moonlander ready to flash",
  with the icon `moonlander-flash` (`contract/osd-icons.txt`);
- the keyboard back within thirty seconds of its bootloader leaving is
  "Moonlander flashed";
- the STM32 DFU is the keyboard's only where one has just left, since any
  STM32 device can be one, and a ZSA bootloader plugged in with its key held
  is "ready to flash" alone;
- in reset mode the status file says `running: the Moonlander is in reset
  mode, ready to flash`, the layer file gives the same as its `why`, and
  `jayos-keymapp-layers` counts no bootloader as plugged in.

The product ids are read from zapp's source; no bootloader has been on a bus
here.

## The rule

`70-zsa-uaccess.rules` tags the board's raw HID node, its USB device and the
Moonlander's STM32 bootloader with uaccess, which logind's
`73-seat-late.rules` acts on: an ACL for the person at the seat, taken back at
logout, with no group to create. It is installed into `/usr/lib/udev/rules.d`
by the package, where until 2026-11-12 JayOS's root helper wrote it into
`/etc/udev/rules.d`. A machine that ran that helper keeps the `/etc` copy,
which masks this one by basename and says the same three lines.

The install file reloads udev's rules and sends a change event to the USB and
hidraw devices, so a board plugged in before the install is opened now rather
than at its next reconnect. It runs in post_install, before the
transaction's hooks, so it reloads itself rather than leaving the reload to
systemd's hook. A failure is said and never fails the install.

## The programs

`jayos-keymapp-layers` and `jayos-moonlander-osd` came from JayOS as they
were, and each file's header is the account: the database read read-only, since
Keymapp may hold it; the revision chosen by the board's USB serial, else the
newest; the daemon's inotify on `/dev/bus/usb`, its own HTTP/2 client for one
unary gRPC call four times a second while a board is plugged in, the half
second a layer must stay before it is said, and a board USBGuard holds back
not counted as plugged in. Two things changed at the move:

- **Where the daemon finds jayos-keymapp-layers.** It looked in JayOS's
  helper directory, `$QS_BIN_DIR`, `$QS_BIN` or `~/.local/bin`, where
  install.sh built both. It looks in `$QS_PKG_BIN_DIR`, `$QS_PKG_BIN` or
  `/usr/bin` now, JayOS's order for a package's commands, since the package
  installs the two side by side.
- **What they share is a copy.** `src/support/` is six files of JayOS's
  jayos-core, copied whole with their tests, for the reason its `mod.rs`
  gives: a git dependency on JayOS's workspace would tie this build to the
  repository it moved out of.

1.1.0 added the board's own connection, the socket, Oryx's names and reset
mode, above, and `--no-popups`, or `JAYOS_MOONLANDER_POPUPS=0`, which runs
the daemon with everything but its popups: a shell that turns the popups off
can keep the connection, the socket and the layer file its panel reads.

### What the daemon takes from outside, and the bounds on it

Since 2026-12-06 everything the daemon reads that something else chose is
bounded, and what it writes cannot be redirected:

- **A board's name** is the device's own string, which sysfs passes through
  with any control character in it, and a newline in it began a second line
  in the status file that JayOS's `moonlander-osd.sh` and doctor read as the
  daemon's. Each run of control characters and whitespace is one space now,
  and the name stops at 64 characters.
- **Keymapp's reply** is refused past 64 KiB of DATA. The one-second limit on
  a call bounded its time and not its size, and a socket that streamed DATA
  frames for that second filled memory.
- **moonlander.sh's note**, `announced`, is opened without following a link
  or waiting on a FIFO, and read to its first 64 bytes: a link there led the
  read wherever it pointed, and a FIFO held the loop that shows every popup.
- **Its files** go through `store::write_atomic`, whose temporary is made with
  O_EXCL at 0600, the one edit this copy of jayos-core carries
  (`src/support/mod.rs`): `File::create` followed a link planted at the
  temporary's name and wrote over whatever it named.
- **Each popup** runs in a process group of its own through std's
  `process_group`, where a `setsid` in an unsafe pre-exec hook did it, so a
  signal aimed at the daemon's group still leaves a popup on screen.
- **The board's reports**, since 1.1.0, are read from a node opened without
  blocking and cut into 32-byte reports, each decoded whole or dropped, and a
  keystroke's bytes are cleared where they were read.
- **The socket's requests** are one line of at most 4096 bytes, sent within a
  second, from this account alone; the client reads at most 64 KiB of answer
  within eight seconds, and asks the daemon's uid too before it says
  anything.
- **Oryx's answers** are bounded at 8 MiB and six seconds, and the ids sent
  are letters and digits; the cache's directories are made 0700, and a kept
  answer is read back only where it is a file of at most 8 MiB in a layout's
  shape.

The daemon's files under `$XDG_RUNTIME_DIR/quickshell/` and the shell's
program it runs are `contract/runtime.txt`; JayOS's lock screen, panel,
overlay and doctor read them, and its `moonlander.sh` writes the note the
daemon reads.

The `layer` file is `{"arrivals":1,"layer":2,"plugged":true,"why":""}`.
`arrivals`, since 1.3.0, is how many boards have come onto the bus since the
daemon started, by the port and the number the kernel gives each device as
it is plugged in. JayOS reads the file every two seconds and sends the board
its colour again when it comes back; a cable pulled and put back between two
readings left the file as it was. A reader that does not know the key reads
the file as before.

## What has run, and what has only been read

RUN for 1.3.0, on 2027-01-01, in a container that is not Arch, under Rust
1.100.1 and python3 3.13, with no Moonlander, no hidraw node and no Keymapp,
all of it through `tools/check.sh`, which exits 0 with one case not
exercised, the same as 1.2.0's:

- `cargo test`: 276 tests, 108 in the library, 95 in
  `jayos-keymapp-layers` and 73 in the daemon. New: a step's modifiers from
  an object of booleans, a list of names and neither, bounded and tidied, a
  key's label, a key with both printed beside one with neither, and a board
  counted as it comes and as it comes back, at the same port and at the same
  number, from a sysfs laid out in a scratch directory.
- `tests/shell/test-layers.sh`, 30 assertions, one of them new: a key with a
  modifier and one with a label, from a database through to the document.
  `tests/shell/test-direct.sh`, 89, and `tests/shell/test-osd.sh`, 59, now
  hold the count after a board is unplugged and plugged back in.
- Mutated: the modifiers and the label ignored, a false or a null modifier
  taken, their bound and their tidying removed, a blank label kept, an empty
  list printed, the label under another name, the kernel's number not read,
  a board that went remembered, the count not raised past one, not written,
  and the bus looked at once alone: 14, and each failed a check.

READ for 1.3.0, not run: how Oryx fills `modifiers` and `customLabel`. The
public layouts read had both keys and no value in either, so the two shapes
taken are the two such a field has in the rest of Oryx's answer. And a real
board pulled and put back, whose device number the kernel moves on by its own
`drivers/usb/core/hub.c`.

RUN for 1.2.0, on 2026-12-25, in a container that is not Arch, under Rust
1.100.1 and python3 3.13, with no Moonlander, no hidraw node, no Keymapp, no
kontroll and no udev, all of it through `tools/check.sh`, which exits 0
with one case not exercised, the same as 1.1.0's:

- `cargo test`: 272 tests, 108 in the library, 92 in
  `jayos-keymapp-layers` and 72 in the daemon. New: the one-request
  handshake against a board played on a socket pair -- paired whole with the
  layer it said, a silent board given up on within two seconds, an old
  board paired and then refused its command with nothing sent -- `once list`
  from a sysfs laid out in a scratch directory, opening nothing, `once` with
  no board, with a chosen board that is not there beside one that is, and
  refusing `pair`, and a daemon still pairing refusing a command rather than
  sending it on.
- `tests/shell/test-direct.sh`, 89 assertions, 17 more than 1.1.0's: with no
  daemon running, the command's every kind of verb through `once` against
  the fake board -- a whole handshake for each, `unset-layer` of the layer
  the board said at pairing, every key of a `key-color` over one
  connection, a board that refuses a colour or will not pair said in its
  words, `list` sending the board nothing, a kept board opened by its name
  and a kept board that is not plugged in refused with the board that is
  sent nothing -- and, with the daemon running, a kept board the daemon
  holds still reached through it, with no handshake of the command's own.
- `tests/shell/test-cli.sh`, 100, rewritten: every verb against a stand-in
  `jayos-moonlander-osd` that records whether the daemon or `once` was
  asked and what, under a PATH with a kontroll that records any call, which
  the last case holds was never run, and the command's code, comments
  stripped, holds no kontroll; then the built client against a fake daemon
  on its socket, and the built `once` over a bus with no board.
  `tests/shell/test-layers.sh`, 29, its `status` case through a stand-in
  daemon where it had a stand-in kontroll; `tests/shell/test-osd.sh`, 49;
  `tests/shell/test-packaging.sh`, 44, with procps-ng out of `depends`;
  `tests/shell/test-release.sh`, 59.
- Eight mutations, each made in the tree, run against its suite and
  restored, and each failed it: in the command, a kept board ignored when
  choosing the daemon, `once` left unbounded, Keymapp with no board answered
  without opening the board, and `list` marking the second board; in the
  Rust, a daemon still pairing sending a command on, `--board` ignored, the
  handshake's replies not sent, and its deadline never checked, which hung
  the silent board's test until it was stopped.

READ for 1.2.0, not run: everything READ for 1.1.0 below, and what a real
board does with a connection opened, paired and closed for each request,
and how Keymapp's live view takes having the board's session taken from it
by one.

RUN for 1.1.0, on 2026-12-21 and 22, in a container that is not Arch, under
Rust 1.100.1, python3 3.13 and curl 8.5, with no Moonlander, no hidraw node,
no Keymapp, no kontroll and no udev, all of it through `tools/check.sh`,
which exits 0 with one case not exercised:

- `cargo test`: 265 tests, 105 in the library -- the codec, the link, the
  session, the socket, Oryx's client and the support modules -- 92 in
  `jayos-keymapp-layers` and 68 in the daemon; clippy with `-D warnings` and
  rustfmt clean; and `cargo audit` over the 31 crates clean, once serde_json
  was moved past three advisories published after v1.0.1.
- `tests/shell/test-direct.sh`, 72 assertions: the built daemon against a
  fake board, a python3 program on a pseudo-terminal standing at a hidraw
  node's place beside a sysfs laid out as the kernel lays one out, which
  answers the handshake as firmware25 does, or as firmware23 does, refuses
  or takes pairing, changes layer, types, is unplugged and plugged back in,
  and writes down every report it is sent. It runs the handshake, the
  layers and popups, the keystroke guarantee, every request on the socket
  and the bytes each sends, pairing again, the replug, a board Keymapp holds
  -- the backoff, measured, against a process named keymapp -- `auto`
  between a fake Keymapp and the board, `--oryx` handed on, `--no-popups`,
  `--probe`, and `jayos-moonlander`'s verbs through the daemon to the board.
  Not exercised as root: a node the account may not open, which a unit test
  covers.
- `tests/shell/test-cli.sh`, 134; `tests/shell/test-layers.sh`, 29, with a
  fake Oryx in python3 on the loopback asked by the real curl;
  `tests/shell/test-osd.sh`, 49, with reset mode over a fake bus;
  `tests/shell/test-packaging.sh`, 44; `tests/shell/test-release.sh`, 59.
- Sixty-two mutations, each made in the tree, run against its suite and
  restored, and each failed it: ten over the codec, eighteen over the
  session, the socket, the link and the daemon's choices, seven end to end,
  ten over the command and its contract, eight over Oryx's opt-in, its
  cache, its ids and the order, seven over reset mode, and two over
  `--no-popups`. Among them: a keystroke read as a layer or printed, the
  buffer not cleared, pairing sent before the serial's answer, no barrier
  after a command, a key's colour sent to its key's index rather than its
  LED, every account admitted to the socket and the socket opened to all,
  a failed connection tried again at once, Oryx asked without the opt-in or
  before Keymapp's copy, a bootloader taken for a keyboard, and any STM32
  DFU taken for a Moonlander.

READ for 1.1.0, not run: the protocol, from ZSA's firmware, kontroll 2 and
zapp, which the fake board plays back to the code written from the same
reading, so the two can agree and both be wrong; a real hidraw node, usbhid
behind it, and a board's timing; Keymapp's live view holding the board's
session on Linux; a board resetting or its pairing lapsing across a sleep,
where only the clocks' arithmetic ran; a private layout's answer from Oryx;
the bootloaders' product ids on a real bus; and the firmware's stale layer
after a pairing again.

RUN for 1.0.1, last on 2026-12-06, in a container that is not Arch, under Rust
1.100.1, with no Moonlander, no Keymapp, no kontroll and no udev, all of it
through `tools/check.sh`, which exits 0:

- `cargo test`: 186 tests, the six support modules' and the two programs'
  unit tests, all passing; `cargo clippy --all-targets -- -D warnings`, whose
  incompatible_msrv holds the code to the `rust-version` Cargo.toml states;
  and rustfmt.
- `cargo audit` over `Cargo.lock`'s 31 crates: no advisory, and no warning.
- `tests/shell/test-cli.sh`, 96 assertions: every verb against a stand-in
  kontroll that records what it is asked and refuses what kontroll refuses,
  once as 1.0.4 and once as 2.0.0, and `access` over rules written there in
  the shapes such rules take. Every case runs under a PATH of the machine's
  own commands without kontroll and keymapp, so the suite answers the same
  where both are installed: run on 2026-12-04 with a kontroll and a Keymapp
  that record every call put into `/usr/bin` through an overlay, as root and
  as an unprivileged user, it passed whole and the machine's kontroll was
  asked nothing, where the suite before failed three cases there, which is
  what refused the first release, and ran that kontroll's `status --json`,
  `set-layer --index 2` and `list`.
- `tests/shell/test-layers.sh`, 13: the built `jayos-keymapp-layers` over a
  database python3's sqlite3 writes in the schema third-party readers of
  Keymapp's show, and `jayos-moonlander status` through it.
- `tests/shell/test-osd.sh`, 40: the built daemon against a fake USB tree, a
  fake Keymapp speaking HTTP/2 and gRPC on a Unix socket, and an `osd.sh`
  that writes down what it is asked and the process group it runs in.
- `tests/shell/test-packaging.sh`, 44, and `tests/shell/test-release.sh`, 59
  (`docs/RELEASES.md` has those).
- Sixteen mutations on 2026-11-12, each restored byte for byte afterwards, and
  each failed its suite: in the command, `color`'s shape check loosened, a
  failed colour let through, `access` blind to uaccess, `layer` called
  unbounded, and Oryx's "Layer" taken for a name; in `packaging/steps.sh`, the
  rule installed under `/etc`, the NEEDED gate let through, and `test-osd.sh`
  left out of `check`; in the install file, the trigger before the reload; in
  the recipe, systemd dropped from `depends` and the install file not named; a
  path added to `contract/files.txt` that nothing installs; the command's
  version drifting from `VERSION`; a verb renamed with the contract left stale,
  which `tools/contract.sh` failed; the rule's hidraw line dropped; and,
  rebuilt, the daemon looking for its helper in JayOS's directory again.
- Seventeen more on 2026-12-03, each made in a copy of the command, and each
  failed `tests/shell/test-cli.sh`: `color restore` asking for another call;
  kontroll 1's connected board not marked in `list`; kontroll 2 finding no
  board made a failure of `list`; Keymapp left connected to the other board;
  kontroll 2 not given the kept board, and kontroll 1 given `--keyboard`; a
  kept board that is unplugged let through, and a board kept by its index;
  the version asked on every call, and on an answered `status`; `keymappApi`
  always true; a layer kontroll 2 did not say read as 0; a call that runs out
  not said; `list` unbounded; kontroll 2 sent `connect`; `disconnect`
  keeping the board; and kontroll 2's sentence for a board no rule opens not
  read.
- Eight more on 2026-12-04, over the suite's PATH, and each failed it: a case
  for no kontroll, `list`'s and `status`'s, put back under `/usr/bin`; the
  stand-in kontroll's calls, `access`'s default and the Keymapp case each run
  under the machine's directories; and, with the overlay's stand-ins in
  `/usr/bin`, kontroll, keymapp, or both kept in the PATH built.
- Fifteen more on 2026-12-06, over the bounds above, the release workflow
  and the packaging suite, each restored byte for byte and each failing its
  test: a board's name keeping its control characters, and its length
  unbounded; the reply's bound taken away; the note's link followed, its
  FIFO waited on, and its read unbounded; the temporary made through a link,
  a stale one not removed, and one left at the default mode; a popup started
  in the daemon's own group, which only `tests/shell/test-osd.sh`'s new case
  failed; in the workflow, the check given a write token, the publish not
  waiting for the check, the two put back into one job that writes, and an
  action pinned by tag; and the packaging suite's stand-in binary, which it
  builds now, built to link libselinux, as Ubuntu 26.04's `env` does.

READ, not run: a real Keymapp database, Keymapp's API, kontroll itself (1's
interface was run once against a stand-in Keymapp in JayOS's history, and
2's calls, output and sentences are read from its source at v2.0.0), a ZSA
keyboard on a real bus, udev and logind acting on the rule, pacman running
the install file, and makepkg.
