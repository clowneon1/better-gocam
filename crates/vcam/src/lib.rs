//! Better GoCam as a camera in other apps (Windows 11).
//!
//! Built twice from the same code: as `vcam.dll`, which Windows' camera service loads and which hands
//! pictures to Zoom, OBS and others, and as a library for the app, which decodes the camera's video
//! and puts it into memory both sides can see. The app decodes only while some app uses the camera.

#![allow(linker_messages)] // the linker would like the two exported functions marked private; Windows does not mind

#[cfg(windows)]
pub mod decode;
#[cfg(windows)]
mod paint;
#[cfg(windows)]
pub mod share;
#[cfg(windows)]
pub mod source;
#[cfg(windows)]
mod register;
#[cfg(windows)]
pub use register::{installed, remove, VirtualCamera};

/// The name people pick in Zoom and OBS.
pub const NAME: &str = "Better GoCam";
/// Names of the shared memory. `Global` is what the camera service can share with the app.
pub const SHARE: &str = "Global\\BetterGoCam";
