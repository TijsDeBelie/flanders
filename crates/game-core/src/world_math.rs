//! Platform math for geometry whose float bits are used in replay and snapshot hashes.
//!
//! Keep the existing Wasm routines and use their portable counterparts on native targets.

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use libm::{atan2f as atan2, cosf as cos, hypotf as hypot, sinf as sin};

#[cfg(target_arch = "wasm32")]
#[inline]
pub(crate) fn atan2(y: f32, x: f32) -> f32 { y.atan2(x) }

#[cfg(target_arch = "wasm32")]
#[inline]
pub(crate) fn cos(x: f32) -> f32 { x.cos() }

#[cfg(target_arch = "wasm32")]
#[inline]
pub(crate) fn hypot(x: f32, y: f32) -> f32 { x.hypot(y) }

#[cfg(target_arch = "wasm32")]
#[inline]
pub(crate) fn sin(x: f32) -> f32 { x.sin() }
