# jayos-moonlander

ZSA Moonlander support behind the [JayOS](https://github.com/Jadocee/jayos)
shell: the layout the board runs, read out of Keymapp's own database or,
where asked, Oryx's public API; a daemon that says when a ZSA keyboard is
plugged in, unplugged, ready to flash or changes layer, reading the layer
from Keymapp's API or from the board itself, and never a keystroke; a
command for the board's layer, brightness, colours and status LEDs, through
that daemon's connection to the board or, with no daemon, a connection of its
own made for each verb -- no kontroll; and the udev rule that
opens the board to whoever is at the machine, without which neither Keymapp
nor the daemon can reach it. Built for JayOS, usable without it.

It moved here from JayOS on 2026-11-12, on the line JayOS's Bluetooth move
of the same day drew: everything but the UI and QML, which stay in JayOS, and
with releases of its own. The held-Super panel, the
overlay, the setup wizard, the lock screen's chip, the settings and the
shell's own glue -- the LED colour taken from the wallpaper, the layer that
follows the focused window, QWERTY for a game -- are JayOS's, and run the
commands here from `/usr/bin`. Nothing here has met a real Moonlander or a
real Keymapp: what runs, runs against a stand-in daemon, a fake USB tree, a
fake Keymapp, a fake board on a pseudo-terminal that plays the protocol as
read from ZSA's sources, and a fake Oryx, and `docs/MOONLANDER.md` says which
claims stand on what.

## What is here

| | |
|---|---|
| `src/bin/jayos-keymapp-layers.rs` | Keymapp's database, read-only, and Oryx's public API where asked: the revision on the keyboard, its layers' titles and keys, and where they came from. `names`, `parse`, `name <n>` and `layout`. |
| `src/bin/jayos-moonlander-osd.rs` | The popups' daemon: the USB bus through inotify, the layer from Keymapp's gRPC socket or the board's own connection, a socket for the command's verbs, the shell's `osd.sh` for a popup, and three files for the shell. And `once`, the same connection made for one request where no daemon runs. |
| `src/oryx.rs`, `src/hidraw.rs`, `src/session.rs`, `src/control.rs` | The board's own connection: its raw HID protocol, with keystrokes dropped unread; its node; the handshake and the commands; the daemon's socket. |
| `src/oryx_api.rs` | Oryx's public API for a revision's names and keys, opt-in, kept by revision. |
| `src/support/` | Six files of JayOS's `jayos-core`, copied; its `mod.rs` says why a copy. |
| `src/jayos-moonlander` | The command: `status`, `layer-names`, `list`, `layer`, `unset-layer`, `brightness`, `color`, `key-color`, `status-led`, `connect`, `disconnect`, `access` and `version`. Bash over the daemon's socket, else `jayos-moonlander-osd once`, which opens the board itself. No kontroll since 1.2.0. |
| `share/udev/70-zsa-uaccess.rules` | The rule that opens the board, installed to `/usr/lib/udev/rules.d/`. It says why this one and not ZSA's own. |
| `contract/` | What JayOS tests its side against: the verbs, the daemon's files, the packaging steps and every installed path. See `contract/README.md`. |
| `packaging/steps.sh` | Every build flag, proof and installed file, once, for both recipes. |
| `packaging/arch/` | The recipe for this checkout, and the install file both recipes carry, which puts the rule into effect for a board already plugged in. |
| `tests/shell/` | The command against a stand-in daemon, a fake one on the real client's socket and udev rules written there; the two programs, built, against a Keymapp database, a fake bus, a fake Keymapp, a fake board and a fake Oryx; the packaging; the releases. |
| `tools/` | `check.sh`, everything checked in one run; `contract.sh`; and the release scripts. |
| `docs/` | `MOONLANDER.md`, how it works and what each claim stands on; `RELEASES.md`, how a release is made. |

## Installing

On Arch, from a checkout:

    cd packaging/arch && makepkg -si

That installs `/usr/bin/jayos-keymapp-layers`, `/usr/bin/jayos-moonlander-osd`,
`/usr/bin/jayos-moonlander`, the udev rule and the contract
(`contract/files.txt` is the whole list). Keymapp is ZSA's, in the AUR as
`zsa-keymapp-bin`, and an optional dependency: without it the daemon and the
command reach the board themselves, and `jayos-moonlander status` says what
is missing where they cannot. ZSA's kontroll is no dependency of any kind
since 1.2.0, and nothing here runs one. curl, which
pacman brings, asks Oryx for names, and only where
`JAYOS_MOONLANDER_ORYX=1` or `--oryx` asks it to. JayOS carries a recipe of its own,
`pkgbuilds/jayos-moonlander/PKGBUILD` there, which builds a release of this
repository pinned by tag and by commit, and which only its Moonlander setup in
the control room runs -- nothing of the Moonlander's is installed until
somebody opts in there.

Without JayOS: `jayos-moonlander status` and the other verbs work from a
terminal, through a running `jayos-moonlander-osd` or, with none running,
through a connection each verb makes for itself, and
`jayos-moonlander-osd --probe` prints what the daemon sees.
`JAYOS_MOONLANDER_TRANSPORT`, `auto`, `keymapp` or `direct`, says where the
daemon reads the layer from (`docs/MOONLANDER.md`, *Which one*). The
daemon's popups go through JayOS's `osd.sh`; without one, or with
`--no-popups`, it keeps the connection and says nothing.

## Checking

    tools/check.sh

Runs a syntax check over every script, the contract against the code,
`cargo build`, `cargo test --locked`, `cargo clippy -- -D warnings` (whose
`incompatible_msrv` holds the code to `Cargo.toml`'s `rust-version`) and
`cargo fmt --check`, ShellCheck at severity warning over every script, and
every suite in `tests/shell/`. Exit 0 is clean, 1 is a failure, 2 is "could
not run" (no cargo, no jq, no ShellCheck, or one older than 0.10) -- which is
not the same answer as clean and is not reported as one. An absolute `CARGO_TARGET_DIR`
is kept, so a build can live outside the tree; without one it is `target/`.

## Linking

The Rust is linked with [mold](https://github.com/rui314/mold), as JayOS's
own is since 2026-11-13. `packaging/steps.sh` appends `-C
link-arg=-fuse-ld=mold` to `RUSTFLAGS` for `build` and `check`, after
makepkg's own and once, and refuses both before cargo where `ld.mold` is not
found; both recipes name `mold` among their makedepends. `RUSTFLAGS` and not
a cargo config, because makepkg sets `RUSTFLAGS`, which cargo takes in place
of every config's flags. `.cargo/config.toml` gives cargo run in this tree
the same flag, and `tools/check.sh` links with Rust's own LLD where mold is
not installed, and counts that as not exercised.
`tests/shell/test-packaging.sh` holds each of these.

Run on 2026-11-13 under rustc 1.97.0 and mold 2.30.0: build in 1 min 18 s and
check in 37 s, `jayos-keymapp-layers` and `jayos-moonlander-osd` both
carrying `mold 2.30.0` in their `.comment` section, and `tools/check.sh`
found nothing to fix. Not run: Arch's makepkg.conf and Arch's mold 3.0.0.

## Releases

A release is a signed tag, `vMAJOR.MINOR.PATCH`, on `main`, whose `VERSION`
says its version; `tools/release.sh` makes it, in a clone that holds the
release key, and the release workflow checks and publishes it. JayOS builds a
release and nothing else. `docs/RELEASES.md` has how, and the steps before
the first one.

## Licence

MIT; see `LICENSE`.
