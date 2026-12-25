//! A session with the board over its own connection: the handshake, pairing
//! again, what the board's events say about its layer, and the commands this
//! package sends it.
//!
//! The session is a state machine fed events and the time, and it answers
//! with the reports to send: no I/O of its own, so a test can play the board
//! step by step. `run` is the one piece that talks, over an `hidraw::Link`.
//!
//! THE HANDSHAKE (src/oryx.rs has where each step was read). GET_FW_VERSION;
//! on its answer, PAIRING_INIT and GET_PROTOCOL_VERSION; ready once the board
//! has said its serial, paired, and said its protocol version or that it has
//! no such command -- within `HANDSHAKE`, as kontroll 2 waits. A board that
//! paired and said nothing of its protocol by then is ready too, and only
//! listened to: commands want protocol 4 (`oryx::MIN_COMMAND_PROTOCOL`).
//! A LAYER event before the session is ready is the one the module firmware25
//! builds sends at pairing, and is the layer the board is on; one after is a
//! change. firmware23 and 24 send none at pairing, and the layer is then not
//! known until the board's next change.
//!
//! PAIRING AGAIN. After the machine sleeps the board may have reset, or its
//! pairing lapsed -- the firmware drops it when a report it sends goes
//! unread -- and nothing says so. `pair_again` runs the handshake's second
//! half once more; jayos-moonlander-osd calls it when the clocks say the
//! machine slept (`SleepWatch`), and when asked to on its socket. Before each
//! SET_LAYER, which the board ignores while unpaired, a PAIRING_INIT goes
//! first: kontroll 2 pairs before every command it sends, and so does this,
//! for the one command that needs it.
//!
//! COMMANDS go out as kontroll 2 sends them, with GET_PROTOCOL_VERSION after
//! them as a barrier: the board answers in order, so its answer to that says
//! every command before it was taken, and an error the board sent before it
//! is the commands' error.

use crate::hidraw::Link;
use crate::oryx::{self, Event, Firmware, Model, Report, Rgb};
use std::time::{Duration, Instant};

/// How long the board has to answer the handshake, or a command's barrier:
/// kontroll 2's answer timeout.
pub const HANDSHAKE: Duration = Duration::from_secs(2);

/// The most index-and-colour pairs one key-colour command carries: every key
/// of the largest board, with room to spare.
pub const MAX_KEY_COLORS: usize = 128;

/// Why a session ended before it was ready.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// Nothing answered the handshake.
    NoAnswer,
    /// The board answered with a serial no Oryx build has: firmware that is
    /// not Oryx's, which this package sends nothing more to.
    NotOryx,
    /// The board answered and did not pair.
    NotPaired,
}

/// What one event or tick changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Happened {
    Nothing,
    /// The handshake is done.
    Ready,
    /// The board moved to a layer, after the handshake.
    Layer(u8),
    Failed(Failure),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub firmware: Option<Firmware>,
    /// Whether the board answered GET_FW_VERSION at all.
    answered: bool,
    pub protocol: Option<u8>,
    /// Whether the board answered GET_PROTOCOL_VERSION, or said it has none.
    protocol_done: bool,
    pub paired: bool,
    /// The board's highest layer, where it has said one.
    pub layer: Option<u8>,
    ready: bool,
    deadline: Option<Instant>,
    failed: Option<Failure>,
}

impl Session {
    /// A new session, and the handshake's first report.
    pub fn start(now: Instant) -> (Session, Vec<Report>) {
        let session = Session {
            firmware: None,
            answered: false,
            protocol: None,
            protocol_done: false,
            paired: false,
            layer: None,
            ready: false,
            deadline: Some(now + HANDSHAKE),
            failed: None,
        };
        (session, vec![oryx::get_firmware_version()])
    }

    pub fn ready(&self) -> bool {
        self.ready
    }

    pub fn failed(&self) -> Option<Failure> {
        self.failed
    }

    /// When the handshake gives up, while it runs.
    pub fn deadline(&self) -> Option<Instant> {
        if self.ready || self.failed.is_some() {
            None
        } else {
            self.deadline
        }
    }

    /// One event from the board: the reports it calls for, and what changed.
    /// A keystroke changes nothing and calls for nothing.
    pub fn feed(&mut self, event: &Event) -> (Vec<Report>, Happened) {
        if self.failed.is_some() {
            return (Vec::new(), Happened::Nothing);
        }
        match event {
            Event::Keystroke
            | Event::SmartLayer
            | Event::Unknown(_)
            | Event::RgbControl(_)
            | Event::StatusLedControl(_) => (Vec::new(), Happened::Nothing),
            Event::Firmware(answer) if !self.answered => {
                self.answered = true;
                match answer {
                    Some(firmware) => {
                        self.firmware = Some(firmware.clone());
                        (
                            vec![oryx::pairing_init(), oryx::get_protocol_version()],
                            Happened::Nothing,
                        )
                    }
                    None => (Vec::new(), self.fail(Failure::NotOryx)),
                }
            }
            // Another program's question, answered to every reader of the node.
            Event::Firmware(_) => (Vec::new(), Happened::Nothing),
            Event::PairingCode(code) if !self.ready && self.answered => {
                (vec![oryx::pairing_validate(*code)], Happened::Nothing)
            }
            Event::PairingCode(_) => (Vec::new(), Happened::Nothing),
            Event::PairingSuccess => {
                self.paired = true;
                (Vec::new(), self.check_ready())
            }
            Event::PairingFailed => {
                self.paired = false;
                (Vec::new(), self.fail(Failure::NotPaired))
            }
            Event::Layer(layer) => {
                self.layer = Some(*layer);
                let happened = if self.ready { Happened::Layer(*layer) } else { Happened::Nothing };
                (Vec::new(), happened)
            }
            Event::ProtocolVersion(version) if !self.ready && self.answered => {
                self.protocol = Some(*version);
                self.protocol_done = true;
                (Vec::new(), self.check_ready())
            }
            Event::ProtocolVersion(_) => (Vec::new(), Happened::Nothing),
            Event::Error(oryx::ERR_UNKNOWN_COMMAND)
                if !self.ready && self.answered && !self.protocol_done =>
            {
                // Firmware with no protocol version command, which answers it
                // as a command it does not know.
                self.protocol_done = true;
                (Vec::new(), self.check_ready())
            }
            Event::Error(_) => (Vec::new(), Happened::Nothing),
        }
    }

    /// The handshake's deadline, checked: a board that paired and has not
    /// said its protocol is ready, one that did not answer or pair has failed.
    pub fn tick(&mut self, now: Instant) -> Happened {
        match self.deadline() {
            Some(deadline) if now >= deadline => {
                if self.answered && self.paired {
                    self.ready = true;
                    Happened::Ready
                } else if self.answered {
                    self.fail(Failure::NotPaired)
                } else {
                    self.fail(Failure::NoAnswer)
                }
            }
            _ => Happened::Nothing,
        }
    }

    /// The handshake again, from pairing, for a board that may have reset or
    /// let its pairing go: after the machine slept, or when asked. A board
    /// that never said its serial starts from the beginning.
    pub fn pair_again(&mut self, now: Instant) -> Vec<Report> {
        let reports = if self.answered && self.firmware.is_some() {
            vec![oryx::pairing_init(), oryx::get_protocol_version()]
        } else {
            self.answered = false;
            vec![oryx::get_firmware_version()]
        };
        self.paired = false;
        self.protocol_done = false;
        self.ready = false;
        self.failed = None;
        self.deadline = Some(now + HANDSHAKE);
        reports
    }

    /// Whether a command may be sent, or why not.
    pub fn can_command(&self) -> Result<(), String> {
        if !self.ready {
            return Err("the board is not paired with this package's connection yet".to_string());
        }
        match self.protocol {
            Some(version) if version >= oryx::MIN_COMMAND_PROTOCOL => Ok(()),
            Some(version) => Err(format!(
                "the board's firmware speaks protocol {version}, older than the {} this package drives: flash it again from Oryx",
                oryx::MIN_COMMAND_PROTOCOL
            )),
            None => Err(format!(
                "the board's firmware does not say its protocol, so it is older than the {} this package drives: flash it again from Oryx",
                oryx::MIN_COMMAND_PROTOCOL
            )),
        }
    }

    fn check_ready(&mut self) -> Happened {
        if !self.ready && self.answered && self.paired && self.protocol_done {
            self.ready = true;
            Happened::Ready
        } else {
            Happened::Nothing
        }
    }

    fn fail(&mut self, failure: Failure) -> Happened {
        self.ready = false;
        self.failed = Some(failure);
        Happened::Failed(failure)
    }
}

/// What a command asks of the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `layer_move`: that layer alone.
    Layer(u8),
    /// `layer_off`: the layer named, or the one the board is on, and the
    /// layer below it back. With neither known, the base layer, as `layer 0`.
    UnsetLayer(Option<u8>),
    /// Every key one colour, until restored.
    Color(Rgb),
    /// The layout's own lighting back, per-key colours included.
    ColorRestore,
    /// Keys by Oryx's key index, each its colour.
    KeyColor(Vec<(usize, Rgb)>),
    /// A status LED, 0 to 5, on or off; the host holds all six from then.
    StatusLed(u8, bool),
    /// All six off, then handed back to the firmware's layer display.
    StatusLedRestore,
    /// Brightness steps, 1 to 255.
    Brightness { up: bool, steps: u32 },
}

/// The reports a command is, for `model`, whose layer the session says is
/// `layer`; or why it cannot be sent. Every bound the firmware does not keep
/// is kept here.
pub fn reports_for(
    command: &Command,
    model: Model,
    layer: Option<u8>,
) -> Result<Vec<Report>, String> {
    let layer_named = |n: u8| {
        if n > oryx::MAX_LAYER {
            Err(format!(
                "there is no layer {n}: a board has layers 0 to {} at most",
                oryx::MAX_LAYER
            ))
        } else {
            Ok(n)
        }
    };
    Ok(match command {
        Command::Layer(n) => vec![oryx::pairing_init(), oryx::set_layer(true, layer_named(*n)?)],
        Command::UnsetLayer(Some(n)) => {
            vec![oryx::pairing_init(), oryx::set_layer(false, layer_named(*n)?)]
        }
        Command::UnsetLayer(None) => match layer {
            Some(on) => vec![oryx::pairing_init(), oryx::set_layer(false, on)],
            None => vec![oryx::pairing_init(), oryx::set_layer(true, 0)],
        },
        Command::Color(rgb) => vec![oryx::set_rgb_all(*rgb)],
        Command::ColorRestore => vec![oryx::rgb_control(false)],
        Command::KeyColor(pairs) => {
            if pairs.is_empty() {
                return Err("no key named: key-color <key>=<#rrggbb> ...".to_string());
            }
            if pairs.len() > MAX_KEY_COLORS {
                return Err(format!(
                    "{} keys at once is more than the {MAX_KEY_COLORS} one command takes",
                    pairs.len()
                ));
            }
            let mut out = Vec::with_capacity(pairs.len());
            for (key, rgb) in pairs {
                let led = model.led(*key).ok_or_else(|| match model.keys() {
                    0 => format!("this package does not know the {}'s key lights", model.name()),
                    keys => format!(
                        "there is no key {key}: the {} has keys 0 to {}",
                        model.name(),
                        keys - 1
                    ),
                })?;
                out.push(oryx::set_rgb_led(led, *rgb));
            }
            out
        }
        Command::StatusLed(led, on) => {
            if *led >= oryx::STATUS_LEDS {
                return Err(format!(
                    "there is no status LED {led}: they are 0 to {}",
                    oryx::STATUS_LEDS - 1
                ));
            }
            vec![oryx::set_status_led(*led, *on)]
        }
        Command::StatusLedRestore => {
            // Off first: firmware23 and 24 hand the LEDs back as the host
            // left them, and the firmware draws its own display only at the
            // next layer change, so a light this package turned on would
            // stay on over a display that no longer means it.
            let mut out: Vec<Report> =
                (0..oryx::STATUS_LEDS).map(|led| oryx::set_status_led(led, false)).collect();
            out.push(oryx::status_led_control(false));
            out
        }
        Command::Brightness { up, steps } => {
            if !(1..=oryx::MAX_BRIGHTNESS_STEPS).contains(steps) {
                return Err(format!("steps must be 1 to {}", oryx::MAX_BRIGHTNESS_STEPS));
            }
            vec![oryx::update_brightness(*up); *steps as usize]
        }
    })
}

/// Sends a command over `link` and waits for the barrier, feeding the session
/// every event that comes back meanwhile -- a layer change the command made
/// among them -- and dropping keystrokes as everywhere else.
pub fn run(
    link: &mut Link,
    session: &mut Session,
    model: Model,
    command: &Command,
) -> Result<(), String> {
    session.can_command()?;
    let mut reports = reports_for(command, model, session.layer)?;
    reports.push(oryx::get_protocol_version());
    for report in &reports {
        link.send(report).map_err(|e| format!("could not reach the board: {e}"))?;
    }
    let deadline = Instant::now() + HANDSHAKE;
    let mut first_error = None;
    let mut events = Vec::new();
    loop {
        if !link.wait(deadline) {
            return Err("the board did not answer".to_string());
        }
        events.clear();
        link.events(&mut events).map_err(|e| format!("the board's connection ended: {e}"))?;
        let mut done = false;
        for event in &events {
            match event {
                Event::ProtocolVersion(_) if !done => done = true,
                Event::Error(code) if !done => {
                    first_error.get_or_insert(*code);
                }
                other => {
                    session.feed(other);
                }
            }
        }
        if done {
            return match first_error {
                Some(code) => Err(oryx::error_words(code)),
                None => Ok(()),
            };
        }
    }
}

/// The whole handshake over `link`, from the first report to a ready
/// session, within `HANDSHAKE`: a connection made for one command and closed
/// after it, as `jayos-moonlander-osd once` makes one where no daemon holds
/// the board. Every event is fed to the session as the daemon feeds it, the
/// reports it calls for sent, and keystrokes dropped as everywhere else.
/// `words` says a failed handshake in words, which the caller knows how to
/// say -- whether Keymapp is running is its to ask.
pub fn pair(
    link: &mut Link,
    now: Instant,
    words: impl Fn(Failure) -> String,
) -> Result<Session, String> {
    let (mut session, first) = Session::start(now);
    let reach = |e: std::io::Error| format!("could not reach the board: {e}");
    for report in &first {
        link.send(report).map_err(reach)?;
    }
    let mut events = Vec::new();
    loop {
        if let Some(failure) = session.failed() {
            return Err(words(failure));
        }
        if session.ready() {
            return Ok(session);
        }
        let Some(deadline) = session.deadline() else {
            return Err(words(Failure::NoAnswer));
        };
        if link.wait(deadline) {
            events.clear();
            link.events(&mut events).map_err(|e| format!("the board's connection ended: {e}"))?;
            for event in &events {
                let (replies, _) = session.feed(event);
                for report in &replies {
                    link.send(report).map_err(reach)?;
                }
            }
        }
        session.tick(Instant::now());
    }
}

/// When the machine slept: CLOCK_BOOTTIME counts a suspend and
/// CLOCK_MONOTONIC does not, so the first running ahead of the second between
/// two looks is time the machine spent asleep.
#[derive(Debug, Clone, Copy)]
pub struct SleepWatch {
    monotonic: Duration,
    boottime: Duration,
}

/// How far the boot clock must run ahead before it counts as a sleep: the
/// two clocks are read one after the other, and a loaded machine can be
/// descheduled between them.
pub const SLEPT: Duration = Duration::from_secs(2);

impl SleepWatch {
    pub fn new((monotonic, boottime): (Duration, Duration)) -> SleepWatch {
        SleepWatch { monotonic, boottime }
    }

    /// Whether the machine slept since the last look.
    pub fn slept(&mut self, (monotonic, boottime): (Duration, Duration)) -> bool {
        let ran = monotonic.saturating_sub(self.monotonic);
        let counted = boottime.saturating_sub(self.boottime);
        self.monotonic = monotonic;
        self.boottime = boottime;
        counted > ran + SLEPT
    }
}

/// The two clocks, now.
pub fn clocks() -> (Duration, Duration) {
    fn read(clock: libc::clockid_t) -> Duration {
        let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: clock_gettime writes one timespec through a valid pointer.
        let ok = unsafe { libc::clock_gettime(clock, &mut ts) } == 0;
        if !ok {
            return Duration::ZERO;
        }
        Duration::new(u64::try_from(ts.tv_sec).unwrap_or(0), u32::try_from(ts.tv_nsec).unwrap_or(0))
    }
    (read(libc::CLOCK_MONOTONIC), read(libc::CLOCK_BOOTTIME))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oryx::REPORT_SIZE;
    use std::fs::File;
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;

    fn firmware() -> Event {
        Event::Firmware(Some(Firmware { layout: "xbJpL".into(), revision: "q8Rm2a".into() }))
    }

    fn codes(reports: &[Report]) -> Vec<u8> {
        reports.iter().map(|r| r[0]).collect()
    }

    /// The handshake of the module firmware25 builds: serial, pairing with
    /// the layer after it, protocol 6.
    fn ready_session(now: Instant) -> Session {
        let (mut s, _) = Session::start(now);
        s.feed(&firmware());
        s.feed(&Event::PairingSuccess);
        s.feed(&Event::Layer(2));
        assert_eq!(s.feed(&Event::ProtocolVersion(6)).1, Happened::Ready);
        s
    }

    #[test]
    fn the_handshake_asks_the_serial_then_pairs_and_asks_the_protocol() {
        let t = Instant::now();
        let (mut s, first) = Session::start(t);
        assert_eq!(codes(&first), vec![0x00]);
        let (sent, happened) = s.feed(&firmware());
        assert_eq!(codes(&sent), vec![0x01, 0xFE]);
        assert_eq!(sent[0][1..7], [0; 6], "pairing sends six zero bytes");
        assert_eq!(happened, Happened::Nothing);
        assert_eq!(s.feed(&Event::PairingSuccess).1, Happened::Nothing);
        // The layer at pairing is the board's, not a change.
        assert_eq!(s.feed(&Event::Layer(2)).1, Happened::Nothing);
        assert_eq!(s.feed(&Event::ProtocolVersion(6)).1, Happened::Ready);
        assert_eq!((s.protocol, s.layer, s.paired), (Some(6), Some(2), true));
        assert_eq!(s.firmware.as_ref().unwrap().to_string(), "xbJpL/q8Rm2a");
        assert_eq!(s.deadline(), None);
        assert!(s.can_command().is_ok());
        // After it, a layer is a change.
        assert_eq!(s.feed(&Event::Layer(0)).1, Happened::Layer(0));
    }

    #[test]
    fn firmware_that_says_no_layer_at_pairing_is_ready_with_none() {
        let (mut s, _) = Session::start(Instant::now());
        s.feed(&firmware());
        s.feed(&Event::PairingSuccess);
        assert_eq!(s.feed(&Event::ProtocolVersion(4)).1, Happened::Ready);
        assert_eq!(s.layer, None, "firmware23 and 24 say the layer only when it changes");
        assert_eq!(s.feed(&Event::Layer(1)).1, Happened::Layer(1));
    }

    #[test]
    fn keystrokes_during_and_after_the_handshake_change_nothing() {
        let t = Instant::now();
        let mut with = Session::start(t).0;
        let mut without = Session::start(t).0;
        for event in [
            firmware(),
            Event::PairingSuccess,
            Event::Layer(2),
            Event::ProtocolVersion(6),
            Event::Layer(3),
        ] {
            let (sent, happened) = with.feed(&Event::Keystroke);
            assert!(sent.is_empty() && happened == Happened::Nothing);
            assert_eq!(with.feed(&event), without.feed(&event));
            assert_eq!(with.feed(&Event::Keystroke), (Vec::new(), Happened::Nothing));
            assert_eq!(with, without, "a keystroke left a trace after {event:?}");
        }
    }

    #[test]
    fn old_firmwares_pairing_code_is_handed_back() {
        let (mut s, _) = Session::start(Instant::now());
        s.feed(&firmware());
        let (sent, _) = s.feed(&Event::PairingCode([1, 2, 3, 4, 5, 6]));
        assert_eq!(sent.len(), 1);
        assert_eq!(&sent[0][..7], &[0x02, 1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn a_board_with_no_protocol_command_is_ready_and_only_listened_to() {
        let (mut s, _) = Session::start(Instant::now());
        s.feed(&firmware());
        s.feed(&Event::PairingSuccess);
        assert_eq!(s.feed(&Event::Error(oryx::ERR_UNKNOWN_COMMAND)).1, Happened::Ready);
        assert_eq!(s.protocol, None);
        assert!(s.can_command().unwrap_err().contains("does not say its protocol"));
        let mut old = ready_session(Instant::now());
        old.protocol = Some(3);
        assert!(old.can_command().unwrap_err().contains("protocol 3"));
    }

    #[test]
    fn the_deadline_fails_a_silent_board_and_readies_a_paired_one() {
        let t = Instant::now();
        let (mut silent, _) = Session::start(t);
        assert_eq!(silent.tick(t + HANDSHAKE / 2), Happened::Nothing);
        assert_eq!(silent.tick(t + HANDSHAKE), Happened::Failed(Failure::NoAnswer));
        let (mut unpaired, _) = Session::start(t);
        unpaired.feed(&firmware());
        assert_eq!(unpaired.tick(t + HANDSHAKE), Happened::Failed(Failure::NotPaired));
        let (mut quiet, _) = Session::start(t);
        quiet.feed(&firmware());
        quiet.feed(&Event::PairingSuccess);
        assert_eq!(quiet.tick(t + HANDSHAKE), Happened::Ready);
        assert_eq!(quiet.protocol, None);
    }

    #[test]
    fn a_serial_no_oryx_build_has_ends_it_before_anything_is_sent() {
        let (mut s, _) = Session::start(Instant::now());
        let (sent, happened) = s.feed(&Event::Firmware(None));
        assert!(sent.is_empty(), "no pairing sent to firmware that is not Oryx's");
        assert_eq!(happened, Happened::Failed(Failure::NotOryx));
        assert_eq!(s.feed(&Event::PairingSuccess), (Vec::new(), Happened::Nothing));
        assert!(!s.ready());
    }

    #[test]
    fn a_refused_pairing_fails_the_session() {
        let (mut s, _) = Session::start(Instant::now());
        s.feed(&firmware());
        assert_eq!(s.feed(&Event::PairingFailed).1, Happened::Failed(Failure::NotPaired));
        let mut ready = ready_session(Instant::now());
        assert_eq!(ready.feed(&Event::PairingFailed).1, Happened::Failed(Failure::NotPaired));
        assert!(!ready.ready());
    }

    #[test]
    fn pairing_again_runs_the_second_half_and_keeps_the_serial() {
        let t = Instant::now();
        let mut s = ready_session(t);
        let sent = s.pair_again(t);
        assert_eq!(codes(&sent), vec![0x01, 0xFE]);
        assert!(!s.ready());
        assert_eq!(s.firmware.as_ref().unwrap().revision, "q8Rm2a");
        s.feed(&Event::PairingSuccess);
        s.feed(&Event::Layer(0));
        assert_eq!(s.feed(&Event::ProtocolVersion(6)).1, Happened::Ready);
        assert_eq!(s.layer, Some(0));
        // A session that never heard the serial asks it again.
        let (mut silent, _) = Session::start(t);
        silent.tick(t + HANDSHAKE);
        assert_eq!(codes(&silent.pair_again(t + HANDSHAKE)), vec![0x00]);
        assert_eq!(silent.failed(), None);
    }

    // ── commands ────────────────────────────────────────────────────────────

    #[test]
    fn each_command_is_its_reports_and_layer_commands_pair_first() {
        let m = Model::Moonlander;
        let r = |c: Command, layer: Option<u8>| reports_for(&c, m, layer).map(|r| codes(&r));
        assert_eq!(r(Command::Layer(2), None), Ok(vec![0x01, 0x04]));
        let sent = reports_for(&Command::Layer(2), m, None).unwrap();
        assert_eq!(&sent[1][..3], &[0x04, 1, 2]);
        let sent = reports_for(&Command::UnsetLayer(Some(3)), m, Some(1)).unwrap();
        assert_eq!(&sent[1][..3], &[0x04, 0, 3], "the layer named, turned off");
        let sent = reports_for(&Command::UnsetLayer(None), m, Some(2)).unwrap();
        assert_eq!(&sent[1][..3], &[0x04, 0, 2], "the layer the board is on, turned off");
        let sent = reports_for(&Command::UnsetLayer(None), m, None).unwrap();
        assert_eq!(&sent[1][..3], &[0x04, 1, 0], "no layer known: the base layer, as before");
        assert!(r(Command::Layer(32), None).unwrap_err().contains("no layer 32"));
        assert_eq!(r(Command::Color(Rgb(1, 2, 3)), None), Ok(vec![0x09]));
        assert_eq!(r(Command::ColorRestore, None), Ok(vec![0x05]));
        assert_eq!(r(Command::StatusLed(5, true), None), Ok(vec![0x07]));
        assert!(r(Command::StatusLed(6, true), None).unwrap_err().contains("no status LED 6"));
        assert_eq!(
            r(Command::StatusLedRestore, None),
            Ok(vec![0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x0A])
        );
        let restore = reports_for(&Command::StatusLedRestore, m, None).unwrap();
        assert!(restore[..6].iter().enumerate().all(|(i, r)| r[1] == i as u8 && r[2] == 0));
        assert_eq!(restore[6][1], 0);
        assert_eq!(r(Command::Brightness { up: true, steps: 3 }, None), Ok(vec![0x08, 0x08, 0x08]));
        assert!(r(Command::Brightness { up: false, steps: 0 }, None).is_err());
        assert!(r(Command::Brightness { up: false, steps: 256 }, None).is_err());
    }

    #[test]
    fn key_colours_are_mapped_to_the_boards_leds_and_bounded() {
        let pairs = vec![(1, Rgb(0xff, 0, 0)), (71, Rgb(0, 0xff, 0))];
        let sent = reports_for(&Command::KeyColor(pairs), Model::Moonlander, None).unwrap();
        assert_eq!(&sent[0][..5], &[0x06, 5, 0xff, 0, 0]);
        assert_eq!(&sent[1][..5], &[0x06, 68, 0, 0xff, 0]);
        let past =
            reports_for(&Command::KeyColor(vec![(72, Rgb(1, 1, 1))]), Model::Moonlander, None);
        assert_eq!(past.unwrap_err(), "there is no key 72: the Moonlander has keys 0 to 71");
        let unknown =
            reports_for(&Command::KeyColor(vec![(0, Rgb(1, 1, 1))]), Model::ErgodoxEz, None);
        assert_eq!(unknown.unwrap_err(), "this package does not know the ErgoDox EZ's key lights");
        assert!(reports_for(&Command::KeyColor(Vec::new()), Model::Moonlander, None).is_err());
        let many = vec![(0, Rgb(1, 1, 1)); MAX_KEY_COLORS + 1];
        assert!(reports_for(&Command::KeyColor(many), Model::Moonlander, None).is_err());
    }

    /// The board, played by a thread on the other end of a socket pair: it
    /// reads every report until the barrier, answers with `answer`'s reports
    /// in order, then the barrier's answer, and hands back the codes it read.
    fn board_answering(
        answer: Vec<Report>,
        mut socket: UnixStream,
    ) -> std::thread::JoinHandle<Vec<Vec<u8>>> {
        std::thread::spawn(move || {
            let mut seen = Vec::new();
            loop {
                let mut packet = [0u8; REPORT_SIZE + 1];
                if socket.read_exact(&mut packet).is_err() {
                    return seen;
                }
                seen.push(packet[1..6].to_vec());
                if packet[1] == 0xFE {
                    for report in &answer {
                        socket.write_all(report).unwrap();
                    }
                    let mut version = [0u8; REPORT_SIZE];
                    version[..3].copy_from_slice(&[0xFE, 6, 0xFE]);
                    socket.write_all(&version).unwrap();
                    return seen;
                }
            }
        })
    }

    fn link_pair() -> (Link, UnixStream) {
        let (ours, board) = UnixStream::pair().unwrap();
        (Link::over(File::from(std::os::fd::OwnedFd::from(ours))), board)
    }

    fn event_report(bytes: &[u8]) -> Report {
        let mut r = [0u8; REPORT_SIZE];
        r[..bytes.len()].copy_from_slice(bytes);
        r
    }

    #[test]
    fn a_command_waits_for_its_barrier_and_learns_the_layer_it_made() {
        let (mut link, board) = link_pair();
        let mut s = ready_session(Instant::now());
        // The board pairs again, sends the layer it is on, a keystroke, and
        // the layer the command moved it to.
        let answer = vec![
            event_report(&[0x04, 0xFE]),
            event_report(&[0x05, 2, 0xFE]),
            event_report(&[0x06, 0x2B, 0x3F, 0xFE]),
            event_report(&[0x05, 3, 0xFE]),
        ];
        let played = board_answering(answer, board);
        assert_eq!(run(&mut link, &mut s, Model::Moonlander, &Command::Layer(3)), Ok(()));
        assert_eq!(s.layer, Some(3));
        let seen = played.join().unwrap();
        assert_eq!(seen.iter().map(|r| r[0]).collect::<Vec<_>>(), vec![0x01, 0x04, 0xFE]);
        assert_eq!(&seen[1][..3], &[0x04, 1, 3]);
    }

    #[test]
    fn an_error_before_the_barrier_is_the_commands() {
        let (mut link, board) = link_pair();
        let mut s = ready_session(Instant::now());
        let played =
            board_answering(vec![event_report(&[0xFF, oryx::ERR_RGB_MATRIX_NOT_ENABLED])], board);
        let result = run(&mut link, &mut s, Model::Moonlander, &Command::Color(Rgb(1, 2, 3)));
        assert_eq!(result, Err("the board's firmware has no RGB lighting to control".to_string()));
        played.join().unwrap();
    }

    #[test]
    fn a_board_that_never_answers_the_barrier_is_said_in_time() {
        let (mut link, _board) = link_pair();
        let mut s = ready_session(Instant::now());
        let started = Instant::now();
        let result = run(&mut link, &mut s, Model::Moonlander, &Command::ColorRestore);
        assert_eq!(result, Err("the board did not answer".to_string()));
        assert!(started.elapsed() < HANDSHAKE + Duration::from_millis(500));
    }

    #[test]
    fn nothing_is_sent_to_a_board_that_cannot_take_a_command() {
        let (mut link, mut board) = link_pair();
        let (mut s, _) = Session::start(Instant::now());
        assert!(run(&mut link, &mut s, Model::Moonlander, &Command::Layer(1)).is_err());
        let mut ready = ready_session(Instant::now());
        assert!(run(&mut link, &mut ready, Model::Moonlander, &Command::Layer(40)).is_err());
        drop(link);
        let mut rest = Vec::new();
        board.read_to_end(&mut rest).unwrap();
        assert!(rest.is_empty(), "the board was sent {} bytes", rest.len());
    }

    /// The board's side of a whole handshake, played by a thread: the
    /// serial, pairing with the layer after it where `layer` says one, and
    /// `protocol` -- or nothing at all where `answer` is false. Hands back the
    /// codes it was sent.
    fn board_pairing(
        mut socket: UnixStream,
        answer: bool,
        layer: Option<u8>,
        protocol: u8,
    ) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut seen = Vec::new();
            loop {
                let mut packet = [0u8; REPORT_SIZE + 1];
                if socket.read_exact(&mut packet).is_err() {
                    return seen;
                }
                seen.push(packet[1]);
                if !answer {
                    continue;
                }
                let mut out = Vec::new();
                match packet[1] {
                    0x00 => {
                        let mut serial = vec![0x00];
                        serial.extend_from_slice(b"xbJpL/q8Rm2a");
                        serial.push(0xFE);
                        out.push(event_report(&serial));
                    }
                    0x01 => {
                        // A keystroke first: dropped, and no step of the
                        // handshake.
                        out.push(event_report(&[0x06, 0x2B, 0x3F, 0xFE]));
                        out.push(event_report(&[0x04, 0xFE]));
                        if let Some(layer) = layer {
                            out.push(event_report(&[0x05, layer, 0xFE]));
                        }
                    }
                    0xFE => {
                        out.push(event_report(&[0xFE, protocol, 0xFE]));
                        for report in &out {
                            socket.write_all(report).unwrap();
                        }
                        return seen;
                    }
                    _ => {}
                }
                for report in &out {
                    socket.write_all(report).unwrap();
                }
            }
        })
    }

    #[test]
    fn a_connection_for_one_command_pairs_whole_and_knows_the_layer() {
        let (mut link, board) = link_pair();
        let played = board_pairing(board, true, Some(2), 6);
        let session = pair(&mut link, Instant::now(), |f| format!("{f:?}")).unwrap();
        assert!(session.ready());
        assert_eq!((session.layer, session.protocol), (Some(2), Some(6)));
        assert_eq!(session.firmware.as_ref().unwrap().to_string(), "xbJpL/q8Rm2a");
        assert!(session.can_command().is_ok());
        drop(link);
        assert_eq!(played.join().unwrap(), vec![0x00, 0x01, 0xFE]);
    }

    #[test]
    fn a_board_that_does_not_answer_the_one_command_handshake_is_said_in_time() {
        let (mut link, board) = link_pair();
        let played = board_pairing(board, false, None, 6);
        let started = Instant::now();
        let result = pair(&mut link, started, |f| format!("{f:?}"));
        assert_eq!(result.unwrap_err(), "NoAnswer");
        assert!(started.elapsed() < HANDSHAKE + Duration::from_millis(500));
        drop(link);
        assert_eq!(played.join().unwrap(), vec![0x00], "nothing after the serial went unanswered");
    }

    #[test]
    fn an_old_board_pairs_for_one_command_and_is_then_refused_it() {
        let (mut link, board) = link_pair();
        let played = board_pairing(board, true, None, 3);
        let mut session = pair(&mut link, Instant::now(), |f| format!("{f:?}")).unwrap();
        assert_eq!(session.layer, None, "firmware that says no layer at pairing");
        let refused = run(&mut link, &mut session, Model::Moonlander, &Command::Layer(1));
        assert!(refused.unwrap_err().contains("protocol 3"));
        drop(link);
        assert_eq!(played.join().unwrap(), vec![0x00, 0x01, 0xFE], "and nothing sent for it");
    }

    // ── sleep ───────────────────────────────────────────────────────────────

    #[test]
    fn the_boot_clock_running_ahead_is_a_sleep() {
        let s = Duration::from_secs;
        let mut watch = SleepWatch::new((s(100), s(100)));
        assert!(!watch.slept((s(130), s(130))), "thirty seconds awake");
        assert!(!watch.slept((s(131), s(132))), "a second's skew between the reads");
        assert!(watch.slept((s(140), s(400))), "four minutes asleep in nine seconds");
        assert!(!watch.slept((s(141), s(401))), "and not again after");
        let (mono, boot) = clocks();
        assert!(boot >= mono, "this machine's boot clock counts at least the monotonic one");
    }
}
