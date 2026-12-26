#!/usr/bin/env python3
"""Turns an OpenStreetMap export into an OmniTransit map. Standard library only.

    python3 tools/import_osm.py

Coordinates are metres from the station: x east, z south. Do not edit the output
by hand, it is overwritten: put changes in the .edits.omap file next to it.
Map data (c) OpenStreetMap contributors, Open Database License.
"""

import heapq
import math
import random
import xml.etree.ElementTree as ET
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "maps/source/mohammedia.osm"
OUTPUT = ROOT / "assets/maps/mohammedia.omap"

ORIGIN = (33.6957, -7.3877)  # Mohammedia station
LINE = "6287650"  # L907 Mohammedia Rachidia - Mohammedia Facultés
FIRST_STOP, LAST_STOP = "Mosquée Mali", "Hopital My Abdellah"

# highway value: (width in metres, class)
WIDTHS = {
    "motorway": (11, "major"), "trunk": (10, "major"), "primary": (10, "major"),
    "secondary": (9, "major"), "tertiary": (8, "major"), "unclassified": (7, "minor"),
    "residential": (7, "minor"), "living_street": (5, "minor"), "service": (4, "service"),
    "track": (3, "service"), "pedestrian": (4, "foot"), "footway": (1.8, "foot"),
    "path": (1.8, "foot"), "steps": (1.8, "foot"),
}
for name in ("motorway", "trunk", "primary", "secondary", "tertiary"):
    WIDTHS[f"{name}_link"] = (6, "minor")


def project(lat, lon):
    x = (lon - ORIGIN[1]) * 111_320 * math.cos(math.radians(ORIGIN[0]))
    return (x, (ORIGIN[0] - lat) * 110_574)


def tags(element):
    return {t.get("k"): t.get("v") for t in element.findall("tag")}


def nearest_on(p, a, b):
    """The closest point to p on segment ab, and how far along it is (0..1)."""
    dx, dz = b[0] - a[0], b[1] - a[1]
    length = dx * dx + dz * dz
    t = 0.0 if length == 0 else max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / length))
    return (a[0] + dx * t, a[1] + dz * t), t


class Grid:
    """Finds things near a point."""

    def __init__(self, cell=40):
        self.cell, self.cells = cell, defaultdict(list)

    def add(self, item, x0, z0, x1, z1):
        for i in range(int(min(x0, x1) // self.cell), int(max(x0, x1) // self.cell) + 1):
            for j in range(int(min(z0, z1) // self.cell), int(max(z0, z1) // self.cell) + 1):
                self.cells[i, j].append(item)

    def near(self, p, radius):
        found = []
        for i in range(int((p[0] - radius) // self.cell), int((p[0] + radius) // self.cell) + 1):
            for j in range(int((p[1] - radius) // self.cell), int((p[1] + radius) // self.cell) + 1):
                found += self.cells.get((i, j), [])
        return found


def main():
    root = ET.parse(SOURCE).getroot()
    nodes = {n.get("id"): project(float(n.get("lat")), float(n.get("lon"))) for n in root.findall("node")}
    node_tags = {n.get("id"): tags(n) for n in root.findall("node")}
    bounds = root.find("bounds")
    west, south = project(float(bounds.get("minlat")), float(bounds.get("minlon")))
    east, north = project(float(bounds.get("maxlat")), float(bounds.get("maxlon")))

    line = next(r for r in root.findall("relation") if r.get("id") == LINE)
    line_ways = {m.get("ref") for m in line.findall("member") if m.get("type") == "way"}

    roads, rails, buildings, areas, segments = [], [], [], [], []
    for way in root.findall("way"):
        t = tags(way)
        refs = [r.get("ref") for r in way.findall("nd") if r.get("ref") in nodes]
        points = [nodes[r] for r in refs]
        if len(points) < 2 or t.get("tunnel") == "yes":
            continue
        if t.get("highway") in WIDTHS and t.get("area") != "yes":
            width, kind = WIDTHS[t["highway"]]
            oneway = t.get("oneway") in ("yes", "1") or t.get("junction") == "roundabout" or t["highway"] == "motorway"
            if t.get("lanes", "").isdigit() and kind != "foot":
                width = max(width if not oneway else 4.0, int(t["lanes"]) * 3.2)
            elif oneway and kind == "major":
                width = 7
            roads.append((kind, width, oneway, points))
            if kind != "foot":
                for i in range(len(refs) - 1):
                    segments.append((refs[i], refs[i + 1], width, oneway, way.get("id") in line_ways))
        elif t.get("railway") == "rail":
            rails.append(points)
        elif "building" in t and len(points) > 3 and refs[0] == refs[-1]:
            levels = t.get("building:levels", "")
            height = int(levels) * 3.1 if levels.isdigit() else random.Random(int(way.get("id"))).choice((7, 10, 13))
            buildings.append((height, points[:-1]))
        elif len(points) > 3 and refs[0] == refs[-1]:
            if t.get("leisure") in ("park", "pitch") or t.get("landuse") == "grass":
                areas.append(("park", points[:-1]))
            elif t.get("natural") == "water":
                areas.append(("water", points[:-1]))

    # --- the line's stops, in order, and the streets joining them ---
    members = [m.get("ref") for m in line.findall("member") if m.get("type") == "node"]
    names = [node_tags.get(r, {}).get("name") for r in members]
    stops = [(names[i], nodes[members[i]]) for i in range(names.index(FIRST_STOP), names.index(LAST_STOP) + 1)]

    graph = defaultdict(list)
    for a, b, width, oneway, on_line in segments:
        cost = math.dist(nodes[a], nodes[b]) * (0.6 if on_line else 1.0)
        graph[a].append((b, cost, width, oneway))
        if not oneway:
            graph[b].append((a, cost, width, oneway))

    def snap(p):
        """The road segment a stop belongs to, preferring the line's own ways."""
        def score(s):
            q, _ = nearest_on(p, nodes[s[0]], nodes[s[1]])
            # Stops are on streets, not in car parks and service lanes.
            return math.dist(p, q) + (0 if s[4] else 15) + (30 if s[2] <= 4 else 0)
        a, b, width, oneway, _ = min(segments, key=score)
        return a, b, width, oneway, nearest_on(p, nodes[a], nodes[b])[0]

    def shortest(starts, goals):
        queue = [(cost, node, [node]) for node, cost in starts]
        heapq.heapify(queue)
        seen = set()
        while queue:
            cost, node, path = heapq.heappop(queue)
            if node in goals:
                return path
            if node in seen:
                continue
            seen.add(node)
            for other, step, _, _ in graph[node]:
                heapq.heappush(queue, (cost + step, other, path + [other]))
        raise SystemExit("the stops are not joined by drivable roads")

    snapped = [snap(p) for _, p in stops]
    centre = [(snapped[0][4], snapped[0][2], snapped[0][3])]
    previous = None
    for here, there in zip(snapped, snapped[1:]):
        a, b, width, oneway, point = here
        starts = [(b, math.dist(point, nodes[b]))]
        if not oneway and (previous is None or previous != b):
            starts.append((a, math.dist(point, nodes[a])))
        goals = {there[0]} if there[3] else {there[0], there[1]}
        path = shortest(starts, goals)
        for i, node in enumerate(path):
            edge = next((e for e in graph[path[i - 1]] if e[0] == node), None) if i else None
            w, o = (edge[2], edge[3]) if edge else (width, oneway)
            centre.append((nodes[node], w, o))
        previous = path[-2] if len(path) > 1 else None
        centre.append((there[4], there[2], there[3]))

    # Drop repeats and the small there-and-back spurs left by snapping.
    clean = []
    for item in centre:
        if clean and math.dist(clean[-1][0], item[0]) < 0.5:
            continue
        while len(clean) > 1:
            u = (clean[-1][0][0] - clean[-2][0][0], clean[-1][0][1] - clean[-2][0][1])
            v = (item[0][0] - clean[-1][0][0], item[0][1] - clean[-1][0][1])
            if (u[0] * v[0] + u[1] * v[1]) / (math.hypot(*u) * math.hypot(*v) + 1e-9) > -0.9:
                break
            clean.pop()
        clean.append(item)

    # Traffic keeps to the right.
    route = []
    for i, (p, width, oneway) in enumerate(clean):
        a, b = clean[max(i - 1, 0)][0], clean[min(i + 1, len(clean) - 1)][0]
        dx, dz = b[0] - a[0], b[1] - a[1]
        length = math.hypot(dx, dz) or 1
        shift = 0 if oneway else width / 4
        route.append((p[0] - dz / length * shift, p[1] + dx / length * shift))

    stop_lines = []
    for (name, _), s in zip(stops, snapped):
        i = min(range(len(route) - 1), key=lambda i: math.dist(s[4], nearest_on(s[4], route[i], route[i + 1])[0]))
        a, b = route[i], route[i + 1]
        on_route, _ = nearest_on(s[4], a, b)
        heading = math.atan2(b[0] - a[0], -(b[1] - a[1]))
        stop_lines.append((on_route, heading, name))

    # --- placeholder houses where the map has none ---
    road_grid, built = Grid(), Grid()
    for kind, width, _, points in roads:
        for a, b in zip(points, points[1:]):
            road_grid.add((a, b, width), a[0], a[1], b[0], b[1])
    for a, b in zip(route, route[1:]):
        road_grid.add((a, b, 6), a[0], a[1], b[0], b[1])
    for rail in rails:
        for a, b in zip(rail, rail[1:]):
            road_grid.add((a, b, 8), a[0], a[1], b[0], b[1])

    def box_of(points):
        xs, zs = [p[0] for p in points], [p[1] for p in points]
        return (min(xs), min(zs), max(xs), max(zs))

    for _, points in buildings + areas:
        built.add(box_of(points), *box_of(points))

    def free(points):
        x0, z0, x1, z1 = box_of(points)
        if any(x0 < b[2] and x1 > b[0] and z0 < b[3] and z1 > b[1] for b in built.near(((x0 + x1) / 2, (z0 + z1) / 2), 30)):
            return False
        centre_point = ((x0 + x1) / 2, (z0 + z1) / 2)
        for a, b, width in road_grid.near(centre_point, 25):
            # Test the middle, corners and edge midpoints.
            samples = [centre_point] + points + [((p[0] + q[0]) / 2, (p[1] + q[1]) / 2)
                                                 for p, q in zip(points, points[1:] + points[:1])]
            if any(math.dist(p, nearest_on(p, a, b)[0]) < width / 2 + 2.0 for p in samples):
                return False
        return west < x0 and x1 < east and north < z0 and z1 < south

    rng = random.Random(907)
    real = len(buildings)
    for kind, width, _, points in roads:
        if kind not in ("minor", "major"):
            continue
        for a, b in zip(points, points[1:]):
            length = math.dist(a, b)
            if length < 10:
                continue
            ux, uz = (b[0] - a[0]) / length, (b[1] - a[1]) / length
            for n in range(int(length // 13)):
                along = 6.5 + n * 13
                for side in (-1, 1):
                    depth, front = rng.uniform(8, 11), rng.uniform(9, 12)
                    out = width / 2 + 3.0 + depth / 2
                    cx, cz = a[0] + ux * along - uz * side * out, a[1] + uz * along + ux * side * out
                    corners = [(cx + ux * i * front / 2 - uz * j * depth / 2, cz + uz * i * front / 2 + ux * j * depth / 2)
                               for i, j in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
                    if free(corners):
                        buildings.append((rng.choice((7, 7, 10, 10, 13, 16)), corners))
                        built.add(box_of(corners), *box_of(corners))

    def text(points):
        return " ".join(f"{x:.1f},{z:.1f}" for x, z in points)

    lines = ["# OmniTransit map 1. Generated by tools/import_osm.py.",
             "# Map data (c) OpenStreetMap contributors, ODbL 1.0.",
             f"bounds {west:.1f} {north:.1f} {east:.1f} {south:.1f}",
             # Casabus lists L907 at 5 DH; departures follow its half-hour pattern.
             "fare 5", "timetable 06:30 20:30 30"]
    lines += [f"area {kind} {text(points)}" for kind, points in areas]
    lines += [f"road {kind} {width:.1f} {int(oneway)} {text(points)}" for kind, width, oneway, points in roads]
    lines += [f"rail {text(points)}" for points in rails]
    lines += [f"building {height:.1f} {text(points)}" for height, points in buildings]
    lines += [f"route {text(route)}"]
    lines += [f"stop {p[0]:.1f} {p[1]:.1f} {h:.4f} {name}" for p, h, name in stop_lines]
    OUTPUT.write_text("\n".join(lines) + "\n", encoding="utf-8")
    total = sum(math.dist(a, b) for a, b in zip(route, route[1:]))
    print(f"{len(roads)} roads, {real} mapped + {len(buildings) - real} generated buildings, "
          f"{len(stop_lines)} stops, route {total:.0f} m, {OUTPUT.stat().st_size // 1024} KiB")


if __name__ == "__main__":
    main()
