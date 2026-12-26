# Maps

| File | What it is |
| --- | --- |
| `maps/source/mohammedia.osm` | Export from openstreetmap.org |
| `assets/maps/mohammedia.omap` | Generated map the simulator loads. Do not edit |
| `assets/maps/mohammedia.edits.omap` | Your hand edits, applied after the map |

After changing the source or the importer, run `python3 tools/import_osm.py`.

## Editing by hand

Add lines to the edits file. Positions are metres from Mohammedia station, x east
and z south.

```
# Remove the buildings around a point
clear 120 -40 15
# Change the fare and the departures (first, last, minutes between)
fare 6
timetable 06:00 22:00 20
# Add a building 12 m high
building 12 100,-60 130,-60 130,-40 100,-40
```

To fix streets or stop names for everyone, edit them on openstreetmap.org and
export again.

## What is real and what is not

Streets, railway, stops and the line come from OpenStreetMap. The export has only
247 buildings, so the importer adds placeholder houses along the streets.

Map data © OpenStreetMap contributors, Open Database License 1.0.
