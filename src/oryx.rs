//! ZSA's raw HID protocol, as a ZSA keyboard speaks it on its own connection:
//! the reports this package sends, and what it reads back. A codec only --
//! nothing here opens a device -- so every report and every decision can be
//! held by a test without a board.
//!
//! READ FROM ZSA's FIRMWARE, AND RUN ONLY AGAINST A FAKE BOARD
//!
//! Every byte below was read from the board's side of the protocol, in ZSA's
//! QMK fork: `quantum/oryx.c` at its firmware23 branch, `keyboards/zsa/common/
//! oryx.c` at firmware24, and the `oryx` module of ZSA's qmk_modules that
//! firmware25, the newest, builds (`oryx/oryx.c` and `oryx.h`); and checked
//! against the host side ZSA's own tools speak, zapp's `zapp-hid-proto` and
//! kontroll 2's `api.rs`. None of their code is here: the opcodes are the
//! protocol, and the rest is written from what the firmware does with them.
//! docs/MOONLANDER.md, *The board's own connection*, lists what was read and
//! what has run. No real keyboard has answered anything here.
//!
//! THE SHAPE. The board exposes a raw HID interface on usage page 0xFF60.
//! Every report is 32 bytes: the first is the command or the event, and the
//! rest are its parameters, which the board ends with 0xFE where they are
//! text or small numbers. A report the host writes is the same 32 bytes after
//! a report id of 0, which hidraw takes as "no numbered reports".
//!
//! THE HANDSHAKE, as kontroll 2 and zapp run it: GET_FW_VERSION, whose answer
//! is the firmware's serial, `<layout id>/<revision id>` for a build Oryx
//! made; then PAIRING_INIT and GET_PROTOCOL_VERSION. From firmware23 on, a
//! PAIRING_INIT is answered at once with PAIRING_SUCCESS -- the typed pairing
//! code of firmware21 and before is gone, and the six bytes sent with it are
//! zeros the board ignores -- and the module firmware25 builds then sends the
//! layer the board is on. firmware23 and 24 send no layer at pairing: their
//! first LAYER event is the next change. The protocol version cannot tell the
//! two apart, since firmware24 and the module's first version both say 4.
//!
//! KEYSTROKES ARE NEVER READ. While the board is paired it sends a report for
//! every key pressed and released -- the key's matrix column and row -- to
//! every program that has its raw HID node open; that is the firmware's
//! doing, and the price of hearing its layer events. This package reads the
//! first byte of each report and nothing else of a keystroke's: `decode`
//! answers [`Event::Keystroke`], which carries nothing, before any other byte
//! is looked at, and the reader that hands reports here scrubs each buffer
//! after decoding it. No keystroke is logged, kept, counted, forwarded or
//! said; tests/shell/test-direct.sh and the tests below hold that.

use std::fmt;

/// The raw HID usage page of the interface the protocol runs on.
pub const USAGE_PAGE: u16 = 0xFF60;

/// Bytes in a report, without the report id a write puts in front.
pub const REPORT_SIZE: usize = 32;

/// What ends a report's parameters.
pub const STOP: u8 = 0xFE;

/// One report, either way.
pub type Report = [u8; REPORT_SIZE];

// What the host sends. The numbers are the firmware's `Oryx_Command_Code`.
const CMD_GET_FW_VERSION: u8 = 0x00;
const CMD_PAIRING_INIT: u8 = 0x01;
const CMD_PAIRING_VALIDATE: u8 = 0x02;
const CMD_SET_LAYER: u8 = 0x04;
const CMD_RGB_CONTROL: u8 = 0x05;
const CMD_SET_RGB_LED: u8 = 0x06;
const CMD_SET_STATUS_LED: u8 = 0x07;
const CMD_UPDATE_BRIGHTNESS: u8 = 0x08;
const CMD_SET_RGB_LED_ALL: u8 = 0x09;
const CMD_STATUS_LED_CONTROL: u8 = 0x0A;
const CMD_GET_PROTOCOL_VERSION: u8 = 0xFE;

// What the board sends, its `Oryx_Event_Code`. The protocol version's answer
// begins with 0xFE, the stop byte's own value, which is why zapp maps it to a
// number of its own; here it is matched before anything reads a stop.
const EVT_FW_VERSION: u8 = 0x00;
const EVT_PAIRING_INPUT: u8 = 0x01;
const EVT_PAIRING_KEY_INPUT: u8 = 0x02;
const EVT_PAIRING_FAILED: u8 = 0x03;
const EVT_PAIRING_SUCCESS: u8 = 0x04;
const EVT_LAYER: u8 = 0x05;
const EVT_KEYDOWN: u8 = 0x06;
const EVT_KEYUP: u8 = 0x07;
const EVT_RGB_CONTROL: u8 = 0x08;
const EVT_TOGGLE_SMART_LAYER: u8 = 0x09;
const EVT_TRIGGER_SMART_LAYER: u8 = 0x0A;
const EVT_STATUS_LED_CONTROL: u8 = 0x0B;
const EVT_PROTOCOL_VERSION: u8 = 0xFE;
const EVT_ERROR: u8 = 0xFF;

/// The firmware's `Oryx_Error_Code`s this package names.
pub const ERR_RGB_MATRIX_NOT_ENABLED: u8 = 0x04;
pub const ERR_STATUS_LED_OUT_OF_RANGE: u8 = 0x05;
pub const ERR_UNKNOWN_COMMAND: u8 = 0xFF;

/// The oldest protocol this package sends a command to. firmware21 and 22
/// took SET_LAYER as one byte, `layer_clear(); layer_on(n)`, so the
/// `[on, layer]` of firmware23 on would put them on the wrong layer; a board
/// that does not say a version is one of those, and is only listened to.
pub const MIN_COMMAND_PROTOCOL: u8 = 4;

/// The highest layer a command names. The firmware's layer state is a bit
/// field of at most 32, and `layer_move(n)` past it is a shift past the
/// field's width.
pub const MAX_LAYER: u8 = 31;

/// Status LEDs a command may name: the Moonlander's six, numbered from 0. The
/// firmware answers ERR_STATUS_LED_OUT_OF_RANGE past them, so this bound is a
/// courtesy, not a guard.
pub const STATUS_LEDS: u8 = 6;

/// The most steps one brightness command takes, as kontroll's.
pub const MAX_BRIGHTNESS_STEPS: u32 = 255;

/// A report holding `code` and `params`, zero after them.
fn report(code: u8, params: &[u8]) -> Report {
    let mut out = [0u8; REPORT_SIZE];
    out[0] = code;
    let n = params.len().min(REPORT_SIZE - 1);
    out[1..1 + n].copy_from_slice(&params[..n]);
    out
}

/// Asks for the firmware's serial: the handshake's first report.
pub fn get_firmware_version() -> Report {
    report(CMD_GET_FW_VERSION, &[])
}

/// Pairs: the board sends layer events, and accepts SET_LAYER, while paired.
/// The six zero bytes are the pairing code's place, which firmware23 on
/// ignores; zapp sends the same.
pub fn pairing_init() -> Report {
    report(CMD_PAIRING_INIT, &[0; 6])
}

/// firmware21's second half of pairing: the code the board showed, handed
/// back. Its handler accepted any code, so echoing it pairs.
pub fn pairing_validate(code: [u8; 6]) -> Report {
    report(CMD_PAIRING_VALIDATE, &code)
}

/// Asks the protocol version; also the barrier after a command, since the
/// board answers in order (kontroll 2's `sync`).
pub fn get_protocol_version() -> Report {
    report(CMD_GET_PROTOCOL_VERSION, &[])
}

/// `on`: `layer_move(layer)`, that layer alone. Off: `layer_off(layer)`, the
/// layer below it back. Only while paired.
pub fn set_layer(on: bool, layer: u8) -> Report {
    report(CMD_SET_LAYER, &[u8::from(on), layer])
}

/// Off hands the lighting back to the layout's own, and clears what the host
/// set; on takes it over.
pub fn rgb_control(on: bool) -> Report {
    report(CMD_RGB_CONTROL, &[u8::from(on)])
}

/// One LED, by the firmware's index, which [`Model::led`] maps a key to. The
/// firmware writes the index into its array unchecked, which is why every
/// caller goes through that map.
pub fn set_rgb_led(led: u8, rgb: Rgb) -> Report {
    report(CMD_SET_RGB_LED, &[led, rgb.0, rgb.1, rgb.2])
}

/// Every LED one colour.
pub fn set_rgb_all(rgb: Rgb) -> Report {
    report(CMD_SET_RGB_LED_ALL, &[rgb.0, rgb.1, rgb.2])
}

/// One status LED on or off; the host holds all six from the first.
pub fn set_status_led(led: u8, on: bool) -> Report {
    report(CMD_SET_STATUS_LED, &[led, u8::from(on)])
}

/// Off hands the status LEDs back to the firmware's own layer display.
pub fn status_led_control(on: bool) -> Report {
    report(CMD_STATUS_LED_CONTROL, &[u8::from(on)])
}

/// One brightness step up or down, the firmware's RGB_MATRIX_VAL_STEP.
pub fn update_brightness(up: bool) -> Report {
    report(CMD_UPDATE_BRIGHTNESS, &[u8::from(up)])
}

/// A colour, red, green and blue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// `#rrggbb` or `rrggbb`, six hexadecimal digits and nothing else.
    pub fn parse(text: &str) -> Option<Rgb> {
        let hex = text.strip_prefix('#').unwrap_or(text);
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let byte = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
        Some(Rgb(byte(0)?, byte(2)?, byte(4)?))
    }
}

/// The firmware's serial, as an Oryx build has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Firmware {
    pub layout: String,
    pub revision: String,
}

impl fmt::Display for Firmware {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.layout, self.revision)
    }
}

impl Firmware {
    /// `<layout>/<revision>`, each a run of the letters and digits Oryx's
    /// hash ids are made of. Anything else is not a serial Oryx wrote, and
    /// kontroll and zapp stop there too.
    pub fn parse(serial: &str) -> Option<Firmware> {
        let (layout, revision) = serial.split_once('/')?;
        let id = |s: &str| {
            !s.is_empty() && s.len() <= 32 && s.bytes().all(|b| b.is_ascii_alphanumeric())
        };
        (id(layout) && id(revision))
            .then(|| Firmware { layout: layout.to_string(), revision: revision.to_string() })
    }
}

/// What a report from the board says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The answer to GET_FW_VERSION: an Oryx build's serial, or None for one
    /// that is not.
    Firmware(Option<Firmware>),
    /// firmware21's pairing code, six bytes, which [`pairing_validate`] hands
    /// back.
    PairingCode([u8; 6]),
    PairingSuccess,
    PairingFailed,
    /// The highest layer on, after a change, or right after pairing.
    Layer(u8),
    /// A key pressed or released, or one typed into firmware21's pairing.
    /// Nothing of it is read: the variant carries nothing, by design.
    Keystroke,
    /// The answer to RGB_CONTROL: whether the host now holds the lighting.
    RgbControl(bool),
    /// The answer to STATUS_LED_CONTROL: whether the host holds the LEDs.
    StatusLedControl(bool),
    /// A Smart Layer key, which Keymapp acts on and Linux's Keymapp does not
    /// offer. Read no further than its code.
    SmartLayer,
    ProtocolVersion(u8),
    /// A command refused, with the firmware's error code.
    Error(u8),
    /// A report this package does not read, by its code alone: the
    /// Voyager's telemetry, automouse and wireless diagnostics among them.
    Unknown(u8),
}

/// A report's text parameters: from the second byte to the first stop, or to
/// the end where there is none. firmware23 does not initialise its reports,
/// so what follows the stop is whatever the stack held.
fn params(report: &Report) -> &[u8] {
    let rest = &report[1..];
    let end = rest.iter().position(|&b| b == STOP).unwrap_or(rest.len());
    &rest[..end]
}

/// What a report says.
///
/// The code byte is matched first, and a keystroke's report is answered
/// before any other byte of it is touched: [`Event::Keystroke`] carries
/// nothing, so nothing of the key can leave this function.
pub fn decode(report: &Report) -> Event {
    let code = report[0];
    match code {
        EVT_KEYDOWN | EVT_KEYUP | EVT_PAIRING_KEY_INPUT => return Event::Keystroke,
        EVT_TOGGLE_SMART_LAYER | EVT_TRIGGER_SMART_LAYER => return Event::SmartLayer,
        _ => {}
    }
    match code {
        EVT_PROTOCOL_VERSION => Event::ProtocolVersion(report[1]),
        EVT_ERROR => Event::Error(report[1]),
        EVT_RGB_CONTROL => Event::RgbControl(report[1] != 0),
        EVT_STATUS_LED_CONTROL => Event::StatusLedControl(report[1] != 0),
        EVT_PAIRING_SUCCESS => Event::PairingSuccess,
        EVT_PAIRING_FAILED => Event::PairingFailed,
        EVT_LAYER => match params(report).first() {
            Some(&layer) => Event::Layer(layer),
            None => Event::Unknown(code),
        },
        EVT_PAIRING_INPUT => match params(report).get(..6) {
            Some(code) => {
                Event::PairingCode([code[0], code[1], code[2], code[3], code[4], code[5]])
            }
            None => Event::Unknown(EVT_PAIRING_INPUT),
        },
        EVT_FW_VERSION => {
            let text = params(report);
            let serial =
                text.iter().all(|b| b.is_ascii_graphic()).then(|| String::from_utf8_lossy(text));
            Event::Firmware(serial.and_then(|s| Firmware::parse(&s)))
        }
        other => Event::Unknown(other),
    }
}

/// The firmware's words for an error, in this package's.
pub fn error_words(code: u8) -> String {
    match code {
        ERR_RGB_MATRIX_NOT_ENABLED => {
            "the board's firmware has no RGB lighting to control".to_string()
        }
        ERR_STATUS_LED_OUT_OF_RANGE => "the board has no status LED with that number".to_string(),
        ERR_UNKNOWN_COMMAND => "the board's firmware does not know that command".to_string(),
        other => format!("the board refused it, with error {other}"),
    }
}

// ── the boards ───────────────────────────────────────────────────────────────

/// ZSA Technology Labs' USB vendor id.
pub const ZSA_VENDOR: u16 = 0x3297;

/// STMicroelectronics' vendor id and its DFU bootloader's product, which a
/// Moonlander without ZSA's own bootloader restarts into to be flashed -- and
/// which any STM32 device can be, so it is a Moonlander only where one has
/// just left the bus (jayos-moonlander-osd's reset watch).
pub const STM32_VENDOR: u16 = 0x0483;
pub const STM32_DFU: u16 = 0xDF11;

/// A ZSA keyboard, by its USB product id: zapp's `identify_keyboard`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    Moonlander,
    Voyager,
    WirelessVoyager,
    ErgodoxEz,
    PlanckEz,
}

impl Model {
    /// A ZSA keyboard running its firmware, by product id.
    pub fn from_pid(pid: u16) -> Option<Model> {
        match pid {
            0x1969 | 0x1972 => Some(Model::Moonlander),
            0x1977 => Some(Model::Voyager),
            0x1978 => Some(Model::WirelessVoyager),
            0x1307 | 0x4974 | 0x4975 | 0x4976 | 0x2010 | 0x2020 | 0x2030 => Some(Model::ErgodoxEz),
            0x6060 | 0xC6CE | 0xC6CF => Some(Model::PlanckEz),
            _ => None,
        }
    }

    /// A ZSA keyboard in reset mode, by its bootloader's product id: ZSA's
    /// Ignition bootloaders, zapp's `identify_bootloader`. 0x2003 is the
    /// Moonlander's.
    pub fn from_bootloader_pid(pid: u16) -> Option<Model> {
        match pid {
            0x0791 | 0x1791 => Some(Model::Voyager),
            0x0792 => Some(Model::WirelessVoyager),
            0x2000..=0x2002 => Some(Model::ErgodoxEz),
            0x2003 => Some(Model::Moonlander),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Model::Moonlander => "Moonlander",
            Model::Voyager => "Voyager",
            Model::WirelessVoyager => "Wireless Voyager",
            Model::ErgodoxEz => "ErgoDox EZ",
            Model::PlanckEz => "Planck EZ",
        }
    }

    /// Oryx's geometry for the model, as zapp's `geometry_for` has it; the
    /// ErgoDox's depends on its chip, which its product id says.
    pub fn geometry(self, pid: u16) -> &'static str {
        match self {
            Model::Moonlander => "moonlander",
            Model::Voyager | Model::WirelessVoyager => "voyager",
            Model::PlanckEz => "planck-ez",
            Model::ErgodoxEz if matches!(pid, 0x2010 | 0x2020 | 0x2030) => "ergodox-ez-st",
            Model::ErgodoxEz => "ergodox-ez",
        }
    }

    /// The firmware's LED index for a key, counted as Oryx lists a layout's
    /// keys and JayOS draws them, or None for a key past the board's or a
    /// board whose LEDs this package does not know. The firmware stores a
    /// SET_RGB_LED's index unchecked, so an unknown board gets no per-key
    /// colour at all rather than a guess.
    pub fn led(self, key: usize) -> Option<u8> {
        match self {
            Model::Moonlander => MOONLANDER_LEDS.get(key).copied(),
            // The Voyager numbers its 52 LEDs in Oryx's key order.
            Model::Voyager | Model::WirelessVoyager => u8::try_from(key).ok().filter(|k| *k < 52),
            Model::ErgodoxEz | Model::PlanckEz => None,
        }
    }

    /// How many keys [`Model::led`] answers for.
    pub fn keys(self) -> usize {
        match self {
            Model::Moonlander => MOONLANDER_LEDS.len(),
            Model::Voyager | Model::WirelessVoyager => 52,
            Model::ErgodoxEz | Model::PlanckEz => 0,
        }
    }
}

/// The Moonlander's LED for each key. Keys are counted as Oryx lists them --
/// each half row by row from its outer edge, 7, 7, 7, 6 and 5 keys, then its
/// red thumb key, then its three thumb keys, the left half first -- and the
/// firmware numbers its LEDs down each column of the left half, then of the
/// right from its outer edge, then the thumbs.
///
/// Derived here from QMK's `keyboards/zsa/moonlander/rev{a,b}/keyboard.json`,
/// matching each key's matrix position in `layouts.LAYOUT` to the LED at that
/// position in `rgb_matrix.layout`, in the key order ZSA's stock layout has
/// in Oryx's public API (its right half lists the red thumb key after the
/// fifth row, where QMK's LAYOUT puts it before). Both revisions give this
/// table, and it equals kontroll 2's, which kontroll says is Keymapp's. Read
/// evidence: no board has lit a key from it.
const MOONLANDER_LEDS: [u8; 72] = [
    0, 5, 10, 15, 20, 25, 29, //
    1, 6, 11, 16, 21, 26, 30, //
    2, 7, 12, 17, 22, 27, 31, //
    3, 8, 13, 18, 23, 28, //
    4, 9, 14, 19, 24, //
    35, 32, 33, 34, //
    65, 61, 56, 51, 46, 41, 36, //
    66, 62, 57, 52, 47, 42, 37, //
    67, 63, 58, 53, 48, 43, 38, //
    64, 59, 54, 49, 44, 39, //
    60, 55, 50, 45, 40, //
    71, 70, 69, 68,
];

#[cfg(test)]
mod tests {
    use super::*;

    /// A report as the board would send it: `code`, `params`, a stop, then
    /// `tail` repeated to the end, standing in for firmware23's uninitialised
    /// bytes.
    fn from_board(code: u8, params: &[u8], tail: u8) -> Report {
        let mut out = [tail; REPORT_SIZE];
        out[0] = code;
        out[1..1 + params.len()].copy_from_slice(params);
        out[1 + params.len()] = STOP;
        out
    }

    // ── what is sent ────────────────────────────────────────────────────────

    #[test]
    fn every_command_is_its_code_and_parameters_then_zeros() {
        let zeros = |n: usize| vec![0u8; REPORT_SIZE - n];
        let cases: Vec<(Report, Vec<u8>)> = vec![
            (get_firmware_version(), vec![0x00]),
            (pairing_init(), vec![0x01, 0, 0, 0, 0, 0, 0]),
            (pairing_validate([1, 2, 3, 4, 5, 6]), vec![0x02, 1, 2, 3, 4, 5, 6]),
            (get_protocol_version(), vec![0xFE]),
            (set_layer(true, 3), vec![0x04, 1, 3]),
            (set_layer(false, 3), vec![0x04, 0, 3]),
            (rgb_control(false), vec![0x05, 0]),
            (rgb_control(true), vec![0x05, 1]),
            (set_rgb_led(35, Rgb(0x12, 0x34, 0x56)), vec![0x06, 35, 0x12, 0x34, 0x56]),
            (set_status_led(5, true), vec![0x07, 5, 1]),
            (set_status_led(0, false), vec![0x07, 0, 0]),
            (update_brightness(true), vec![0x08, 1]),
            (update_brightness(false), vec![0x08, 0]),
            (set_rgb_all(Rgb(0xff, 0, 0x80)), vec![0x09, 0xff, 0, 0x80]),
            (status_led_control(false), vec![0x0A, 0]),
        ];
        for (sent, head) in cases {
            let mut want = head.clone();
            want.extend(zeros(head.len()));
            assert_eq!(sent.to_vec(), want, "{head:?}");
        }
    }

    #[test]
    fn colours_are_six_hex_digits_with_or_without_the_hash() {
        assert_eq!(Rgb::parse("#89b4fa"), Some(Rgb(0x89, 0xb4, 0xfa)));
        assert_eq!(Rgb::parse("CBA6F7"), Some(Rgb(0xcb, 0xa6, 0xf7)));
        for bad in ["", "#", "#12345", "#1234567", "12345g", "--stdin", "#+12345", " 123456"] {
            assert_eq!(Rgb::parse(bad), None, "{bad:?}");
        }
    }

    // ── what comes back ─────────────────────────────────────────────────────

    #[test]
    fn the_firmware_answers_with_the_serial_oryx_built_it_with() {
        let mut serial = b"xbJpL/q8Rm2a".to_vec();
        let firmware = Firmware { layout: "xbJpL".into(), revision: "q8Rm2a".into() };
        assert_eq!(decode(&from_board(0x00, &serial, 0)), Event::Firmware(Some(firmware.clone())));
        // firmware23's garbage after the stop is not the serial's.
        assert_eq!(
            decode(&from_board(0x00, &serial, 0x41)),
            Event::Firmware(Some(firmware.clone()))
        );
        assert_eq!(firmware.to_string(), "xbJpL/q8Rm2a");
        // Not an Oryx serial: no slash, a third part, a byte that is not a
        // letter or digit, nothing at all.
        for bad in [&b"xbJpL"[..], b"a/b/c", b"xb Jp/q8", b"/q8Rm2a", b""] {
            assert_eq!(decode(&from_board(0x00, bad, 0)), Event::Firmware(None), "{bad:?}");
        }
        // A serial with no stop runs to the end of the report.
        serial.resize(REPORT_SIZE - 1, b'a');
        let long =
            Firmware { layout: "xbJpL".into(), revision: format!("q8Rm2a{}", "a".repeat(19)) };
        assert_eq!(decode(&report(0x00, &serial)), Event::Firmware(Some(long)));
        // An id longer than any Oryx hash is not one.
        assert_eq!(Firmware::parse(&format!("{}/q8Rm2a", "x".repeat(33))), None);
        assert!(Firmware::parse(&format!("{}/q8Rm2a", "x".repeat(32))).is_some());
    }

    #[test]
    fn pairing_layer_and_protocol_answers_are_read() {
        assert_eq!(decode(&from_board(0x04, &[], 0x33)), Event::PairingSuccess);
        assert_eq!(decode(&from_board(0x03, &[], 0)), Event::PairingFailed);
        assert_eq!(decode(&from_board(0x05, &[2], 0x77)), Event::Layer(2));
        assert_eq!(decode(&from_board(0x05, &[0], 0)), Event::Layer(0));
        assert_eq!(
            decode(&from_board(0x05, &[], 0)),
            Event::Unknown(0x05),
            "a layer event with no layer"
        );
        // The protocol version's answer begins with the stop byte's value.
        assert_eq!(decode(&from_board(0xFE, &[6], 0)), Event::ProtocolVersion(6));
        assert_eq!(decode(&from_board(0xFE, &[4], 0x99)), Event::ProtocolVersion(4));
        assert_eq!(
            decode(&from_board(0x01, &[1, 2, 3, 4, 5, 6], 0)),
            Event::PairingCode([1, 2, 3, 4, 5, 6])
        );
        assert_eq!(decode(&from_board(0x01, &[1, 2], 0)), Event::Unknown(0x01), "a code cut short");
    }

    #[test]
    fn the_answers_to_commands_and_errors_are_read_as_binary() {
        assert_eq!(decode(&report(0x08, &[1])), Event::RgbControl(true));
        assert_eq!(decode(&report(0x08, &[0])), Event::RgbControl(false));
        assert_eq!(decode(&report(0x0B, &[0])), Event::StatusLedControl(false));
        assert_eq!(decode(&report(0xFF, &[0x05])), Event::Error(ERR_STATUS_LED_OUT_OF_RANGE));
        assert_eq!(decode(&report(0xFF, &[0xFF])), Event::Error(ERR_UNKNOWN_COMMAND));
        // An error code of 0xFE is the code, not a stop.
        assert_eq!(decode(&report(0xFF, &[0xFE])), Event::Error(0xFE));
    }

    #[test]
    fn reports_this_package_does_not_read_are_only_their_code() {
        assert_eq!(decode(&from_board(0x09, &[], 0)), Event::SmartLayer);
        assert_eq!(decode(&from_board(0x0A, &[], 0)), Event::SmartLayer);
        for code in [0x0C, 0x0D, 0x11, 0x15, 0x42, 0xF0] {
            assert_eq!(decode(&from_board(code, &[1, 2, 3], 0)), Event::Unknown(code));
        }
    }

    // ── keystrokes ──────────────────────────────────────────────────────────

    /// Every column and row a keystroke report can carry, and every byte after
    /// them, decodes to the one event that carries nothing: no part of a key
    /// leaves `decode`. Its Debug rendering is checked too, since that is what
    /// a log line would print.
    #[test]
    fn a_keystroke_is_dropped_whatever_it_says() {
        for code in [0x06u8, 0x07, 0x02] {
            for col in [0u8, 1, 6, 0x2B, 0xD3, 0xFE, 0xFF] {
                for row in [0u8, 5, 11, 0x3F, 0xBB, 0xFE] {
                    for tail in [0u8, 0xFE, 0x5A] {
                        let mut r = [tail; REPORT_SIZE];
                        r[0] = code;
                        r[1] = col;
                        r[2] = row;
                        let event = decode(&r);
                        assert_eq!(event, Event::Keystroke, "{code:#x} {col} {row}");
                        assert_eq!(format!("{event:?}"), "Keystroke");
                    }
                }
            }
        }
    }

    #[test]
    fn a_keystroke_is_never_mistaken_for_a_layer() {
        // The report kontroll's and zapp's codec reads a column and row out of,
        // shaped so that a decoder reading bytes one and two as a layer would
        // answer layer 2.
        assert_eq!(decode(&from_board(0x06, &[2, 0], 0)), Event::Keystroke);
        assert_eq!(decode(&from_board(0x07, &[2, 0], 0)), Event::Keystroke);
    }

    #[test]
    fn errors_are_said_in_words() {
        assert_eq!(error_words(0x04), "the board's firmware has no RGB lighting to control");
        assert_eq!(error_words(0x05), "the board has no status LED with that number");
        assert_eq!(error_words(0xFF), "the board's firmware does not know that command");
        assert_eq!(error_words(9), "the board refused it, with error 9");
    }

    // ── the boards ──────────────────────────────────────────────────────────

    #[test]
    fn product_ids_name_the_models_and_their_bootloaders() {
        assert_eq!(Model::from_pid(0x1969), Some(Model::Moonlander));
        assert_eq!(Model::from_pid(0x1972), Some(Model::Moonlander));
        assert_eq!(Model::from_pid(0x1977), Some(Model::Voyager));
        assert_eq!(Model::from_pid(0x2003), None, "the Moonlander's bootloader is no keyboard");
        assert_eq!(Model::from_bootloader_pid(0x2003), Some(Model::Moonlander));
        assert_eq!(Model::from_bootloader_pid(0x1969), None, "and the keyboard no bootloader");
        assert_eq!(Model::from_bootloader_pid(0x0791), Some(Model::Voyager));
        assert_eq!(Model::from_bootloader_pid(0x2001), Some(Model::ErgodoxEz));
        assert_eq!(Model::Moonlander.geometry(0x1972), "moonlander");
        assert_eq!(Model::ErgodoxEz.geometry(0x2020), "ergodox-ez-st");
        assert_eq!(Model::ErgodoxEz.geometry(0x4974), "ergodox-ez");
    }

    #[test]
    fn the_moonlanders_table_lights_every_led_once() {
        let mut seen = MOONLANDER_LEDS.to_vec();
        seen.sort_unstable();
        assert_eq!(seen, (0..72).collect::<Vec<u8>>());
    }

    #[test]
    fn a_moonlander_key_is_its_led_by_the_derived_table() {
        let m = Model::Moonlander;
        // The left half's first row runs down the columns: LED 0, 5, 10 ...
        assert_eq!((m.led(0), m.led(1), m.led(6)), (Some(0), Some(5), Some(29)));
        // Its fifth row, red thumb key and thumb cluster.
        assert_eq!(
            (m.led(27), m.led(32), m.led(33), m.led(35)),
            (Some(4), Some(35), Some(32), Some(34))
        );
        // The right half from its outer edge, and its red thumb key after its
        // fifth row, as Oryx lists it.
        assert_eq!(
            (m.led(36), m.led(42), m.led(63), m.led(67)),
            (Some(65), Some(36), Some(60), Some(40))
        );
        assert_eq!((m.led(68), m.led(69), m.led(71)), (Some(71), Some(70), Some(68)));
        assert_eq!(m.led(72), None);
        assert_eq!(m.keys(), 72);
    }

    #[test]
    fn only_boards_whose_leds_are_known_take_a_key() {
        assert_eq!(Model::Voyager.led(51), Some(51));
        assert_eq!(Model::Voyager.led(52), None);
        assert_eq!(Model::WirelessVoyager.led(0), Some(0));
        assert_eq!(Model::ErgodoxEz.led(0), None);
        assert_eq!(Model::PlanckEz.led(0), None);
    }
}
