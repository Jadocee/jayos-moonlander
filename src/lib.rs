//! ZSA Moonlander support for the JayOS shell.
//!
//! Two programs, in `src/bin/`: `jayos-keymapp-layers`, which reads the
//! layout the board runs out of Keymapp's own database or, where asked,
//! Oryx's public API, and `jayos-moonlander-osd`, the daemon that says when a
//! ZSA keyboard is plugged in, unplugged, ready to flash or changes layer.
//! Each carries its own unit tests; this library is what they share:
//! `support`; `oryx`, the board's own protocol; `hidraw`, its node;
//! `session`, the handshake and the commands; `control`, the daemon's socket;
//! and `oryx_api`, Oryx's public API.

pub mod control;
pub mod hidraw;
pub mod oryx;
pub mod oryx_api;
pub mod session;
pub mod support;
