//! Hush's camera: takes any webcam, gets the most out of its hardware, and makes the picture look like a much better one.
pub mod brain;
pub mod capture;
pub mod face;
pub mod gpu;
pub mod hardware;
pub mod jpeg;
pub mod live;
pub mod look;
pub mod seer;
pub mod studio;
pub mod tools;
pub mod usbcam;

/// USB ids of the camera Hush makes. pid.codes test id; a wide release needs its own registered product id.
pub const OWN: (u16, u16) = (0x1209, 0x0002);
/// The same for a test copy of Hush, so that it never gets in the way of the installed one.
pub const OWN_TEST: (u16, u16) = (0x1209, 0x0004);
