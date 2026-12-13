"""Compile the pinned Grab3D character rigs into the live game's skin format.

Run from any directory with a local download cache as the single argument.
See v2/art/people/README.md for dependencies, attribution and source URLs.
"""

import ctypes
import hashlib
import io
import json
import struct
import sys
import urllib.request
from pathlib import Path

import meshoptimizer
import numpy as np
from people_surface import brow_reference, finish, reshape
from PIL import Image

DEST = Path(__file__).resolve().parents[1] / "art" / "people"
SOURCES = {
    "business-woman": "56b7f7e3917760cb7b86aa8ef4011940431fd8d379264472955f47b45d2cff0a",
    "construction-worker": "4f0a51d4d1108c5b3d70be25be97bce18984a9e0923dc6feb1ec3d63c4154b81",
    "female-mechanic": "253671b5eee8ea4b0b55f689d829f028996a99597c3a7cee5bf286f695300e71",
    "hiker": "1235034c1d7224aeba9a51fe528bf80a19cd37ba67a8897a4a07d8781b96fbb1",
    "hoodie-teen": "19a4e86810479ce1586b8447b97f8de2186341534795b22305e904c70e2527f9",
    "man-in-t-shirt": "fd28741177f5dda9942aa444b3035d11d07d80f7b70044445ececb1586d98d5f",
    "teacher": "c4af74d248629be783bd3a28500f4ac693cbfbe1e71934dbbb6805d564bf772a",
    "woman-in-sweater": "6241e2c7e4cd75aa4f303919b1fe78407bb5d30baa2f6b874f6fb9054420dc83",
}
JOINTS = [
    "Hips",
    "LeftUpLeg",
    "LeftLeg",
    "LeftFoot",
    "LeftToeBase",
    "RightUpLeg",
    "RightLeg",
    "RightFoot",
    "RightToeBase",
    "Spine02",
    "Spine01",
    "Spine",
    "LeftShoulder",
    "LeftArm",
    "LeftForeArm",
    "LeftHand",
    "neck",
    "Head",
    "head_end",
    "headfront",
    "RightShoulder",
    "RightArm",
    "RightForeArm",
    "RightHand",
]
PEDESTRIANS = ("man-in-t-shirt", "woman-in-sweater", "business-woman", "teacher")
TYPES = {5126: "<f4", 5123: "<u2", 5125: "<u4", 5121: "u1"}
DIMS = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}


def source(name, cache):
    path = cache / f"{name}.glb"
    if not path.exists():
        url = f"https://grab3d.com/dl/{name}-rigged/{name}-rigged.glb"
        urllib.request.urlretrieve(url, path)
    raw = path.read_bytes()
    if hashlib.sha256(raw).hexdigest() != SOURCES[name]:
        raise ValueError(f"{path} differs from the pinned source")
    size = struct.unpack_from("<I", raw, 12)[0]
    document = json.loads(raw[20 : 20 + size])
    data = raw[28 + size :]

    def read(index):
        a = document["accessors"][index]
        view = document["bufferViews"][a["bufferView"]]
        columns = DIMS[a["type"]]
        t = np.dtype(TYPES[a["componentType"]])
        return np.ndarray(
            (a["count"], columns),
            dtype=t,
            buffer=data,
            offset=view.get("byteOffset", 0) + a.get("byteOffset", 0),
            strides=(view.get("byteStride", columns * t.itemsize), t.itemsize),
        ).copy()

    def texture(index, width):
        image = document["images"][document["textures"][index]["source"]]
        v = document["bufferViews"][image["bufferView"]]
        start = v.get("byteOffset", 0)
        with Image.open(io.BytesIO(data[start : start + v["byteLength"]])) as im:
            return im.convert("RGB").resize((width, width), Image.Resampling.LANCZOS)

    return document, read, texture


class Output:
    def __init__(self, name):
        self.data = bytearray()
        self.doc = {
            "asset": {
                "version": "2.0",
                "generator": "kwtycoon people.py",
                "extras": {
                    "license": "CC0-1.0",
                    "source": f"https://grab3d.com/models/characters/{name}/",
                },
            },
            "bufferViews": [],
            "accessors": [],
            "images": [],
            "textures": [],
            "materials": [],
        }

    def view(self, raw):
        self.data += bytes(-len(self.data) % 4)
        items = self.doc["bufferViews"]
        items.append(
            {"buffer": 0, "byteOffset": len(self.data), "byteLength": len(raw)}
        )
        self.data += raw
        return len(items) - 1

    def accessor(self, a, component, dimension, position=False):
        assert np.all(np.isfinite(a))
        desc = {
            "bufferView": self.view(a.astype(TYPES[component]).tobytes()),
            "type": dimension,
            "componentType": component,
            "count": len(a),
        }
        if dimension != "MAT4":
            self.doc["bufferViews"][desc["bufferView"]]["target"] = (
                34963 if dimension == "SCALAR" else 34962
            )
        if position:
            desc.update(min=a.min(axis=0).tolist(), max=a.max(axis=0).tolist())
        self.doc["accessors"].append(desc)
        return len(self.doc["accessors"]) - 1

    def image(self, image):
        stream = io.BytesIO()
        image.save(stream, format="JPEG", quality=90, subsampling=0)
        index = len(self.doc["images"])
        self.doc["images"].append(
            {"bufferView": self.view(stream.getvalue()), "mimeType": "image/jpeg"}
        )
        self.doc["textures"].append({"source": index})
        return {"index": index}

    def save(self, name):
        self.data += bytes(-len(self.data) % 4)
        self.doc["buffers"] = [{"byteLength": len(self.data)}]
        meta = json.dumps(self.doc, separators=(",", ":")).encode()
        meta += b" " * (-len(meta) % 4)
        glb = (
            struct.pack(
                "<4sIII4s",
                b"glTF",
                2,
                28 + len(meta) + len(self.data),
                len(meta),
                b"JSON",
            )
            + meta
            + struct.pack("<I4s", len(self.data), b"BIN\0")
            + self.data
        )
        (DEST / f"{name}.glb").write_bytes(glb)


def anatomy(attributes, pivots):
    """Retain an even grid of original vertices on the face, hair and hands.

    A purely geometric error metric collapses small, smooth skin surfaces at
    the same rate as a flat trouser panel. Preserve nearby landmarks instead.
    """
    pos = attributes["POSITION"]
    joints = attributes["JOINTS_0"]
    weights = attributes["WEIGHTS_0"]
    hands = (((joints == 15) | (joints == 23)) * weights).sum(axis=1)
    head = pos[:, 1] > pivots[17, 1] - 0.015
    locked = np.zeros(len(pos), np.uint8)
    for mask, spacing in ((head, 0.0085), (hands > 0.35, 0.0055)):
        vertices = np.flatnonzero(mask)
        voxels = np.rint(pos[vertices] / spacing).astype(np.int32)
        representatives = np.unique(voxels, axis=0, return_index=True)[1]
        locked[vertices[representatives]] = 1
    return locked


def finger_pivots(attributes, pivots, name):
    """Split the original rigid palms at the knuckles and first finger joint."""
    # Signed z - side*x offsets through the web between thumb and index,
    # measured on each scan (left and right hands, metres).
    webs = {
        "man-in-t-shirt": (0.011, 0.016),
        "woman-in-sweater": (0.019, 0.020),
        "business-woman": (0.025, 0.036),
        "teacher": (0.040, 0.040),
        "construction-worker": (0.036, 0.045),
        "female-mechanic": (0.014, 0.021),
        "hiker": (0.065, 0.067),
        "hoodie-teen": (0.036, 0.039),
    }
    additions = []
    j = attributes["JOINTS_0"]
    w = attributes["WEIGHTS_0"]
    for index, hand in enumerate((15, 23)):
        local = attributes["POSITION"] - pivots[hand]
        eligible = ((j == hand) * w).sum(axis=1) > 0.05
        d = -local[:, 1]
        proximal = len(pivots) + len(additions)
        for length in (0.105, 0.152):
            band = eligible & (abs(d - length) < 0.014)
            point = np.median(local[band], axis=0)
            point[1] = -length
            additions.append(pivots[hand] + point)
        # Keep the thumbs in the palm group. Bend the other fingers with
        # smooth overlap across both hinge lines.
        active = eligible & (d > 0.055)
        t = d[active]
        x = local[active, 0]
        z = local[active, 2]
        # A hard cutoff through a thumb tears its tip when the hand
        # closes on the handle. Feather the hinge across the web.
        offset = z - (x if index == 0 else -x)
        curl = np.clip((webs[name][index] + 0.008 - offset) / 0.016, 0.0, 1.0)
        a = np.clip((t - 0.088) / 0.034, 0.0, 1.0) * curl
        b = np.clip((t - 0.139) / 0.026, 0.0, 1.0) * curl
        w[active] = np.column_stack((1 - a, a - b, b, np.zeros_like(t)))
        j[active] = [hand, proximal, proximal + 1, 0]
    return np.vstack((pivots, additions))


def shoe_weights(attributes, pivot):
    """Keep a bending knee from lifting the heel of a planted shoe."""
    joints = attributes["JOINTS_0"]
    weights = attributes["WEIGHTS_0"]
    height = attributes["POSITION"][:, 1]
    for ankle in (3, 7):
        # Move shin influence to the ankle below the shoe collar while
        # retaining toe flexion. Feather the fabric over the ankle joint.
        u = np.clip((pivot[ankle, 1] + 0.016 - height) / 0.080, 0, 1)
        amount = u * u * (3 - 2 * u)
        shin = joints == ankle - 1
        heel = joints == ankle
        moved = (weights * shin).sum(axis=1) * amount
        assert np.all(heel[moved > 0].sum(axis=1) == 1)
        weights[shin] *= 1 - np.broadcast_to(amount[:, None], weights.shape)[shin]
        weights += heel * moved[:, None]


def outsole(pos, joints, weights, feet, pivot):
    """Pack eight real outsole samples per shoe for in-between pose contacts."""
    patches = []
    for ankle, side in ((3, 1), (7, -1)):
        idx = pos[:, 0] * side > 0
        p = pos[idx]
        # Start with four corners of the tread. Add vertices that touch
        # the pavement during heel strike and push-off.
        corners = np.array([[x, 1, z] for x in (-0.11, 0.11) for z in (-0.32, 0.32)])
        picks = list((p @ corners.T).argmin(axis=0))
        y = feet[:, idx, 1]
        for _ in range(4):
            gap = y[:, picks].min(axis=1) - y.min(axis=1)
            picks.append(y[gap.argmax()].argmin())
        toe = ((joints[idx] == ankle + 1) * weights[idx]).sum(axis=1)[picks, None]
        a = (p[picks] - pivot[ankle]) * (1 - toe)
        b = (p[picks] - pivot[ankle + 1]) * toe
        patches.append(np.hstack((a, b, toe)))
    return np.vstack(patches).astype("<f4").tobytes()


def pavement_walk(walk, attributes, pivot):
    """Measure travel at the soles, keeping the support foot on the pavement."""
    from scipy.spatial.transform import Rotation

    # Use weighted shoe vertices, since the heel and toe on these rigs roll
    # independently and the ankle joint never touches the ground.
    mask = attributes["POSITION"][:, 1] < 0.061
    pos = attributes["POSITION"][mask]
    joints = attributes["JOINTS_0"][mask]
    weights = attributes["WEIGHTS_0"][mask]
    rot = Rotation.from_quat(walk[:, :, 3:].reshape(-1, 4)).as_matrix()
    rot = rot.reshape(len(walk), len(pivot), 3, 3)
    local = (pos[:, None, :] - pivot[joints]) * weights[..., None]
    feet = np.einsum("tmnji,mni->tmj", rot[:, joints], local)
    feet += np.einsum("tmnj,mn->tmj", walk[:, joints, :3], weights)

    # Recover displacement from the contact patch between consecutive
    # samples, including the last-to-first interval. Reject large spikes at
    # heel strike when support passes between two differently moving feet.
    nxt = np.roll(feet, -1, axis=0)
    height = (feet[:, :, 1] + nxt[:, :, 1]) / 2
    contact = np.clip(1 - (height - height.min(axis=1, keepdims=True)) / 0.007, 0, 1)
    delta = np.einsum("tmj,tm->tj", feet - nxt, contact)
    delta /= contact.sum(axis=1, keepdims=True)
    step = np.median(delta[:, 2])
    delta[:, 2] = np.clip(delta[:, 2], step * 0.75, step * 1.25)
    stride = delta[:, 2].sum()

    # The game advances its root at a constant rate. Retain cyclic sway,
    # absorbing only deviations from that travel into the whole body.
    correction = np.roll((delta - delta.mean(axis=0)).cumsum(axis=0), 1, axis=0)
    correction[:, 1] = -feet[:, :, 1].min(axis=1)
    walk[:, :, :3] += correction[:, None, :]
    assert walk.shape == (25, 24, 7) and np.isfinite(walk).all()
    assert 1.25 < stride < 1.70
    patches = outsole(pos, joints, weights, feet, pivot)
    return struct.pack("<f", stride) + walk.astype("<f4").tobytes() + patches


def gait(doc, read, offset, pedestrian=None):
    """Bake source animation channels in the body's metre-scale rest basis."""
    from scipy.spatial.transform import Rotation

    skin = doc["skins"][0]
    joints = skin["joints"]
    root = next(n for n in doc["nodes"] if joints[0] in n.get("children", []))
    scale = root["scale"][0]
    origin = np.array(root.get("translation", [0.0, 0.0, 0.0])) - offset
    inverse = (
        read(skin["inverseBindMatrices"])
        .reshape(-1, 4, 4)
        .transpose(0, 2, 1)[:, :3, :3]
    )
    inverse = Rotation.from_matrix(inverse).as_matrix()

    def sample(animation):
        props = {}
        keys = len(read(animation["samplers"][0]["input"]))
        # The final key on customer walks is still in stance. Dropping it
        # would skip about 5 cm of travel at every loop boundary.
        count = keys if pedestrian else keys - 1
        for channel in animation["channels"]:
            target = channel["target"]
            name = target["path"]
            sampler = animation["samplers"][channel["sampler"]]
            frames = read(sampler["output"])
            assert len(frames) in (2, keys)
            if len(frames) == 2:
                frames = np.stack([frames[0]] * count)
            else:
                frames = frames[:count]
            props[target["node"], name] = frames
        points = np.empty((count, 24, 3))
        rotations = np.empty((count, 24, 4))

        def visit(n, parent, base, factor):
            r = Rotation.from_quat(props[n, "rotation"]).as_matrix()
            point = base + (
                parent @ (props[n, "translation"] * factor)[:, :, None]
            ).squeeze(-1)
            world = parent @ r
            k = joints.index(n)
            points[:, k, :] = point
            rotations[:, k, :] = Rotation.from_matrix(world @ inverse[k]).as_quat()
            for child in doc["nodes"][n].get("children", []):
                visit(child, world, point, factor * props[n, "scale"])

        visit(joints[0], np.eye(3), origin, scale)
        return np.concatenate([points, rotations], axis=-1)

    if pedestrian:
        walk = next(a for a in doc["animations"] if a["name"] == "walk")
        return pavement_walk(sample(walk), *pedestrian)
    clip = {animation["name"]: sample(animation) for animation in doc["animations"]}
    # Remove the auto-rigger's small ground clearance, retaining flight in runs.
    clip["walk"][:, :, 1] -= 0.018
    clip["run"][:, :, 1] -= 0.010
    data = np.concatenate([clip["walk"], clip["run"]])
    assert data.shape == (39, 24, 7) and np.isfinite(data).all()
    return data.astype("<f4").tobytes()


def compile_model(name, cache):
    doc, read, texture = source(name, cache)
    out = Output(name)
    p = doc["meshes"][0]["primitives"][0]
    attributes = {k: read(i) for k, i in p["attributes"].items()}
    indices = read(p["indices"]).flatten()
    skin = doc["skins"][0]
    assert [doc["nodes"][n]["name"] for n in skin["joints"]] == JOINTS
    # The runtime solves absolute joint rotations in metres. Strip the authoring
    # hierarchy, bind rotations and animation clips, keeping the original pivots.
    matrices = read(skin["inverseBindMatrices"]).reshape(-1, 4, 4)
    pivot = np.linalg.inv(matrices)[:, 3, :3].copy()
    offset = pivot[0] * [1, 0, 1]
    pivot -= offset
    pos = attributes["POSITION"]
    pos -= offset
    locked = anatomy(attributes, pivot)
    pivot = finger_pivots(attributes, pivot, name)
    names = JOINTS + ["LeftKnuckles", "LeftFingers", "RightKnuckles", "RightFingers"]
    bind = np.tile(np.eye(4), (len(names), 1, 1))
    bind[:, 3, :3] = -pivot
    nodes = [{"name": name, "mesh": 0, "skin": 0}]
    nodes += [
        {"name": joint, "translation": point.tolist()}
        for joint, point in zip(names, pivot)
    ]
    joint_ids = list(range(1, len(nodes)))
    root = len(nodes)
    nodes.append({"name": "Armature", "children": joint_ids})
    out.doc.update(
        nodes=nodes,
        scene=0,
        scenes=[{"nodes": [0, root]}],
        skins=[
            {
                "joints": joint_ids,
                "skeleton": root,
                "inverseBindMatrices": out.accessor(bind, 5126, "MAT4"),
            }
        ],
    )

    # Protect normal and texture gradients during edge collapse. Use surviving
    # vertices' original skin weights, including seams shared across UV islands.
    target = np.empty_like(indices)
    n = meshoptimizer.simplify_with_attributes(
        target,
        indices,
        pos,
        np.hstack((attributes["NORMAL"], attributes["TEXCOORD_0"])),
        np.array([0.012] * 3 + [0.04] * 2, np.float32),
        vertex_lock=locked,
        target_index_count=3 * 44000,
        target_error=ctypes.c_float(0.015),
    )
    keep, remap = np.unique(target[:n], return_inverse=True)
    assert len(keep) < 65535 and 110000 < n < 146000
    assert np.allclose(
        np.linalg.norm(attributes["NORMAL"][keep], axis=1), 1, atol=0.001
    )
    assert attributes["JOINTS_0"][keep].max() < len(names)
    assert np.isfinite(pivot).all() and len(names) == len(pivot) == 28
    pedestrian = None
    if name in PEDESTRIANS:
        shoe_weights(attributes, pivot)
        # Measure only the retained vertices of the final game mesh.
        pedestrian = ({k: a[keep] for k, a in attributes.items()}, pivot[:24])
    (DEST / f"{name}.gait").write_bytes(gait(doc, read, offset, pedestrian))
    attributes["JOINTS_0"][attributes["WEIGHTS_0"] == 0] = 0
    reshape(name, attributes["POSITION"], attributes["NORMAL"], pivot[17])
    attrs = {}
    for key, a in attributes.items():
        a = a[keep]
        if key == "WEIGHTS_0":
            a /= a.sum(axis=1, keepdims=True)
        attrs[key] = out.accessor(
            a,
            5123 if key == "JOINTS_0" else 5126,
            f"VEC{a.shape[1]}",
            key == "POSITION",
        )
    primitive = {
        "attributes": attrs,
        "indices": out.accessor(remap, 5123, "SCALAR"),
        "material": 0,
    }
    out.doc["meshes"] = [{"primitives": [primitive]}]
    material = doc["materials"][0]
    pbr = material["pbrMetallicRoughness"]
    reference = None
    if name in ("hoodie-teen", "construction-worker"):
        reference = brow_reference(source("man-in-t-shirt", cache))
        out.doc["asset"]["extras"]["detailSource"] = (
            "https://grab3d.com/models/characters/man-in-t-shirt/"
        )
    uniforms, normal_map, surface_map = finish(
        name,
        attributes,
        indices,
        pivot,
        texture(pbr["baseColorTexture"]["index"], 1536),
        texture(material["normalTexture"]["index"], 1024),
        texture(pbr["metallicRoughnessTexture"]["index"], 768),
        reference,
    )
    normal = out.image(normal_map)
    surface = out.image(surface_map)
    for color in uniforms:
        out.doc["materials"].append(
            {
                "normalTexture": normal,
                "occlusionTexture": surface,
                "pbrMetallicRoughness": {
                    "baseColorTexture": out.image(color),
                    "metallicRoughnessTexture": surface,
                },
            }
        )
    out.save(name)
    print(f"{name}: {n // 3} triangles, {len(keep)} split vertices")


if __name__ == "__main__":
    cache_dir = Path(sys.argv[1])
    cache_dir.mkdir(parents=True, exist_ok=True)
    DEST.mkdir(parents=True, exist_ok=True)
    for model in SOURCES:
        compile_model(model, cache_dir)
