# Changelog

## Unreleased

- Licence: the code is now under AGPL-3.0-only.
- Faster on integrated graphics: the 3D view is limited to 900 lines (720 with
  `--low`) and upscaled, `--scale` overrides it; cheaper shadow edges; near
  things are drawn first.
- PBR surface maps for the town (relief, roughness, shading), reflections on
  glass and paint, and glTF normal, roughness and occlusion textures for models.
- Sky computed from atmospheric scattering that follows the game clock, with
  sunrise, sunset and night, and colour grading.
- Graphics (M6): textured roads, pavements and buildings with windows, kerbs,
  trees, palms and street lamps, a new sky and lighting, and a more detailed bus.
- Repository, Rust workspace, automation and website (M0).
- Renderer (M1): glTF models, sun lighting, shadows, sky, fog, free camera,
  low quality setting and screenshots.
- Service (M5): timetabled departures, passengers getting on and off, fares and
  change, an on-screen panel and an end-of-trip score.
- World (M4): a Mohammedia district imported from OpenStreetMap, drawn in tiles,
  with building collisions, six stops of line L907 and next-stop guidance.
- Bus systems (M3): battery and engine start, 6-speed automatic gearbox,
  compressed air with compressor and spring brake, doors with interlock, lights
  and indicators, and a 3D cab with clickable switches and working gauges.
- Driving (M2): bus physics, test track with slalom and bus bay, chase, driver
  and free cameras, keyboard and gamepad.
