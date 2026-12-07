//! Real display enumeration and mode control.
//!
//! Backends, in preference order:
//! - `wlr-randr` (wlroots compositors — Hyprland/Sway/niri)
//! - `xrandr` (X11 sessions)
//! - `/sys/class/drm` status files (detection only)

use std::process::Command;

/// A connected display output.
#[derive(Debug, Clone, PartialEq)]
pub struct DisplayOutput {
    pub name: String,
    pub description: String,
    pub make: String,
    pub model: String,
    pub serial: String,
    pub current_mode: Option<String>,
    pub position: Option<(i32, i32)>,
    pub scale: Option<f32>,
    pub enabled: bool,
    pub modes: Vec<String>,
}

fn backend() -> Option<&'static str> {
    // Explicit override wins.
    if let Ok(b) = std::env::var("SIGMAOS_DISPLAY_BACKEND") {
        return match b.as_str() {
            "wlr-randr" => Some("wlr-randr"),
            "xrandr" => Some("xrandr"),
            _ => None,
        };
    }
    ["wlr-randr", "xrandr"]
        .into_iter()
        .find(|name| command_on_path(name))
}

fn command_on_path(cmd: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(cmd).is_file()))
}

fn run(cmd: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(cmd)
        .args(args)
        .output()
        .map_err(|e| format!("spawn {cmd}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "{cmd} {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Parse `wlr-randr` output into display outputs.
///
/// wlr-randr format (per output block):
/// ```text
/// HDMI-A-1 "DEL brand" (manufacturer: DEL, model: X, serial: 1)
///   1920x1080@60.000Hz - current
///   1280x720@60.000Hz
///   pos: 0, 0
///   scale: 1
/// ```
pub fn parse_wlr_randr(text: &str) -> Vec<DisplayOutput> {
    let mut outputs = Vec::new();
    let mut cur: Option<DisplayOutput> = None;
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        // Output header: `NAME "desc" (...)` — starts at column 0.
        if !line.starts_with(' ') && !line.starts_with('\t') {
            if let Some(o) = cur.take() {
                outputs.push(o);
            }
            let name = line.split_whitespace().next().unwrap_or("").to_string();
            if name.is_empty() {
                continue;
            }
            let desc = line.split('"').nth(1).unwrap_or("").to_string();
            cur = Some(DisplayOutput {
                name,
                description: desc,
                make: String::new(),
                model: String::new(),
                serial: String::new(),
                current_mode: None,
                position: None,
                scale: None,
                enabled: true,
                modes: Vec::new(),
            });
            // Extract manufacturer/model/serial from the parenthesized
            // metadata when present.
            if let Some(o) = cur.as_mut() {
                // Metadata lives inside the parenthesized trailer:
                // `(manufacturer: X, model: Y, serial: Z)`.
                if let Some(meta) = line.rsplit('(').next() {
                    for part in meta.trim_end_matches(')').split(',') {
                        let part = part.trim();
                        if let Some(v) = part.strip_prefix("manufacturer:") {
                            o.make = v.trim().to_string();
                        } else if let Some(v) = part.strip_prefix("model:") {
                            o.model = v.trim().to_string();
                        } else if let Some(v) = part.strip_prefix("serial:") {
                            o.serial = v.trim().to_string();
                        }
                    }
                }
            }
            continue;
        }
        let Some(o) = cur.as_mut() else { continue };
        let t = line.trim();
        // Mode line: `1920x1080@60.000Hz - current` or plain mode.
        if t.contains('x') && t.contains('@') {
            let mode = t.split('@').next().unwrap_or("").trim().to_string();
            let is_current = t.contains("- current") || t.contains("*current*");
            if is_current {
                o.current_mode = Some(mode.clone());
                o.enabled = true;
            }
            o.modes.push(mode);
        } else if let Some(rest) = t.strip_prefix("pos:") {
            let mut it = rest.trim().split(',');
            if let (Some(x), Some(y)) = (it.next(), it.next()) {
                o.position = Some((x.trim().parse().unwrap_or(0), y.trim().parse().unwrap_or(0)));
            }
        } else if let Some(rest) = t.strip_prefix("scale:") {
            o.scale = rest.trim().parse().ok();
        } else if t.contains("disabled") {
            o.enabled = false;
        }
    }
    if let Some(o) = cur.take() {
        outputs.push(o);
    }
    outputs
}

/// List connected display outputs using the best available backend.
pub fn list_outputs() -> Result<Vec<DisplayOutput>, String> {
    match backend().ok_or("no display backend (wlr-randr/xrandr) found")? {
        "wlr-randr" => Ok(parse_wlr_randr(&run("wlr-randr", &[])?)),
        "xrandr" => list_outputs_xrandr(),
        _ => unreachable!(),
    }
}

/// Parse `xrandr` output.
///
/// Output header lines start at column 0:
/// `eDP-1 connected primary 1920x1080+0+0 (normal left inverted ...) 344mm x 194mm`
/// Mode lines are indented: `   1920x1080     60.02*+`
/// (`*` marks the current mode, `+` preferred).
fn list_outputs_xrandr() -> Result<Vec<DisplayOutput>, String> {
    let text = run("xrandr", &[])?;
    let mut outputs: Vec<DisplayOutput> = Vec::new();
    for line in text.lines() {
        if line.starts_with(' ') || line.starts_with('\t') {
            // Indented mode line for the current output.
            let Some(cur) = outputs.last_mut() else {
                continue;
            };
            let mut toks = line.split_whitespace();
            let Some(res) = toks.next() else { continue };
            if !res.contains('x') {
                continue;
            }
            let mode = res.to_string();
            let flags = toks.next().unwrap_or("");
            if flags.contains('*') {
                cur.current_mode = Some(mode.clone());
            }
            cur.modes.push(mode);
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(name) = parts.next() else { continue };
        if !name.contains('-') {
            continue; // "Screen 0:" header etc.
        }
        let conn = parts.next().unwrap_or("");
        let enabled = conn == "connected";
        // Geometry token `WxH+X+Y` on the header line.
        let mut mode = None;
        let mut pos = None;
        for tok in parts {
            if let Some((wh, rest)) = tok.split_once('+') {
                if wh.contains('x') {
                    mode = Some(wh.to_string());
                    let mut rc = rest.split('+');
                    if let (Some(x), Some(y)) = (rc.next(), rc.next()) {
                        pos = Some((x.parse().unwrap_or(0), y.parse().unwrap_or(0)));
                    }
                }
            }
        }
        outputs.push(DisplayOutput {
            name: name.to_string(),
            description: String::new(),
            make: String::new(),
            model: String::new(),
            serial: String::new(),
            current_mode: mode,
            position: pos,
            scale: None,
            enabled,
            modes: Vec::new(),
        });
    }
    Ok(outputs)
}

/// Apply a mode/position/scale to an output via wlr-randr or xrandr.
pub fn set_mode(
    output: &str,
    mode: &str,
    position: Option<(i32, i32)>,
    scale: Option<f32>,
) -> Result<(), String> {
    match backend().ok_or("no display backend found")? {
        "wlr-randr" => {
            let mut args = vec!["--output", output, "--mode", mode];
            let pos_str;
            let scale_str;
            if let Some((x, y)) = position {
                pos_str = format!("{x},{y}");
                args.extend(["--pos", &pos_str]);
            }
            if let Some(s) = scale {
                scale_str = format!("{s}");
                args.extend(["--scale", &scale_str]);
            }
            run("wlr-randr", &args).map(|_| ())
        }
        "xrandr" => {
            let mut args = vec!["--output", output, "--mode", mode];
            let pos_str;
            if let Some((x, y)) = position {
                pos_str = format!("{x}x{y}");
                args.extend(["--pos", &pos_str]);
            }
            run("xrandr", &args).map(|_| ())
        }
        _ => unreachable!(),
    }
}

/// Enable or disable an output.
pub fn set_enabled(output: &str, enabled: bool) -> Result<(), String> {
    match backend().ok_or("no display backend found")? {
        "wlr-randr" => run(
            "wlr-randr",
            &["--output", output, if enabled { "--on" } else { "--off" }],
        )
        .map(|_| ()),
        "xrandr" => run(
            "xrandr",
            &["--output", output, if enabled { "--auto" } else { "--off" }],
        )
        .map(|_| ()),
        _ => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_wlr_randr() {
        let text = r#"HDMI-A-1 "DEL U2723QE" (manufacturer: DEL, model: U2723QE, serial: 1234)
  3840x2160@60.000Hz - current
  1920x1080@60.000Hz
  pos: 0, 0
  scale: 1.5
DP-1 "Disconnected"
  disabled
"#;
        let outs = parse_wlr_randr(text);
        assert_eq!(outs.len(), 2);
        let hdmi = &outs[0];
        assert_eq!(hdmi.name, "HDMI-A-1");
        assert_eq!(hdmi.description, "DEL U2723QE");
        assert_eq!(hdmi.make, "DEL");
        assert_eq!(hdmi.current_mode.as_deref(), Some("3840x2160"));
        assert_eq!(hdmi.position, Some((0, 0)));
        assert_eq!(hdmi.scale, Some(1.5));
        assert_eq!(hdmi.modes.len(), 2);
        assert!(!outs[1].enabled);
    }

    #[test]
    fn test_parse_wlr_randr_pos_scale() {
        let text = "eDP-1 \"\" (manufacturer: BOE, model: 0x1234, serial: 0)\n  1920x1080@144.00Hz - current\n  pos: -1920, 0\n  scale: 2\n";
        let outs = parse_wlr_randr(text);
        assert_eq!(outs.len(), 1);
        assert_eq!(outs[0].position, Some((-1920, 0)));
        assert_eq!(outs[0].scale, Some(2.0));
    }
}
