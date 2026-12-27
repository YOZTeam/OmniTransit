//! OmniTransit M5: work a timetabled trip on a test line in Mohammedia.

mod game;
mod input;
mod offscreen;
mod window;

use omnitransit_core::world::{self, World};
use omnitransit_render::Quality;
use std::{
    error::Error,
    path::{Path, PathBuf},
};

const HELP: &str = "OmniTransit [options] [bus.glb]
  --low                 settings for weak graphics cards
  --track               drive on the test track instead of the town
  --map FILE            drive on another map
  --time HH:MM          take the first departure from this time
  --scale PART          draw the 3D view at this part of the window's size,
                        0.25 to 1 (chosen automatically without it)
  --screenshot FILE     render one frame to a PNG and exit
  --help

To move off: B battery, I engine, wait for air, F drive, Space parking brake.

Keyboard: W / Up throttle, S / Down brake, A D / Left Right steer,
F drive, N neutral, R reverse, Space parking brake, O front door, P rear door,
L headlights, K interior light, Z X indicators, H hazards, C camera,
Backspace restarts the trip (or starts the next one), G guide line, Esc quit.
Tickets: 1, 2, 3 count out 1, 5 and 10 DH, Enter gives the change, 0 starts again.
Mouse: in the driver's seat click the switches; hold the right button to look.
Free camera: W A S D move, E / Q up and down, Shift fast, arrows look.
Gamepad: right trigger throttle, left trigger brake, left stick steer,
right stick look, Back battery then engine, d-pad left / right / up count
change and down gives it, X drive / reverse / neutral,
A parking brake, bumpers doors, d-pad indicators, lights and hazards,
Y camera, Start reset.";

pub struct Options {
    pub quality: Quality,
    pub screenshot: Option<PathBuf>,
    pub model: Option<PathBuf>,
    pub map: Option<PathBuf>,
    pub track: bool,
    pub scale: Option<f32>,
    /// Minutes after midnight.
    pub time: u32,
}

fn parse(args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let mut options = Options {
        quality: Quality::High,
        scale: None,
        screenshot: None,
        model: None,
        map: None,
        track: false,
        time: 0,
    };
    let mut args = args;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(None),
            "--low" => options.quality = Quality::Low,
            "--track" => options.track = true,
            "--map" => {
                let path = args.next().ok_or("--map needs a file name")?;
                options.map = Some(path.into());
            }
            "--time" => {
                options.time = world::time_of_day(args.next().as_deref())?;
            }
            "--scale" => {
                let part = args.next().and_then(|v| v.parse::<f32>().ok());
                match part {
                    Some(part) if (0.25..=1.0).contains(&part) => options.scale = Some(part),
                    _ => return Err("--scale needs a number from 0.25 to 1".into()),
                }
            }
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
fn default_asset(relative: &str) -> Option<PathBuf> {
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

fn default_model() -> Option<PathBuf> {
    default_asset("assets/models/placeholder_bus.glb")
}

/// Reads a map and then the hand edits next to it, if there are any.
fn load_map(path: &Path) -> Result<World, Box<dyn Error>> {
    let mut world = World::default();
    let edits = path.with_extension("edits.omap");
    for (file, required) in [(path, true), (edits.as_path(), false)] {
        if required || file.is_file() {
            let text = std::fs::read_to_string(file)?;
            world
                .read(&text)
                .map_err(|why| format!("{}: {why}", file.display()))?;
        }
    }
    if world.route.len() < 2 || world.stops.is_empty() {
        return Err("the map has no route or no stops".into());
    }
    Ok(world)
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
    let map = if options.track {
        None
    } else {
        let path = options
            .map
            .clone()
            .or_else(|| default_asset("assets/maps/mohammedia.omap"))
            .ok_or("cannot find assets/maps/mohammedia.omap")?;
        Some(load_map(&path)?)
    };
    let departure = map
        .as_ref()
        .map_or(0, |world| world.timetable.departure_from(options.time));
    let game = game::Game::new(&model, map, departure)?;
    match &options.screenshot {
        Some(path) => offscreen::screenshot(path, options.quality, &game),
        None => window::run(options.quality, options.scale, game),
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
        assert!(parse(["--scale", "3"].map(String::from).into_iter()).is_err());
    }
}
