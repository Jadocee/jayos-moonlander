//! Show the shell's OSD when a ZSA keyboard is plugged in or unplugged, and
//! when it changes layer.
//!
//!     jayos-moonlander-osd            watch and report changes
//!     jayos-moonlander-osd --probe    print what it sees as it changes, and exit on Ctrl-C
//!     jayos-moonlander-osd ask <request>
//!                                     one request to the running daemon's socket
//!     jayos-moonlander-osd once [--board <name>] list|<request>
//!                                     one request to the board, with no daemon
//!
//! The caps lock popup's counterpart for the Moonlander, run and stopped the
//! same way: hypr/moonlander-osd.sh is daemon-lifecycle.sh over this, the
//! control room's "Moonlander popups" row is a DaemonSwitchService over that,
//! and the popup is osd.sh's `show`, as jayos-lock-osd's is.
//!
//! Those are JayOS's files: the shell starts and stops this, and draws what it
//! says. This program moved here from JayOS's `rust/crates/jayos-hw` on
//! 2026-11-12 (docs/MOONLANDER.md), and the script names below are JayOS's,
//! under `config/common/scripts/` there.
//!
//! THREE SOURCES, AND ONLY THE FIRST IS ALWAYS THERE
//!
//! Plugged in and unplugged come from the kernel. A device under
//! /sys/bus/usb/devices whose idVendor is 3297 is a ZSA keyboard -- the id
//! doctor.d/50-hardware.sh looks for in the udev rules -- and its `product`
//! attribute is the name it gives itself ("Moonlander Mark I"). Both
//! attributes are readable by everyone, so this half needs no Keymapp, no
//! kontroll and no udev rule, and works on a machine with none of them.
//!
//! The layer comes from Keymapp's API or from the board itself. Keymapp's API
//! answers `GetStatus` with the keyboard it is connected to and that
//! keyboard's current layer, and is off until it is switched on in Keymapp's
//! settings. The board's own connection is its raw HID interface, which
//! Keymapp and kontroll 2 speak too: paired, the board says its layer each
//! time it changes, and takes the commands jayos-moonlander sends through
//! the socket below. With neither, there are no layer popups, and the plug
//! popups go on.
//!
//! WHICH ONE: THE TRANSPORT. JAYOS_MOONLANDER_TRANSPORT, or `--transport=`,
//! which wins: `auto`, the default, `keymapp` or `direct`. `keymapp` is the
//! daemon before 1.1.0, Keymapp's API alone. `direct` is the board's own
//! connection alone. `auto` keeps Keymapp's API wherever it answers with the
//! board, which is the path every earlier release took, and uses the board's
//! own connection where it does not: Keymapp not running, its API off, or
//! Keymapp 2.x on Linux with no API at all, which nobody here could rule out.
//! While the board's own connection is up, Keymapp is asked again every
//! `RESCAN_EVERY`, and taken back to where it answers with the board. An
//! unknown value is `auto`, said on stderr: a daemon that refused to start
//! over a typo would leave the popups off for the session.
//!
//! THE BOARD'S OWN CONNECTION (src/oryx.rs, src/hidraw.rs, src/session.rs).
//! The raw HID node is found through /sys/class/hidraw, opened, and the
//! handshake run as kontroll 2 runs it; then the board's LAYER events are
//! read as they come, and nothing is polled. KEYSTROKES ARE NEVER READ: while
//! paired, the board reports every key pressed to every reader of the node,
//! and those reports are dropped at their first byte (src/oryx.rs says how,
//! and the tests hold it). A failure is tried again after `RETRY_FIRST`,
//! doubling to `RETRY_LAST`, and at once when the bus changes; where Keymapp
//! is running and the board will not open, answer or pair, the reason given
//! is "Keymapp has the board" -- its live view holds the board's one session
//! -- and the backoff is what keeps this from taking it back every second.
//! When the clocks say the machine slept (session::SleepWatch), the board is
//! paired again: it may have reset, and its pairing lapses unsaid.
//!
//! THE SOCKET (src/control.rs). `$XDG_RUNTIME_DIR/jayos-moonlander/
//! board.sock`, 0600 in a 0700 directory, answering only this account: the
//! board's commands over the session this daemon keeps, for jayos-moonlander's
//! verbs, and `status`. Under Keymapp's API, or with no session, a command is
//! answered as one to send another way, and the verb goes through `once`,
//! below. A session of the daemon's own that cannot take a command -- one
//! still pairing, or a board whose firmware is too old -- refuses it instead:
//! `once` would open the same node and take the board's one session from
//! this daemon. `--probe` serves no socket. `jayos-moonlander-osd ask
//! <request>` is the client.
//!
//! ONE COMMAND, WITH NO DAEMON. `jayos-moonlander-osd once [--board <name>]
//! <request>` opens the board itself, runs the whole handshake, sends the one
//! request the socket would have taken, waits for its barrier and closes the
//! node: what jayos-moonlander does where no daemon holds the board, which
//! ZSA's kontroll did for it before 1.2.0. `--board` names the board by the
//! name it gives itself, the one `once list` says and a choice of board is
//! kept by; with none, the first, as the daemon takes it. `once list` reads
//! sysfs alone and opens nothing; `once status` pairs and says what the
//! socket's `status` says. Each pairing is the board's one live session for
//! as long as it lasts, so a `once` beside Keymapp's live view takes the
//! board from it, as kontroll 2 did.
//!
//! NOT POLLED FOR A KEYBOARD THAT IS NOT THERE
//!
//! A plug or an unplug creates or removes a node under /dev/bus/usb/<bus>/,
//! and inotify says so; the bus is read again only then, plus once every
//! `RESCAN_EVERY` in case an event was missed. A machine with no ZSA keyboard
//! wakes this process for USB hotplug and for that backstop, twice a minute,
//! and asks Keymapp nothing. Without inotify --
//! no /dev/bus/usb, as in a container -- it reads the bus every
//! `RESCAN_BLIND`, which is the same answer later.
//!
//! UNDER KEYMAPP'S API THE LAYER IS POLLED, AND WHY NOT THROUGH KONTROLL
//!
//! The API has no event to wait on: `GetStatus` is its only read
//! (proto/keymapp.proto in kontroll 1.0.4), so the layer has to be asked for,
//! and asked for every `ASK_EVERY` to feel like the caps lock popup. Only
//! while a ZSA keyboard is plugged in, which is the whole of the cost.
//!
//! kontroll 1 is ZSA's command line over that API. Here it would be a
//! process, a multi-threaded tokio runtime and a fresh connection four times
//! a second for a whole session, to read one number, and this package needs
//! no kontroll at all since 1.2.0. So this asks itself, over the same Unix
//! socket kontroll finds the same way: `$KEYMAPP_SOCKET`, else `.keymapp/keymapp.sock` in the
//! configuration directory -- `$XDG_CONFIG_HOME` when it is absolute,
//! otherwise `~/.config`, as kontroll's `directories` crate resolves it.
//!
//! Each question is one connection, one HTTP/2 stream and one unary call,
//! sent with prior knowledge as kontroll's tonic sends it, and the reply's
//! protobuf read field by field. One connection per question rather than one
//! held open, because a held one needs flow-control windows topped up, pings
//! answered for as long as it lives and a GOAWAY handled at any moment, and a
//! Unix-socket connect costs microseconds.
//!
//! What is deliberately NOT here is an HPACK decoder. Nothing in the reply's
//! headers is needed: a message in DATA frames is the answer, and a HEADERS
//! frame that ends the stream with no DATA before it is gRPC's trailers-only
//! reply, which is an error whatever the status inside it says. The request's
//! own headers are static-table indexes and literals that are never indexed,
//! so neither side's dynamic table is ever touched.
//!
//! A LAYER HAS TO STAY BEFORE IT IS ANNOUNCED
//!
//! A held layer key -- symbols under a thumb, released after one character --
//! is a layer change too, and announcing each of those would put a popup over
//! every bracket typed. So a new layer is announced once it has been read for
//! `SETTLE`; one that is gone again by then never was. A layer held longer
//! than that is announced, and so is the way back from it. That is the cost,
//! and the reason for the number: half a second covers a key held for one
//! character, and a switch that stays is on screen half a second after it is
//! made.
//!
//! WHAT IS NEVER ANNOUNCED
//!
//! What is already there when the daemon starts: a keyboard plugged in before
//! login, and the layer it is on. And the first layer after a gap -- a
//! keyboard plugged back in, Keymapp started, its API switched on, the board
//! paired again -- which is adopted silently, because a reading with nothing
//! before it is not a change anyone made. A keyboard that is plugged in says
//! so; the layer it comes up on is the one it always comes up on. The one
//! exception is a board whose firmware says no layer at pairing, firmware23
//! and 24: its first LAYER event is a key somebody pressed, and is announced.
//!
//! NAMES ARE FETCHED BESIDE THE LOOP. jayos-keymapp-layers reads Keymapp's
//! database, and with JAYOS_MOONLANDER_ORYX set may ask Oryx over the
//! network, so it runs on a thread of its own once a source answers, and a
//! layer due to be said waits up to `SAY_WAIT` for the names. Run in the
//! loop, a slow answer held the board's reports in the kernel's queue, which
//! keeps 64 and drops the oldest.
//!
//! STDOUT STAYS EMPTY, as jayos-lock-osd's does: this runs for the session, and
//! what it produces is the OSD and three files under the runtime directory:
//! `pid`, `status` for moonlander-osd.sh and doctor, and `layer` for the panel
//! a held Super shows (JayOS's docs/features/CONTROLLER.md, *Its layers while
//! Super is held*). `--probe`
//! writes none of them, shows no popup and prints what it sees on stderr.
//!
//! THE LAYER FILE
//!
//! `{"arrivals":1,"layer":2,"plugged":true,"why":""}`, written whenever it
//! changes: the layer Keymapp reads the board on now -- not the settled one the popup waits
//! for, because a panel on screen shows the layer under the hands -- or null
//! with the reason there is none. It is written from readings this already
//! takes, so the panel polls nothing; it reads the file only while it is up,
//! and asks the bus itself whether a board is there, so a file left by a
//! daemon that did not stop cleanly cannot put the panel up for a board that
//! is gone. moonlander-osd.sh removes it on stop.
//!
//! `arrivals`, since 1.3.0, is how many boards have come onto the bus since
//! the daemon started, the ones there as it started among them. A board keeps
//! the colours it is sent in memory alone, so JayOS sends them again when a
//! board comes back, and it reads this file every two seconds: a cable pulled
//! and put back between two readings left the file as it was, and the board
//! without them.
//!
//! A SWITCH moonlander.sh MADE IS ITS OWN TO SAY
//!
//! moonlander.sh switches to QWERTY for a game, a window or a while, and back
//! (JayOS's docs/features/CONTROLLER.md, *QWERTY when it matters*), and says
//! so itself, with
//! why: "QWERTY layer, for a game" says what "QWERTY layer" alone does not.
//! It notes `<layer> <epoch>` in its `announced` file as it switches, and a
//! layer this would announce within `SAID_FOR` of that note is not said a
//! second time.
//!
//! QUIET. `--no-popups`, or JAYOS_MOONLANDER_POPUPS=0, runs everything but
//! the popups: the board's own connection, the files and the socket. JayOS
//! runs the daemon for its popups, and a shell that wants the connection --
//! the board's colour, its status LEDs, its layer for the lock screen and
//! the panel -- with its popups turned off has this to run it with.
//!
//! A BOOTLOADER IS NOT A KEYBOARD. To be flashed a ZSA keyboard restarts
//! into its bootloader: ZSA's own, whose product ids zapp lists -- 3297:2003
//! for the Moonlander -- or the STM32 DFU, 0483:df11, which a Moonlander
//! without ZSA's has. Neither types or has layers, and its coming was a
//! keyboard going and another coming, two popups that were both untrue. So a
//! keyboard's leaving is said `RESET_WAIT` late, and where a bootloader comes
//! in that time the popup is "Moonlander ready to flash"; where the keyboard
//! comes back within `FLASHED_WITHIN` of its bootloader leaving, "Moonlander
//! flashed". The STM32 DFU can be any STM32 device's, and is the keyboard's
//! only where one has just left. In reset mode the status and the layer file
//! say so, and the board is not plugged in.
//!
//! A BOARD USBGUARD HAS BLOCKED IS NOT PLUGGED IN
//!
//! Its `authorized` reads 0 until it is allowed, and it sends nothing until
//! then, so "connected" for it was a popup about a keyboard that did not type.
//! It is announced when it is allowed, as a board plugged in then -- and the
//! bus is read every `HELD_BACK_EVERY` while it waits, because allowing it
//! makes no node for inotify to see.

use jayos_moonlander::control::{self, Request};
use jayos_moonlander::hidraw::{self, Link};
use jayos_moonlander::oryx::{self, Model};
use jayos_moonlander::session::{self, Failure, Happened, Session, SleepWatch};
use jayos_moonlander::support::{self, cli, emit, paths, proc, store, sysfs};

use serde_json::Value;
use std::collections::BTreeMap;
use std::ffi::{CString, OsString};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// ZSA Technology Labs' USB vendor id, as sysfs writes it.
const ZSA_VENDOR: &str = "3297";

/// STMicroelectronics' vendor id, as sysfs writes it: the STM32 DFU
/// bootloader's.
const STM32_VENDOR: &str = "0483";

/// What a ZSA keyboard is called when it does not say.
const UNNAMED: &str = "ZSA keyboard";

/// The longest board name a popup or the status line carries, in characters.
/// A USB string descriptor holds 126, and ZSA's names are a fraction of that.
const NAME_MAX: usize = 64;

/// How often the bus is read when inotify is watching it: a backstop for an
/// event that was missed, not the way a plug is noticed.
const RESCAN_EVERY: Duration = Duration::from_secs(30);

/// How often the bus is read when nothing is watching it.
const RESCAN_BLIND: Duration = Duration::from_secs(2);

/// How long after a hotplug event the bus is read a second time. The node in
/// /dev and the attributes in /sys are made by the same device_add, but a
/// second look costs nothing and covers an attribute read before it was
/// written.
const RECHECK_AFTER: Duration = Duration::from_secs(1);

/// How often the bus is read while a ZSA keyboard on it is held back by
/// USBGuard. Allowing it writes `authorized` and makes no node under
/// /dev/bus/usb -- the node was there from the plug -- so inotify says
/// nothing, and the board waited for `RESCAN_EVERY`: up to half a minute
/// between answering the prompt and the popup. The answer comes from somebody
/// at the prompt, within seconds, and the wait is for as long as the board
/// is held back and no longer.
const HELD_BACK_EVERY: Duration = Duration::from_secs(1);

/// How often Keymapp is asked, while it answers with a keyboard.
const ASK_EVERY: Duration = Duration::from_millis(250);

/// How often, while it answers with no keyboard connected to it: Keymapp
/// connects by itself once the keyboard is plugged in, and is asked again
/// soon enough to catch that.
const ASK_IDLE: Duration = Duration::from_secs(1);

/// How often, while its socket is not there: Keymapp not running, or its API
/// not started. A connect to a socket that is not there fails at once, so
/// this is about the log a person reads in `--probe`, not about cost. A
/// socket that is there and answers badly is asked again at `ASK_IDLE`:
/// that is a Keymapp that is running, and its next answer may be a layer.
const ASK_RETRY: Duration = Duration::from_secs(3);

/// How long a new layer has to be read before it is announced. The header
/// says why there is one, and why this long.
const SETTLE: Duration = Duration::from_millis(500);

/// The whole of one question to Keymapp: connect, ask, read the answer.
/// Keymapp answers in well under a millisecond; one that takes a second is
/// stuck, and the next question is a fresh connection anyway.
const CALL_LIMIT: Duration = Duration::from_secs(1);

/// How long the layer names may take, on their own thread. jayos-keymapp-
/// layers waits up to 1.5 seconds for Keymapp to let go of its database, and
/// gives Oryx six where it is asked; this is longer than both.
const NAMES_LIMIT: Duration = Duration::from_secs(10);

/// How long a layer due to be said waits for names still being fetched,
/// before it is said by its number.
const SAY_WAIT: Duration = Duration::from_secs(3);

/// How often the loop looks again while names are being fetched.
const NAMES_LOOK: Duration = Duration::from_millis(100);

/// The board's own connection is tried again this long after a failure,
/// doubling each time up to `RETRY_LAST`. A board another program holds is
/// not asked every second; a hotplug event asks again at once.
const RETRY_FIRST: Duration = Duration::from_secs(2);
const RETRY_LAST: Duration = Duration::from_secs(60);

/// The reason given where the board will not open, answer or pair while
/// Keymapp is running: its live view holds the board's one session.
const KEYMAPP_HAS_IT: &str = "Keymapp has the board";

/// How long a switch moonlander.sh made and said counts as said. Its note is
/// written as it switches; the reading of that layer arrives at the next
/// question and is announced SETTLE after it, well inside this.
const SAID_FOR: Duration = Duration::from_secs(5);

/// How long each popup stays, in milliseconds, as osd.sh takes it. A layer is
/// read at a glance and changes often; a plug is rarer and has more to read.
const LAYER_MS: &str = "1200";
const PLUG_MS: &str = "2000";

/// The OSD's names for the popups, which OsdModel.ts maps to glyphs. `-off`
/// is what makes the unplugged one red there, as it does for caps lock
/// turning off; `-flash` is a keyboard in its bootloader, ready to be
/// flashed, and its return is said as plugged in.
const ICON_PLUGGED: &str = "moonlander";
const ICON_UNPLUGGED: &str = "moonlander-off";
const ICON_LAYER: &str = "moonlander-layer";
const ICON_FLASH: &str = "moonlander-flash";

/// What the status file says between the claim and the first look at the bus.
/// Written before the pid for the reason jayos-lock-osd's LOOKING_STATUS gives:
/// a reader that finds the pid also finds a status this process wrote.
const LOOKING_STATUS: &str = "running: looking for a ZSA keyboard";

// ── the bus ─────────────────────────────────────────────────────────────────

/// Where `/` is, for /sys and /dev. QS_USB_ROOT moves it, as it does for
/// jayos-usb; nothing but the suite sets it.
fn usb_root() -> PathBuf {
    std::env::var_os("QS_USB_ROOT")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// A board's `product` attribute, as a popup and the status line can carry it.
///
/// The string is the device's own, so any device that claims ZSA's vendor id
/// chooses it, and the kernel passes control characters through. A newline in
/// it began a second line in the status file, which moonlander-osd.sh and the
/// doctor read as the daemon's own. Each run of control characters and
/// whitespace is one space here, and the name stops at NAME_MAX characters.
fn board_name(product: Option<String>) -> String {
    let product = product.unwrap_or_default();
    let words: Vec<&str> = product
        .split(|c: char| c.is_control() || c.is_whitespace())
        .filter(|word| !word.is_empty())
        .collect();
    let name: String = words.join(" ").chars().take(NAME_MAX).collect();
    match name.trim_end() {
        "" => UNNAMED.to_string(),
        name => name.to_string(),
    }
}

/// One look at the bus: every ZSA keyboard on it, by its sysfs name (`1-4.2`)
/// with the name it gives itself and its product id, every device in reset
/// mode, and whether a keyboard is waiting for USBGuard to allow it.
#[derive(Debug, Default)]
struct Bus {
    boards: BTreeMap<String, String>,
    pids: BTreeMap<String, u16>,
    /// The number the kernel gave each keyboard as it was plugged in, which
    /// one plugged in again at the same port does not keep.
    devnums: BTreeMap<String, String>,
    /// The bootloaders a ZSA keyboard restarts into to be flashed, by port:
    /// ZSA's own, with the model its product id says, and the generic STM32
    /// DFU, which says none -- any STM32 device can be one.
    resetting: BTreeMap<String, Option<Model>>,
    held_back: bool,
}

/// A product id as sysfs writes it, four hexadecimal digits.
fn pid_at(at: &Path) -> Option<u16> {
    sysfs::read(at.join("idProduct")).and_then(|p| u16::from_str_radix(&p, 16).ok())
}

/// Read the bus once for every answer, which were two walks of it.
///
/// An entry with a colon is one of a device's interfaces, not a device, and
/// has no idVendor of its own. A device that disappears between the listing
/// and the read is simply not there, which is what it is. A ZSA device whose
/// product id is one of ZSA's bootloaders' is no keyboard (the header's A
/// BOOTLOADER IS NOT A KEYBOARD); one with no product id to read is taken
/// for the keyboard it has always been taken for.
fn look(root: &Path) -> Bus {
    let dir = root.join("sys/bus/usb/devices");
    let mut bus = Bus::default();
    for name in sysfs::entry_names(&dir) {
        if name.contains(':') {
            continue;
        }
        let at = dir.join(&name);
        let vendor = sysfs::read(at.join("idVendor"));
        let pid = pid_at(&at);
        if vendor.as_deref() == Some(STM32_VENDOR) && pid == Some(oryx::STM32_DFU) {
            bus.resetting.insert(name, None);
            continue;
        }
        if vendor.as_deref() != Some(ZSA_VENDOR) {
            continue;
        }
        if let Some(model) = pid.and_then(Model::from_bootloader_pid) {
            bus.resetting.insert(name, Some(model));
            continue;
        }
        if sysfs::read(at.join("authorized")).as_deref() == Some("0") {
            bus.held_back = true;
            continue;
        }
        bus.boards.insert(name.clone(), board_name(sysfs::read(at.join("product"))));
        if let Some(devnum) = sysfs::read(at.join("devnum")) {
            bus.devnums.insert(name.clone(), devnum);
        }
        if let Some(pid) = pid {
            bus.pids.insert(name, pid);
        }
    }
    bus
}

/// How long a keyboard's disconnect is held back, in case a bootloader takes
/// its place: the board restarts into one in about a second when its reset
/// key is pressed or a flasher asks it to.
const RESET_WAIT: Duration = Duration::from_millis(1500);

/// How long after a bootloader leaves a keyboard coming back is the flashed
/// board, rather than one plugged in.
const FLASHED_WITHIN: Duration = Duration::from_secs(30);

/// A keyboard whose disconnect is held back.
#[derive(Debug, Clone, PartialEq)]
struct Gone {
    name: String,
    model: Option<Model>,
    until: Instant,
}

/// The popups the bus calls for, look by look: a keyboard plugged in or
/// unplugged, and a keyboard restarted into its bootloader to be flashed and
/// back -- which is "ready to flash" and "flashed", not a keyboard going and
/// another coming.
///
/// The first look has nothing before it and calls for none: a keyboard
/// plugged in before the daemon started was not plugged in by anyone just
/// now. A keyboard that leaves is said `RESET_WAIT` later, unless a
/// bootloader comes for it first; a keyboard that comes says what is held
/// back first, so a keyboard moved to another port ends on the popup that is
/// true. The STM32 DFU is any STM32 device's bootloader, and is a keyboard
/// in reset mode only where one has just left the bus.
#[derive(Debug, Default)]
struct PlugWatch {
    before: Option<BTreeMap<String, String>>,
    models_before: BTreeMap<String, Option<Model>>,
    resets_before: BTreeMap<String, Option<Model>>,
    /// Each device in reset mode taken for a keyboard's: its name and model.
    resetting: BTreeMap<String, (String, Option<Model>)>,
    gone: Vec<Gone>,
    /// A bootloader that left, a keyboard expected back.
    flashing: Option<(Option<Model>, Instant)>,
}

/// How many boards have come onto the bus, for the layer file's `arrivals`.
///
/// By the number the kernel gave each as well as its port, so a board gone
/// and back between two looks is counted: the loop can be held by a question
/// to Keymapp while both happen.
#[derive(Debug, Default)]
struct Arrivals {
    before: BTreeMap<String, Option<String>>,
    count: u64,
}

impl Arrivals {
    fn look(&mut self, bus: &Bus) {
        let now: BTreeMap<String, Option<String>> =
            bus.boards.keys().map(|port| (port.clone(), bus.devnums.get(port).cloned())).collect();
        self.count +=
            now.iter().filter(|(port, devnum)| self.before.get(*port) != Some(*devnum)).count()
                as u64;
        self.before = now;
    }
}

/// A model's name, or a ZSA keyboard's where none is known.
fn model_name(model: Option<Model>) -> &'static str {
    model.map_or(UNNAMED, Model::name)
}

impl PlugWatch {
    fn look(&mut self, bus: &Bus, now: Instant) -> Vec<(&'static str, String)> {
        let mut out = Vec::new();
        let models_now: BTreeMap<String, Option<Model>> = bus
            .boards
            .keys()
            .map(|port| (port.clone(), bus.pids.get(port).and_then(|pid| Model::from_pid(*pid))))
            .collect();
        let Some(before) = self.before.replace(bus.boards.clone()) else {
            for (port, model) in &bus.resetting {
                if let Some(model) = model {
                    self.resetting.insert(port.clone(), (model.name().to_string(), Some(*model)));
                }
            }
            self.models_before = models_now;
            self.resets_before = bus.resetting.clone();
            return out;
        };
        for (port, name) in &before {
            if !bus.boards.contains_key(port) {
                let model = self.models_before.get(port).copied().flatten();
                self.gone.push(Gone { name: name.clone(), model, until: now + RESET_WAIT });
            }
        }
        for (port, model) in &bus.resetting {
            if self.resets_before.contains_key(port) {
                continue;
            }
            // The keyboard that left for it, where one did: its leaving was
            // the reset, and is not said.
            let left = (!self.gone.is_empty()).then(|| self.gone.remove(0));
            let model = model.or(left.as_ref().and_then(|g| g.model));
            let name = match (model, &left) {
                (Some(model), _) => model.name().to_string(),
                (None, Some(gone)) => gone.name.clone(),
                // An STM32 DFU nothing left the bus for: another device's.
                (None, None) => continue,
            };
            out.push((ICON_FLASH, format!("{name} ready to flash")));
            self.resetting.insert(port.clone(), (name, model));
        }
        for port in self.resets_before.keys() {
            if !bus.resetting.contains_key(port) {
                if let Some((_, model)) = self.resetting.remove(port) {
                    self.flashing = Some((model, now));
                }
            }
        }
        let came: Vec<&String> =
            bus.boards.keys().filter(|port| !before.contains_key(*port)).collect();
        if !came.is_empty() {
            out.extend(self.say_gone(None));
        }
        for port in came {
            let flashed = self.flashing.filter(|(_, at)| now.duration_since(*at) <= FLASHED_WITHIN);
            if let Some((model, _)) = flashed {
                self.flashing = None;
                let model = models_now.get(port).copied().flatten().or(model);
                out.push((ICON_PLUGGED, format!("{} flashed", model_name(model))));
            } else {
                out.push((ICON_PLUGGED, format!("{} connected", bus.boards[port])));
            }
        }
        self.models_before = models_now;
        self.resets_before = bus.resetting.clone();
        out
    }

    /// The disconnects held back whose time has come by `now`, or every one
    /// with None.
    fn say_gone(&mut self, now: Option<Instant>) -> Vec<(&'static str, String)> {
        let (due, kept): (Vec<Gone>, Vec<Gone>) = std::mem::take(&mut self.gone)
            .into_iter()
            .partition(|g| now.is_none_or(|now| now >= g.until));
        self.gone = kept;
        due.into_iter().map(|g| (ICON_UNPLUGGED, format!("{} disconnected", g.name))).collect()
    }

    /// When the next held-back disconnect is due.
    fn next_due(&self) -> Option<Instant> {
        self.gone.iter().map(|g| g.until).min()
    }

    /// The name of a keyboard in reset mode now, where there is one.
    fn in_reset(&self) -> Option<&str> {
        self.resetting.values().next().map(|(name, _)| name.as_str())
    }
}

/// inotify on /dev/bus/usb: the directory itself for a bus appearing, and
/// each bus directory for a device node made or removed.
struct Hotplug {
    file: File,
    dir: PathBuf,
}

impl Hotplug {
    fn new(dir: &Path) -> Option<Self> {
        // SAFETY: inotify_init1 takes flags and nothing else, and returns a
        // descriptor this process owns or -1.
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd < 0 {
            return None;
        }
        // SAFETY: fd is a fresh descriptor nothing else holds, so the File
        // is its only owner and closes it once.
        let file = unsafe { File::from_raw_fd(fd) };
        let hotplug = Hotplug { file, dir: dir.to_path_buf() };
        if !hotplug.watch(dir, libc::IN_CREATE | libc::IN_DELETE | libc::IN_ONLYDIR) {
            return None;
        }
        hotplug.watch_buses();
        Some(hotplug)
    }

    fn watch(&self, path: &Path, mask: u32) -> bool {
        let Ok(path) = CString::new(path.as_os_str().as_bytes()) else { return false };
        // SAFETY: the path is NUL-terminated and outlives the call, and the
        // descriptor is this struct's own.
        unsafe { libc::inotify_add_watch(self.file.as_raw_fd(), path.as_ptr(), mask) >= 0 }
    }

    /// A watch on every bus directory. Asking again for one already watched
    /// returns its existing watch, so this is safe to repeat after every
    /// event, which is how a bus that appears later is covered.
    fn watch_buses(&self) {
        for bus in sysfs::entries(&self.dir) {
            if bus.is_dir() {
                self.watch(&bus, libc::IN_CREATE | libc::IN_DELETE);
            }
        }
    }

    fn fd(&self) -> RawFd {
        self.file.as_raw_fd()
    }

    /// The events read and thrown away, once poll has said there are some,
    /// so the next wait waits. They say which node, and nothing here needs to
    /// know: the bus is read again either way.
    fn drain(&self) {
        let mut buffer = [0u8; 4096];
        while matches!((&self.file).read(&mut buffer), Ok(n) if n > 0) {}
        self.watch_buses();
    }
}

/// Waits up to `timeout` for any of `fds` to be readable -- or to have ended,
/// which reading says -- and answers for each. With none, it sleeps: no
/// /dev/bus/usb to watch, and nothing else open.
fn poll_fds(fds: &[RawFd], timeout: Duration) -> Vec<bool> {
    if fds.is_empty() {
        std::thread::sleep(timeout);
        return Vec::new();
    }
    let mut polls: Vec<libc::pollfd> =
        fds.iter().map(|&fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 }).collect();
    let ms = timeout.as_millis().min(i32::MAX as u128) as libc::c_int;
    // SAFETY: `polls` holds `polls.len()` pollfds, and poll writes only their
    // revents.
    let ready = unsafe { libc::poll(polls.as_mut_ptr(), polls.len() as libc::nfds_t, ms) };
    if ready <= 0 {
        // A timeout, or a signal during the wait. Either way the loop goes
        // round and asks again when it has to.
        return vec![false; fds.len()];
    }
    polls.iter().map(|p| p.revents != 0).collect()
}

// ── Keymapp's API ───────────────────────────────────────────────────────────

/// Where Keymapp listens, by kontroll's rule (the header says which).
fn keymapp_socket() -> PathBuf {
    socket_from(
        std::env::var_os("KEYMAPP_SOCKET"),
        std::env::var_os("XDG_CONFIG_HOME"),
        paths::home(),
    )
}

/// `keymapp_socket` with its three inputs handed in, so a test can give it
/// each case without touching this process's environment.
///
/// A relative XDG_CONFIG_HOME is ignored, as the XDG specification says it
/// must be and as `directories` ignores it; paths::config_root does not
/// ignore one, which is why this does not call it.
fn socket_from(explicit: Option<OsString>, config: Option<OsString>, home: PathBuf) -> PathBuf {
    if let Some(socket) = explicit.filter(|s| !s.is_empty()) {
        return PathBuf::from(socket);
    }
    let config = config
        .map(PathBuf::from)
        .filter(|c| c.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    config.join(".keymapp").join("keymapp.sock")
}

/// The one call made, by its gRPC path: package `api`, service
/// `KeyboardService` (proto/keymapp.proto).
const GET_STATUS: &str = "/api.KeyboardService/GetStatus";

/// What every HTTP/2 client says first (RFC 9113 §3.4).
const PREFACE: &[u8] = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n";

const DATA: u8 = 0x0;
const HEADERS: u8 = 0x1;
const RST_STREAM: u8 = 0x3;
const SETTINGS: u8 = 0x4;
const PUSH_PROMISE: u8 = 0x5;
const PING: u8 = 0x6;
const GOAWAY: u8 = 0x7;

const END_STREAM: u8 = 0x1;
const ACK: u8 = 0x1;
const END_HEADERS: u8 = 0x4;
const PADDED: u8 = 0x8;

/// The stream the call is made on: a client's first stream is 1.
const STREAM: u32 = 1;

/// The largest frame a peer may send without being told otherwise. This never
/// says otherwise, so a longer one is a peer that is not speaking HTTP/2, and
/// is refused before its length is allocated.
const MAX_FRAME: usize = 16_384;

/// The most of a reply's DATA this keeps. `GetStatus` answers in well under a
/// hundred bytes. CALL_LIMIT bounds a call's time and not its size, and a
/// server streaming DATA frames over a local socket for that second filled
/// memory at gigabytes a second, so past this the reply is refused.
const MAX_BODY: usize = 4 * MAX_FRAME;

/// One frame: a nine-byte header, then the payload (RFC 9113 §4.1).
fn frame(kind: u8, flags: u8, stream: u32, payload: &[u8]) -> Vec<u8> {
    let len = payload.len();
    let mut out = Vec::with_capacity(9 + len);
    out.extend_from_slice(&[(len >> 16) as u8, (len >> 8) as u8, len as u8, kind, flags]);
    out.extend_from_slice(&(stream & 0x7fff_ffff).to_be_bytes());
    out.extend_from_slice(payload);
    out
}

/// An HPACK integer in an `prefix`-bit prefix, `high` holding the bits above
/// it (RFC 7541 §5.1).
fn hpack_int(out: &mut Vec<u8>, high: u8, prefix: u32, value: usize) {
    let max = (1usize << prefix) - 1;
    if value < max {
        out.push(high | value as u8);
        return;
    }
    out.push(high | max as u8);
    let mut rest = value - max;
    while rest >= 0x80 {
        out.push((rest & 0x7f) as u8 | 0x80);
        rest >>= 7;
    }
    out.push(rest as u8);
}

/// An HPACK string, sent as it is rather than Huffman-coded (§5.2).
fn hpack_str(out: &mut Vec<u8>, text: &str) {
    hpack_int(out, 0x00, 7, text.len());
    out.extend_from_slice(text.as_bytes());
}

/// The request's header block.
///
/// `:method POST` and `:scheme http` are whole static-table entries, 3 and 6.
/// `:path`, `:authority` and `content-type` take their names from the static
/// table (4, 1 and 31) and their values literally, and `te` is literal
/// throughout -- all as "literal without indexing" (§6.2.2), so nothing is
/// added to the server's dynamic table and nothing here has to remember it.
/// `te: trailers` is in because gRPC requires it, and some servers refuse a
/// call without it.
fn request_headers(path: &str) -> Vec<u8> {
    let mut out = vec![0x80 | 3, 0x80 | 6];
    hpack_int(&mut out, 0x00, 4, 4);
    hpack_str(&mut out, path);
    hpack_int(&mut out, 0x00, 4, 1);
    hpack_str(&mut out, "localhost");
    hpack_int(&mut out, 0x00, 4, 31);
    hpack_str(&mut out, "application/grpc");
    out.push(0x00);
    hpack_str(&mut out, "te");
    hpack_str(&mut out, "trailers");
    out
}

/// Everything the client sends for one call, in one write: the preface, a
/// SETTINGS frame turning server push off, the HEADERS, and a DATA frame
/// holding the empty request message -- a zero compression flag and a zero
/// length -- that ends the stream.
fn request(path: &str) -> Vec<u8> {
    let mut out = PREFACE.to_vec();
    out.extend(frame(SETTINGS, 0, 0, &[0x00, 0x02, 0, 0, 0, 0]));
    out.extend(frame(HEADERS, END_HEADERS, STREAM, &request_headers(path)));
    out.extend(frame(DATA, END_STREAM, STREAM, &[0, 0, 0, 0, 0]));
    out
}

/// Fill `buffer` from the stream before `deadline`.
fn read_by(stream: &mut UnixStream, buffer: &mut [u8], deadline: Instant) -> Result<(), String> {
    let mut at = 0;
    while at < buffer.len() {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err("Keymapp did not answer in time".to_string());
        }
        stream
            .set_read_timeout(Some(left))
            .map_err(|e| format!("could not wait for Keymapp: {e}"))?;
        match stream.read(&mut buffer[at..]) {
            Ok(0) => return Err("Keymapp closed the connection before answering".to_string()),
            Ok(n) => at += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                return Err("Keymapp did not answer in time".to_string());
            }
            Err(e) => return Err(format!("reading from Keymapp: {e}")),
        }
    }
    Ok(())
}

/// One frame as read: type, flags, stream and payload.
type Frame = (u8, u8, u32, Vec<u8>);

/// One frame from the server.
fn read_frame(stream: &mut UnixStream, deadline: Instant) -> Result<Frame, String> {
    let mut head = [0u8; 9];
    read_by(stream, &mut head, deadline)?;
    let len = usize::from(head[0]) << 16 | usize::from(head[1]) << 8 | usize::from(head[2]);
    if len > MAX_FRAME {
        return Err(format!("Keymapp sent a {len}-byte frame, longer than HTTP/2 allows here"));
    }
    let id = u32::from_be_bytes([head[5], head[6], head[7], head[8]]) & 0x7fff_ffff;
    let mut payload = vec![0u8; len];
    read_by(stream, &mut payload, deadline)?;
    Ok((head[3], head[4], id, payload))
}

/// A DATA frame's payload without its padding (RFC 9113 §6.1).
fn unpadded(flags: u8, payload: &[u8]) -> Result<&[u8], String> {
    if flags & PADDED == 0 {
        return Ok(payload);
    }
    let pad = usize::from(*payload.first().ok_or("Keymapp sent a padded frame with no length")?);
    if pad + 1 > payload.len() {
        return Err("Keymapp sent more padding than frame".to_string());
    }
    Ok(&payload[1..payload.len() - pad])
}

/// Send the request and collect the reply's DATA on the call's stream.
///
/// The server's SETTINGS are acknowledged and its PINGs answered, as HTTP/2
/// requires of any peer; a failure to write either is not this call's
/// failure, since a server that has gone shows up in the next read. Frames on
/// other streams, WINDOW_UPDATE, PRIORITY, CONTINUATION and any type this does
/// not know are passed over, which is what RFC 9113 §4.1 asks of an unknown
/// type and all the rest need.
fn exchange(stream: &mut UnixStream, path: &str, deadline: Instant) -> Result<Vec<u8>, String> {
    stream
        .set_write_timeout(Some(CALL_LIMIT))
        .and_then(|_| stream.write_all(&request(path)))
        .map_err(|e| format!("could not ask Keymapp: {e}"))?;
    let mut body = Vec::new();
    loop {
        let (kind, flags, id, payload) = read_frame(stream, deadline)?;
        match kind {
            SETTINGS if id == 0 && flags & ACK == 0 => {
                let _ = stream.write_all(&frame(SETTINGS, ACK, 0, &[]));
            }
            PING if flags & ACK == 0 => {
                let _ = stream.write_all(&frame(PING, ACK, 0, &payload));
            }
            GOAWAY => {
                let last = payload
                    .get(..4)
                    .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) & 0x7fff_ffff)
                    .unwrap_or(0);
                if last < STREAM {
                    return Err("Keymapp closed the connection without taking the call".to_string());
                }
            }
            PUSH_PROMISE => return Err("Keymapp pushed a stream it was told not to".to_string()),
            RST_STREAM if id == STREAM => {
                let code = payload
                    .get(..4)
                    .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
                    .unwrap_or(0);
                return Err(format!("Keymapp cancelled the call (HTTP/2 error {code})"));
            }
            HEADERS if id == STREAM && flags & END_STREAM != 0 => {
                return if body.is_empty() {
                    Err("Keymapp answered the call with an error".to_string())
                } else {
                    Ok(body)
                };
            }
            DATA if id == STREAM => {
                let data = unpadded(flags, &payload)?;
                if body.len() + data.len() > MAX_BODY {
                    return Err(format!("Keymapp's answer ran past {MAX_BODY} bytes"));
                }
                body.extend_from_slice(data);
                if flags & END_STREAM != 0 {
                    return Ok(body);
                }
            }
            _ => {}
        }
    }
}

/// The message inside a gRPC reply body: a compression flag, a four-byte
/// length, then that many bytes. Nothing here offered compression, so a
/// compressed message is one this cannot read rather than one to inflate.
fn grpc_message(body: &[u8]) -> Result<&[u8], String> {
    if body.len() < 5 {
        return Err("Keymapp's answer was too short to hold a message".to_string());
    }
    if body[0] != 0 {
        return Err("Keymapp compressed its answer, which nothing asked for".to_string());
    }
    let len = u32::from_be_bytes([body[1], body[2], body[3], body[4]]) as usize;
    body.get(5..5 + len).ok_or_else(|| "Keymapp's answer was cut short".to_string())
}

/// What `GetStatus` says.
#[derive(Debug, Clone, PartialEq, Default)]
struct Status {
    keymapp: String,
    keyboard: Option<Board>,
}

/// The keyboard Keymapp is connected to.
#[derive(Debug, Clone, PartialEq, Default)]
struct Board {
    name: String,
    firmware: String,
    layer: i32,
}

/// One field's value, as the wire carries it. Fixed-width values are skipped
/// rather than kept: neither message has one.
#[derive(Debug, PartialEq)]
enum Wire<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Fixed,
}

fn varint(buf: &[u8], at: &mut usize) -> Result<u64, String> {
    let mut value = 0u64;
    let mut shift = 0;
    loop {
        let byte = *buf.get(*at).ok_or("Keymapp's answer ends inside a number")?;
        *at += 1;
        if shift >= 64 {
            return Err("Keymapp's answer holds a number longer than ten bytes".to_string());
        }
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
        shift += 7;
    }
}

/// Every field of a protobuf message, in order, by number.
fn fields(buf: &[u8]) -> Result<Vec<(u64, Wire<'_>)>, String> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < buf.len() {
        let key = varint(buf, &mut at)?;
        let skip = |at: &mut usize, n: usize| -> Result<(), String> {
            *at = at
                .checked_add(n)
                .filter(|end| *end <= buf.len())
                .ok_or("Keymapp's answer ends inside a field")?;
            Ok(())
        };
        let value = match key & 7 {
            0 => Wire::Varint(varint(buf, &mut at)?),
            1 => {
                skip(&mut at, 8)?;
                Wire::Fixed
            }
            2 => {
                let len = usize::try_from(varint(buf, &mut at)?)
                    .map_err(|_| "a field longer than memory")?;
                let start = at;
                skip(&mut at, len)?;
                Wire::Bytes(&buf[start..at])
            }
            5 => {
                skip(&mut at, 4)?;
                Wire::Fixed
            }
            wire => {
                return Err(format!(
                    "Keymapp's answer holds wire type {wire}, which proto3 never sends"
                ))
            }
        };
        out.push((key >> 3, value));
    }
    Ok(out)
}

/// `GetStatusReply`: `keymapp_version` is field 1 and `connected_keyboard`
/// field 2, absent when Keymapp is connected to no keyboard.
fn parse_status(message: &[u8]) -> Result<Status, String> {
    let mut status = Status::default();
    for (number, value) in fields(message)? {
        match (number, value) {
            (1, Wire::Bytes(b)) => status.keymapp = String::from_utf8_lossy(b).into_owned(),
            (2, Wire::Bytes(b)) => status.keyboard = Some(parse_board(b)?),
            _ => {}
        }
    }
    Ok(status)
}

/// `ConnectedKeyboard`: `friendly_name` 1, `firmware_version` 2,
/// `current_layer` 3. An int32 below zero is sent as the ten-byte varint of
/// its 64-bit sign extension, so the low 32 bits are the value either way.
fn parse_board(message: &[u8]) -> Result<Board, String> {
    let mut board = Board::default();
    for (number, value) in fields(message)? {
        match (number, value) {
            (1, Wire::Bytes(b)) => board.name = String::from_utf8_lossy(b).into_owned(),
            (2, Wire::Bytes(b)) => board.firmware = String::from_utf8_lossy(b).into_owned(),
            (3, Wire::Varint(v)) => board.layer = v as u32 as i32,
            _ => {}
        }
    }
    Ok(board)
}

/// Ask Keymapp what it is connected to.
fn ask(socket: &Path) -> Result<Status, String> {
    let deadline = Instant::now() + CALL_LIMIT;
    let mut stream = UnixStream::connect(socket)
        .map_err(|e| format!("Keymapp's API does not answer at {}: {e}", socket.display()))?;
    let body = exchange(&mut stream, GET_STATUS, deadline)?;
    parse_status(grpc_message(&body)?)
}

// ── the layer, and when it has changed ──────────────────────────────────────

/// The layer last announced or adopted, and a different one being read.
#[derive(Debug, Default)]
struct Layers {
    current: Option<i32>,
    pending: Option<(i32, Instant)>,
    /// A source is connected and has not said its layer: the first it says
    /// is a change, not a reading to adopt.
    primed: bool,
}

impl Layers {
    /// One reading, or None for a gap: Keymapp not answering, connected to
    /// no keyboard, or reporting no layer; the board's own connection down or
    /// pairing. Returns the layer to announce.
    ///
    /// A gap forgets the layer, so the first reading after it is adopted
    /// rather than announced (the header's WHAT IS NEVER ANNOUNCED) -- unless
    /// `prime` said a source is there whose first word will be a change. A
    /// reading that differs from the current layer is announced once the same
    /// value has been read for `SETTLE`; one that changes again before then
    /// starts the wait over, and one that returns to the current layer drops
    /// it.
    fn see(&mut self, reading: Option<i32>, now: Instant) -> Option<i32> {
        let Some(layer) = reading.filter(|l| *l >= 0) else {
            *self = Layers::default();
            return None;
        };
        if (self.current.is_none() && !self.primed) || self.current == Some(layer) {
            self.current = Some(layer);
            self.pending = None;
            self.primed = false;
            return None;
        }
        match self.pending {
            Some((waiting, since)) if waiting == layer => {
                if now.duration_since(since) < SETTLE {
                    return None;
                }
                self.current = Some(layer);
                self.pending = None;
                self.primed = false;
                Some(layer)
            }
            _ => {
                self.pending = Some((layer, now));
                None
            }
        }
    }

    /// A source is connected and has said no layer yet: firmware23 and 24
    /// say none at pairing, so the first they say is somebody's key. With a
    /// layer already known there is nothing to prime.
    fn prime(&mut self) {
        if self.current.is_none() {
            self.primed = true;
        }
    }

    /// When a layer being read will have stayed for `SETTLE`: over the
    /// board's own connection nothing is polled, so the loop has to wake then
    /// to say it.
    fn settle_at(&self) -> Option<Instant> {
        self.pending.map(|(_, since)| since + SETTLE)
    }
}

/// The layer names, fetched on a thread of their own once a source answers
/// (the header's NAMES ARE FETCHED BESIDE THE LOOP) and kept until the next
/// gap.
#[derive(Default)]
struct Names {
    have: Option<Vec<String>>,
    job: Option<mpsc::Receiver<Vec<String>>>,
}

impl Names {
    /// Starts the fetch, where there are no names and none is under way.
    fn want(&mut self) {
        if self.have.is_some() || self.job.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let started = std::thread::Builder::new().name("names".into()).spawn(move || {
            let _ = tx.send(layer_names());
        });
        match started {
            Ok(_) => self.job = Some(rx),
            // No thread to be had: numbers, rather than a fetch in the loop.
            Err(_) => self.have = Some(Vec::new()),
        }
    }

    /// The fetch's answer, where it has come.
    fn poll(&mut self) {
        let Some(job) = &self.job else { return };
        match job.try_recv() {
            Ok(names) => {
                self.have = Some(names);
                self.job = None;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.have = Some(Vec::new());
                self.job = None;
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }

    /// A gap: the layout may change before the next source answers. A fetch
    /// under way finishes on its thread and its answer goes nowhere.
    fn forget(&mut self) {
        self.have = None;
        self.job = None;
    }

    fn loading(&self) -> bool {
        self.job.is_some()
    }

    fn get(&self) -> &[String] {
        self.have.as_deref().unwrap_or(&[])
    }
}

/// Where this package's other program is: jayos-keymapp-layers is installed
/// beside this one, in /usr/bin. In jayos's paths.sh order for a package's
/// commands -- QS_PKG_BIN_DIR, then the QS_PKG_BIN paths.sh exports, then
/// /usr/bin -- so a suite or a second copy of the tree can name another.
///
/// It was QS_BIN_DIR, QS_BIN, then ~/.local/bin while both were jayos's
/// helpers, which install.sh built there; since the move on 2026-11-12 that
/// directory holds, at most, the copy an earlier install left, which jayos's
/// migrations/021 removes.
fn bin_dir() -> PathBuf {
    ["QS_PKG_BIN_DIR", "QS_PKG_BIN"]
        .iter()
        .find_map(|key| std::env::var_os(key).filter(|v| !v.is_empty()))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/usr/bin"))
}

/// The layer names, from jayos-keymapp-layers' envelope, or none.
///
/// Asked once a source answers after a gap, on `Names`' thread, and kept
/// until the next gap: the layout changes only when a flash puts another on
/// the board, and flashing restarts the keyboard, which is a gap. The helper
/// is handed this process's environment, JAYOS_MOONLANDER_ORYX among it.
fn layer_names() -> Vec<String> {
    let helper = bin_dir().join("jayos-keymapp-layers");
    let env: &[(&str, &str)] =
        if ORYX.get() == Some(&true) { &[("JAYOS_MOONLANDER_ORYX", "1")] } else { &[] };
    let Ok(out) = proc::output_within_env(&helper, &[], env, NAMES_LIMIT) else {
        return Vec::new();
    };
    names_from(&out.stdout)
}

/// `--oryx`: the names' helper is asked to read Oryx too, as
/// JAYOS_MOONLANDER_ORYX in this process's own environment already asks it.
static ORYX: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

fn names_from(envelope: &str) -> Vec<String> {
    serde_json::from_str::<Value>(envelope)
        .ok()
        .and_then(|v| {
            v.get("names")?
                .as_array()
                .map(|a| a.iter().map(|n| n.as_str().unwrap_or("").to_string()).collect())
        })
        .unwrap_or_default()
}

/// What the layer popup says.
///
/// "Symbols layer" for a layer with a name, and the name alone when it says
/// "layer" already, since "Nav layer layer" says it twice. An unnamed layer is
/// its number, which is the index the board reports and moonlanderDefaultLayer
/// takes: base is 0.
///
/// A layer titled "Layer" and nothing else is unnamed. That is the title Oryx
/// gives a layer nobody has named -- each of the three in ZSA's default
/// Moonlander layout, by Oryx's own API -- and printed alone it says "Layer"
/// for every one of them, where the number at least says which.
fn layer_message(layer: i32, names: &[String]) -> String {
    let named = usize::try_from(layer)
        .ok()
        .and_then(|i| names.get(i))
        .map(|n| n.trim())
        .filter(|n| !n.is_empty() && !n.eq_ignore_ascii_case("layer"));
    match named {
        Some(name) if name.to_lowercase().contains("layer") => name.to_string(),
        Some(name) => format!("{name} layer"),
        None => format!("Layer {layer}"),
    }
}

/// The most of moonlander.sh's note this reads. A note is `<layer> <epoch>`.
const NOTE_MAX: u64 = 64;

/// moonlander.sh's `announced` note, or "" where there is none to read.
///
/// Opened without following a link and without waiting, and only its first
/// NOTE_MAX bytes read. read_to_string followed a link at that name to
/// whatever it named, /dev/zero a read that never ends, and a FIFO there held
/// the open until something wrote to it, which stopped the loop that shows
/// every popup.
fn read_note(path: &Path) -> String {
    use std::os::unix::fs::OpenOptionsExt;
    let Ok(file) = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    else {
        return String::new();
    };
    let mut note = String::new();
    match file.take(NOTE_MAX).read_to_string(&mut note) {
        Ok(_) => note,
        Err(_) => String::new(),
    }
}

/// Whether moonlander.sh has said `layer` itself a moment ago: its
/// `announced` note, `<layer> <epoch>`, naming it within SAID_FOR of `now`.
fn said_already(note: &str, layer: i32, now: i64) -> bool {
    let mut words = note.split_whitespace();
    let (Some(said), Some(at)) = (words.next(), words.next()) else {
        return false;
    };
    let (Ok(said), Ok(at)) = (said.parse::<i32>(), at.parse::<i64>()) else {
        return false;
    };
    said == layer && (0..=SAID_FOR.as_secs() as i64).contains(&(now - at))
}

// ── the popup ───────────────────────────────────────────────────────────────

/// osd.sh's `show`, with the icon, the message, no value and no maximum --
/// which osd.sh fills with its own defaults -- and how long it stays.
fn osd_args(script: &Path, icon: &str, message: &str, ms: &str) -> Vec<String> {
    vec![
        script.to_string_lossy().into_owned(),
        "show".to_string(),
        icon.to_string(),
        message.to_string(),
        String::new(),
        String::new(),
        ms.to_string(),
    ]
}

/// The popups started so far, kept only so they can be reaped: jayos-lock-osd's
/// `Osd` says why a dropped Child is a zombie for the rest of the session.
#[derive(Default)]
struct Osd {
    children: Vec<Child>,
    /// `--no-popups`: everything but the popup (the header's QUIET).
    quiet: bool,
}

impl Osd {
    fn show(&mut self, icon: &str, message: &str, ms: &str) {
        if self.quiet {
            return;
        }
        self.children.retain_mut(|child| matches!(child.try_wait(), Ok(None)));
        let script = paths::script("osd.sh");
        let mut command = Command::new("bash");
        command
            .args(osd_args(&script, icon, message, ms))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // A process group of its own, for the reason jayos-lock-osd gives: a
        // signal aimed at this daemon's group should not take a popup off the
        // screen halfway. The group is all such a signal reaches, so this
        // asks for no new session: setsid needed an unsafe pre_exec hook, and
        // a hook kept std from starting each popup through posix_spawn.
        command.process_group(0);
        match command.spawn() {
            Ok(child) => self.children.push(child),
            Err(e) => eprintln!("jayos-moonlander-osd: could not run {}: {e}", script.display()),
        }
    }
}

// ── the two files under the runtime directory ───────────────────────────────

fn run_dir() -> PathBuf {
    paths::run_dir("moonlander-osd")
}

fn write_status_in(dir: &Path, text: &str) {
    let _ = store::write_atomic(dir.join("status"), format!("{text}\n").as_bytes());
}

/// What the layer file, the status line, the probe and the socket's `status`
/// say of the source the layer is read from.
#[derive(Debug, Clone, PartialEq)]
enum View {
    /// Keymapp's API: its answer, or why there is none.
    Keymapp(Result<Status, String>),
    /// The board's own connection.
    Direct(DirectState),
}

#[derive(Debug, Clone, PartialEq)]
enum DirectState {
    /// The handshake is under way.
    Pairing,
    /// Paired, with the layer the board has said, where it has said one.
    Ready(Option<u8>),
    /// No connection, and why.
    Down(String),
}

/// The layer file's reason while a board whose firmware says no layer at
/// pairing has not changed layer since.
const NO_LAYER_YET: &str = "the board says its layer when it next changes";

const PAIRING: &str = "pairing with the board";

const ENDED: &str = "the board's connection ended";

/// The `layer` file's line: the header's THE LAYER FILE.
fn layer_doc(plugged: bool, view: &View, idle: &str, arrivals: u64) -> String {
    let (layer, why) = if !plugged {
        (None, idle.to_string())
    } else {
        match view {
            View::Keymapp(Ok(Status { keyboard: Some(board), .. })) if board.layer >= 0 => {
                (Some(board.layer), String::new())
            }
            View::Keymapp(Ok(Status { keyboard: Some(_), .. })) => {
                (None, "Keymapp reports no layer".to_string())
            }
            View::Keymapp(Ok(_)) => (None, "Keymapp is connected to no keyboard".to_string()),
            View::Keymapp(Err(why)) => (None, why.clone()),
            View::Direct(DirectState::Ready(Some(layer))) => {
                (Some(i32::from(*layer)), String::new())
            }
            View::Direct(DirectState::Ready(None)) => (None, NO_LAYER_YET.to_string()),
            View::Direct(DirectState::Pairing) => (None, PAIRING.to_string()),
            View::Direct(DirectState::Down(why)) => (None, why.clone()),
        }
    };
    serde_json::json!({"arrivals": arrivals, "plugged": plugged, "layer": layer, "why": why})
        .to_string()
}

fn write_layer_in(dir: &Path, doc: &str) {
    let _ = store::write_atomic(dir.join("layer"), format!("{doc}\n").as_bytes());
}

fn write_pid_in(dir: &Path) {
    let _ = store::write_atomic(dir.join("pid"), format!("{}\n", std::process::id()).as_bytes());
}

/// The claim's two writes, the status before the pid, each its own writer so
/// a test can see the order and not only the result.
fn claim(dir: &Path, status: impl FnOnce(&Path), pid: impl FnOnce(&Path)) {
    status(dir);
    pid(dir);
}

/// One line saying what the daemon can see, for moonlander-osd.sh and doctor.
/// Every line begins `running:`, which is the word those read; what follows
/// says why a popup a person expected did not come, and "no layer popups"
/// where none can, which JayOS's doctor shows as a note.
fn status_line(boards: &BTreeMap<String, String>, view: &View, idle: &str) -> String {
    if boards.is_empty() {
        return format!("running: {idle}");
    }
    let names: Vec<&str> = boards.values().map(String::as_str).collect();
    let names = names.join(", ");
    match view {
        View::Keymapp(Ok(Status { keyboard: Some(_), .. })) => {
            format!("running: {names} plugged in; layers from Keymapp")
        }
        View::Keymapp(Ok(_)) => format!(
            "running: {names} plugged in; Keymapp is connected to no keyboard, so no layer popups"
        ),
        View::Keymapp(Err(why)) | View::Direct(DirectState::Down(why)) => {
            format!("running: {names} plugged in; no layer popups: {why}")
        }
        View::Direct(DirectState::Ready(Some(_))) => {
            format!("running: {names} plugged in; layers from the board's own connection")
        }
        View::Direct(DirectState::Ready(None)) => format!(
            "running: {names} plugged in; layers from the board's own connection, which says its layer when it next changes"
        ),
        View::Direct(DirectState::Pairing) => format!("running: {names} plugged in; {PAIRING}"),
    }
}

/// The probe's line for what the source says.
fn heard_line(view: &View, direct: Option<&Direct>) -> String {
    match view {
        View::Keymapp(Ok(Status { keyboard: Some(b), keymapp: v })) => {
            format!("Keymapp {v}: {} on layer {}", b.name, b.layer)
        }
        View::Keymapp(Ok(Status { keymapp: v, .. })) => {
            format!("Keymapp {v}: connected to no keyboard")
        }
        View::Keymapp(Err(why)) => why.clone(),
        View::Direct(DirectState::Ready(layer)) => {
            let (label, firmware, protocol) = match direct {
                Some(d) => (
                    d.iface.label.clone(),
                    d.session
                        .firmware
                        .as_ref()
                        .map_or("no Oryx serial".to_string(), |f| f.to_string()),
                    d.session
                        .protocol
                        .map_or("no protocol version".to_string(), |p| format!("protocol {p}")),
                ),
                None => ("the board".to_string(), String::new(), String::new()),
            };
            let layer = layer.map_or(NO_LAYER_YET.to_string(), |l| format!("on layer {l}"));
            format!("paired with {label} ({firmware}, {protocol}), {layer}")
        }
        View::Direct(DirectState::Pairing) => PAIRING.to_string(),
        View::Direct(DirectState::Down(why)) => format!("the board's own connection: {why}"),
    }
}

/// The socket's `status`: what the daemon reads the board through, and what
/// it knows. `transport` is `keymapp` or `direct`, or null with nothing
/// plugged in; `state` is `idle`, `pairing`, `ready` or `down`. A struct, so
/// that its keys keep this order, `ok` first.
#[derive(Debug, Default, serde::Serialize)]
struct StatusReply {
    ok: bool,
    transport: Option<&'static str>,
    state: &'static str,
    board: Option<String>,
    firmware: Option<String>,
    protocol: Option<u8>,
    layer: Option<i32>,
    why: String,
}

fn status_reply(plugged: bool, view: &View, direct: Option<&Direct>, idle: &str) -> String {
    let mut out = StatusReply { ok: true, state: "idle", ..StatusReply::default() };
    if !plugged {
        out.why = idle.to_string();
        return serde_json::to_string(&out).unwrap_or_default();
    }
    match view {
        View::Keymapp(answer) => {
            out.transport = Some("keymapp");
            match answer {
                Ok(Status { keyboard: Some(b), .. }) => {
                    out.state = "ready";
                    out.board = Some(b.name.clone());
                    out.firmware = Some(b.firmware.clone()).filter(|f| !f.is_empty());
                    out.layer = Some(b.layer).filter(|l| *l >= 0);
                }
                Ok(_) => {
                    out.state = "down";
                    out.why = "Keymapp is connected to no keyboard".to_string();
                }
                Err(why) => {
                    out.state = "down";
                    out.why = why.clone();
                }
            }
        }
        View::Direct(state) => {
            out.transport = Some("direct");
            if let Some(d) = direct {
                out.board = Some(d.iface.label.clone());
                out.firmware = d.session.firmware.as_ref().map(|f| f.to_string());
                out.protocol = d.session.protocol;
            }
            match state {
                DirectState::Ready(layer) => {
                    out.state = "ready";
                    out.layer = layer.map(i32::from);
                    if layer.is_none() {
                        out.why = NO_LAYER_YET.to_string();
                    }
                }
                DirectState::Pairing => {
                    out.state = "pairing";
                    out.why = PAIRING.to_string();
                }
                DirectState::Down(why) => {
                    out.state = "down";
                    out.why = why.clone();
                }
            }
        }
    }
    serde_json::to_string(&out).unwrap_or_default()
}

// ── the transport ───────────────────────────────────────────────────────────

/// Where the layer is read from: the header's WHICH ONE: THE TRANSPORT.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Transport {
    Auto,
    Keymapp,
    Direct,
}

impl Transport {
    fn name(self) -> &'static str {
        match self {
            Transport::Auto => "auto",
            Transport::Keymapp => "keymapp",
            Transport::Direct => "direct",
        }
    }

    /// `--transport=`'s value over JAYOS_MOONLANDER_TRANSPORT's, and a note
    /// where the one given is none of the three.
    fn chosen(flag: Option<&str>, variable: Option<&str>) -> (Transport, Option<String>) {
        match flag.or(variable).map(str::trim).unwrap_or("") {
            "" | "auto" => (Transport::Auto, None),
            "keymapp" => (Transport::Keymapp, None),
            "direct" => (Transport::Direct, None),
            other => (
                Transport::Auto,
                Some(format!("transport {other:?} is not auto, keymapp or direct, so auto")),
            ),
        }
    }
}

/// When the board's own connection is tried again after a failure.
#[derive(Debug, Clone, Copy)]
struct Retry {
    at: Instant,
    step: u32,
}

impl Retry {
    fn new(now: Instant) -> Retry {
        Retry { at: now, step: 0 }
    }

    fn due(&self, now: Instant) -> bool {
        now >= self.at
    }

    fn failed(&mut self, now: Instant) {
        self.at = now + backoff(self.step);
        self.step = self.step.saturating_add(1);
    }

    fn succeeded(&mut self) {
        self.step = 0;
    }

    /// The bus changed: look again now, keeping the backoff, so that a board
    /// that still will not pair is not asked faster for it.
    fn now(&mut self, now: Instant) {
        self.at = now;
    }
}

/// `RETRY_FIRST` doubled `step` times, and never more than `RETRY_LAST`.
fn backoff(step: u32) -> Duration {
    RETRY_FIRST.saturating_mul(1u32 << step.min(6)).min(RETRY_LAST)
}

/// The board's own connection, while there is one.
struct Direct {
    iface: hidraw::Interface,
    link: Link,
    session: Session,
}

impl Direct {
    /// Sends `reports`; false where the connection has ended.
    fn send(&mut self, reports: &[jayos_moonlander::oryx::Report]) -> bool {
        reports.iter().all(|r| self.link.send(r).is_ok())
    }

    fn state(&self) -> DirectState {
        if self.session.ready() {
            DirectState::Ready(self.session.layer)
        } else {
            DirectState::Pairing
        }
    }
}

/// Where the layer comes from now. Leaving `Direct` drops it, which closes
/// the board's node.
enum Source {
    /// Nothing answers yet: nothing plugged in, or each way still to try.
    None,
    Keymapp,
    Direct(Box<Direct>),
}

/// What the source reads.
enum Reading {
    /// No layer: no source, or one that has none to give.
    Gap,
    /// A source is there and has not said its layer.
    Unknown,
    Layer(i32),
}

/// Whether a process called keymapp runs, by its name as `pgrep -xi
/// keymapp` would ask it, and only for which reason a failure gives.
fn keymapp_running() -> bool {
    sysfs::entry_names("/proc").iter().filter(|n| n.bytes().all(|b| b.is_ascii_digit())).any(
        |pid| {
            sysfs::read(format!("/proc/{pid}/comm"))
                .is_some_and(|comm| comm.eq_ignore_ascii_case("keymapp"))
        },
    )
}

/// `why`, or Keymapp's having the board where Keymapp is running.
fn held_or(why: &str, keymapp: bool) -> String {
    if keymapp {
        KEYMAPP_HAS_IT.to_string()
    } else {
        why.to_string()
    }
}

/// Opens the first board's raw HID node and starts the handshake.
fn connect(root: &Path, now: Instant) -> Result<Direct, String> {
    let Some(iface) = hidraw::find(root).into_iter().next() else {
        return Err(held_or(
            "the board has no raw HID interface: its firmware may not be Oryx's",
            keymapp_running(),
        ));
    };
    let mut link = Link::open(&iface.node).map_err(|e| open_failure(&e, keymapp_running))?;
    let (session, first) = Session::start(now);
    for report in &first {
        link.send(report).map_err(|e| format!("could not reach the board: {e}"))?;
    }
    Ok(Direct { iface, link, session })
}

/// Why the board's node would not open, in words; `keymapp` is asked only
/// where the answer depends on it. A node closed to this account is the udev
/// rule's to open, whoever else is running.
fn open_failure(e: &io::Error, keymapp: impl Fn() -> bool) -> String {
    match e.raw_os_error() {
        Some(libc::EACCES | libc::EPERM) => "no udev rule opens the board to you".to_string(),
        Some(libc::EBUSY) => held_or("another program has the board", keymapp()),
        Some(libc::ENOENT) => held_or("the board's raw HID node is not there", keymapp()),
        _ => format!("could not open the board: {e}"),
    }
}

/// A handshake that failed, in words.
fn failure_words(failure: Failure) -> String {
    match failure {
        Failure::NoAnswer => held_or("the board did not answer", keymapp_running()),
        Failure::NotPaired => held_or("the board did not pair", keymapp_running()),
        Failure::NotOryx => {
            "the board's firmware was not built by Oryx, so nothing is sent to it".to_string()
        }
    }
}

/// When Keymapp is asked again after `answer`: the constants say why each.
fn keymapp_again(answer: &Result<Status, String>, socket: &Path) -> Duration {
    match answer {
        Ok(Status { keyboard: Some(_), .. }) => ASK_EVERY,
        Ok(_) => ASK_IDLE,
        Err(_) if socket.exists() => ASK_IDLE,
        Err(_) => ASK_RETRY,
    }
}

/// Whether Keymapp's API is the source after `answer`: always under
/// `keymapp`; under `auto`, where it answers with the board, and, once it is
/// the source, for as long as it answers at all -- a Keymapp connected to no
/// keyboard for a moment, after a plug, connects by itself.
fn keymapp_keeps(transport: Transport, answer: &Result<Status, String>, on_keymapp: bool) -> bool {
    let with_board = matches!(answer, Ok(Status { keyboard: Some(_), .. }));
    transport == Transport::Keymapp || with_board || (on_keymapp && answer.is_ok())
}

/// What the files and the socket say, from the source and what was heard.
fn view_of(
    source: &Source,
    keymapp: &Result<Status, String>,
    down: &str,
    transport: Transport,
) -> View {
    match source {
        Source::Keymapp => View::Keymapp(keymapp.clone()),
        Source::Direct(d) => View::Direct(d.state()),
        Source::None if transport == Transport::Keymapp || down.is_empty() => {
            View::Keymapp(keymapp.clone())
        }
        Source::None => View::Direct(DirectState::Down(down.to_string())),
    }
}

/// One request from the socket, answered from `source`.
fn serve(line: &str, source: &mut Source, down: &str, status: &str) -> String {
    match control::parse(line) {
        Err(why) => control::refused(&why),
        Ok(Request::Status) => status.to_string(),
        Ok(Request::Pair) => match source {
            Source::Direct(d) => {
                let again = d.session.pair_again(Instant::now());
                if d.send(&again) {
                    control::ok()
                } else {
                    control::refused(ENDED)
                }
            }
            _ => control::elsewhere("this daemon has no connection of its own to a board"),
        },
        Ok(Request::Board(command)) => match source {
            // Refused, not sent elsewhere: the one other way is a connection
            // of its own to the same node, whose pairing would take the
            // board's one session from this daemon's mid-handshake.
            Source::Direct(d) => match d.session.can_command() {
                Err(why) => control::refused(&why),
                Ok(()) => {
                    match session::run(&mut d.link, &mut d.session, d.iface.model, &command) {
                        Ok(()) => control::ok(),
                        Err(why) => control::refused(&why),
                    }
                }
            },
            Source::Keymapp => {
                control::elsewhere("this daemon reads the board through Keymapp's API")
            }
            Source::None if down.is_empty() => {
                control::elsewhere("this daemon has no connection of its own to a board")
            }
            Source::None => control::elsewhere(down),
        },
    }
}

/// A layer, said: by the popup, unless moonlander.sh said it a moment ago.
fn say(layer: i32, names: &[String], probe: bool, osd: &mut Osd) {
    let note = read_note(&paths::run_dir("moonlander").join("announced"));
    let message = layer_message(layer, names);
    if said_already(&note, layer, support::now_unix()) {
        if probe {
            eprintln!("  {message}, said by moonlander.sh");
        }
    } else if probe {
        eprintln!("  {message}");
    } else {
        osd.show(ICON_LAYER, &message, LAYER_MS);
    }
}

// ── one command, with no daemon ─────────────────────────────────────────────

/// `jayos-moonlander-osd once [--board <name>] <request>`: the header's ONE
/// COMMAND, WITH NO DAEMON. Prints one line of JSON, the socket's answer for
/// the same request, and exits 0 where it was done -- `status` and `list`
/// always, since a reason is their answer -- 1 where it was refused, and 2
/// for a usage error.
fn once(args: &[String]) -> ExitCode {
    let (board, words) = match args {
        [flag, name, rest @ ..] if flag == "--board" => (Some(name.as_str()), rest),
        rest => (None, rest),
    };
    let line = words.join(" ");
    if line.trim().is_empty() || line.len() > control::MAX_REQUEST || line.contains('\n') {
        eprintln!(
            "usage: jayos-moonlander-osd once [--board <name>] list|<request>, one line (src/control.rs lists them)"
        );
        return ExitCode::from(2);
    }
    let (reply, code) = once_reply(&usb_root(), board, &line);
    println!("{reply}");
    ExitCode::from(code)
}

/// Every ZSA keyboard's raw HID interface, as `list` says them: by index,
/// in the order the daemon looks for them, with the name the board gives
/// itself -- the name a choice of board is kept by. No node is opened.
fn once_list(root: &Path) -> String {
    let boards: Vec<Value> = hidraw::find(root)
        .iter()
        .enumerate()
        .map(|(index, iface)| serde_json::json!({"index": index, "name": iface.label}))
        .collect();
    Value::Array(boards).to_string()
}

/// The answer to one request, and the exit status that goes with it.
fn once_reply(root: &Path, board: Option<&str>, line: &str) -> (String, u8) {
    if line.trim() == "list" {
        return (once_list(root), 0);
    }
    let request = match control::parse(line) {
        Ok(request) => request,
        Err(why) => return (control::refused(&why), 1),
    };
    let command = match request {
        Request::Status => None,
        Request::Board(command) => Some(command),
        Request::Pair => {
            return (
                control::refused(
                    "pair is the daemon's: a connection for one command pairs as it opens",
                ),
                1,
            )
        }
    };
    let mut out = StatusReply { ok: true, state: "idle", ..StatusReply::default() };
    let found = hidraw::find(root);
    let iface = match board {
        Some(name) => found.into_iter().find(|i| i.label == name),
        None => found.into_iter().next(),
    };
    let Some(iface) = iface else {
        let why = match board {
            Some(name) => format!("{name}, the keyboard chosen with connect, is not plugged in"),
            None if !look(root).boards.is_empty() => {
                "the board has no raw HID interface: its firmware may not be Oryx's".to_string()
            }
            None => "no ZSA keyboard plugged in".to_string(),
        };
        return match command {
            None => {
                out.why = why;
                (serde_json::to_string(&out).unwrap_or_default(), 0)
            }
            Some(_) => (control::refused(&why), 1),
        };
    };
    out.transport = Some("direct");
    out.board = Some(iface.label.clone());
    let paired = Link::open(&iface.node).map_err(|e| open_failure(&e, keymapp_running)).and_then(
        |mut link| session::pair(&mut link, Instant::now(), failure_words).map(|s| (link, s)),
    );
    let (mut link, mut session) = match paired {
        Ok(paired) => paired,
        Err(why) => {
            return match command {
                None => {
                    out.state = "down";
                    out.why = why;
                    (serde_json::to_string(&out).unwrap_or_default(), 0)
                }
                Some(_) => (control::refused(&why), 1),
            };
        }
    };
    let Some(command) = command else {
        out.state = "ready";
        out.firmware = session.firmware.as_ref().map(|f| f.to_string());
        out.protocol = session.protocol;
        out.layer = session.layer.map(i32::from);
        if session.layer.is_none() {
            out.why = NO_LAYER_YET.to_string();
        }
        return (serde_json::to_string(&out).unwrap_or_default(), 0);
    };
    match session::run(&mut link, &mut session, iface.model, &command) {
        Ok(()) => (control::ok(), 0),
        Err(why) => (control::refused(&why), 1),
    }
}

// ── the loop ────────────────────────────────────────────────────────────────

/// `files` is the directory the status and layer files go in, resolved once by
/// main, which has made it already; None under `--probe`, which writes none.
/// `server` is the socket, which `--probe` does not serve.
fn watch(
    probe: bool,
    files: Option<&Path>,
    transport: Transport,
    server: Option<control::Server>,
    popups: bool,
) -> ExitCode {
    let root = usb_root();
    let socket = keymapp_socket();
    let hotplug = Hotplug::new(&root.join("dev/bus/usb"));
    let rescan_every = if hotplug.is_some() { RESCAN_EVERY } else { RESCAN_BLIND };
    if probe {
        match &hotplug {
            Some(_) => eprintln!("watching {} for hotplug", root.join("dev/bus/usb").display()),
            None => eprintln!(
                "cannot watch {}; reading the bus every {}s",
                root.join("dev/bus/usb").display(),
                RESCAN_BLIND.as_secs()
            ),
        }
        eprintln!("transport: {}", transport.name());
        if transport != Transport::Direct {
            eprintln!("asking Keymapp at {}", socket.display());
        }
    }

    let mut osd = Osd { quiet: !popups, ..Osd::default() };
    let mut plugs = PlugWatch::default();
    let mut arrivals = Arrivals::default();
    let mut boards: Option<BTreeMap<String, String>> = None;
    let mut layers = Layers::default();
    let mut names = Names::default();
    let mut keymapp: Result<Status, String> = Err("not asked yet".to_string());
    let mut source = Source::None;
    // Why the board's own connection is not up, once it has been tried.
    let mut down = String::new();
    let mut retry = Retry::new(Instant::now());
    let mut sleep = SleepWatch::new(session::clocks());
    let mut saying: Option<(i32, Instant)> = None;
    let mut said = String::new();
    let mut layer_said = String::new();
    let mut heard = String::new();
    let mut next_scan = Instant::now();
    let mut next_ask = Instant::now();
    let mut recheck = false;

    loop {
        let now = Instant::now();

        // The machine slept: the board may have reset, and its pairing
        // lapsed without a word.
        if sleep.slept(session::clocks()) {
            next_scan = now;
            next_ask = now;
            retry.now(now);
            let mut lost = false;
            if let Source::Direct(d) = &mut source {
                let again = d.session.pair_again(now);
                lost = !d.send(&again);
            }
            if lost {
                source = Source::None;
                down = ENDED.to_string();
            }
            if probe {
                eprintln!("  the machine slept: pairing again");
            }
        }

        let mut popups = plugs.say_gone(Some(now));
        if now >= next_scan {
            let bus = look(&root);
            popups.extend(plugs.look(&bus, now));
            arrivals.look(&bus);
            let Bus { boards: seen, held_back, .. } = bus;
            if seen.is_empty() {
                keymapp = Err("no ZSA keyboard plugged in".to_string());
                source = Source::None;
                down.clear();
            } else if boards.as_ref().is_none_or(|b| b.is_empty()) {
                next_ask = now;
                retry.now(now);
            }
            boards = Some(seen);
            next_scan = now
                + if recheck {
                    RECHECK_AFTER
                } else if held_back {
                    HELD_BACK_EVERY
                } else {
                    rescan_every
                };
            recheck = false;
        }
        for (icon, message) in popups {
            if probe {
                eprintln!("  {message}");
            } else {
                osd.show(icon, &message, PLUG_MS);
            }
        }

        let plugged = boards.as_ref().is_some_and(|b| !b.is_empty());
        // What there is to say with no keyboard: none, or one in reset mode.
        let idle = match plugs.in_reset() {
            Some(name) => format!("the {name} is in reset mode, ready to flash"),
            None => "no ZSA keyboard plugged in".to_string(),
        };
        if plugged {
            // Keymapp's API, where the transport has it asked: always under
            // `keymapp`, and under `auto` kept where it answers with the
            // board, taken back to where it starts to.
            if transport != Transport::Direct && now >= next_ask {
                let answer = ask(&socket);
                let on_keymapp = matches!(source, Source::Keymapp);
                if keymapp_keeps(transport, &answer, on_keymapp) {
                    source = Source::Keymapp;
                    next_ask = now + keymapp_again(&answer, &socket);
                } else {
                    if on_keymapp {
                        source = Source::None;
                    }
                    let up = matches!(&source, Source::Direct(d) if d.session.ready());
                    next_ask = now + if up { RESCAN_EVERY } else { ASK_RETRY };
                }
                keymapp = answer;
            }
            // The board's own connection, where the transport has it tried.
            if transport != Transport::Keymapp && matches!(source, Source::None) && retry.due(now) {
                match connect(&root, now) {
                    Ok(direct) => {
                        source = Source::Direct(Box::new(direct));
                        down.clear();
                    }
                    Err(why) => {
                        down = why;
                        retry.failed(now);
                    }
                }
            }
            // What the board said: the handshake's answers, its layer, and
            // nothing of a keystroke, which the link hands over as nothing.
            let mut lost: Option<String> = None;
            if let Source::Direct(d) = &mut source {
                let mut events = Vec::new();
                let read = d.link.events(&mut events);
                for event in &events {
                    let (reply, happened) = d.session.feed(event);
                    if !d.send(&reply) {
                        lost = Some(ENDED.to_string());
                    }
                    if happened == Happened::Ready {
                        retry.succeeded();
                    }
                }
                if d.session.tick(now) == Happened::Ready {
                    retry.succeeded();
                }
                if let Some(failure) = d.session.failed() {
                    lost = Some(failure_words(failure));
                } else if read.is_err() {
                    lost.get_or_insert_with(|| ENDED.to_string());
                }
            }
            if let Some(why) = lost {
                source = Source::None;
                down = why;
                retry.failed(now);
            }
        }

        // The layer as the source reads it, and whether it is to be said.
        let reading = match (&source, plugged) {
            (_, false) => Reading::Gap,
            (Source::Keymapp, true) => match &keymapp {
                Ok(Status { keyboard: Some(board), .. }) => Reading::Layer(board.layer),
                _ => Reading::Gap,
            },
            (Source::Direct(d), true) if d.session.ready() => {
                d.session.layer.map_or(Reading::Unknown, |l| Reading::Layer(i32::from(l)))
            }
            _ => Reading::Gap,
        };
        let announce = match reading {
            Reading::Gap => {
                names.forget();
                layers.see(None, now)
            }
            Reading::Unknown => {
                names.want();
                layers.prime();
                None
            }
            Reading::Layer(layer) => {
                names.want();
                layers.see(Some(layer), now)
            }
        };
        names.poll();
        if let Some(layer) = announce {
            saying = Some((layer, now + SAY_WAIT));
        }
        if let Some((layer, until)) = saying {
            if !names.loading() || now >= until {
                saying = None;
                say(layer, names.get(), probe, &mut osd);
            }
        }

        let view = view_of(&source, &keymapp, &down, transport);
        if let Some(server) = &server {
            let direct = match &source {
                Source::Direct(d) => Some(&**d),
                _ => None,
            };
            let status = status_reply(plugged, &view, direct, &idle);
            while let Some(mut client) = server.accept() {
                let reply = match control::read_request(&mut client) {
                    Ok(line) => serve(&line, &mut source, &down, &status),
                    Err(why) => control::refused(&why),
                };
                control::answer(&mut client, &reply);
            }
        }
        let view = view_of(&source, &keymapp, &down, transport);
        let direct = match &source {
            Source::Direct(d) => Some(&**d),
            _ => None,
        };

        if probe && plugged {
            let line = heard_line(&view, direct);
            if line != heard {
                eprintln!("  {line}");
                heard = line;
            }
        }

        if let Some(dir) = files {
            let line = status_line(boards.as_ref().unwrap_or(&BTreeMap::new()), &view, &idle);
            if line != said {
                write_status_in(dir, &line);
                said = line;
            }
            let doc = layer_doc(plugged, &view, &idle, arrivals.count);
            if doc != layer_said {
                write_layer_in(dir, &doc);
                layer_said = doc;
            }
        }

        // Until the next thing due: a look at the bus, a question to
        // Keymapp, a retry, the handshake's deadline, a layer settling, or a
        // layer waiting for its names -- or a hotplug event, the board's
        // report or a client, whichever comes first.
        let mut until = next_scan;
        if plugged {
            if transport != Transport::Direct {
                until = until.min(next_ask);
            }
            if transport != Transport::Keymapp && matches!(source, Source::None) {
                until = until.min(retry.at);
            }
            if let Some(deadline) = direct.and_then(|d| d.session.deadline()) {
                until = until.min(deadline);
            }
        }
        if let Some(settle) = layers.settle_at() {
            until = until.min(settle);
        }
        if let Some(due) = plugs.next_due() {
            until = until.min(due);
        }
        if let Some((_, by)) = saying {
            until = until.min(by).min(now + NAMES_LOOK);
        }
        let mut fds = Vec::new();
        if let Some(h) = &hotplug {
            fds.push(h.fd());
        }
        if let Some(d) = direct {
            fds.push(d.link.fd());
        }
        if let Some(s) = &server {
            fds.push(s.fd());
        }
        let ready = poll_fds(&fds, until.saturating_duration_since(Instant::now()));
        if let (Some(h), Some(true)) = (&hotplug, ready.first()) {
            h.drain();
            next_scan = Instant::now();
            recheck = true;
            retry.now(Instant::now());
        }
    }
}

fn main() -> ExitCode {
    // The client, `ask <request>`, before anything a daemon does.
    let argv = cli::argv_lossy();
    if argv.first().map(String::as_str) == Some("ask") {
        return control::ask(&argv[1..]);
    }
    if argv.first().map(String::as_str) == Some("once") {
        return once(&argv[1..]);
    }
    // `--probe` from anywhere in argv and nothing else looked at, for the
    // reason jayos-lock-osd gives at its own `has("probe")`: a daemon that
    // refused to start over a mistyped flag in a login script would leave the
    // popups off for the session. jayos-core's cli.rs table in jayos named both.
    // `--transport=` and `--oryx` are read the same way.
    let args = cli::Args::from_env();
    let variable = std::env::var("JAYOS_MOONLANDER_TRANSPORT").ok();
    let (transport, note) = Transport::chosen(args.value("transport"), variable.as_deref());
    if let Some(note) = note {
        eprintln!("jayos-moonlander-osd: {note}");
    }
    let _ = ORYX.set(args.has("oryx"));
    let popups = shows_popups(
        args.has("no-popups"),
        std::env::var("JAYOS_MOONLANDER_POPUPS").ok().as_deref(),
    );
    let probe = args.has("probe");
    if probe {
        return watch(true, None, transport, None, popups);
    }
    let dir = run_dir();
    claim(&dir, |d| write_status_in(d, LOOKING_STATUS), write_pid_in);
    if !dir.join("pid").exists() {
        return emit::failure(format!("could not write {}", dir.join("pid").display()));
    }
    // No socket is no reason to stop: the popups go on, and the verbs open
    // the board themselves, through `once`.
    let server = match control::Server::bind(&control::socket_dir()) {
        Ok(server) => Some(server),
        Err(e) => {
            eprintln!("jayos-moonlander-osd: no socket for the board's commands: {e}");
            None
        }
    };
    watch(false, Some(&dir), transport, server, popups)
}

/// Whether popups are shown: not under `--no-popups`, nor where
/// JAYOS_MOONLANDER_POPUPS says 0, off, no or false.
fn shows_popups(no_popups: bool, variable: Option<&str>) -> bool {
    let off = variable.is_some_and(|v| {
        matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "no" | "false")
    });
    !(no_popups || off)
}

#[cfg(test)]
mod tests {
    /// What the files say with no keyboard plugged in.
    const IDLE: &str = "no ZSA keyboard plugged in";

    use super::*;
    use std::fs;
    use std::thread;

    fn tmpdir(test: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("qs-moonlander-osd-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    // ── the bus ─────────────────────────────────────────────────────────────

    fn device(root: &Path, name: &str, vendor: &str, product: Option<&str>) {
        let at = root.join("sys/bus/usb/devices").join(name);
        fs::create_dir_all(&at).unwrap();
        fs::write(at.join("idVendor"), format!("{vendor}\n")).unwrap();
        if let Some(p) = product {
            fs::write(at.join("product"), format!("{p}\n")).unwrap();
        }
    }

    #[test]
    fn a_board_is_counted_as_it_comes_and_again_as_it_comes_back() {
        let root = tmpdir("arrivals");
        let devnum = |n: &str| {
            fs::write(root.join("sys/bus/usb/devices/1-4/devnum"), format!("{n}\n")).unwrap();
        };
        let mut arrivals = Arrivals::default();
        let mut count = |root: &Path| {
            arrivals.look(&look(root));
            arrivals.count
        };
        fs::create_dir_all(root.join("sys/bus/usb/devices")).unwrap();
        assert_eq!(count(&root), 0, "no board yet");
        device(&root, "1-4", ZSA_VENDOR, Some("Moonlander Mark I"));
        devnum("5");
        assert_eq!(count(&root), 1);
        assert_eq!(count(&root), 1, "one that stays is counted once");
        fs::remove_dir_all(root.join("sys/bus/usb/devices/1-4")).unwrap();
        assert_eq!(count(&root), 1, "and a board that goes is not one that came");
        device(&root, "1-4", ZSA_VENDOR, Some("Moonlander Mark I"));
        // The kernel's numbers come round again, past 127.
        devnum("5");
        assert_eq!(count(&root), 2, "back at the same port and number");
        // Gone and back between two looks: the port says nothing, the
        // kernel's number does.
        devnum("7");
        assert_eq!(count(&root), 3);
        device(&root, "1-5", ZSA_VENDOR, Some("Voyager"));
        assert_eq!(count(&root), 4, "a second board comes too");
        let doc: Value = serde_json::from_str(&layer_doc(
            true,
            &View::Direct(DirectState::Ready(Some(0))),
            IDLE,
            arrivals.count,
        ))
        .unwrap();
        assert_eq!(doc["arrivals"], 4);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_layer_moonlander_sh_has_just_said_is_not_said_again() {
        assert!(said_already("0 1000\n", 0, 1000));
        assert!(said_already("0 1000", 0, 1005), "within SAID_FOR");
        assert!(!said_already("0 1000", 0, 1006), "and not after it");
        assert!(!said_already("0 1000", 1, 1001), "another layer is the board's own");
        assert!(!said_already("0 1000", 0, 999), "nor a note from the future");
        assert!(!said_already("", 0, 1000));
        assert!(!said_already("zero 1000", 0, 1000));
        assert!(!said_already("0", 0, 1000));
    }

    #[test]
    fn the_note_is_read_from_a_regular_file_and_only_its_first_bytes() {
        let dir = tmpdir("note");
        let note = dir.join("announced");
        fs::write(&note, "2 1000\n").unwrap();
        assert_eq!(read_note(&note), "2 1000\n");
        fs::write(&note, "7".repeat(1 << 20)).unwrap();
        assert_eq!(read_note(&note).len() as u64, NOTE_MAX);
        assert_eq!(read_note(&dir.join("missing")), "");
    }

    #[test]
    fn a_link_or_a_fifo_at_the_note_is_no_note_and_no_wait() {
        let dir = tmpdir("note-planted");
        let target = dir.join("elsewhere");
        fs::write(&target, "2 1000\n").unwrap();
        let link = dir.join("announced");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert_eq!(read_note(&link), "", "a link is not followed");

        let fifo = dir.join("fifo");
        let made = Command::new("mkfifo").arg(&fifo).status();
        if !made.is_ok_and(|s| s.success()) {
            eprintln!("skip a fifo at the note: mkfifo did not make one");
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let reader = thread::spawn(move || tx.send(read_note(&fifo)).unwrap());
        let read = rx.recv_timeout(Duration::from_secs(2));
        assert_eq!(read.as_deref(), Ok(""), "a FIFO with no writer did not hold the read");
        reader.join().unwrap();
    }

    #[test]
    fn only_zsa_devices_are_keyboards_here_and_interfaces_are_not_devices() {
        let root = tmpdir("bus");
        device(&root, "1-4", "3297", Some("Moonlander Mark I"));
        device(&root, "1-4:1.0", "3297", Some("an interface"));
        device(&root, "1-5", "046d", Some("USB Receiver"));
        device(&root, "2-1", "3297", None);
        device(&root, "usb1", "1d6b", Some("xHCI Host Controller"));
        let found = look(&root).boards;
        assert_eq!(
            found.into_iter().collect::<Vec<_>>(),
            vec![
                ("1-4".to_string(), "Moonlander Mark I".to_string()),
                ("2-1".to_string(), UNNAMED.to_string()),
            ]
        );
    }

    #[test]
    fn a_board_usbguard_has_not_allowed_is_not_plugged_in() {
        let root = tmpdir("bus-authorized");
        device(&root, "1-4", "3297", Some("Moonlander Mark I"));
        device(&root, "1-6", "3297", Some("Voyager"));
        fs::write(root.join("sys/bus/usb/devices/1-4/authorized"), "0\n").unwrap();
        fs::write(root.join("sys/bus/usb/devices/1-6/authorized"), "1\n").unwrap();
        let found = look(&root).boards;
        assert_eq!(
            found.into_iter().collect::<Vec<_>>(),
            vec![("1-6".to_string(), "Voyager".to_string())]
        );
        // Allowed, it is a board plugged in then, and is announced so.
        let mut plugs = PlugWatch::default();
        let t = Instant::now();
        plugs.look(&look(&root), t);
        fs::write(root.join("sys/bus/usb/devices/1-4/authorized"), "1\n").unwrap();
        assert_eq!(
            plugs.look(&look(&root), t),
            vec![(ICON_PLUGGED, "Moonlander Mark I connected".to_string())]
        );
    }

    #[test]
    fn a_board_held_back_is_looked_at_until_it_is_allowed() {
        let root = tmpdir("bus-held-back");
        device(&root, "1-4", "3297", Some("Moonlander Mark I"));
        device(&root, "1-5", "046d", Some("USB Receiver"));
        fs::write(root.join("sys/bus/usb/devices/1-5/authorized"), "0\n").unwrap();
        assert!(!look(&root).held_back, "another vendor's blocked device is not a board waiting");
        fs::write(root.join("sys/bus/usb/devices/1-4/authorized"), "0\n").unwrap();
        assert!(look(&root).held_back, "a ZSA board USBGuard blocked is");
        fs::write(root.join("sys/bus/usb/devices/1-4/authorized"), "1\n").unwrap();
        assert!(!look(&root).held_back, "and once allowed it is not");
        fs::create_dir_all(root.join("sys/bus/usb/devices/1-4:1.0")).unwrap();
        fs::write(root.join("sys/bus/usb/devices/1-4:1.0/authorized"), "0\n").unwrap();
        assert!(!look(&root).held_back, "an interface's own flag is not the board's");
    }

    fn layer_of(doc: &str) -> (Value, Value, Value) {
        let v: Value = serde_json::from_str(doc).expect("the layer file is JSON");
        (v["plugged"].clone(), v["layer"].clone(), v["why"].clone())
    }

    #[test]
    fn the_layer_file_says_the_layer_keymapp_reads_now() {
        let board = Board { name: "Moonlander MK1".into(), firmware: "x".into(), layer: 2 };
        let status = Ok(Status { keymapp: "2.0".into(), keyboard: Some(board) });
        assert_eq!(
            layer_of(&layer_doc(true, &View::Keymapp(status.clone()), IDLE, 1)),
            (Value::Bool(true), serde_json::json!(2), serde_json::json!(""))
        );
        // One line, since the panel reads it whole.
        assert!(!layer_doc(true, &View::Keymapp(status.clone()), IDLE, 1).contains('\n'));
    }

    #[test]
    fn with_no_layer_the_layer_file_says_why() {
        let none = Ok(Status { keymapp: "2.0".into(), keyboard: None });
        let (plugged, layer, why) =
            layer_of(&layer_doc(true, &View::Keymapp(none.clone()), IDLE, 1));
        assert_eq!((plugged, layer), (Value::Bool(true), Value::Null));
        assert_eq!(why, "Keymapp is connected to no keyboard");

        let refused: Result<Status, String> = Err("Keymapp's API does not answer at /x".into());
        let (_, layer, why) = layer_of(&layer_doc(true, &View::Keymapp(refused.clone()), IDLE, 1));
        assert_eq!(
            (layer, why),
            (Value::Null, serde_json::json!("Keymapp's API does not answer at /x"))
        );

        let board = Board { name: "M".into(), firmware: "x".into(), layer: -1 };
        let negative = Ok(Status { keymapp: "2.0".into(), keyboard: Some(board) });
        let (_, layer, why) = layer_of(&layer_doc(true, &View::Keymapp(negative.clone()), IDLE, 1));
        assert_eq!((layer, why), (Value::Null, serde_json::json!("Keymapp reports no layer")));
    }

    #[test]
    fn unplugged_the_layer_file_has_no_layer_whatever_keymapp_last_said() {
        let board = Board { name: "M".into(), firmware: "x".into(), layer: 3 };
        let stale = Ok(Status { keymapp: "2.0".into(), keyboard: Some(board) });
        assert_eq!(
            layer_of(&layer_doc(false, &View::Keymapp(stale.clone()), IDLE, 1)),
            (Value::Bool(false), Value::Null, serde_json::json!("no ZSA keyboard plugged in"))
        );
    }

    #[test]
    fn no_bus_is_no_keyboard_rather_than_an_error() {
        assert!(look(&tmpdir("nobus")).boards.is_empty());
    }

    #[test]
    fn a_name_the_device_gives_reaches_the_status_on_one_line() {
        let root = tmpdir("bus-name");
        device(&root, "1-4", "3297", Some("Moonlander\nrunning: Voyager plugged in\tagain\u{7}"));
        let boards = look(&root).boards;
        let name = &boards["1-4"];
        assert_eq!(name, "Moonlander running: Voyager plugged in again");
        let status = status_line(&boards, &View::Keymapp(Err("x".to_string())), IDLE);
        assert_eq!(status.lines().count(), 1, "{status:?}");
    }

    #[test]
    fn a_long_name_stops_at_name_max_and_a_blank_one_is_unnamed() {
        let long = "M".repeat(400);
        assert_eq!(board_name(Some(long)).chars().count(), NAME_MAX);
        let cut = format!("{} tail", "x".repeat(NAME_MAX - 1));
        assert_eq!(board_name(Some(cut)), "x".repeat(NAME_MAX - 1), "no space left at the cut");
        assert_eq!(board_name(Some("\n\t \u{1b}".to_string())), UNNAMED);
        assert_eq!(board_name(None), UNNAMED);
        assert_eq!(board_name(Some("Moonlander Mark I".to_string())), "Moonlander Mark I");
    }

    fn map(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
        entries.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    /// A look at a bus of `boards`, each `(port, name, pid)`, and devices in
    /// reset mode, each `(port, model)`.
    fn bus_of(boards: &[(&str, &str, u16)], resetting: &[(&str, Option<Model>)]) -> Bus {
        Bus {
            boards: boards.iter().map(|(p, n, _)| (p.to_string(), n.to_string())).collect(),
            pids: boards.iter().map(|(p, _, pid)| (p.to_string(), *pid)).collect(),
            devnums: BTreeMap::new(),
            resetting: resetting.iter().map(|(p, m)| (p.to_string(), *m)).collect(),
            held_back: false,
        }
    }

    fn say(icon: &'static str, message: &str) -> (&'static str, String) {
        (icon, message.to_string())
    }

    const MOON: (&str, &str, u16) = ("1-4", "Moonlander Mark I", 0x1969);

    #[test]
    fn the_first_look_announces_nothing() {
        let mut plugs = PlugWatch::default();
        assert!(plugs.look(&bus_of(&[MOON], &[]), Instant::now()).is_empty());
    }

    #[test]
    fn a_keyboard_plugged_in_and_unplugged_says_so_the_unplug_a_moment_later() {
        let t = Instant::now();
        let mut plugs = PlugWatch::default();
        plugs.look(&bus_of(&[], &[]), t);
        assert_eq!(
            plugs.look(&bus_of(&[MOON], &[]), t),
            vec![say(ICON_PLUGGED, "Moonlander Mark I connected")]
        );
        assert!(plugs.look(&bus_of(&[MOON], &[]), t).is_empty());
        assert!(
            plugs.look(&bus_of(&[], &[]), t).is_empty(),
            "held back, in case a bootloader comes"
        );
        assert_eq!(plugs.next_due(), Some(t + RESET_WAIT));
        assert!(plugs.say_gone(Some(t + RESET_WAIT / 2)).is_empty());
        assert_eq!(
            plugs.say_gone(Some(t + RESET_WAIT)),
            vec![say(ICON_UNPLUGGED, "Moonlander Mark I disconnected")]
        );
        assert_eq!(plugs.next_due(), None);
    }

    #[test]
    fn a_keyboard_moved_to_another_port_ends_on_connected() {
        let t = Instant::now();
        let mut plugs = PlugWatch::default();
        plugs.look(&bus_of(&[MOON], &[]), t);
        let popups = plugs.look(&bus_of(&[("3-2", "Moonlander Mark I", 0x1969)], &[]), t);
        assert_eq!(
            popups,
            vec![
                say(ICON_UNPLUGGED, "Moonlander Mark I disconnected"),
                say(ICON_PLUGGED, "Moonlander Mark I connected")
            ]
        );
        assert!(plugs.say_gone(Some(t + RESET_WAIT)).is_empty(), "and not said twice");
    }

    #[test]
    fn a_reset_into_zsas_bootloader_and_back_is_ready_to_flash_and_flashed() {
        let t = Instant::now();
        let mut plugs = PlugWatch::default();
        plugs.look(&bus_of(&[MOON], &[]), t);
        // The board leaves, and its bootloader comes a moment later.
        assert!(plugs.look(&bus_of(&[], &[]), t).is_empty());
        let boot = bus_of(&[], &[("1-4", Some(Model::Moonlander))]);
        assert_eq!(
            plugs.look(&boot, t + RESET_WAIT / 2),
            vec![say(ICON_FLASH, "Moonlander ready to flash")]
        );
        assert_eq!(plugs.in_reset(), Some("Moonlander"));
        assert!(
            plugs.say_gone(Some(t + RESET_WAIT * 4)).is_empty(),
            "the board's leaving was the reset"
        );
        // Flashed: the bootloader goes, and the board comes back.
        assert!(plugs.look(&bus_of(&[], &[]), t + RESET_WAIT * 5).is_empty());
        assert_eq!(plugs.in_reset(), None);
        assert_eq!(
            plugs.look(&bus_of(&[MOON], &[]), t + RESET_WAIT * 6),
            vec![say(ICON_PLUGGED, "Moonlander flashed")]
        );
        // And a later replug is a replug.
        plugs.look(&bus_of(&[], &[]), t + RESET_WAIT * 7);
        plugs.say_gone(None);
        assert_eq!(
            plugs.look(&bus_of(&[MOON], &[]), t + RESET_WAIT * 8),
            vec![say(ICON_PLUGGED, "Moonlander Mark I connected")]
        );
    }

    #[test]
    fn a_board_and_its_bootloader_swapped_within_one_look_say_only_ready_to_flash() {
        let t = Instant::now();
        let mut plugs = PlugWatch::default();
        plugs.look(&bus_of(&[MOON], &[]), t);
        let boot = bus_of(&[], &[("1-4", Some(Model::Moonlander))]);
        assert_eq!(plugs.look(&boot, t), vec![say(ICON_FLASH, "Moonlander ready to flash")]);
        assert!(plugs.say_gone(None).is_empty());
    }

    #[test]
    fn stm32_dfu_is_a_moonlander_only_where_one_has_just_left() {
        let t = Instant::now();
        let mut plugs = PlugWatch::default();
        plugs.look(&bus_of(&[MOON], &[]), t);
        plugs.look(&bus_of(&[], &[]), t);
        let dfu = bus_of(&[], &[("2-1", None)]);
        assert_eq!(plugs.look(&dfu, t), vec![say(ICON_FLASH, "Moonlander ready to flash")]);
        plugs.look(&bus_of(&[], &[]), t);
        assert_eq!(
            plugs.look(&bus_of(&[MOON], &[]), t),
            vec![say(ICON_PLUGGED, "Moonlander flashed")]
        );
        // An STM32 DFU with no keyboard gone before it is somebody else's.
        let mut other = PlugWatch::default();
        other.look(&bus_of(&[], &[]), t);
        assert!(other.look(&bus_of(&[], &[("2-1", None)]), t).is_empty());
        assert_eq!(other.in_reset(), None);
    }

    #[test]
    fn a_bootloader_plugged_in_with_its_key_held_is_ready_to_flash() {
        let t = Instant::now();
        let mut plugs = PlugWatch::default();
        plugs.look(&bus_of(&[], &[]), t);
        let boot = bus_of(&[], &[("1-4", Some(Model::Moonlander))]);
        assert_eq!(plugs.look(&boot, t), vec![say(ICON_FLASH, "Moonlander ready to flash")]);
        // Its board, long after the bootloader went, is plugged in.
        plugs.look(&bus_of(&[], &[]), t);
        assert_eq!(
            plugs.look(&bus_of(&[MOON], &[]), t + FLASHED_WITHIN * 2),
            vec![say(ICON_PLUGGED, "Moonlander Mark I connected")]
        );
    }

    #[test]
    fn the_bus_tells_bootloaders_from_keyboards() {
        let root = tmpdir("bus-bootloaders");
        device(&root, "1-4", "3297", Some("Moonlander Mark I"));
        fs::write(root.join("sys/bus/usb/devices/1-4/idProduct"), "1969\n").unwrap();
        device(&root, "1-5", "3297", Some("Moonlander Bootloader"));
        fs::write(root.join("sys/bus/usb/devices/1-5/idProduct"), "2003\n").unwrap();
        device(&root, "2-1", "0483", Some("STM32  BOOTLOADER"));
        fs::write(root.join("sys/bus/usb/devices/2-1/idProduct"), "df11\n").unwrap();
        device(&root, "2-2", "0483", Some("Another STM32 device"));
        fs::write(root.join("sys/bus/usb/devices/2-2/idProduct"), "5740\n").unwrap();
        let bus = look(&root);
        assert_eq!(bus.boards.keys().collect::<Vec<_>>(), ["1-4"]);
        assert_eq!(bus.pids.get("1-4"), Some(&0x1969));
        assert_eq!(
            bus.resetting.into_iter().collect::<Vec<_>>(),
            vec![("1-5".to_string(), Some(Model::Moonlander)), ("2-1".to_string(), None)]
        );
    }

    #[test]
    fn a_keyboard_in_reset_mode_is_said_where_none_is_plugged_in() {
        let reset = "the Moonlander is in reset mode, ready to flash";
        assert_eq!(
            status_line(&BTreeMap::new(), &View::Direct(DirectState::Pairing), reset),
            format!("running: {reset}")
        );
        assert_eq!(
            layer_of(&layer_doc(false, &View::Direct(DirectState::Pairing), reset, 1)),
            (Value::Bool(false), Value::Null, serde_json::json!(reset))
        );
    }

    #[test]
    fn a_device_node_made_in_a_watched_bus_wakes_the_wait() {
        let root = tmpdir("inotify");
        let dir = root.join("dev/bus/usb");
        fs::create_dir_all(dir.join("001")).unwrap();
        let hotplug = Hotplug::new(&dir).expect("inotify on a temporary directory");
        // The loop's wait: poll, and drain what woke it.
        let wait = |timeout: Duration| {
            let woke = poll_fds(&[hotplug.fd()], timeout) == vec![true];
            if woke {
                hotplug.drain();
            }
            woke
        };
        assert!(!wait(Duration::from_millis(50)), "nothing happened yet");
        fs::write(dir.join("001/005"), b"").unwrap();
        assert!(wait(Duration::from_secs(2)), "a node made in a bus directory");
        assert!(!wait(Duration::from_millis(50)), "and the wait was drained");
        fs::create_dir_all(dir.join("002")).unwrap();
        assert!(wait(Duration::from_secs(2)), "a new bus");
        fs::write(dir.join("002/003"), b"").unwrap();
        assert!(wait(Duration::from_secs(2)), "and a node on the bus that appeared later");
        fs::remove_file(dir.join("001/005")).unwrap();
        assert!(wait(Duration::from_secs(2)), "a node removed");
    }

    #[test]
    fn no_bus_directory_is_no_hotplug_and_the_wait_is_a_sleep() {
        assert!(Hotplug::new(&tmpdir("blind").join("dev/bus/usb")).is_none());
        let started = Instant::now();
        assert!(poll_fds(&[], Duration::from_millis(50)).is_empty());
        assert!(started.elapsed() >= Duration::from_millis(40));
    }

    // ── where Keymapp is ────────────────────────────────────────────────────

    #[test]
    fn the_socket_is_found_the_way_kontroll_finds_it() {
        let home = PathBuf::from("/home/me");
        assert_eq!(
            socket_from(Some("/run/k.sock".into()), Some("/cfg".into()), home.clone()),
            PathBuf::from("/run/k.sock")
        );
        assert_eq!(
            socket_from(None, Some("/cfg".into()), home.clone()),
            PathBuf::from("/cfg/.keymapp/keymapp.sock")
        );
        assert_eq!(
            socket_from(Some("".into()), None, home.clone()),
            PathBuf::from("/home/me/.config/.keymapp/keymapp.sock")
        );
        assert_eq!(
            socket_from(None, Some("relative/cfg".into()), home),
            PathBuf::from("/home/me/.config/.keymapp/keymapp.sock")
        );
    }

    // ── what is sent ────────────────────────────────────────────────────────

    #[test]
    fn hpack_integers_are_the_rfcs_examples() {
        let mut out = Vec::new();
        hpack_int(&mut out, 0, 5, 10);
        assert_eq!(out, [0x0a]);
        out.clear();
        hpack_int(&mut out, 0, 5, 1337);
        assert_eq!(out, [0x1f, 0x9a, 0x0a]);
        out.clear();
        hpack_int(&mut out, 0, 8, 42);
        assert_eq!(out, [0x2a]);
        out.clear();
        hpack_int(&mut out, 0, 4, 31);
        assert_eq!(out, [0x0f, 0x10]);
    }

    #[test]
    fn the_request_headers_are_these_bytes() {
        let mut want = vec![0x83, 0x86, 0x04, 30];
        want.extend_from_slice(b"/api.KeyboardService/GetStatus");
        want.extend_from_slice(&[0x01, 9]);
        want.extend_from_slice(b"localhost");
        want.extend_from_slice(&[0x0f, 0x10, 16]);
        want.extend_from_slice(b"application/grpc");
        want.extend_from_slice(&[0x00, 2]);
        want.extend_from_slice(b"te");
        want.push(8);
        want.extend_from_slice(b"trailers");
        assert_eq!(request_headers(GET_STATUS), want);
    }

    #[test]
    fn the_request_is_preface_settings_headers_and_an_empty_message() {
        let bytes = request(GET_STATUS);
        assert!(bytes.starts_with(PREFACE));
        let rest = &bytes[PREFACE.len()..];
        assert_eq!(&rest[..9], &[0, 0, 6, SETTINGS, 0, 0, 0, 0, 0]);
        assert_eq!(&rest[9..15], &[0, 2, 0, 0, 0, 0]);
        let headers = &rest[15..];
        let len = usize::from(headers[2]);
        assert_eq!(&headers[3..9], &[HEADERS, END_HEADERS, 0, 0, 0, 1]);
        let data = &headers[9 + len..];
        assert_eq!(data, &[0, 0, 5, DATA, END_STREAM, 0, 0, 0, 1, 0, 0, 0, 0, 0]);
    }

    // ── what comes back ─────────────────────────────────────────────────────

    fn pb_varint(mut v: u64, out: &mut Vec<u8>) {
        while v >= 0x80 {
            out.push((v & 0x7f) as u8 | 0x80);
            v >>= 7;
        }
        out.push(v as u8);
    }

    fn pb_bytes(field: u64, bytes: &[u8], out: &mut Vec<u8>) {
        pb_varint(field << 3 | 2, out);
        pb_varint(bytes.len() as u64, out);
        out.extend_from_slice(bytes);
    }

    fn reply(version: &str, board: Option<(&str, &str, i32)>) -> Vec<u8> {
        let mut out = Vec::new();
        pb_bytes(1, version.as_bytes(), &mut out);
        if let Some((name, firmware, layer)) = board {
            let mut b = Vec::new();
            pb_bytes(1, name.as_bytes(), &mut b);
            pb_bytes(2, firmware.as_bytes(), &mut b);
            if layer != 0 {
                pb_varint(3 << 3, &mut b);
                pb_varint(layer as i64 as u64, &mut b);
            }
            pb_bytes(2, &b, &mut out);
        }
        out
    }

    #[test]
    fn a_status_with_a_keyboard_reads_its_layer() {
        let status = parse_status(&reply("1.3.4", Some(("Moonlander MK1", "abc/def", 2)))).unwrap();
        assert_eq!(status.keymapp, "1.3.4");
        assert_eq!(
            status.keyboard,
            Some(Board { name: "Moonlander MK1".into(), firmware: "abc/def".into(), layer: 2 })
        );
    }

    #[test]
    fn layer_zero_is_not_sent_and_reads_as_zero() {
        let status = parse_status(&reply("1.3.4", Some(("Moonlander MK1", "x", 0)))).unwrap();
        assert_eq!(status.keyboard.unwrap().layer, 0);
    }

    #[test]
    fn no_keyboard_field_is_no_keyboard() {
        assert_eq!(parse_status(&reply("1.3.4", None)).unwrap().keyboard, None);
        assert_eq!(parse_status(&[]).unwrap(), Status::default());
    }

    #[test]
    fn a_negative_layer_is_its_ten_byte_varint() {
        let status = parse_status(&reply("1", Some(("k", "f", -1)))).unwrap();
        assert_eq!(status.keyboard.unwrap().layer, -1);
    }

    #[test]
    fn fields_this_does_not_know_are_skipped_whatever_their_wire_type() {
        let mut message = Vec::new();
        pb_varint(9 << 3, &mut message);
        pb_varint(300, &mut message);
        pb_varint(10 << 3 | 1, &mut message);
        message.extend_from_slice(&[1; 8]);
        pb_varint(11 << 3 | 5, &mut message);
        message.extend_from_slice(&[2; 4]);
        pb_bytes(12, b"later", &mut message);
        message.extend(reply("1.3.4", Some(("k", "f", 3))));
        assert_eq!(parse_status(&message).unwrap().keyboard.unwrap().layer, 3);
    }

    #[test]
    fn a_cut_or_malformed_message_is_an_error_not_a_layer() {
        let whole = reply("1.3.4", Some(("Moonlander MK1", "f", 2)));
        assert!(parse_status(&whole[..whole.len() - 1]).is_err());
        assert!(parse_status(&[0x80]).is_err());
        assert!(parse_status(&[1 << 3 | 3]).is_err(), "a group, which proto3 never sends");
        assert!(parse_status(&[
            0x08, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01
        ])
        .is_err());
    }

    #[test]
    fn a_grpc_body_is_flag_length_message() {
        let mut body = vec![0, 0, 0, 0, 3, 7, 8, 9];
        assert_eq!(grpc_message(&body).unwrap(), &[7, 8, 9]);
        body[0] = 1;
        assert!(grpc_message(&body).is_err(), "compressed");
        assert!(grpc_message(&[0, 0, 0, 0, 4, 1]).is_err(), "cut short");
        assert!(grpc_message(&[0, 0]).is_err(), "too short for a length");
    }

    #[test]
    fn padding_is_taken_off_and_too_much_of_it_is_an_error() {
        assert_eq!(unpadded(PADDED, &[2, 7, 8, 0, 0]).unwrap(), &[7, 8]);
        assert_eq!(unpadded(0, &[2, 7, 8]).unwrap(), &[2, 7, 8]);
        assert!(unpadded(PADDED, &[5, 1]).is_err());
        assert!(unpadded(PADDED, &[]).is_err());
    }

    // ── a whole call, against a server played by the test ───────────────────

    /// What a test server reads from the client: the preface, then frames,
    /// until the request's DATA has ended the stream.
    fn read_request(server: &mut UnixStream) -> Vec<Frame> {
        let mut preface = [0u8; 24];
        server.read_exact(&mut preface).unwrap();
        assert_eq!(&preface[..], PREFACE);
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut frames = Vec::new();
        loop {
            let f = read_frame(server, deadline).unwrap();
            let done = f.0 == DATA && f.1 & END_STREAM != 0;
            frames.push(f);
            if done {
                return frames;
            }
        }
    }

    /// Run the client against a server thread that answers with `script`,
    /// and hand back the client's answer and every frame the server read.
    fn call(
        script: impl FnOnce(&mut UnixStream) + Send + 'static,
    ) -> (Result<Vec<u8>, String>, Vec<Frame>) {
        let (mut client, mut server) = UnixStream::pair().unwrap();
        let handle = thread::spawn(move || {
            let mut frames = read_request(&mut server);
            script(&mut server);
            server.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
            let deadline = Instant::now() + Duration::from_millis(200);
            while let Ok(f) = read_frame(&mut server, deadline) {
                frames.push(f);
            }
            frames
        });
        let answer = exchange(&mut client, GET_STATUS, Instant::now() + Duration::from_secs(2));
        drop(client);
        (answer, handle.join().unwrap())
    }

    fn message_body(message: &[u8]) -> Vec<u8> {
        let mut body = vec![0];
        body.extend_from_slice(&(message.len() as u32).to_be_bytes());
        body.extend_from_slice(message);
        body
    }

    fn send(server: &mut UnixStream, kind: u8, flags: u8, stream: u32, payload: &[u8]) {
        server.write_all(&frame(kind, flags, stream, payload)).unwrap();
    }

    #[test]
    fn a_whole_call_returns_the_message_and_acknowledges_the_servers_settings() {
        let message = reply("1.3.4", Some(("Moonlander MK1", "f", 4)));
        let body = message_body(&message);
        let (answer, frames) = call(move |s| {
            send(s, SETTINGS, 0, 0, &[0, 3, 0, 0, 0, 100]);
            send(s, SETTINGS, ACK, 0, &[]);
            send(s, HEADERS, END_HEADERS, STREAM, &[0x88]);
            send(s, DATA, 0, STREAM, &body);
            send(s, HEADERS, END_HEADERS | END_STREAM, STREAM, &[0x40, 1, b'x', 1, b'0']);
        });
        let body = answer.unwrap();
        assert_eq!(parse_status(grpc_message(&body).unwrap()).unwrap().keyboard.unwrap().layer, 4);
        assert!(frames.iter().any(|f| f.0 == SETTINGS && f.1 == ACK && f.3.is_empty()));
        assert!(frames.iter().any(|f| f.0 == HEADERS && f.2 == STREAM));
    }

    #[test]
    fn a_ping_is_answered_with_its_own_bytes() {
        let body = message_body(&reply("1", None));
        let (answer, frames) = call(move |s| {
            send(s, PING, 0, 0, b"12345678");
            send(s, HEADERS, END_HEADERS, STREAM, &[0x88]);
            send(s, DATA, 0, STREAM, &body);
            send(s, HEADERS, END_HEADERS | END_STREAM, STREAM, &[0x88]);
        });
        assert!(answer.is_ok());
        assert!(frames.iter().any(|f| f.0 == PING && f.1 == ACK && f.3 == b"12345678"));
    }

    #[test]
    fn data_split_and_padded_and_other_streams_and_types_are_handled() {
        let body = message_body(&reply("1.3.4", Some(("k", "f", 5))));
        let (first, second) = body.split_at(3);
        let (first, second) = (first.to_vec(), second.to_vec());
        let (answer, _) = call(move |s| {
            send(s, HEADERS, 0, STREAM, &[0x88]);
            send(s, 0x9, END_HEADERS, STREAM, &[0x40, 1, b'a', 1, b'b']);
            send(s, 0x8, 0, 0, &[0, 0, 1, 0]);
            send(s, DATA, 0, 3, b"not ours");
            send(s, 0xfa, 0, 0, b"a type nobody knows");
            let mut padded = vec![2];
            padded.extend_from_slice(&first);
            padded.extend_from_slice(&[0, 0]);
            send(s, DATA, PADDED, STREAM, &padded);
            send(s, DATA, 0, STREAM, &second);
            send(s, HEADERS, END_HEADERS | END_STREAM, STREAM, &[0x88]);
        });
        let body = answer.unwrap();
        assert_eq!(parse_status(grpc_message(&body).unwrap()).unwrap().keyboard.unwrap().layer, 5);
    }

    #[test]
    fn a_trailers_only_reply_is_an_error() {
        let (answer, _) = call(|s| {
            send(s, HEADERS, END_HEADERS | END_STREAM, STREAM, &[0x88]);
        });
        assert!(answer.unwrap_err().contains("error"));
    }

    #[test]
    fn a_reset_a_goaway_before_the_call_and_a_push_are_errors() {
        let (answer, _) = call(|s| send(s, RST_STREAM, 0, STREAM, &[0, 0, 0, 8]));
        assert!(answer.unwrap_err().contains("error 8"));
        let (answer, _) = call(|s| send(s, GOAWAY, 0, 0, &[0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(answer.is_err());
        let (answer, _) = call(|s| send(s, PUSH_PROMISE, END_HEADERS, STREAM, &[0, 0, 0, 2, 0x82]));
        assert!(answer.is_err());
    }

    #[test]
    fn a_goaway_after_the_call_still_lets_it_finish() {
        let body = message_body(&reply("1", Some(("k", "f", 1))));
        let (answer, _) = call(move |s| {
            send(s, GOAWAY, 0, 0, &[0, 0, 0, 1, 0, 0, 0, 0]);
            send(s, DATA, 0, STREAM, &body);
            send(s, HEADERS, END_HEADERS | END_STREAM, STREAM, &[0x88]);
        });
        assert!(answer.is_ok());
    }

    #[test]
    fn a_server_that_hangs_up_or_says_nothing_is_an_error_in_time() {
        let (answer, _) = call(|_| {});
        assert!(answer.unwrap_err().contains("closed"));

        let (mut client, mut server) = UnixStream::pair().unwrap();
        let started = Instant::now();
        let handle = thread::spawn(move || {
            let _ = read_request(&mut server);
            thread::sleep(Duration::from_millis(600));
        });
        let answer = exchange(&mut client, GET_STATUS, Instant::now() + Duration::from_millis(200));
        assert!(answer.unwrap_err().contains("in time"));
        assert!(started.elapsed() < Duration::from_millis(500));
        handle.join().unwrap();
    }

    #[test]
    fn a_frame_longer_than_allowed_is_refused_before_it_is_read() {
        let (answer, _) = call(|s| {
            s.write_all(&[0x01, 0x00, 0x00, DATA, 0, 0, 0, 0, 1]).unwrap();
        });
        assert!(answer.unwrap_err().contains("frame"));
    }

    #[test]
    fn a_reply_longer_than_max_body_is_refused_as_it_arrives() {
        let chunk = vec![0u8; MAX_FRAME];
        let (answer, _) = call(move |s| {
            send(s, HEADERS, END_HEADERS, STREAM, &[0x88]);
            for _ in 0..=MAX_BODY / MAX_FRAME {
                send(s, DATA, 0, STREAM, &chunk);
            }
        });
        assert!(answer.unwrap_err().contains("ran past"));

        // And a reply of exactly MAX_BODY is still read.
        let body = vec![0u8; MAX_BODY];
        let (answer, _) = call(move |s| {
            for part in body.chunks(MAX_FRAME) {
                send(s, DATA, 0, STREAM, part);
            }
            send(s, HEADERS, END_HEADERS | END_STREAM, STREAM, &[0x88]);
        });
        assert_eq!(answer.unwrap().len(), MAX_BODY);
    }

    #[test]
    fn ask_over_a_socket_that_is_not_there_says_where_it_looked() {
        let socket = tmpdir("nosocket").join("keymapp.sock");
        let why = ask(&socket).unwrap_err();
        assert!(why.contains(&socket.display().to_string()), "{why}");
    }

    // ── when a layer is announced ───────────────────────────────────────────

    #[test]
    fn the_first_reading_and_the_first_after_a_gap_are_adopted() {
        let t = Instant::now();
        let mut layers = Layers::default();
        assert_eq!(layers.see(Some(2), t), None);
        assert_eq!(layers.current, Some(2));
        assert_eq!(layers.see(None, t), None);
        assert_eq!(layers.see(Some(1), t + SETTLE * 4), None);
        assert_eq!(layers.current, Some(1));
    }

    #[test]
    fn a_layer_is_announced_once_it_has_stayed() {
        let t = Instant::now();
        let mut layers = Layers::default();
        layers.see(Some(0), t);
        assert_eq!(layers.see(Some(2), t + ASK_EVERY), None);
        assert_eq!(layers.see(Some(2), t + ASK_EVERY * 2), None);
        assert_eq!(layers.see(Some(2), t + ASK_EVERY + SETTLE), Some(2));
        assert_eq!(layers.see(Some(2), t + ASK_EVERY * 8), None, "and only once");
    }

    #[test]
    fn a_layer_gone_before_it_settled_is_never_announced() {
        let t = Instant::now();
        let mut layers = Layers::default();
        layers.see(Some(0), t);
        layers.see(Some(1), t + ASK_EVERY);
        assert_eq!(layers.see(Some(0), t + ASK_EVERY * 2), None);
        assert_eq!(layers.see(Some(0), t + ASK_EVERY * 9), None);
        assert_eq!(layers.current, Some(0));
    }

    #[test]
    fn a_layer_that_changes_again_starts_the_wait_over() {
        let t = Instant::now();
        let mut layers = Layers::default();
        layers.see(Some(0), t);
        layers.see(Some(1), t + ASK_EVERY);
        assert_eq!(layers.see(Some(2), t + ASK_EVERY + SETTLE), None);
        assert_eq!(layers.see(Some(2), t + ASK_EVERY * 2 + SETTLE), None);
        assert_eq!(layers.see(Some(2), t + ASK_EVERY + SETTLE * 2), Some(2));
    }

    #[test]
    fn a_negative_layer_is_a_gap() {
        let t = Instant::now();
        let mut layers = Layers::default();
        layers.see(Some(3), t);
        assert_eq!(layers.see(Some(-1), t + SETTLE * 2), None);
        assert_eq!(layers.current, None);
    }

    // ── what the popups say ─────────────────────────────────────────────────

    #[test]
    fn a_layer_is_named_when_keymapp_names_it() {
        let names: Vec<String> = ["Base", "Symbols", "Layer 2", "  ", "Nav layer"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(layer_message(1, &names), "Symbols layer");
        assert_eq!(layer_message(2, &names), "Layer 2");
        assert_eq!(layer_message(3, &names), "Layer 3");
        assert_eq!(layer_message(4, &names), "Nav layer");
        assert_eq!(layer_message(7, &names), "Layer 7");
        assert_eq!(layer_message(0, &[]), "Layer 0");
    }

    #[test]
    fn a_layer_titled_only_layer_is_its_number() {
        // Oryx's title for a layer nobody named, on every layer of ZSA's
        // default layout. Alone, every popup would say "Layer".
        let names: Vec<String> =
            ["Layer", " layer ", "LAYER"].iter().map(|s| s.to_string()).collect();
        assert_eq!(layer_message(0, &names), "Layer 0");
        assert_eq!(layer_message(1, &names), "Layer 1");
        assert_eq!(layer_message(2, &names), "Layer 2");
    }

    #[test]
    fn the_names_are_read_from_the_helpers_envelope() {
        assert_eq!(
            names_from(r#"{"names":["Base","Symbols"],"error":""}"#),
            vec!["Base", "Symbols"]
        );
        assert!(names_from(r#"{"names":[],"error":"no layout in the database"}"#).is_empty());
        assert!(names_from("").is_empty());
        assert_eq!(names_from(r#"{"names":["Base",7,"Media"]}"#), vec!["Base", "", "Media"]);
    }

    #[test]
    fn the_osd_is_asked_with_show_first() {
        let args = osd_args(Path::new("/s/osd.sh"), ICON_LAYER, "Symbols layer", LAYER_MS);
        assert_eq!(
            args,
            vec!["/s/osd.sh", "show", "moonlander-layer", "Symbols layer", "", "", "1200"]
        );
    }

    #[test]
    fn the_status_says_why_there_are_no_layer_popups() {
        let none = BTreeMap::new();
        let one = map(&[("1-4", "Moonlander Mark I")]);
        assert_eq!(
            status_line(&none, &View::Keymapp(Err("x".into())), IDLE),
            "running: no ZSA keyboard plugged in"
        );
        let with = Ok(Status { keymapp: "1".into(), keyboard: Some(Board::default()) });
        assert!(
            status_line(&one, &View::Keymapp(with.clone()), IDLE).ends_with("layers from Keymapp")
        );
        let without = Ok(Status { keymapp: "1".into(), keyboard: None });
        assert!(status_line(&one, &View::Keymapp(without.clone()), IDLE)
            .contains("connected to no keyboard"));
        assert!(status_line(
            &one,
            &View::Keymapp(Err("Keymapp's API does not answer at /s".into())),
            IDLE
        )
        .contains("/s"));
        for line in [
            status_line(&none, &View::Keymapp(with.clone()), IDLE),
            status_line(&one, &View::Keymapp(with.clone()), IDLE),
            status_line(&one, &View::Keymapp(without.clone()), IDLE),
        ] {
            assert!(line.starts_with("running: "), "{line}");
        }
    }

    #[test]
    fn the_status_is_written_before_the_pid() {
        let dir = tmpdir("claim");
        let order = std::cell::RefCell::new(Vec::new());
        claim(
            &dir,
            |d| {
                order.borrow_mut().push("status");
                write_status_in(d, LOOKING_STATUS);
            },
            |d| {
                assert!(d.join("status").exists(), "the status is there before the pid is");
                order.borrow_mut().push("pid");
                write_pid_in(d);
            },
        );
        assert_eq!(*order.borrow(), vec!["status", "pid"]);
        assert_eq!(fs::read_to_string(dir.join("status")).unwrap(), format!("{LOOKING_STATUS}\n"));
        assert_eq!(
            fs::read_to_string(dir.join("pid")).unwrap(),
            format!("{}\n", std::process::id())
        );
    }

    // ── the transport, and the board's own connection ───────────────────────

    #[test]
    fn the_transport_is_the_flags_then_the_variables_and_auto_otherwise() {
        assert_eq!(Transport::chosen(None, None), (Transport::Auto, None));
        assert_eq!(Transport::chosen(None, Some("direct")), (Transport::Direct, None));
        assert_eq!(Transport::chosen(Some("keymapp"), Some("direct")), (Transport::Keymapp, None));
        assert_eq!(Transport::chosen(Some(" direct "), None), (Transport::Direct, None));
        assert_eq!(Transport::chosen(Some(""), Some("auto")), (Transport::Auto, None));
        let (transport, note) = Transport::chosen(None, Some("usb"));
        assert_eq!(transport, Transport::Auto, "a typo starts the daemon, as auto");
        assert!(note.unwrap().contains("\"usb\""));
    }

    #[test]
    fn a_failed_connection_waits_longer_each_time_up_to_a_minute() {
        let s = Duration::from_secs;
        let waits: Vec<Duration> = (0..9).map(backoff).collect();
        assert_eq!(waits, vec![s(2), s(4), s(8), s(16), s(32), s(60), s(60), s(60), s(60)]);
        let t = Instant::now();
        let mut retry = Retry::new(t);
        assert!(retry.due(t));
        retry.failed(t);
        retry.failed(t + s(2));
        assert!(!retry.due(t + s(5)), "four seconds after the second failure");
        assert!(retry.due(t + s(6)));
        retry.now(t + s(3));
        assert!(retry.due(t + s(3)), "a hotplug asks again at once");
        assert_eq!(retry.step, 2, "and keeps the backoff");
        retry.succeeded();
        retry.failed(t);
        assert!(retry.due(t + s(2)), "a success starts the backoff over");
    }

    #[test]
    fn a_source_with_no_layer_yet_says_its_first_as_a_change() {
        let t = Instant::now();
        let mut layers = Layers::default();
        layers.prime();
        assert_eq!(layers.see(Some(2), t), None, "pending, not adopted");
        assert_eq!(layers.settle_at(), Some(t + SETTLE));
        assert_eq!(layers.see(Some(2), t + SETTLE), Some(2), "and said once it stays");
        assert_eq!(layers.settle_at(), None);
        // A gap unprimes it: the next first reading is adopted again.
        layers.see(None, t + SETTLE * 2);
        assert_eq!(layers.see(Some(1), t + SETTLE * 3), None);
        assert_eq!(layers.current, Some(1));
        // A layer already known is not primed over.
        layers.prime();
        assert!(!layers.primed);
    }

    #[test]
    fn the_layer_file_says_what_the_boards_own_connection_knows() {
        let ready = View::Direct(DirectState::Ready(Some(3)));
        assert_eq!(
            layer_of(&layer_doc(true, &ready, IDLE, 1)),
            (Value::Bool(true), serde_json::json!(3), serde_json::json!(""))
        );
        let unknown = View::Direct(DirectState::Ready(None));
        assert_eq!(layer_of(&layer_doc(true, &unknown, IDLE, 1)).2, NO_LAYER_YET);
        assert_eq!(
            layer_of(&layer_doc(true, &View::Direct(DirectState::Pairing), IDLE, 1)).2,
            PAIRING
        );
        let down = View::Direct(DirectState::Down(KEYMAPP_HAS_IT.to_string()));
        assert_eq!(
            layer_of(&layer_doc(true, &down, IDLE, 1)),
            (Value::Bool(true), Value::Null, serde_json::json!(KEYMAPP_HAS_IT))
        );
        assert_eq!(
            layer_of(&layer_doc(false, &ready, IDLE, 1)).1,
            Value::Null,
            "unplugged, whatever it last said"
        );
    }

    #[test]
    fn the_status_line_says_where_the_layer_comes_from() {
        let one = map(&[("1-4", "Moonlander Mark I")]);
        assert_eq!(
            status_line(&one, &View::Direct(DirectState::Ready(Some(0))), IDLE),
            "running: Moonlander Mark I plugged in; layers from the board's own connection"
        );
        assert!(status_line(&one, &View::Direct(DirectState::Ready(None)), IDLE)
            .ends_with("when it next changes"));
        assert_eq!(
            status_line(&one, &View::Direct(DirectState::Down(KEYMAPP_HAS_IT.to_string())), IDLE),
            "running: Moonlander Mark I plugged in; no layer popups: Keymapp has the board"
        );
        assert!(status_line(&one, &View::Direct(DirectState::Pairing), IDLE)
            .ends_with("pairing with the board"));
    }

    #[test]
    fn the_view_is_the_sources_and_a_failed_connection_says_why() {
        let none: Result<Status, String> = Err("Keymapp's API does not answer at /s".into());
        assert_eq!(
            view_of(&Source::Keymapp, &none, "", Transport::Auto),
            View::Keymapp(none.clone())
        );
        assert_eq!(view_of(&Source::None, &none, "", Transport::Auto), View::Keymapp(none.clone()));
        assert_eq!(
            view_of(&Source::None, &none, KEYMAPP_HAS_IT, Transport::Auto),
            View::Direct(DirectState::Down(KEYMAPP_HAS_IT.to_string()))
        );
        assert_eq!(
            view_of(&Source::None, &none, KEYMAPP_HAS_IT, Transport::Keymapp),
            View::Keymapp(none)
        );
    }

    #[test]
    fn the_sockets_status_is_one_line_with_every_key() {
        let reply: Value = serde_json::from_str(&status_reply(
            false,
            &View::Direct(DirectState::Pairing),
            None,
            IDLE,
        ))
        .unwrap();
        assert_eq!(
            (reply["ok"].clone(), reply["state"].clone(), reply["transport"].clone()),
            (Value::Bool(true), serde_json::json!("idle"), Value::Null)
        );
        let board =
            Board { name: "Moonlander MK1".into(), firmware: "xbJpL/q8Rm2a".into(), layer: 2 };
        let keymapp = View::Keymapp(Ok(Status { keymapp: "2.0".into(), keyboard: Some(board) }));
        let line = status_reply(true, &keymapp, None, IDLE);
        assert!(!line.contains('\n'));
        assert!(line.starts_with(r#"{"ok":true,"transport":"keymapp","state":"ready","#), "{line}");
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["transport"], "keymapp");
        assert_eq!(
            (reply["state"].clone(), reply["layer"].clone(), reply["firmware"].clone()),
            (serde_json::json!("ready"), serde_json::json!(2), serde_json::json!("xbJpL/q8Rm2a"))
        );
        for key in ["ok", "transport", "state", "board", "firmware", "protocol", "layer", "why"] {
            assert!(reply.get(key).is_some(), "{key}");
        }
        let down: Value = serde_json::from_str(&status_reply(
            true,
            &View::Direct(DirectState::Down("x".into())),
            None,
            IDLE,
        ))
        .unwrap();
        assert_eq!(
            (down["transport"].clone(), down["state"].clone(), down["why"].clone()),
            (serde_json::json!("direct"), serde_json::json!("down"), serde_json::json!("x"))
        );
    }

    #[test]
    fn a_command_with_no_connection_of_the_daemons_goes_elsewhere() {
        let mut source = Source::Keymapp;
        let reply: Value = serde_json::from_str(&serve("layer 2", &mut source, "", "{}")).unwrap();
        assert_eq!(reply["fallback"], true);
        assert!(reply["error"].as_str().unwrap().contains("Keymapp's API"));
        let mut source = Source::None;
        let reply: Value =
            serde_json::from_str(&serve("color #112233", &mut source, KEYMAPP_HAS_IT, "{}"))
                .unwrap();
        assert_eq!(
            (reply["fallback"].clone(), reply["error"].clone()),
            (Value::Bool(true), serde_json::json!(KEYMAPP_HAS_IT))
        );
        let reply: Value = serde_json::from_str(&serve("pair", &mut source, "", "{}")).unwrap();
        assert_eq!(reply["fallback"], true);
        // A request that is no request is refused, not sent elsewhere.
        let reply: Value = serde_json::from_str(&serve("layer x", &mut source, "", "{}")).unwrap();
        assert_eq!(
            (reply["ok"].clone(), reply.get("fallback").is_none()),
            (Value::Bool(false), true)
        );
        assert_eq!(serve("status", &mut source, "", r#"{"ok":true}"#), r#"{"ok":true}"#);
    }

    /// A raw HID interface of a ZSA keyboard under `root`, as sysfs lays
    /// one out, whose node is `dev/<name>`.
    fn raw_hid(root: &Path, name: &str, pid: &str, label: &str) {
        let device = root.join("sys/class/hidraw").join(name).join("device");
        fs::create_dir_all(&device).unwrap();
        fs::write(
            device.join("uevent"),
            format!("HID_ID=0003:00003297:0000{pid}\nHID_NAME=ZSA Technology Labs {label}\n"),
        )
        .unwrap();
        fs::write(device.join("report_descriptor"), [0x06, 0x60, 0xFF, 0x09, 0x61]).unwrap();
    }

    #[test]
    fn once_lists_the_boards_by_the_names_they_give_and_opens_nothing() {
        let root = tmpdir("once-list");
        assert_eq!(once_reply(&root, None, "list"), ("[]".to_string(), 0));
        raw_hid(&root, "hidraw3", "1969", "Moonlander Mark I");
        raw_hid(&root, "hidraw7", "1977", "Voyager");
        assert_eq!(
            once_reply(&root, None, "list"),
            (
                r#"[{"index":0,"name":"Moonlander Mark I"},{"index":1,"name":"Voyager"}]"#
                    .to_string(),
                0
            )
        );
        assert!(!root.join("dev").exists(), "no node was looked for, let alone opened");
    }

    #[test]
    fn once_with_no_board_says_why_and_a_chosen_board_is_never_the_other() {
        let root = tmpdir("once-none");
        let (status, code) = once_reply(&root, None, "status");
        let status: Value = serde_json::from_str(&status).unwrap();
        assert_eq!(
            (code, status["ok"].clone(), status["state"].clone(), status["why"].clone()),
            (0, Value::Bool(true), serde_json::json!("idle"), serde_json::json!(IDLE))
        );
        assert_eq!(
            once_reply(&root, None, "layer 2"),
            (control::refused(IDLE), 1),
            "a command with no board is refused"
        );
        // A board on the bus with no raw interface: its firmware's, said.
        let usb = root.join("sys/bus/usb/devices/1-4");
        fs::create_dir_all(&usb).unwrap();
        fs::write(usb.join("idVendor"), "3297\n").unwrap();
        fs::write(usb.join("idProduct"), "1969\n").unwrap();
        let (refused, code) = once_reply(&root, None, "color #112233");
        assert_eq!(code, 1);
        assert!(refused.contains("no raw HID interface"), "{refused}");
        // The Voyager is there, and the Moonlander chosen is not: refused,
        // and the Voyager's node never opened.
        raw_hid(&root, "hidraw7", "1977", "Voyager");
        let chosen = "Moonlander Mark I, the keyboard chosen with connect, is not plugged in";
        assert_eq!(
            once_reply(&root, Some("Moonlander Mark I"), "layer 1"),
            (control::refused(chosen), 1)
        );
        let (status, _) = once_reply(&root, Some("Moonlander Mark I"), "status");
        assert_eq!(serde_json::from_str::<Value>(&status).unwrap()["why"], chosen);
        // The Voyager chosen: its node, which is not there, is what is said.
        let (status, code) = once_reply(&root, Some("Voyager"), "status");
        let status: Value = serde_json::from_str(&status).unwrap();
        assert_eq!(
            (code, status["state"].clone(), status["board"].clone(), status["transport"].clone()),
            (
                0,
                serde_json::json!("down"),
                serde_json::json!("Voyager"),
                serde_json::json!("direct")
            )
        );
    }

    #[test]
    fn once_refuses_what_is_no_request_and_the_daemons_pairing() {
        let root = tmpdir("once-refused");
        assert_eq!(once_reply(&root, None, "layer x").1, 1);
        assert_eq!(once_reply(&root, None, "sideways").1, 1);
        let (pair, code) = once_reply(&root, None, "pair");
        assert_eq!(code, 1);
        assert!(pair.contains("pair is the daemon's"), "{pair}");
    }

    #[test]
    fn a_session_of_the_daemons_that_cannot_take_a_command_refuses_it_rather_than_send_it_on() {
        let (ours, _board) = std::os::unix::net::UnixStream::pair().unwrap();
        let link = Link::over(File::from(std::os::fd::OwnedFd::from(ours)));
        let (session, _) = Session::start(Instant::now());
        let iface = hidraw::Interface {
            name: "hidraw3".into(),
            node: PathBuf::from("/nowhere/hidraw3"),
            pid: 0x1969,
            model: Model::Moonlander,
            label: "Moonlander Mark I".into(),
            serial: None,
        };
        let mut source = Source::Direct(Box::new(Direct { iface, link, session }));
        let reply: Value = serde_json::from_str(&serve("layer 2", &mut source, "", "{}")).unwrap();
        assert_eq!(
            (reply["ok"].clone(), reply.get("fallback").is_none()),
            (Value::Bool(false), true),
            "still pairing: refused, so nothing else opens the node it holds"
        );
    }

    #[test]
    fn keymapp_is_asked_as_often_as_its_last_answer_wants() {
        let dir = tmpdir("again");
        let socket = dir.join("keymapp.sock");
        let with = Ok(Status { keymapp: "2".into(), keyboard: Some(Board::default()) });
        assert_eq!(keymapp_again(&with, &socket), ASK_EVERY);
        assert_eq!(keymapp_again(&Ok(Status::default()), &socket), ASK_IDLE);
        assert_eq!(keymapp_again(&Err("x".into()), &socket), ASK_RETRY, "no socket");
        fs::write(&socket, b"").unwrap();
        assert_eq!(
            keymapp_again(&Err("x".into()), &socket),
            ASK_IDLE,
            "a socket that answered badly"
        );
    }

    #[test]
    fn auto_takes_keymapp_where_it_answers_with_the_board_and_leaves_it_where_it_stops() {
        let with = Ok(Status { keymapp: "2".into(), keyboard: Some(Board::default()) });
        let without: Result<Status, String> = Ok(Status::default());
        let silent: Result<Status, String> = Err("Keymapp's API does not answer at /s".into());
        // From the board's own connection, or from nothing.
        assert!(
            keymapp_keeps(Transport::Auto, &with, false),
            "back to Keymapp where it has the board"
        );
        assert!(!keymapp_keeps(Transport::Auto, &without, false), "not to a Keymapp with no board");
        assert!(!keymapp_keeps(Transport::Auto, &silent, false));
        // Once on Keymapp: kept while it answers, left once it does not.
        assert!(keymapp_keeps(Transport::Auto, &without, true));
        assert!(!keymapp_keeps(Transport::Auto, &silent, true));
        // `keymapp` keeps it whatever it says, as the daemon before 1.1.0 did.
        assert!(keymapp_keeps(Transport::Keymapp, &silent, false));
    }

    #[test]
    fn a_node_that_will_not_open_says_why() {
        let os = io::Error::from_raw_os_error;
        assert_eq!(open_failure(&os(libc::EACCES), || true), "no udev rule opens the board to you");
        assert_eq!(open_failure(&os(libc::EPERM), || false), "no udev rule opens the board to you");
        assert_eq!(open_failure(&os(libc::EBUSY), || true), KEYMAPP_HAS_IT);
        assert_eq!(open_failure(&os(libc::EBUSY), || false), "another program has the board");
        assert_eq!(
            open_failure(&os(libc::ENOENT), || false),
            "the board's raw HID node is not there"
        );
        assert!(open_failure(&os(libc::EIO), || true).starts_with("could not open the board: "));
    }

    #[test]
    fn popups_are_shown_unless_the_flag_or_the_variable_says_not() {
        assert!(shows_popups(false, None));
        assert!(!shows_popups(true, None));
        for off in ["0", "off", "No", " false "] {
            assert!(!shows_popups(false, Some(off)), "{off}");
        }
        assert!(shows_popups(false, Some("1")));
        assert!(shows_popups(false, Some("")), "an empty variable is no word");
        let mut quiet = Osd { quiet: true, ..Osd::default() };
        quiet.show(ICON_LAYER, "Symbols layer", LAYER_MS);
        assert!(quiet.children.is_empty(), "nothing run");
    }
}
