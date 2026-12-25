# OmniTransit

[![CI](https://github.com/YOZTeam/OmniTransit/actions/workflows/ci.yml/badge.svg)](https://github.com/YOZTeam/OmniTransit/actions/workflows/ci.yml)
[![Security](https://github.com/YOZTeam/OmniTransit/actions/workflows/security.yml/badge.svg)](https://github.com/YOZTeam/OmniTransit/actions/workflows/security.yml)

A realistic transport simulator written in Rust: buses first, then trams, trains,
ships and aircraft.

**Status:** early development (milestone M4). You can start up a placeholder bus
from its 3D cab and drive it through Mohammedia, along part of line L907 from
Mosquée Mali to Hopital My Abdellah.

## Build

```sh
cargo run --release -p omnitransit
```

On Linux, install the gamepad headers first: `sudo apt install libudev-dev`.

Add `-- --low` for weak graphics cards, `-- --track` for the test track, `-- my_bus.glb` to try another model, or
`-- --screenshot shot.png` to save one frame.

To move off: battery, engine, wait for the air pressure, Drive, release the
parking brake, then throttle. The window title shows the next step.

| Action | Keyboard | Gamepad |
| --- | --- | --- |
| Battery / engine | B / I | Back (battery first, then engine) |
| Drive / neutral / reverse | F / N / R | X (cycles) |
| Parking brake | Space | A |
| Throttle / brake | W / S or Up / Down | Right / left trigger |
| Steer | A / D or Left / Right | Left stick |
| Front / rear door | O / P | Left / right bumper |
| Indicators | Z / X | D-pad left / right |
| Headlights / hazards | L / H | D-pad up / down |
| Interior light | K | |
| Change camera | C | Y |
| Guide line on or off | G | |
| Use a cab switch | Left click (driver's seat) | |
| Look around | Right mouse button | Right stick |
| Back to start | Backspace | Start |

In the free camera, W A S D move, E / Q go up and down, Shift is fast and the
arrows look.

## Plan

See [ROADMAP.md](ROADMAP.md). Version 1 is one city bus on a test line near
Mohammedia train station, on Windows, Linux and macOS.

## Map data

The town is built from data © [OpenStreetMap](https://www.openstreetmap.org/copyright)
contributors, under the Open Database License. See [docs/MAPS.md](docs/MAPS.md).

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md).

## License

Source-available, **not open source**. You may contribute, but you may not publish
your own edition. See [LICENSE](LICENSE) and [ASSETS_LICENSE.md](ASSETS_LICENSE.md).
