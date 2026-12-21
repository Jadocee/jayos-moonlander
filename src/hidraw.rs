//! The board's raw HID node: finding it, and the link to it that hands the
//! rest of the package events and never a report.
//!
//! FINDING IT. A ZSA keyboard exposes several HID interfaces -- the keyboard
//! itself, its extra keys, and the raw one Oryx's protocol runs on -- each a
//! `/dev/hidrawN` with an entry under `/sys/class/hidraw`. The entry's
//! `device/uevent` names the bus, vendor and product (`HID_ID`), the name the
//! board gives itself (`HID_NAME`) and its USB serial (`HID_UNIQ`, which
//! usbhid fills from the serial string, an Oryx build's `layout/revision`),
//! and its `device/report_descriptor` is the interface's HID descriptor,
//! whose usage page says which interface is the raw one: 0xFF60, as hidapi
//! decides it on Linux. Every file read is readable by everyone; opening the
//! node is what needs the udev rule share/udev/ installs. QS_USB_ROOT moves
//! `/` for both, as it does for the daemon's bus.
//!
//! THE LINK. A write is one report behind a report id of 0, in one write(2);
//! a read is one report, 32 bytes, which hidraw never splits -- but a pty,
//! which tests/shell/test-direct.sh's fake board is, can, so reads gather
//! into a buffer and are cut into reports there. Each report is decoded
//! (`oryx::decode`) as it is cut, and the bytes it was cut from are scrubbed
//! before anything else runs: what leaves this module is an `Event`, and a
//! keystroke's is one that carries nothing (src/oryx.rs, *KEYSTROKES ARE
//! NEVER READ*).

use crate::oryx::{self, Event, Model, Report, REPORT_SIZE, USAGE_PAGE, ZSA_VENDOR};
use crate::support::sysfs;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{compiler_fence, Ordering};
use std::time::{Duration, Instant};

/// USB, in HID_ID's bus field. The Wireless Voyager's Bluetooth link is
/// another bus, and another package's.
const BUS_USB: u32 = 0x0003;

/// A ZSA keyboard's raw HID interface, as sysfs describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interface {
    /// `hidrawN`.
    pub name: String,
    /// `<root>/dev/hidrawN`.
    pub node: PathBuf,
    pub pid: u16,
    pub model: Model,
    /// What the board calls itself, as HID_NAME has it, or the model's name.
    pub label: String,
    /// The USB serial, an Oryx build's `layout/revision`, where there is one.
    pub serial: Option<String>,
}

/// Every ZSA keyboard's raw HID interface under `root`, in the order sysfs
/// lists them, sorted by name. A bootloader is no keyboard and is passed
/// over, as is a device on another bus or an interface whose descriptor is
/// not the raw one.
pub fn find(root: &Path) -> Vec<Interface> {
    let class = root.join("sys/class/hidraw");
    let mut out = Vec::new();
    for name in sysfs::entry_names(&class) {
        let device = class.join(&name).join("device");
        let Some(uevent) = sysfs::read(device.join("uevent")) else { continue };
        let Some((bus, vendor, pid)) = hid_id(&uevent) else { continue };
        if bus != BUS_USB || vendor != ZSA_VENDOR {
            continue;
        }
        let Some(model) = Model::from_pid(pid) else { continue };
        let descriptor = std::fs::read(device.join("report_descriptor")).unwrap_or_default();
        if !usage_pages(&descriptor).contains(&USAGE_PAGE) {
            continue;
        }
        let field = |key: &str| {
            uevent
                .lines()
                .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_string)
        };
        out.push(Interface {
            node: root.join("dev").join(&name),
            name,
            pid,
            model,
            label: field("HID_NAME").map_or_else(|| model.name().to_string(), |n| tidy_label(&n)),
            serial: field("HID_UNIQ"),
        });
    }
    out
}

/// HID_ID's three fields: `0003:00003297:00001969`, bus, vendor and product
/// in hexadecimal.
fn hid_id(uevent: &str) -> Option<(u32, u16, u16)> {
    let value = uevent.lines().find_map(|line| line.strip_prefix("HID_ID="))?.trim();
    let mut parts = value.split(':');
    let bus = u32::from_str_radix(parts.next()?, 16).ok()?;
    let vendor = u32::from_str_radix(parts.next()?, 16).ok()?;
    let product = u32::from_str_radix(parts.next()?, 16).ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((bus, u16::try_from(vendor).ok()?, u16::try_from(product).ok()?))
}

/// HID_NAME is the manufacturer and the product, "ZSA Technology Labs
/// Moonlander Mark I"; the popups and the status line name the product, as
/// the bus's `product` attribute does, so the maker is taken off. Control
/// characters go, as the daemon's board_name takes them out of the bus's.
fn tidy_label(name: &str) -> String {
    let name = name.strip_prefix("ZSA Technology Labs").unwrap_or(name);
    let words: Vec<&str> = name
        .split(|c: char| c.is_control() || c.is_whitespace())
        .filter(|w| !w.is_empty())
        .collect();
    words.join(" ").chars().take(64).collect()
}

/// Every Usage Page a HID report descriptor declares, walking its items:
/// a short item's first byte holds its size, type and tag, a long item
/// (0xFE) its size in the next byte. A Usage Page is the global item of tag
/// 0, one, two or four bytes little-endian. A descriptor cut short ends the
/// walk with what it had found.
pub fn usage_pages(descriptor: &[u8]) -> Vec<u16> {
    let mut pages = Vec::new();
    let mut at = 0;
    while at < descriptor.len() {
        let prefix = descriptor[at];
        if prefix == 0xFE {
            let Some(&size) = descriptor.get(at + 1) else { break };
            at += 3 + usize::from(size);
            continue;
        }
        let size = match prefix & 0x03 {
            3 => 4,
            n => usize::from(n),
        };
        let Some(data) = descriptor.get(at + 1..at + 1 + size) else { break };
        let kind = (prefix >> 2) & 0x03;
        let tag = prefix >> 4;
        if kind == 1 && tag == 0 && size > 0 {
            let value = data.iter().rev().fold(0u32, |v, b| v << 8 | u32::from(*b));
            // A four-byte Usage Page carries the page in its low half.
            pages.push((value & 0xFFFF) as u16);
        }
        at += 1 + size;
    }
    pages
}

/// Zeroes `bytes` with writes the compiler may not drop as dead: what a
/// report held is gone from this process once it is decoded.
fn scrub(bytes: &mut [u8]) {
    for byte in bytes.iter_mut() {
        // SAFETY: `byte` is a valid, aligned and exclusive reference to a u8.
        unsafe { std::ptr::write_volatile(byte, 0) };
    }
    compiler_fence(Ordering::SeqCst);
}

/// An open connection to a board's raw HID node, or to anything that speaks
/// like one: a pty or a socket in the tests.
pub struct Link {
    file: File,
    /// Bytes read and not yet a whole report. Room for two, so that a read
    /// always has a whole report's room after what is waiting: hidraw cuts a
    /// report to the buffer it is handed.
    held: [u8; 2 * REPORT_SIZE],
    len: usize,
    /// How the connection ended, once it has: said by every `events` after.
    ended: Option<io::ErrorKind>,
}

impl Link {
    /// Opens the node to read and write, without blocking, and without
    /// becoming its controlling terminal where it is a pty.
    pub fn open(node: &Path) -> io::Result<Link> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC | libc::O_NOCTTY)
            .open(node)?;
        Ok(Link::over(file))
    }

    /// A link over a file already open: the tests hand one end of a socket
    /// pair here. It is set not to block, as `open` opens one.
    pub fn over(file: File) -> Link {
        // SAFETY: fcntl reads and sets the flags of a descriptor this File
        // owns, and touches no memory.
        unsafe {
            let flags = libc::fcntl(file.as_raw_fd(), libc::F_GETFL);
            if flags >= 0 {
                libc::fcntl(file.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK);
            }
        }
        Link { file, held: [0; 2 * REPORT_SIZE], len: 0, ended: None }
    }

    pub fn fd(&self) -> RawFd {
        self.file.as_raw_fd()
    }

    /// Sends one report, behind its report id, in one write.
    pub fn send(&mut self, report: &Report) -> io::Result<()> {
        let mut packet = [0u8; REPORT_SIZE + 1];
        packet[1..].copy_from_slice(report);
        let written = (&self.file).write(&packet)?;
        if written != packet.len() {
            return Err(io::Error::other(format!(
                "the board took {written} of a report's 33 bytes"
            )));
        }
        Ok(())
    }

    /// Every whole report waiting, decoded, onto `out`. Ok with nothing new
    /// where nothing waits; an error where the connection has ended -- an
    /// unplugged board's node, or a closed pty or socket -- once the reports
    /// read before the end are handed over: a board that answers and is
    /// unplugged has still answered.
    pub fn events(&mut self, out: &mut Vec<Event>) -> io::Result<()> {
        if let Some(kind) = self.ended {
            return Err(io::Error::new(kind, "the board's connection ended"));
        }
        let before = out.len();
        loop {
            let read = (&self.file).read(&mut self.held[self.len..]);
            match read {
                Ok(0) => return self.end(io::ErrorKind::UnexpectedEof, out.len() > before),
                Ok(n) => self.len += n,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(()),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return self.end(e.kind(), out.len() > before),
            }
            while self.len >= REPORT_SIZE {
                let mut report = [0u8; REPORT_SIZE];
                report.copy_from_slice(&self.held[..REPORT_SIZE]);
                self.held.copy_within(REPORT_SIZE..self.len, 0);
                self.len -= REPORT_SIZE;
                scrub(&mut self.held[self.len..]);
                out.push(oryx::decode(&report));
                scrub(&mut report);
            }
        }
    }

    /// The connection has ended: said now, or at the next call where this
    /// one handed reports over.
    fn end(&mut self, kind: io::ErrorKind, handed_over: bool) -> io::Result<()> {
        self.ended = Some(kind);
        if handed_over {
            return Ok(());
        }
        Err(io::Error::new(kind, "the board's connection ended"))
    }

    /// Waits until a report may be read, or `deadline`. True when there is
    /// something to read, or the connection has ended -- which the next
    /// `events` says.
    pub fn wait(&self, deadline: Instant) -> bool {
        let left = deadline.saturating_duration_since(Instant::now());
        poll_one(self.fd(), left)
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        let len = self.held.len();
        scrub(&mut self.held[..len]);
    }
}

/// poll(2) on one descriptor for reading, up to `timeout`.
fn poll_one(fd: RawFd, timeout: Duration) -> bool {
    let mut fds = [libc::pollfd { fd, events: libc::POLLIN, revents: 0 }];
    let ms = timeout.as_millis().min(i32::MAX as u128) as libc::c_int;
    // SAFETY: one pollfd and a count of one; poll writes only revents.
    let ready = unsafe { libc::poll(fds.as_mut_ptr(), 1, ms) };
    ready > 0 && fds[0].revents != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::net::UnixStream;

    fn tmpdir(test: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("qs-moonlander-hidraw-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// QMK's raw HID descriptor opens with its usage page and usage.
    const RAW: &[u8] = &[0x06, 0x60, 0xFF, 0x09, 0x61, 0xA1, 0x01, 0x09, 0x62, 0x15, 0x00, 0xC0];
    /// A boot keyboard's, Generic Desktop.
    const KEYBOARD: &[u8] = &[0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x05, 0x07, 0xC0];

    fn entry(root: &Path, name: &str, hid_id: &str, descriptor: &[u8], extra: &str) {
        let device = root.join("sys/class/hidraw").join(name).join("device");
        fs::create_dir_all(&device).unwrap();
        fs::write(device.join("uevent"), format!("DRIVER=hid-generic\nHID_ID={hid_id}\n{extra}"))
            .unwrap();
        fs::write(device.join("report_descriptor"), descriptor).unwrap();
    }

    #[test]
    fn usage_pages_are_read_from_short_long_and_wide_items() {
        assert_eq!(usage_pages(RAW), vec![0xFF60]);
        assert_eq!(usage_pages(KEYBOARD), vec![0x0001, 0x0007]);
        // A long item is stepped over, and a four-byte usage page read.
        let mut long = vec![0xFE, 2, 0x10, 0xAA, 0xBB];
        long.extend_from_slice(&[0x07, 0x60, 0xFF, 0x00, 0x00]);
        assert_eq!(usage_pages(&long), vec![0xFF60]);
        // A Usage (local, tag 0) is not a Usage Page.
        assert!(usage_pages(&[0x09, 0x60]).is_empty());
        // Cut short: what was found before the cut.
        assert_eq!(usage_pages(&[0x05, 0x0C, 0x06, 0x60]), vec![0x000C]);
        assert!(usage_pages(&[]).is_empty());
    }

    #[test]
    fn the_raw_interface_of_a_zsa_keyboard_is_found_and_nothing_else() {
        let root = tmpdir("find");
        entry(&root, "hidraw2", "0003:00003297:00001969", KEYBOARD, "");
        entry(
            &root,
            "hidraw3",
            "0003:00003297:00001969",
            RAW,
            "HID_NAME=ZSA Technology Labs Moonlander Mark I\nHID_UNIQ=xbJpL/q8Rm2a\n",
        );
        // Another vendor's raw HID, a ZSA bootloader, a ZSA board over
        // Bluetooth, and a HID_ID that does not parse.
        entry(&root, "hidraw4", "0003:0000feed:00001307", RAW, "");
        entry(&root, "hidraw5", "0003:00003297:00002003", RAW, "");
        entry(&root, "hidraw6", "0005:00003297:00001978", RAW, "");
        entry(&root, "hidraw7", "usb:3297:1969", RAW, "");
        let found = find(&root);
        assert_eq!(
            found,
            vec![Interface {
                name: "hidraw3".into(),
                node: root.join("dev/hidraw3"),
                pid: 0x1969,
                model: Model::Moonlander,
                label: "Moonlander Mark I".into(),
                serial: Some("xbJpL/q8Rm2a".into()),
            }]
        );
        assert!(find(&tmpdir("find-none")).is_empty(), "no hidraw class at all");
    }

    #[test]
    fn a_board_that_names_nothing_is_named_by_its_model() {
        let root = tmpdir("find-unnamed");
        entry(&root, "hidraw0", "0003:00003297:00001972", RAW, "HID_NAME=\n");
        let found = find(&root);
        assert_eq!((found[0].label.as_str(), found[0].serial.as_deref()), ("Moonlander", None));
        assert_eq!(tidy_label("ZSA Technology Labs\tMoon\nlander"), "Moon lander");
    }

    fn pair() -> (Link, UnixStream) {
        let (ours, board) = UnixStream::pair().unwrap();
        (Link::over(File::from(std::os::fd::OwnedFd::from(ours))), board)
    }

    #[test]
    fn a_report_goes_out_behind_report_id_zero_in_one_write() {
        let (mut link, mut board) = pair();
        link.send(&oryx::set_layer(true, 2)).unwrap();
        let mut got = [0u8; REPORT_SIZE + 1];
        board.read_exact(&mut got).unwrap();
        assert_eq!(&got[..4], &[0, 0x04, 1, 2]);
        assert!(got[4..].iter().all(|&b| b == 0));
    }

    #[test]
    fn reports_split_across_reads_are_whole_events() {
        let (mut link, mut board) = pair();
        let mut layer = [0u8; REPORT_SIZE];
        layer[..3].copy_from_slice(&[0x05, 3, 0xFE]);
        let mut success = [0u8; REPORT_SIZE];
        success[..2].copy_from_slice(&[0x04, 0xFE]);
        let mut events = Vec::new();
        // Nothing waits: no event, no error.
        link.events(&mut events).unwrap();
        assert!(events.is_empty());
        board.write_all(&layer[..10]).unwrap();
        link.events(&mut events).unwrap();
        assert!(events.is_empty(), "a third of a report is no event");
        board.write_all(&layer[10..]).unwrap();
        board.write_all(&success).unwrap();
        board.write_all(&layer[..5]).unwrap();
        link.events(&mut events).unwrap();
        assert_eq!(events, vec![Event::Layer(3), Event::PairingSuccess]);
        assert_eq!(link.len, 5, "the next report's start, kept");
        assert!(link.held[5..].iter().all(|&b| b == 0), "and what was cut from, scrubbed");
    }

    #[test]
    fn a_keystroke_leaves_the_link_as_nothing_and_no_byte_of_it_stays() {
        let (mut link, mut board) = pair();
        let mut key = [0x5Au8; REPORT_SIZE];
        key[..4].copy_from_slice(&[0x06, 0x2B, 0x3F, 0xFE]);
        board.write_all(&key).unwrap();
        board.write_all(&key[..7]).unwrap();
        let mut events = Vec::new();
        link.events(&mut events).unwrap();
        assert_eq!(events, vec![Event::Keystroke]);
        // Seven bytes of the next keystroke wait for the rest of it; nothing
        // of the first is left anywhere in the buffer.
        assert_eq!(link.len, 7);
        assert!(link.held[7..].iter().all(|&b| b == 0));
    }

    #[test]
    fn the_end_of_the_connection_is_an_error() {
        let (mut link, board) = pair();
        drop(board);
        let mut events = Vec::new();
        assert!(
            link.wait(Instant::now() + Duration::from_secs(1)),
            "an ended connection wakes the wait"
        );
        assert!(link.events(&mut events).is_err());
    }

    #[test]
    fn what_was_read_before_the_end_is_handed_over_and_the_end_said_after() {
        let (mut link, mut board) = pair();
        let mut layer = [0u8; REPORT_SIZE];
        layer[..3].copy_from_slice(&[0x05, 1, 0xFE]);
        board.write_all(&layer).unwrap();
        drop(board);
        let mut events = Vec::new();
        assert!(link.events(&mut events).is_ok());
        assert_eq!(events, vec![Event::Layer(1)]);
        assert!(link.events(&mut events).is_err(), "and the end, at the next call");
        assert!(link.events(&mut events).is_err(), "and every call after");
    }

    #[test]
    fn a_wait_with_nothing_to_read_ends_at_its_deadline() {
        let (link, _board) = pair();
        let started = Instant::now();
        assert!(!link.wait(Instant::now() + Duration::from_millis(50)));
        assert!(started.elapsed() >= Duration::from_millis(40));
    }
}
