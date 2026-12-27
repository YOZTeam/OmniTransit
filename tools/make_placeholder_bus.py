"""Writes assets/models/placeholder_bus.glb: a fictional 12 m bus made of simple shapes.

Standard library only. The nose points north (-z); the origin is on the road.
"""
import json
import math
import struct
import zlib
from pathlib import Path

MATERIALS = {  # name: (linear RGBA, metallic, roughness)
    "body": ((0.02, 0.22, 0.16, 1.0), 0.1, 0.2),
    "roof": ((0.75, 0.75, 0.73, 1.0), 0.0, 0.5),
    "glass": ((0.02, 0.04, 0.06, 0.82), 0.0, 0.08),
    "rubber": ((0.012, 0.012, 0.012, 1.0), 0.0, 0.9),
    "floor": ((0.09, 0.09, 0.10, 1.0), 0.0, 0.8),
    "dash": ((0.035, 0.038, 0.045, 1.0), 0.0, 0.6),
    "seat": ((0.03, 0.06, 0.22, 1.0), 0.0, 0.9),
    "lamp_white": ((0.9, 0.85, 0.6, 1.0), 0.0, 0.2),
    "lamp_amber": ((0.75, 0.28, 0.0, 1.0), 0.0, 0.3),
    "lamp_red": ((0.45, 0.01, 0.01, 1.0), 0.0, 0.3),
    "grip": ((0.16, 0.17, 0.19, 1.0), 0.1, 0.45),
    "needle": ((0.85, 0.08, 0.02, 1.0), 0.0, 0.4),
    "trim": ((0.008, 0.009, 0.011, 1.0), 0.0, 0.25),
    "stripe": ((0.80, 0.55, 0.06, 1.0), 0.1, 0.35),
    "metal": ((0.55, 0.56, 0.58, 1.0), 0.8, 0.35),
    "rail": ((0.85, 0.55, 0.0, 1.0), 0.2, 0.35),
}

# The nose points to -z, the driver sits on the left (-x), doors are on the right.
DOORS = {"front": (-5.55, -4.35), "rear": (-0.25, 1.25)}

BOXES = [  # material, centre, size
    ("floor", (0, 0.45, 0), (2.50, 0.10, 11.9)),
    ("body", (-1.24, 0.90, 0), (0.07, 1.10, 12.0)),
    ("body", (0, 0.90, -5.96), (2.48, 1.10, 0.08)),
    ("body", (0, 0.90, 5.96), (2.48, 1.10, 0.08)),
    ("body", (1.24, 0.90, -5.775), (0.07, 1.10, 0.45)),
    ("body", (1.24, 0.90, -2.30), (0.07, 1.10, 4.10)),
    ("body", (1.24, 0.90, 3.625), (0.07, 1.10, 4.75)),
    ("glass", (-1.24, 2.00, 0), (0.03, 1.10, 11.9)),
    ("glass", (0, 2.00, -5.97), (2.46, 1.10, 0.03)),
    ("glass", (0, 2.00, 5.97), (2.46, 1.10, 0.03)),
    ("glass", (1.24, 2.00, -5.775), (0.03, 1.10, 0.45)),
    ("glass", (1.24, 2.00, -2.30), (0.03, 1.10, 4.10)),
    ("glass", (1.24, 2.00, 3.625), (0.03, 1.10, 4.75)),
    ("dash", (-0.62, 0.90, -5.62), (1.20, 0.80, 0.50)),
    ("seat", (-0.70, 1.05, -4.55), (0.50, 0.12, 0.45)),
    ("seat", (-0.70, 1.45, -4.28), (0.50, 0.75, 0.10)),
]
BOXES += [("seat", (x, z_y, z), size) for x in (-0.82, 0.82) for z in (-2.6, -1.6, 2.4, 3.4, 4.4)
          for z_y, size in ((0.95, (0.75, 0.10, 0.45)),)]
BOXES += [("seat", (x, 1.30, z + 0.24), (0.75, 0.65, 0.08))
          for x in (-0.82, 0.82) for z in (-2.6, -1.6, 2.4, 3.4, 4.4)]
BOXES += [("body", (x, 2.00, z), (0.06, 1.12, 0.10))
          for x, zs in ((-1.25, (-5.92, -4.2, -2.2, -0.2, 1.8, 3.8, 5.92)),
                        (1.25, (-5.55, -4.35, -2.2, -0.25, 1.25, 3.8, 5.92)))
          for z in zs]
BOXES += [("rubber", (0, 0.42, z), (1.9, 0.2, 0.2)) for z in (-3.4, 2.7)]  # axles

# Outside details. Right-hand spans leave the doorways free.
RIGHT = ((-6.0, -5.55), (-4.35, -0.25), (1.25, 6.0))
for x, spans in ((-1.28, ((-6.0, 6.0),)), (1.28, RIGHT)):
    for z0, z1 in spans:
        middle, length = (z0 + z1) / 2, z1 - z0
        BOXES += [
            ("trim", (x, 1.47, middle), (0.02, 0.07, length)),  # under the windows
            ("trim", (x, 2.55, middle), (0.02, 0.07, length)),  # over them
            ("stripe", (x, 1.30, middle), (0.015, 0.09, length)),
            ("trim", (x, 0.43, middle), (0.02, 0.16, length)),  # skirt
        ]
for z, out in ((-6.02, -1), (6.02, 1)):
    BOXES += [
        ("trim", (0, 0.47, z + out * 0.04), (2.56, 0.24, 0.10)),  # bumper
        ("roof", (0, 0.66, z), (0.52, 0.12, 0.012)),  # number plate
        ("trim", (0, 1.47, z - out * 0.02), (2.50, 0.07, 0.03)),
        ("stripe", (0, 1.30, z - out * 0.035), (2.48, 0.09, 0.015)),
    ]
BOXES += [("trim", (x, 2.00, -5.99), (0.07, 1.12, 0.06)) for x in (-1.22, 1.22)]
BOXES += [("trim", (x, 1.68, -6.0), (0.025, 0.40, 0.015)) for x in (-0.35, 0.55)]  # wipers
BOXES += [("trim", (x, 1.52, -6.0), (0.50, 0.025, 0.015)) for x in (-0.58, 0.32)]
BOXES += [("trim", (0, 0.85, 6.02), (1.5, 0.45, 0.02))]  # engine hatch
BOXES += [("body", (0, 0.66 + i * 0.09, 6.035), (1.3, 0.025, 0.012)) for i in range(5)]
# Mirrors on arms ahead of the front corners.
for side in (-1, 1):
    BOXES += [
        ("trim", (side * 1.38, 2.48, -6.05), (0.30, 0.04, 0.05)),
        ("trim", (side * 1.52, 2.34, -6.10), (0.04, 0.30, 0.05)),
        ("trim", (side * 1.52, 2.00, -6.10), (0.20, 0.42, 0.09)),
        ("metal", (side * 1.52, 2.00, -6.052), (0.16, 0.36, 0.006)),
    ]
# Handrails inside.
BOXES += [("rail", (x, 1.50, z), (0.04, 2.00, 0.04))
          for x, z in ((1.05, -4.30), (0.45, -2.1), (-0.45, 0.6), (1.05, -0.30), (1.05, 1.30), (0.45, 2.9))]
BOXES += [("rail", (x, 2.38, 0.8), (0.035, 0.035, 8.0)) for x in (-0.55, 0.55)]
# Vents on the roof unit.
BOXES += [("trim", (0, 3.135, -1.6 + i * 0.3), (1.2, 0.012, 0.14)) for i in range(8)]

# Shapes along the length of the bus: material, outline in (x, y), from z, to z.
PRISMS = [
    ("body", [(-1.275, 2.55), (1.275, 2.55), (1.275, 2.72), (1.12, 2.87), (-1.12, 2.87), (-1.275, 2.72)],
     -6.04, 6.04),
    ("roof", [(-1.05, 2.87), (1.05, 2.87), (0.88, 3.13), (-0.88, 3.13)], -2.2, 1.6),
    ("roof", [(-0.85, 2.87), (0.85, 2.87), (0.72, 3.05), (-0.72, 3.05)], 2.4, 5.0),
    ("roof", [(-0.75, 2.87), (0.75, 2.87), (0.64, 3.00), (-0.64, 3.00)], -4.9, -3.0),
]
# The dark arches over the wheels.
for z in (-3.4, 2.7):
    for x0, x1 in ((-1.335, -1.27), (1.27, 1.335)):
        ring = [(math.cos(math.pi * i / 10), math.sin(math.pi * i / 10)) for i in range(11)]
        for (c0, s0), (c1, s1) in zip(ring, ring[1:]):
            outline = [(z + 0.54 * c0, 0.48 + 0.54 * s0), (z + 0.66 * c0, 0.48 + 0.66 * s0),
                       (z + 0.66 * c1, 0.48 + 0.66 * s1), (z + 0.54 * c1, 0.48 + 0.54 * s1)]
            PRISMS.append(("trim", outline, x0, x1, "x"))

# Wheels are separate nodes so the simulator can steer and spin them.
WHEELS = {
    "wheel_fl": (-1.14, 0.48, -3.4), "wheel_fr": (1.14, 0.48, -3.4),
    "wheel_rl": (-1.14, 0.48, 2.7), "wheel_rr": (1.14, 0.48, 2.7),
}


def wheel(radius=0.48, width=0.36, sides=20):
    """A cylinder lying along x."""
    positions, normals, indices = [], [], []
    ring = [(math.cos(2 * math.pi * i / sides), math.sin(2 * math.pi * i / sides)) for i in range(sides)]
    for i in range(sides):
        (c0, s0), (c1, s1) = ring[i], ring[(i + 1) % sides]
        base = len(positions)
        for x, c, s in ((-1, c0, s0), (1, c0, s0), (1, c1, s1), (-1, c1, s1)):
            positions.append((x * width / 2, c * radius, s * radius))
            normals.append((0.0, c, s))
        indices += [base + j for j in (0, 2, 1, 0, 3, 2)]
        for x in (-1, 1):
            base = len(positions)
            positions += [(x * width / 2, 0.0, 0.0), (x * width / 2, c0 * radius, s0 * radius),
                          (x * width / 2, c1 * radius, s1 * radius)]
            normals += [(float(x), 0.0, 0.0)] * 3
            indices += [base, base + 1, base + 2] if x > 0 else [base, base + 2, base + 1]
    return positions, normals, indices

FACES = [  # normal, then two tangents
    ((1, 0, 0), (0, 0, -1), (0, 1, 0)), ((-1, 0, 0), (0, 0, 1), (0, 1, 0)),
    ((0, 1, 0), (1, 0, 0), (0, 0, -1)), ((0, -1, 0), (1, 0, 0), (0, 0, 1)),
    ((0, 0, 1), (1, 0, 0), (0, 1, 0)), ((0, 0, -1), (-1, 0, 0), (0, 1, 0)),
]


# Named parts the simulator animates or lets you click. A part is a list of
# (material, centre, size) boxes relative to its own pivot.
PARTS = []


def part(name, pivot, boxes, tilt=0.0):
    PARTS.append((name, pivot, boxes, tilt))


# Door leaves: two per door, hinged at the outer edges.
for door, (z0, z1) in DOORS.items():
    half = (z1 - z0) / 2
    for leaf, hinge, side in (("a", z0, 1), ("b", z1, -1)):
        part(f"door_{door}_{leaf}", (1.24, 0.50, hinge), [
            ("body", (0, 0.35, side * half / 2), (0.05, 0.70, half - 0.01)),
            ("glass", (0, 1.38, side * half / 2), (0.03, 1.36, half - 0.01)),
            ("dash", (0, 1.38, side * (half - 0.03)), (0.06, 1.38, 0.05)),
        ])

part("lamp_head", (0, 0.75, -6.01), [("lamp_white", (x, 0, 0), (0.35, 0.18, 0.04)) for x in (-0.85, 0.85)])
part("lamp_tail", (0, 0.95, 6.01), [("lamp_red", (x, 0, 0), (0.25, 0.30, 0.04)) for x in (-0.95, 0.95)])
for side, x in (("left", -1.15), ("right", 1.15)):
    part(f"lamp_{side}", (x, 0.75, 0), [("lamp_amber", (0, 0, z), (0.16, 0.16, 0.06)) for z in (-6.02, 6.02)])
part("lamp_interior", (0, 2.53, 0), [("lamp_white", (x, 0, 0), (0.18, 0.03, 9.0)) for x in (-0.75, 0.75)])

# The dashboard panel is tilted towards the driver. Parts on it use its
# coordinates: u to the right, v up the panel.
TILT = -0.95  # radians about x
PANEL = (-0.63, 1.42, -5.34)


def on_panel(u, v, lift=0.0):
    c, s = math.cos(TILT), math.sin(TILT)
    return (PANEL[0] + u, PANEL[1] + v * c - lift * s, PANEL[2] + v * s + lift * c)


part("panel", PANEL, [("dash", (0, 0, -0.03), (1.14, 0.46, 0.05))], TILT)

# name, label, u, v
SWITCHES = [
    ("battery", "BAT", -0.50, 0.12), ("engine", "ENG", -0.41, 0.12),
    ("headlights", "HEAD", -0.50, 0.02), ("interior", "INT", -0.41, 0.02),
    ("left", "<", -0.50, -0.08), ("right", ">", -0.41, -0.08), ("hazards", "HAZ", -0.455, -0.17),
    ("drive", "D", 0.32, 0.12), ("neutral", "N", 0.41, 0.12), ("reverse", "R", 0.50, 0.12),
    ("door_front", "DR1", 0.32, 0.02), ("door_rear", "DR2", 0.41, 0.02), ("parking", "P", 0.41, -0.08),
]

# name, label, u, v
GAUGES = [("speed", "KMH", -0.11, 0.09), ("rpm", "RPM", 0.11, 0.09), ("air", "AIR", 0.20, -0.09)]
for name, _, u, v in GAUGES:
    part(f"needle_{name}", on_panel(u, v, 0.012), [("needle", (0, 0.032, 0), (0.007, 0.075, 0.004))], TILT)

# A ring of short bars around a hub.
part("steering_wheel", (-0.70, 1.24, -5.08), [
    ("grip", (0.23 * math.cos(a), 0.23 * math.sin(a), 0), (0.05, 0.05, 0.03))
    for a in (2 * math.pi * i / 28 for i in range(28))
] + [("grip", (0, 0, 0), (0.44, 0.035, 0.02)), ("grip", (0, -0.11, 0), (0.05, 0.22, 0.02))], -0.75)

FONT = {  # 3x5 pixels, one int per row
    "A": (2, 5, 7, 5, 5), "B": (6, 5, 6, 5, 6), "D": (6, 5, 5, 5, 6), "E": (7, 4, 6, 4, 7),
    "G": (3, 4, 5, 5, 3), "H": (5, 5, 7, 5, 5), "I": (7, 2, 2, 2, 7), "K": (5, 5, 6, 5, 5),
    "M": (5, 7, 7, 5, 5), "N": (6, 5, 5, 5, 5), "P": (6, 5, 6, 4, 4), "R": (6, 5, 6, 5, 5),
    "T": (7, 2, 2, 2, 2), "Z": (7, 1, 2, 4, 7), "1": (2, 6, 2, 2, 7), "2": (6, 1, 2, 4, 7),
    "<": (1, 2, 4, 2, 1), ">": (4, 2, 1, 2, 4), "O": (2, 5, 5, 5, 2), "L": (4, 4, 4, 4, 7),
    "0": (7, 5, 5, 5, 7), "7": (7, 1, 2, 2, 2), "9": (7, 5, 7, 1, 7), " ": (0, 0, 0, 0, 0),
}


def label_png(text, size=64, dial=False):
    """A square texture: white text on dark, with tick marks for a gauge."""
    pixels = [[(28, 30, 36)] * size for _ in range(size)]
    scale = max(1, min(6, (size - 8) // (4 * len(text))))
    if dial:
        scale = 2
        for i in range(11):
            angle = math.radians(225 - i * 27)
            for r in range(24, 30):
                pixels[int(32 - r * math.sin(angle))][int(32 + r * math.cos(angle))] = (235, 235, 230)
    left = (size - (4 * len(text) - 1) * scale) // 2
    top = 42 if dial else (size - 5 * scale) // 2
    for n, letter in enumerate(text):
        for row, bits in enumerate(FONT[letter]):
            for col in range(3):
                if bits & (4 >> col):
                    for y in range(scale):
                        for x in range(scale):
                            pixels[top + row * scale + y][left + (n * 4 + col) * scale + x] = (240, 240, 232)
    return png(pixels)


def sign_png(text):
    """A destination display: amber letters on black."""
    scale, width = 4, (4 * len(text) - 1) * 4 + 16
    pixels = [[(10, 10, 10)] * width for _ in range(5 * scale + 8)]
    for n, letter in enumerate(text):
        for row, bits in enumerate(FONT[letter]):
            for col in range(3):
                if bits & (4 >> col):
                    for y in range(scale):
                        for x in range(scale):
                            pixels[4 + row * scale + y][8 + (n * 4 + col) * scale + x] = (255, 170, 20)
    return png(pixels)


def png(pixels):
    raw = b"".join(b"\0" + b"".join(bytes(p) for p in row) for row in pixels)

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", len(pixels[0]), len(pixels), 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def quad(width, height):
    """A rectangle in the x/y plane facing +z, with texture coordinates."""
    x, y = width / 2, height / 2
    positions = [(-x, -y, 0), (x, -y, 0), (x, y, 0), (-x, y, 0)]
    return positions, [(0, 0, 1)] * 4, [0, 1, 2, 0, 2, 3], [(0, 1), (1, 1), (1, 0), (0, 0)]


def box_geometry(boxes):
    positions, normals, indices = [], [], []
    for centre, size in boxes:
        for normal, u, v in FACES:
            base = len(positions)
            for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
                positions.append(tuple(
                    centre[i] + (normal[i] + u[i] * a + v[i] * b) * size[i] / 2 for i in range(3)))
                normals.append(normal)
            indices += [base + i for i in (0, 1, 2, 0, 2, 3)]
    return positions, normals, indices


def prism_geometry(outline, start, end, axis="z"):
    """A convex outline pulled along z (outline in x, y) or x (outline in z, y)."""
    def at(p, d):
        return (p[0], p[1], d) if axis == "z" else (d, p[1], p[0])

    def normal_of(a, b, c):
        u = [b[i] - a[i] for i in range(3)]
        v = [c[i] - a[i] for i in range(3)]
        n = (u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0])
        length = math.hypot(*n) or 1.0
        return tuple(x / length for x in n)

    middle = [sum(p[i] for p in outline) / len(outline) for i in range(2)]
    centre = at(middle, (start + end) / 2)
    faces = [[at(a, start), at(b, start), at(b, end), at(a, end)]
             for a, b in zip(outline, outline[1:] + outline[:1])]
    faces += [[at(p, d) for p in outline] for d in (start, end)]
    positions, normals, indices = [], [], []
    for face in faces:
        normal = normal_of(*face[:3])
        # Point outwards, and wind the corners to match.
        if sum(normal[i] * (face[0][i] - centre[i]) for i in range(3)) < 0:
            face = face[::-1]
            normal = tuple(-x for x in normal)
        base = len(positions)
        positions += face
        normals += [normal] * len(face)
        for i in range(1, len(face) - 1):
            indices += [base, base + i, base + i + 1]
    return positions, normals, indices


def merge(shapes):
    positions, normals, indices = [], [], []
    for p, n, i in shapes:
        indices += [len(positions) + j for j in i]
        positions += p
        normals += n
    return positions, normals, indices


def tilted(angle):
    """A rotation about x as a glTF quaternion."""
    return [math.sin(angle / 2), 0.0, 0.0, math.cos(angle / 2)]


def main():
    blob = bytearray()
    views, accessors = [], []

    def add(data, target, component, kind, count, bounds=None):
        views.append({"buffer": 0, "byteOffset": len(blob), "byteLength": len(data), "target": target})
        blob.extend(data)
        blob.extend(b"\0" * (-len(blob) % 4))
        accessor = {"bufferView": len(views) - 1, "componentType": component, "count": count, "type": kind}
        if bounds:
            accessor["min"], accessor["max"] = bounds
        accessors.append(accessor)
        return len(accessors) - 1

    def primitive(positions, normals, indices, material, uvs=None):
        pack = lambda rows: b"".join(struct.pack(f"<{len(rows[0])}f", *r) for r in rows)
        bounds = ([min(p[i] for p in positions) for i in range(3)],
                  [max(p[i] for p in positions) for i in range(3)])
        attributes = {
            "POSITION": add(pack(positions), 34962, 5126, "VEC3", len(positions), bounds),
            "NORMAL": add(pack(normals), 34962, 5126, "VEC3", len(normals)),
        }
        if uvs:
            attributes["TEXCOORD_0"] = add(pack(uvs), 34962, 5126, "VEC2", len(uvs))
        return {
            "attributes": attributes,
            "indices": add(struct.pack(f"<{len(indices)}H", *indices), 34963, 5123, "SCALAR", len(indices)),
            "material": material,
        }

    names = list(MATERIALS)
    meshes, nodes, images, extra_materials = [], [], [], []

    def node(name, primitives, translation=(0, 0, 0), tilt=0.0, rotation=None):
        nodes.append({"mesh": len(meshes), "name": name, "translation": list(translation),
                      "rotation": rotation or tilted(tilt)})
        meshes.append({"primitives": primitives})

    def textured(name, data, translation, width, height, roughness=0.9, **turn):
        views.append({"buffer": 0, "byteOffset": len(blob), "byteLength": len(data)})
        blob.extend(data)
        blob.extend(b"\0" * (-len(blob) % 4))
        images.append({"bufferView": len(views) - 1, "mimeType": "image/png"})
        extra_materials.append({
            "name": name,
            "pbrMetallicRoughness": {"baseColorTexture": {"index": len(images) - 1},
                                     "metallicFactor": 0.0, "roughnessFactor": 0.9}})
        extra_materials[-1]["pbrMetallicRoughness"]["roughnessFactor"] = roughness
        positions, normals, indices, uvs = quad(width, height)
        material = len(names) + len(extra_materials) - 1
        node(name, [primitive(positions, normals, indices, material, uvs)], translation, **turn)

    def labelled(name, label, translation, size, dial=False):
        textured(name, label_png(label, dial=dial), translation, size, size, tilt=TILT)

    # One node per material, so the windows can be hidden in the driver's view.
    for index, name in enumerate(names):
        boxes = [(centre, size) for material, centre, size in BOXES if material == name]
        shapes = [prism_geometry(*rest) for material, *rest in PRISMS if material == name]
        if boxes:
            shapes.append(box_geometry(boxes))
        if shapes:
            node(name, [primitive(*merge(shapes), index)])

    for name, pivot, boxes, tilt in PARTS:
        primitives = []
        for index, material in enumerate(names):
            mine = [(centre, size) for m, centre, size in boxes if m == material]
            if mine:
                primitives.append(primitive(*box_geometry(mine), index))
        node(name, primitives, pivot, tilt)

    for name, label, u, v in SWITCHES:
        labelled(f"sw_{name}", label, on_panel(u, v, 0.008), 0.075)
    for name, label, u, v in GAUGES:
        labelled(f"dial_{name}", label, on_panel(u, v, 0.004), 0.19 if name != "air" else 0.14, dial=True)

    # Line number and destination at the front, the number again at the back.
    textured("sign_front", sign_png("907 HOPITAL"), (0, 2.70, -6.047), 1.9, 0.27, rotation=[0.0, 1.0, 0.0, 0.0])
    textured("sign_rear", sign_png("907"), (0, 2.70, 6.047), 0.6, 0.27)

    tyre = len(meshes)
    meshes.append({"primitives": [primitive(*wheel(), names.index("rubber"))]})
    hub = len(meshes)
    nuts = [((x, 0.17 * math.cos(a), 0.17 * math.sin(a)), (0.02, 0.05, 0.05))
            for x in (-0.195, 0.195) for a in (2 * math.pi * i / 6 for i in range(6))]
    meshes.append({"primitives": [
        primitive(*wheel(0.29, 0.375, 20), names.index("metal")),
        primitive(*wheel(0.10, 0.41, 8), names.index("roof")),
        # Dark nuts, so that turning is visible.
        primitive(*box_geometry(nuts), names.index("trim")),
    ]})
    for name, position in WHEELS.items():
        nodes.append({"mesh": tyre, "name": name, "translation": position})
        nodes.append({"mesh": hub, "name": name, "translation": position})

    document = {
        "asset": {"version": "2.0", "generator": "OmniTransit tools/make_placeholder_bus.py"},
        "scene": 0,
        "scenes": [{"nodes": list(range(len(nodes)))}],
        "nodes": nodes,
        "meshes": meshes,
        "materials": [
            {"name": n, "alphaMode": "BLEND" if c[3] < 1 else "OPAQUE",
             "pbrMetallicRoughness": {"baseColorFactor": c, "metallicFactor": m, "roughnessFactor": r}}
            for n, (c, m, r) in MATERIALS.items()] + extra_materials,
        "images": images,
        "textures": [{"source": i} for i in range(len(images))],
        "buffers": [{"byteLength": len(blob)}],
        "bufferViews": views,
        "accessors": accessors,
    }
    text = json.dumps(document, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    out = Path(__file__).resolve().parent.parent / "assets" / "models" / "placeholder_bus.glb"
    total = 12 + 8 + len(text) + 8 + len(blob)
    out.write_bytes(
        struct.pack("<4sII", b"glTF", 2, total)
        + struct.pack("<I4s", len(text), b"JSON") + text
        + struct.pack("<I4s", len(blob), b"BIN\0") + blob)


if __name__ == "__main__":
    main()
