//! jayos-moonlander-osd's socket: the board's commands, over the one session
//! the daemon keeps with it, for `jayos-moonlander`'s verbs.
//!
//! WHY A SOCKET. Without the daemon each command is a process that opens the
//! board, pairs and closes it -- `jayos-moonlander-osd once` does, as
//! kontroll 2 did, in up to two seconds of handshake a call -- and pairing
//! takes the board's one live session from whoever held it. The daemon is
//! paired already and reads the board's answers anyway, so a command is a
//! line to it and the board's answer back.
//!
//! WHERE, AND WHO. `$XDG_RUNTIME_DIR/jayos-moonlander/board.sock`, resolved as
//! the package's paths resolve the runtime directory (src/support/paths.rs),
//! in a directory made 0700 and refused where it is a link or another
//! account's, the socket itself 0600. Each connection's peer is asked for its
//! uid (SO_PEERCRED), and one that is not this process's is closed unanswered;
//! the client asks the same of the daemon before it says anything. One
//! request a connection: a line, at most `MAX_REQUEST` bytes, and a line of
//! JSON back.
//!
//! THE REQUESTS (contract/runtime.txt names this file for them):
//!
//! ```text
//! status
//! layer <n>                    unset-layer [<n>]
//! color <#rrggbb>|restore      key-color <key>=<#rrggbb> ...
//! status-led <0-5> on|off      status-led restore
//! brightness up|down <steps>   pair
//! ```
//!
//! The answer is `{"ok":true}` for a command done, `{"ok":false,"error":...}`
//! for one the board or the request refused, and `{"ok":false,"fallback":
//! true,"error":...}` where the daemon is not the one to do it -- it reads the
//! board through Keymapp, or has no session with it -- so that the command
//! opens the board itself, through `jayos-moonlander-osd once`. `status` answers
//! `{"ok":true,"transport":...,"state":...}` with what the daemon knows.

use crate::oryx::Rgb;
use crate::session::Command;
use crate::support::paths;
use serde::Serialize;
use std::fs;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

/// The longest request line read.
pub const MAX_REQUEST: usize = 4096;

/// The longest answer the client reads.
const MAX_REPLY: usize = 65_536;

/// How long a client has to send its line. A peer that connects and says
/// nothing holds the daemon's loop for this long and no longer.
const REQUEST_LIMIT: Duration = Duration::from_secs(1);

/// How long the client waits for the answer: a command waits up to two
/// seconds for the board, and 255 brightness steps are 255 writes first.
const REPLY_LIMIT: Duration = Duration::from_secs(8);

/// What a client asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Status,
    /// Run the handshake's pairing again.
    Pair,
    Board(Command),
}

/// The directory the socket is in.
pub fn socket_dir() -> PathBuf {
    paths::runtime_root().join("jayos-moonlander")
}

pub fn socket_path() -> PathBuf {
    socket_dir().join("board.sock")
}

/// A number that is a run of at most `max_digits` digits and no more than
/// `max`, read in base 10 whatever it starts with.
fn number(text: &str, max_digits: usize, max: u32) -> Option<u32> {
    if text.is_empty() || text.len() > max_digits || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<u32>().ok().filter(|n| *n <= max)
}

/// One request line, as the client sends it.
pub fn parse(line: &str) -> Result<Request, String> {
    let words: Vec<&str> = line.split_ascii_whitespace().collect();
    let layer = |w: &str| {
        number(w, 3, u32::from(u8::MAX)).map(|n| n as u8).ok_or_else(|| format!("not a layer: {w}"))
    };
    Ok(match words.as_slice() {
        ["status"] => Request::Status,
        ["pair"] => Request::Pair,
        ["layer", n] => Request::Board(Command::Layer(layer(n)?)),
        ["unset-layer"] => Request::Board(Command::UnsetLayer(None)),
        ["unset-layer", n] => Request::Board(Command::UnsetLayer(Some(layer(n)?))),
        ["color", "restore"] => Request::Board(Command::ColorRestore),
        ["color", hex] => Request::Board(Command::Color(
            Rgb::parse(hex).ok_or_else(|| format!("not a colour: {hex}"))?,
        )),
        ["key-color", pairs @ ..] if !pairs.is_empty() => {
            let mut out = Vec::with_capacity(pairs.len());
            for pair in pairs {
                let (key, hex) =
                    pair.split_once('=').ok_or_else(|| format!("not <key>=<#rrggbb>: {pair}"))?;
                let key = number(key, 3, 999).ok_or_else(|| format!("not a key: {key}"))?;
                let rgb = Rgb::parse(hex).ok_or_else(|| format!("not a colour: {hex}"))?;
                out.push((key as usize, rgb));
            }
            Request::Board(Command::KeyColor(out))
        }
        ["status-led", "restore"] => Request::Board(Command::StatusLedRestore),
        ["status-led", led, state @ ("on" | "off")] => {
            let led = number(led, 2, 99).ok_or_else(|| format!("not a status LED: {led}"))?;
            Request::Board(Command::StatusLed(led as u8, *state == "on"))
        }
        ["brightness", way @ ("up" | "down"), steps] => {
            let steps =
                number(steps, 3, 999).ok_or_else(|| format!("not a number of steps: {steps}"))?;
            Request::Board(Command::Brightness { up: *way == "up", steps })
        }
        _ => return Err(format!("not a request this daemon takes: {}", line.trim())),
    })
}

/// A command done.
pub fn ok() -> String {
    answer_line(&Answer { ok: true, fallback: None, error: None })
}

/// A command refused, by the board or for what was asked.
pub fn refused(why: &str) -> String {
    answer_line(&Answer { ok: false, fallback: None, error: Some(why) })
}

/// A command this daemon is not the one to do: the client goes on to `once`.
pub fn elsewhere(why: &str) -> String {
    answer_line(&Answer { ok: false, fallback: Some(true), error: Some(why) })
}

/// An answer's keys in the order a person reads them, `ok` first: serde_json's
/// `json!` sorts them, and put it last.
#[derive(Serialize)]
struct Answer<'a> {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    fallback: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<&'a str>,
}

fn answer_line(answer: &Answer) -> String {
    serde_json::to_string(answer).unwrap_or_else(|_| r#"{"ok":false}"#.to_string())
}

/// This process's effective uid.
fn euid() -> u32 {
    // SAFETY: geteuid has no preconditions and cannot fail.
    unsafe { libc::geteuid() }
}

/// The uid of the process at the other end of `stream`, as the kernel
/// recorded it when the connection was made.
pub fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
    let mut cred = libc::ucred { pid: 0, uid: u32::MAX, gid: u32::MAX };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: getsockopt writes at most `len` bytes into `cred`, which is a
    // ucred, the type SO_PEERCRED fills, and updates `len`.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast(),
            &mut len,
        )
    };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(cred.uid)
}

/// Whether a peer may talk to this process: only its own account.
pub fn admits(peer: u32, own: u32) -> bool {
    peer == own
}

/// The listening socket.
pub struct Server {
    listener: UnixListener,
    path: PathBuf,
}

impl Server {
    /// Makes `dir` 0700 and the socket in it 0600. A socket there already is
    /// taken over where nothing answers on it -- one a daemon that was killed
    /// left -- and left alone where something does: a second daemon would
    /// pair the board twice and answer half the commands.
    pub fn bind(dir: &Path) -> io::Result<Server> {
        match fs::DirBuilder::new().mode(0o700).create(dir) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        let meta = fs::symlink_metadata(dir)?;
        if !meta.is_dir() || meta.uid() != euid() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{} is not a directory of this account's", dir.display()),
            ));
        }
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
        let path = dir.join("board.sock");
        if let Ok(meta) = fs::symlink_metadata(&path) {
            if !meta.file_type().is_socket() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("{} is there and is not a socket", path.display()),
                ));
            }
            if UnixStream::connect(&path).is_ok() {
                return Err(io::Error::new(
                    io::ErrorKind::AddrInUse,
                    format!("another daemon answers at {}", path.display()),
                ));
            }
            fs::remove_file(&path)?;
        }
        let listener = UnixListener::bind(&path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        Ok(Server { listener, path })
    }

    pub fn fd(&self) -> RawFd {
        self.listener.as_raw_fd()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The next waiting connection from this account, if any; one from
    /// another is closed unanswered and the next looked at.
    pub fn accept(&self) -> Option<UnixStream> {
        loop {
            let (stream, _) = self.listener.accept().ok()?;
            match peer_uid(&stream) {
                Ok(uid) if admits(uid, euid()) => {
                    let _ = stream.set_nonblocking(false);
                    return Some(stream);
                }
                _ => drop(stream),
            }
        }
    }
}

/// One request line from a client, within `REQUEST_LIMIT`.
pub fn read_request(stream: &mut UnixStream) -> Result<String, String> {
    stream.set_read_timeout(Some(REQUEST_LIMIT)).map_err(|e| e.to_string())?;
    read_line(stream, MAX_REQUEST).map_err(|e| format!("no request read: {e}"))
}

/// One answer to a client; a client that has gone is no error of the daemon's.
pub fn answer(stream: &mut UnixStream, reply: &str) {
    let _ = stream.set_write_timeout(Some(REQUEST_LIMIT));
    let _ = stream.write_all(format!("{reply}\n").as_bytes());
}

/// Bytes up to a newline, at most `max`, as text.
fn read_line(stream: &mut UnixStream, max: usize) -> io::Result<String> {
    let mut line = Vec::new();
    let mut byte = [0u8; 256];
    loop {
        let n = stream.read(&mut byte)?;
        if n == 0 {
            break;
        }
        line.extend_from_slice(&byte[..n]);
        if let Some(end) = line.iter().position(|&b| b == b'\n') {
            line.truncate(end);
            break;
        }
        if line.len() > max {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("longer than {max} bytes"),
            ));
        }
    }
    String::from_utf8(line).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "not text"))
}

/// The client: `jayos-moonlander-osd ask <request...>`. Prints the daemon's
/// answer. Exit 0 when the command was done, 1 when it was refused, 3 when
/// the daemon is not the one to do it or none answers, which the command
/// takes as "open the board itself", and 2 for nothing asked.
pub fn ask(words: &[String]) -> ExitCode {
    let line = words.join(" ");
    if line.trim().is_empty() || line.len() > MAX_REQUEST || line.contains('\n') {
        eprintln!(
            "usage: jayos-moonlander-osd ask <request>, one line (src/control.rs lists them)"
        );
        return ExitCode::from(2);
    }
    match ask_at(&socket_path(), &line) {
        Ok(reply) => {
            println!("{reply}");
            ExitCode::from(exit_for(&reply))
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::from(3)
        }
    }
}

/// The client's exit status for an answer: 0 done, 3 elsewhere, 1 refused.
fn exit_for(reply: &str) -> u8 {
    let answer: serde_json::Value = serde_json::from_str(reply).unwrap_or_default();
    if answer["ok"] == serde_json::Value::Bool(true) {
        0
    } else if answer["fallback"] == serde_json::Value::Bool(true) {
        3
    } else {
        1
    }
}

/// One request to the socket at `path`, and its answer; or why there is
/// none: nothing listening, a server of another account, which is never told
/// the request, or one that hung up or said nothing in time.
fn ask_at(path: &Path, line: &str) -> Result<String, String> {
    let mut stream = UnixStream::connect(path)
        .map_err(|e| format!("no jayos-moonlander-osd answers at {}: {e}", path.display()))?;
    match peer_uid(&stream) {
        Ok(uid) if admits(uid, euid()) => {}
        _ => {
            return Err(format!(
                "{} is served by another account, so it is not asked",
                path.display()
            ))
        }
    }
    let sent = stream
        .set_write_timeout(Some(REQUEST_LIMIT))
        .and_then(|_| stream.write_all(format!("{line}\n").as_bytes()))
        .and_then(|_| stream.set_read_timeout(Some(REPLY_LIMIT)));
    match sent.and_then(|_| read_line(&mut stream, MAX_REPLY)) {
        Ok(reply) if !reply.is_empty() => Ok(reply),
        Ok(_) => Err("jayos-moonlander-osd closed the connection without answering".to_string()),
        Err(e) => Err(format!("jayos-moonlander-osd did not answer: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(test: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("qs-moonlander-control-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn every_request_parses_and_anything_else_is_refused() {
        let b = |c: Command| Ok(Request::Board(c));
        assert_eq!(parse("status"), Ok(Request::Status));
        assert_eq!(parse("pair"), Ok(Request::Pair));
        assert_eq!(parse("layer 2"), b(Command::Layer(2)));
        assert_eq!(parse("layer 007"), b(Command::Layer(7)), "base 10, whatever it starts with");
        assert_eq!(parse("unset-layer"), b(Command::UnsetLayer(None)));
        assert_eq!(parse("unset-layer 3"), b(Command::UnsetLayer(Some(3))));
        assert_eq!(parse("color restore"), b(Command::ColorRestore));
        assert_eq!(parse("color #89b4fa"), b(Command::Color(Rgb(0x89, 0xb4, 0xfa))));
        assert_eq!(
            parse("key-color 1=#ff0000 71=00ff00"),
            b(Command::KeyColor(vec![(1, Rgb(0xff, 0, 0)), (71, Rgb(0, 0xff, 0))]))
        );
        assert_eq!(parse("status-led 2 on"), b(Command::StatusLed(2, true)));
        assert_eq!(parse("status-led 5 off"), b(Command::StatusLed(5, false)));
        assert_eq!(parse("status-led restore"), b(Command::StatusLedRestore));
        assert_eq!(parse("brightness up 3"), b(Command::Brightness { up: true, steps: 3 }));
        assert_eq!(parse("brightness down 255"), b(Command::Brightness { up: false, steps: 255 }));
        for bad in [
            "",
            "layer",
            "layer -1",
            "layer 256",
            "layer two",
            "layer 1 2",
            "color",
            "color #12345",
            "key-color",
            "key-color 1",
            "key-color 1=#12345g",
            "key-color x=#ff0000",
            "status-led 1",
            "status-led 1 dim",
            "brightness sideways 1",
            "brightness up",
            "brightness up 1000",
            "reset",
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_answers_are_one_line_of_json() {
        assert_eq!(ok(), r#"{"ok":true}"#);
        assert_eq!(refused("no"), r#"{"ok":false,"error":"no"}"#, "ok first, as a person reads it");
        assert_eq!(elsewhere("no"), r#"{"ok":false,"fallback":true,"error":"no"}"#);
        let refused: serde_json::Value =
            serde_json::from_str(&refused("no \"such\" layer\n")).unwrap();
        assert_eq!(refused["error"], "no \"such\" layer\n");
        assert_eq!(refused["ok"], false);
        assert!(refused.get("fallback").is_none());
        let elsewhere: serde_json::Value =
            serde_json::from_str(&elsewhere("Keymapp reads it")).unwrap();
        assert_eq!(elsewhere["fallback"], true);
        assert!(!super::refused("a\nb").contains('\n'));
    }

    #[test]
    fn only_this_account_is_admitted() {
        assert!(admits(1000, 1000));
        assert!(!admits(0, 1000), "not even root's");
        assert!(!admits(1001, 1000));
        let (a, _b) = UnixStream::pair().unwrap();
        assert_eq!(peer_uid(&a).unwrap(), euid(), "a pair's peer is this process");
    }

    /// Waits until nothing answers at `path`, a listener just dropped. The
    /// tests run side by side, and a child another test forked while the
    /// listener was open holds a copy of it until its exec closes it; the
    /// daemon binds once, and never meets this.
    fn until_dead(path: &Path) {
        let until = std::time::Instant::now() + Duration::from_secs(2);
        while UnixStream::connect(path).is_ok() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn the_socket_is_0600_in_a_0700_directory() {
        let dir = tmpdir("modes").join("jayos-moonlander");
        let server = Server::bind(&dir).unwrap();
        let mode = |p: &Path| fs::symlink_metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(server.path()), 0o600);
        // A directory left wider is narrowed.
        let path = server.path().to_path_buf();
        drop(server);
        until_dead(&path);
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        let _server = Server::bind(&dir).unwrap();
        assert_eq!(mode(&dir), 0o700);
    }

    #[test]
    fn a_link_in_the_directorys_place_is_refused() {
        let base = tmpdir("link");
        let elsewhere = base.join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, base.join("jayos-moonlander")).unwrap();
        assert!(Server::bind(&base.join("jayos-moonlander")).is_err());
        assert!(
            fs::read_dir(&elsewhere).unwrap().next().is_none(),
            "nothing made through the link"
        );
    }

    #[test]
    fn a_dead_socket_is_taken_over_and_a_live_one_left_alone() {
        let dir = tmpdir("stale").join("jayos-moonlander");
        let first = Server::bind(&dir).unwrap();
        assert!(Server::bind(&dir).is_err(), "something answers there");
        let path = first.path().to_path_buf();
        drop(first);
        until_dead(&path);
        assert!(Server::bind(&dir).is_ok(), "what a killed daemon left");
        let plain = tmpdir("plain").join("jayos-moonlander");
        fs::create_dir_all(&plain).unwrap();
        fs::write(plain.join("board.sock"), "not a socket").unwrap();
        assert!(Server::bind(&plain).is_err());
        assert_eq!(fs::read_to_string(plain.join("board.sock")).unwrap(), "not a socket");
    }

    #[test]
    fn a_request_round_trips_and_a_long_one_is_refused() {
        let dir = tmpdir("round").join("jayos-moonlander");
        let server = Server::bind(&dir).unwrap();
        let mut client = UnixStream::connect(server.path()).unwrap();
        client.write_all(b"layer 2\n").unwrap();
        let mut stream = loop {
            if let Some(s) = server.accept() {
                break s;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(read_request(&mut stream), Ok("layer 2".to_string()));
        answer(&mut stream, &ok());
        assert_eq!(read_line(&mut client, MAX_REPLY).unwrap(), r#"{"ok":true}"#);

        let mut long = UnixStream::connect(server.path()).unwrap();
        long.write_all(&vec![b'a'; MAX_REQUEST + 300]).unwrap();
        let mut stream = loop {
            if let Some(s) = server.accept() {
                break s;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(read_request(&mut stream).is_err());

        // A client that says nothing holds the read for its limit, no longer.
        let _quiet = UnixStream::connect(server.path()).unwrap();
        let mut stream = loop {
            if let Some(s) = server.accept() {
                break s;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let started = std::time::Instant::now();
        assert!(read_request(&mut stream).is_err());
        assert!(started.elapsed() < REQUEST_LIMIT + Duration::from_millis(500));
    }

    #[test]
    fn the_clients_status_is_the_answers() {
        assert_eq!(exit_for(&ok()), 0);
        assert_eq!(exit_for(&refused("no")), 1);
        assert_eq!(exit_for(&elsewhere("Keymapp's")), 3);
        assert_eq!(exit_for("not json"), 1);
        let missing = tmpdir("nobody").join("board.sock");
        assert!(ask_at(&missing, "status")
            .unwrap_err()
            .starts_with("no jayos-moonlander-osd answers at"));
    }

    /// Whether this run can play another account: root, with setpriv and
    /// python3 to connect or listen as uid 65534. Said where it cannot, since
    /// cargo counts no skip.
    fn as_nobody() -> bool {
        let found = |p: &str| {
            std::process::Command::new("sh")
                .args(["-c", &format!("command -v {p}")])
                .output()
                .is_ok_and(|o| o.status.success())
        };
        if euid() != 0 || !found("setpriv") || !found("python3") {
            eprintln!("skip another account's peer not exercised: needs root, setpriv and python3");
            return false;
        }
        true
    }

    fn nobody(script: &str, arg: &Path) -> std::process::Child {
        std::process::Command::new("setpriv")
            .args([
                "--reuid=65534",
                "--regid=65534",
                "--clear-groups",
                "python3",
                "-I",
                "-c",
                script,
            ])
            .arg(arg)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap()
    }

    #[test]
    fn a_client_of_another_account_is_closed_unanswered() {
        if !as_nobody() {
            return;
        }
        let base = tmpdir("peer");
        let dir = base.join("jayos-moonlander");
        let server = Server::bind(&dir).unwrap();
        // The test opens the way the daemon keeps shut, so that the other
        // account reaches the socket at all and only the uid stands between.
        for (path, mode) in [(&base, 0o755), (&dir, 0o755), (&server.path().to_path_buf(), 0o666)] {
            fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        }
        // Connected, it sends a request and says how much came back: 0 for a
        // close, or for the reset that closing on an unread request gives.
        let script = "import socket, sys\ns = socket.socket(socket.AF_UNIX)\ns.connect(sys.argv[1])\nprint('connected', flush=True)\ns.sendall(b'status\\n')\ns.settimeout(3)\ntry:\n    n = len(s.recv(4096))\nexcept OSError:\n    n = 0\nprint(n)";
        let child = nobody(script, server.path());
        let until = std::time::Instant::now() + Duration::from_secs(2);
        while std::time::Instant::now() < until {
            assert!(server.accept().is_none(), "another account's connection was handed over");
            std::thread::sleep(Duration::from_millis(20));
        }
        let out = child.wait_with_output().unwrap();
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            "connected\n0",
            "it was closed with nothing said"
        );
    }

    #[test]
    fn a_server_of_another_account_is_not_told_the_request() {
        if !as_nobody() {
            return;
        }
        let base = tmpdir("impostor");
        fs::set_permissions(&base, fs::Permissions::from_mode(0o777)).unwrap();
        let path = base.join("board.sock");
        // It writes down whatever it is told, and answers as a daemon would.
        let script = "import os, socket, sys\np = sys.argv[1]\ns = socket.socket(socket.AF_UNIX)\ns.bind(p)\nos.chmod(p, 0o666)\ns.listen(1)\nprint('ready', flush=True)\nc, _ = s.accept()\nc.settimeout(2)\ntry:\n    d = c.recv(4096)\nexcept OSError:\n    d = b''\nprint(repr(d) if d else 'nothing', flush=True)\nc.sendall(b'{\"ok\":true}\\n')";
        let mut child = nobody(script, &path);
        let mut stdout = child.stdout.take().unwrap();
        let mut ready = [0u8; 6];
        stdout.read_exact(&mut ready).unwrap();
        let asked = ask_at(&path, "layer 2");
        assert!(asked.unwrap_err().contains("served by another account"));
        let mut told = String::new();
        stdout.read_to_string(&mut told).unwrap();
        let _ = child.wait();
        assert_eq!(told.trim(), "nothing", "the request reached another account");
    }
}
