#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-display-config: real display configuration backend.
//!
//! Wraps `wlr-randr` (wlroots compositors) or `xrandr` (X11) to
//! enumerate outputs, read modes/positions/scales, and apply
//! mode/position/enable changes. See `displays` for the backend
//! implementation and output parsers.

pub mod displays;

pub use displays::{list_outputs, parse_wlr_randr, set_enabled, set_mode, DisplayOutput};
