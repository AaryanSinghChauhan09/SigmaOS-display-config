#![forbid(unsafe_code)]
//! SigmaOS-display-config — display configuration CLI.
//!
//! Commands:
//!   list                    List connected outputs, modes, geometry
//!   mode OUTPUT WxH [--pos X,Y] [--scale F]
//!   on OUTPUT | off OUTPUT  Enable/disable an output
//!
//! Backends: wlr-randr (preferred) or xrandr, auto-detected.
//! Env: SIGMAOS_DISPLAY_BACKEND=wlr-randr|xrandr to force.

use std::process::ExitCode;

use display_config::{list_outputs, set_enabled, set_mode};

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("sigmaos-display-config: {msg}");
    ExitCode::FAILURE
}

const USAGE: &str = "usage: sigmaos-display-config <command>\n\
         \n\
         commands:\n\
         \x20 list\n\
         \x20 mode OUTPUT WxH [--pos X,Y] [--scale F]\n\
         \x20 on OUTPUT\n\
         \x20 off OUTPUT";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn help() -> ! {
    println!("{USAGE}");
    std::process::exit(0);
}

fn opt_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        help();
    }
    match args[0].as_str() {
        "list" => match list_outputs() {
            Ok(outputs) => {
                for o in outputs {
                    println!(
                        "{}\t{}\t{}\tpos={:?}\tscale={:?}\tmodes={}",
                        o.name,
                        if o.enabled { "on" } else { "off" },
                        o.current_mode.as_deref().unwrap_or("-"),
                        o.position,
                        o.scale,
                        o.modes.len()
                    );
                }
                ExitCode::SUCCESS
            }
            Err(e) => fail(e),
        },
        "mode" => {
            let (Some(output), Some(mode)) = (args.get(1), args.get(2)) else {
                usage()
            };
            let pos = opt_value(&args, "--pos").and_then(|p| {
                let mut it = p.split(',');
                Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
            });
            let scale = opt_value(&args, "--scale").and_then(|s| s.parse().ok());
            match set_mode(output, mode, pos, scale) {
                Ok(()) => {
                    println!("{output}: mode {mode} applied");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "on" | "off" => {
            let Some(output) = args.get(1) else { usage() };
            match set_enabled(output, args[0] == "on") {
                Ok(()) => {
                    println!(
                        "{output}: {}",
                        if args[0] == "on" {
                            "enabled"
                        } else {
                            "disabled"
                        }
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        _ => usage(),
    }
}
