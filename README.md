# OmniTransit

[![CI](https://github.com/YOZTeam/OmniTransit/actions/workflows/ci.yml/badge.svg)](https://github.com/YOZTeam/OmniTransit/actions/workflows/ci.yml)
[![Security](https://github.com/YOZTeam/OmniTransit/actions/workflows/security.yml/badge.svg)](https://github.com/YOZTeam/OmniTransit/actions/workflows/security.yml)

A realistic transport simulator written in Rust: buses first, then trams, trains,
ships and aircraft.

**Status:** early development (milestone M5). You can work a timetabled trip in a
placeholder bus on part of line L907 in Mohammedia, from Mosquée Mali to Hopital
My Abdellah, with passengers and tickets.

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

## Working a trip

You start at Mosquée Mali two minutes before departure. At each stop, halt
beside the shelter, open the front door (O) and let people off and on. When
someone pays more than the 5 DH fare, count out the change (1 = 1 DH, 2 = 5 DH,
3 = 10 DH) and press Enter. Gamepad: d-pad left, right and up count, down gives.
Close the doors and leave on time.

You lose points for leaving early, running late, wrong change, leaving people
behind and missing someone's stop. The report appears at Hopital My Abdellah;
Backspace then starts the next trip. `--time 17:00` picks a later departure.

## Map data

The town is built from data © [OpenStreetMap](https://www.openstreetmap.org/copyright)
contributors, under the Open Database License. See [docs/MAPS.md](docs/MAPS.md).

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md).

## License

Copyright (C) 2026 YOZTeam and contributors.

The code is free software under the
[GNU Affero General Public License, version 3 only](LICENSE) (AGPL-3.0-only).
You may use, study, change and share it, including your own edition, as long as
you share its source under the same licence. It comes without any warranty.

Models, textures and sounds have their own terms, see
[ASSETS_LICENSE.md](ASSETS_LICENSE.md). Map data is from OpenStreetMap (ODbL).
