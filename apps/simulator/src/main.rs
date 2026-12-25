//! OmniTransit M3: start up and drive the placeholder bus from its cab.

mod game;
mod input;
mod offscreen;
mod window;

use omnitransit_render::Quality;
use std::{error::Error, path::PathBuf};

const HELP: &str = "OmniTransit [options] [bus.glb]
  --low                 settings for weak graphics cards
  --screenshot FILE     render one frame to a PNG and exit
  --help

To move off: B battery, I engine, wait for air, F drive, Space parking brake.

Keyboard: W / Up throttle, S / Down brake, A D / Left Right steer,
F drive, N neutral, R reverse, Space parking brake, O front door, P rear door,
L headlights, K interior light, Z X indicators, H hazards, C camera,
Backspace back to the start, Esc quit.
Mouse: in the driver's seat click the switches; hold the right button to look.
Free camera: W A S D move, E / Q up and down, Shift fast, arrows look.
Gamepad: right trigger throttle, left trigger brake, left stick steer,
right stick look, Back battery then engine, X drive / reverse / neutral,
A parking brake, bumpers doors, d-pad indicators, lights and hazards,
Y camera, Start reset.";

pub struct Options {
    pub quality: Quality,
    pub screenshot: Option<PathBuf>,
    pub model: Option<PathBuf>,
}

fn parse(args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let mut options = Options {
        quality: Quality::High,
        screenshot: None,
        model: None,
    };
    let mut args = args;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(None),
            "--low" => options.quality = Quality::Low,
            "--screenshot" => {
                let path = args.next().ok_or("--screenshot needs a file name")?;
                options.screenshot = Some(path.into());
            }
            other if other.starts_with('-') => return Err(format!("unknown option {other}")),
            other => options.model = Some(other.into()),
        }
    }
    Ok(Some(options))
}

/// Looks next to the executable (packages), then in the source tree.
fn default_model() -> Option<PathBuf> {
    let relative = "assets/models/placeholder_bus.glb";
    let beside_exe = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(relative)));
    let in_source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative);
    beside_exe
        .into_iter()
        .chain([PathBuf::from(relative), in_source])
        .find(|path| path.is_file())
}

fn main() -> Result<(), Box<dyn Error>> {
    let Some(options) = parse(std::env::args().skip(1))? else {
        println!("{HELP}");
        return Ok(());
    };
    let model = options
        .model
        .clone()
        .or_else(default_model)
        .ok_or("cannot find assets/models/placeholder_bus.glb")?;
    let game = game::Game::new(&model)?;
    match &options.screenshot {
        Some(path) => offscreen::screenshot(path, options.quality, &game),
        None => window::run(options.quality, game),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_options() {
        let args = ["--low", "bus.glb"].map(String::from).into_iter();
        let options = parse(args).unwrap().unwrap();
        assert_eq!(options.quality, Quality::Low);
        assert_eq!(options.model, Some("bus.glb".into()));
        assert!(parse(["--nope".to_string()].into_iter()).is_err());
    }
}
