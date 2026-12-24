"""Writes assets/models/placeholder_bus.glb: a fictional 12 m bus made of boxes.

Standard library only. The nose points north (-z); the origin is on the road.
"""
import json
import math
import struct
from pathlib import Path

MATERIALS = {  # name: (linear RGBA, metallic, roughness)
    "body": ((0.02, 0.22, 0.16, 1.0), 0.1, 0.3),
    "roof": ((0.75, 0.75, 0.73, 1.0), 0.0, 0.5),
    "glass": ((0.02, 0.04, 0.06, 0.82), 0.0, 0.08),
    "rubber": ((0.012, 0.012, 0.012, 1.0), 0.0, 0.9),
    "lamp": ((0.9, 0.85, 0.6, 1.0), 0.0, 0.2),
}

BOXES = [  # material, centre, size
    ("body", (0, 0.90, 0), (2.55, 1.10, 12.0)),
    ("glass", (0, 2.00, 0), (2.50, 1.10, 11.8)),
    ("body", (0, 2.68, 0), (2.55, 0.26, 12.0)),
    ("roof", (0, 2.95, 0.6), (2.30, 0.30, 9.0)),
    ("lamp", (-0.85, 0.75, -6.01), (0.35, 0.18, 0.04)),
    ("lamp", (0.85, 0.75, -6.01), (0.35, 0.18, 0.04)),
]
BOXES += [("body", (x, 2.00, z), (0.06, 1.12, 0.14))
          for x in (-1.25, 1.25) for z in (-5.85, -4.2, -2.2, -0.2, 1.8, 3.8, 5.85)]
BOXES += [("rubber", (0, 0.42, z), (1.9, 0.2, 0.2)) for z in (-3.4, 2.7)]  # axles

# Wheels are separate nodes so the simulator can steer and spin them.
WHEELS = {
    "wheel_fl": (-1.14, 0.48, -3.4), "wheel_fr": (1.14, 0.48, -3.4),
    "wheel_rl": (-1.14, 0.48, 2.7), "wheel_rr": (1.14, 0.48, 2.7),
}


def wheel(radius=0.48, width=0.36, sides=14):
    """A cylinder lying along x, with a pale hub bar so rotation is visible."""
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

    def primitive(positions, normals, indices, material):
        pack = lambda rows: b"".join(struct.pack("<3f", *r) for r in rows)
        bounds = ([min(p[i] for p in positions) for i in range(3)],
                  [max(p[i] for p in positions) for i in range(3)])
        return {
            "attributes": {
                "POSITION": add(pack(positions), 34962, 5126, "VEC3", len(positions), bounds),
                "NORMAL": add(pack(normals), 34962, 5126, "VEC3", len(normals)),
            },
            "indices": add(struct.pack(f"<{len(indices)}H", *indices), 34963, 5123, "SCALAR", len(indices)),
            "material": material,
        }

    # One node per material, so the windows can be hidden in the driver's view.
    meshes, nodes = [], []
    for index, name in enumerate(MATERIALS):
        positions, normals, indices = [], [], []
        for material, centre, size in BOXES:
            if material != name:
                continue
            for normal, u, v in FACES:
                base = len(positions)
                for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
                    positions.append(tuple(
                        centre[i] + (normal[i] + u[i] * a + v[i] * b) * size[i] / 2 for i in range(3)))
                    normals.append(normal)
                indices += [base + i for i in (0, 1, 2, 0, 2, 3)]
        nodes.append({"mesh": len(meshes), "name": name})
        meshes.append({"primitives": [primitive(positions, normals, indices, index)]})

    names = list(MATERIALS)
    tyre = len(meshes)
    meshes.append({"primitives": [primitive(*wheel(), names.index("rubber"))]})
    hub = len(meshes)
    meshes.append({"primitives": [primitive(*wheel(0.14, 0.4, 4), names.index("roof"))]})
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
            for n, (c, m, r) in MATERIALS.items()],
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
