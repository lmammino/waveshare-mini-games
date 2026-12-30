use embedded_graphics::{pixelcolor::Rgb565, prelude::*};

use crate::{
    input::Gesture,
    shell::{Env, Screen},
};

pub mod clock;
pub mod launcher;
pub mod settings;
pub mod tilt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppAction {
    /// Not interested; the shell may use the gesture for navigation.
    Ignored,
    /// Consumed; redraw.
    Handled,
    Exit,
    Open(Screen),
    SetBrightness(u8),
}

pub trait App {
    fn on_enter(&mut self, _env: &Env) {}
    fn on_gesture(&mut self, g: Gesture, env: &Env) -> AppAction;
    /// New sensor data arrived; return true if the screen should be redrawn.
    fn on_env(&mut self, env: &Env) -> bool;
    fn draw<D: DrawTarget<Color = Rgb565>>(&self, d: &mut D, env: &Env) -> Result<(), D::Error>;
}
