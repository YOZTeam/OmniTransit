# OmniTransit

[![CI](https://github.com/YOZTeam/OmniTransit/actions/workflows/ci.yml/badge.svg)](https://github.com/YOZTeam/OmniTransit/actions/workflows/ci.yml)
[![Security](https://github.com/YOZTeam/OmniTransit/actions/workflows/security.yml/badge.svg)](https://github.com/YOZTeam/OmniTransit/actions/workflows/security.yml)

A realistic transport simulator written in Rust: buses first, then trams, trains,
ships and aircraft.

**Status:** early development (milestone M2). You can drive a placeholder bus
around a test track.

## Build

```sh
cargo run --release -p omnitransit
```

On Linux, install the gamepad headers first: `sudo apt install libudev-dev`.

Add `-- --low` for weak graphics cards, `-- my_bus.glb` to try another model, or
`-- --screenshot shot.png` to save one frame.

| Action | Keyboard | Gamepad |
| --- | --- | --- |
| Throttle / brake | W / S or Up / Down | Right / left trigger |
| Steer | A / D or Left / Right | Left stick |
| Parking brake | Space | A |
| Drive / reverse (when stopped) | R | X |
| Change camera | C | Y |
| Look around | Right mouse button | Right stick |
| Back to start | Backspace | Start |

The bus starts with the parking brake on. In the free camera, W A S D move,
E / Q go up and down, Shift is fast and the arrows look.

## Plan

See [ROADMAP.md](ROADMAP.md). Version 1 is one city bus on a test line near
Mohammedia train station, on Windows, Linux and macOS.

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md).

## License

Source-available, **not open source**. You may contribute, but you may not publish
your own edition. See [LICENSE](LICENSE) and [ASSETS_LICENSE.md](ASSETS_LICENSE.md).
