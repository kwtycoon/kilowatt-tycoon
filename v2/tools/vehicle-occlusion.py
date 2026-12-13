"""Rebuild the local vehicle vertex shading. Requires bpy and numpy.

Run node v2/tools/vehicles.mjs to verify the six CC BY source GLBs first.
Output is one linear light multiplier per POSITION vertex in glTF primitive
order. The model, materials and original GLB files remain unchanged.
"""

import json
from pathlib import Path
import struct
import sys

import bpy  # noqa: F401 - loads Blender's mathutils module
from mathutils.bvhtree import BVHTree
import numpy as np


ART = Path(__file__).resolve().parents[1] / "art" / "vehicles"
MODELS = ("electric-fastback", "hot-hatchback", "luxury-suv", "sport-sedan",
          "scooter", "street-motorcycle")


def read(path):
    data = path.read_bytes()
    length = struct.unpack_from("<I", data, 12)[0]
    scene = json.loads(data[20:20+length])

    def array(index):
        channel = scene["accessors"][index]
        view = scene["bufferViews"][channel["bufferView"]]
        size = {"SCALAR": 1, "VEC3": 3}[channel["type"]]
        dtype = np.dtype({5121: "u1", 5123: "<u2", 5125: "<u4", 5126: "<f4"}[channel["componentType"]])
        offset = 28 + length + view.get("byteOffset", 0) + channel.get("byteOffset", 0)
        return np.ndarray((channel["count"], size), dtype, data, offset=offset,
                          strides=(view.get("byteStride", size*dtype.itemsize), dtype.itemsize))

    for mesh in scene["meshes"]:
        # Each moving part, including the wheel shared by all four hubs, is
        # baked in isolation. The geometry turns together with its occlusion.
        primitives = []
        for primitive in mesh["primitives"]:
            material = scene["materials"][primitive["material"]]["name"]
            attrs = primitive["attributes"]
            primitives.append((material, array(attrs["POSITION"]), array(attrs["NORMAL"]),
                               array(primitive["indices"]).reshape(-1, 3)))
        yield mesh["name"], primitives


def ambient(parts, reach):
    # Visible lights, glazing, panel gaps and alpha cards shouldn't cast
    # opaque shadows across seats, lenses or the paint on a moving door.
    ignore = ("Glass", "Lens", "Gap", "LED", "Lamp_", "Mesh_", "Screen", "Dials", "Plate")
    vertices, triangles = [], []
    for name, xyz, _, indices in parts:
        if not name.startswith(ignore):
            triangles.extend((indices.astype(np.int32) + len(vertices)).tolist())
            vertices.extend(xyz.tolist())
    tree = BVHTree.FromPolygons(vertices, triangles, all_triangles=True)
    samples = 56
    # Deterministic cosine-weighted spiral. Contact darkening falls to zero
    # at reach. Two short edge-aware smoothing passes remove sampling noise.
    i = np.arange(samples) + 0.5
    theta = i * 2.399963229728653
    r = np.sqrt(i / samples)
    spiral = np.stack([r * np.cos(theta), r * np.sin(theta), np.sqrt(1 - i/samples)], 1)
    for name, xyz, normals, indices in parts:
        if name.startswith(ignore):
            yield bytes([255]) * len(xyz)
            continue
        n = normals / np.maximum(1e-9, np.linalg.norm(normals, axis=1, keepdims=True))
        tangent = np.cross(n, np.where(abs(n[:, 1:2]) > 0.88, (1, 0, 0), (0, 1, 0)))
        tangent /= np.maximum(1e-9, np.linalg.norm(tangent, axis=1, keepdims=True))
        frames = np.stack([tangent, np.cross(n, tangent), n], axis=1)
        origins = xyz + n * 0.0018
        blocked = np.zeros(len(xyz))
        for k, (origin, frame) in enumerate(zip(origins.tolist(), frames)):
            weight = 0.
            for direction in (spiral @ frame).tolist():
                distance = tree.ray_cast(origin, direction, reach)[3]
                if distance is not None:
                    weight += 1. - (distance/reach)**0.65
            blocked[k] = weight / samples
        a, b = indices.ravel(), indices[:, [1, 2, 0]].ravel()
        w = np.clip(np.sum(n[a] * n[b], axis=1), 0, 1) ** 2
        w /= 1 + np.linalg.norm(xyz[a] - xyz[b], axis=1) / 0.05
        for _ in range(2):
            strength = np.bincount(a, weights=w, minlength=len(n))
            blocked = (blocked + np.bincount(a, weights=blocked[b] * w, minlength=len(n))) / (1 + strength)
        yield np.rint(255 * (1 - 0.8 * blocked)).astype("u1").tobytes()


def bake(model):
    output = bytearray()
    for mesh, parts in read(ART / (model + ".glb")):
        reach = 0.16 if mesh != "Body" else 0.24 if model in MODELS[-2:] else 0.43
        for shading in ambient(parts, reach):
            output.extend(shading)
    (ART / (model + ".ao")).write_bytes(output)
    print(model, len(output), "vertices", flush=True)


if __name__ == "__main__":
    for model in sys.argv[1:] or MODELS:
        bake(model)
