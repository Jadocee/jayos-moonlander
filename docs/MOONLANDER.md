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

## The command

`jayos-moonlander` drives ZSA's kontroll rather than speaking to the board
from bash. Its header gives each kontroll call as kontroll spells it, and the
history: JayOS's script once called `set-layer 2`, `set-rgb-all r g b 0`,
`unset-layer` and `set-brightness`, which kontroll 1.0.x refuses, and every
call's output went to `/dev/null`, so nothing changed and nothing said so; and
it tested a TCP port that kontroll 1.0.1 and later never use on Linux.

### Two kontrolls

kontroll 1 is a client of Keymapp's gRPC API. kontroll 2 opens the board
itself, over raw HID, and needs no Keymapp. Both take every call the command
makes in the same spelling, and 2 takes `--keyboard <index>` before any of
them. What differs is what each says -- 2's `status --json` has no
`keymapp_version` and gives `current_layer` as null where the board did not
say one, and its `list` says `(USB)` or `(Bluetooth, ...)` where 1's says
`(connected)` -- and `connect`, `connect-any` and `disconnect`, which 2 keeps
only so old scripts run, and which do nothing there. So the command asks
`kontroll --version`, once a run, where the two differ and nowhere else: an
answered `status`, and a verb that sets something with no board chosen, make
the one call they always made. Each call and sentence was read from
kontroll's source at its tags 1.0.4 and v2.0.0.

- **`status` tells the failures apart.** Under kontroll 1: kontroll missing
  or older than 1.0.3, Keymapp not running, and Keymapp running with its API
  off, which is Keymapp's default; a Keymapp connected to no keyboard is a
  fourth. Under kontroll 2, kontroll's own reason, which is about the board:
  none found, one no udev rule opens to you, or its words for anything else.
  `layer` is null where kontroll 2 says the board gave none, rather than 0, a
  layer JayOS's switching would take for one it can go back to.
  `keymappApi` says whether Keymapp's API is there, which
  `jayos-moonlander-osd` reads the layer from: true where kontroll 1 was
  answered, and under kontroll 2 where the API's socket is. Each call is
  bounded at five seconds, and one that runs out says so, since a Keymapp
  that accepts the connection and never answers held a call for good.
- **`list` is kontroll's list as JSON**,
  `[{"index":0,"name":"Moonlander MK1","connected":true}]`, `connected` the
  board the verbs reach: under kontroll 1 the one Keymapp is connected to,
  and under 2 the kept board, else the first, which kontroll 2 opens when it
  is named none. `[]` and 0 where kontroll was asked and sees none; `[]` and
  1, with the reason on stderr, where it could not be asked.
- **`connect <index>` keeps the board by its name**, in
  `$XDG_STATE_HOME/jayos-moonlander/keyboard`: an index is a place in a list
  that changes as boards come and go, and a Keymapp started again connects to
  whichever board it likes. Every verb that reaches the board finds that name
  in the list first, and kontroll 2 is given it as `--keyboard`, while
  Keymapp, under kontroll 1, is connected to it where it is connected to
  another board or to none. A kept board that is not plugged in is a failure,
  never the other board. `connect` with no index, and `disconnect`, forget
  it. Two boards of one model share a name, and kontroll 2 reaches only the
  first of those anyway. With none kept, the usual case of one board, no
  verb asks for the list.
- **`color` takes a colour and chooses none.** JayOS chooses it, from the
  wallpaper's palette; this checks its shape, six hexadecimal digits, so that
  nothing else reaches kontroll's parser, and holds it with `--sustain 0`.
  `color restore` gives the layout's own colours back, through kontroll's
  `restore-rgb-leds`, which JayOS asks for when the shell stops colouring
  the board.
- **`access` counts a rule for what it grants**, not for naming ZSA's vendor
  id: uaccess, a mode that opens the node to every account, or a group that
  exists and the person is in. A rule can name ZSA's vendor id and grant
  nothing -- an ENV alone, or a group the machine lacks or the person is not
  in -- and JayOS's doctor once called such a board reachable. udev's four
  directories are read in its order, a file masking one of the same basename
  later, as udev does. This page and the rule's comment said until 1.1.0 that
  Arch's zsa-udev gave the board to a plugdev group; its rules, wally's at
  bceec97, tag it uaccess (*The rule*, below).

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

`jayos-keymapp-layers` and `jayos-moonlander-osd` are as they were in JayOS,
and each file's header is the account: the database read read-only, since
Keymapp may hold it; the revision chosen by the board's USB serial, else the
newest; the daemon's inotify on `/dev/bus/usb`, its own HTTP/2 client for one
unary gRPC call four times a second while a board is plugged in, the half
second a layer must stay before it is said, and a board USBGuard holds back
not counted as plugged in. Two things changed:

- **Where the daemon finds jayos-keymapp-layers.** It looked in JayOS's
  helper directory, `$QS_BIN_DIR`, `$QS_BIN` or `~/.local/bin`, where
  install.sh built both. It looks in `$QS_PKG_BIN_DIR`, `$QS_PKG_BIN` or
  `/usr/bin` now, JayOS's order for a package's commands, since the package
  installs the two side by side.
- **What they share is a copy.** `src/support/` is six files of JayOS's
  jayos-core, copied whole with their tests, for the reason its `mod.rs`
  gives: a git dependency on JayOS's workspace would tie this build to the
  repository it moved out of.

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

The daemon's files under `$XDG_RUNTIME_DIR/quickshell/` and the shell's
program it runs are `contract/runtime.txt`; JayOS's lock screen, panel,
overlay and doctor read them, and its `moonlander.sh` writes the note the
daemon reads.

## What has run, and what has only been read

RUN, last on 2026-12-06, in a container that is not Arch, under Rust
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
