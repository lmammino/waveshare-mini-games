//! Platform-independent UI for the Waveshare ESP32-S3-Touch-AMOLED-1.8.
//!
//! Everything in here draws through `embedded-graphics` and knows nothing
//! about the hardware. The firmware crate feeds it touch events and sensor
//! readings ([`Env`]) and renders it to the AMOLED; the `sim` crate does the
//! same into an SDL2 window.

#![no_std]

pub mod apps;
pub mod input;
pub mod shell;
pub mod theme;
pub mod widgets;

/// Screen width in pixels.
pub const WIDTH: u32 = 368;
/// Screen height in pixels.
pub const HEIGHT: u32 = 448;
/// Height of the status bar drawn along the top of every screen.
pub const STATUS_BAR_H: u32 = 32;

pub use input::{Gesture, GestureDetector, TouchEvent};
pub use shell::{Accel, Action, Battery, Clock, Env, Screen, Shell};
