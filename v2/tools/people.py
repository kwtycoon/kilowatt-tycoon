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
import people_hands as hands
import people_shoes as shoes
from people_detail import Body
from people_surface import LANDMARKS, brow_reference, finish, project, raster, reshape
from PIL import Image
from scipy.spatial import cKDTree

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
    "elderly-woman": "62345960beb594398aaaf2cb970076e88796fd39da00eb8de92b98965e6e7843",
    "female-athlete": "c40e86e7e3566990b46472e231b21eb5e10581a1491fc453b49f062c45c332f6",
    "female-pilot": "43ae16b900c09edb0c6464f1157a5b9d4c6c3709c0e6634c18d4a1f0c4dc1c09",
    "fisherman": "3986f102ad6828cd1b54c24cfda640dbab4b55d577f2c13eb4967bf8830b387a",
    "guitarist": "da08615c9870bcf786c9d1db357faa2c646e0f3a469a01a01830cefd3a15778f",
    "jungle-explorer": "b3c869c2f9c1f7c9b043e015455262b6dffa834ffbc29ed30e44ffe7bc0fa332",
    "mechanic": "05142fc3469def0cf51d719b6f66b144e3737aa939f22f4f84f9a1a2f4992978",
    "teen-girl": "c449ec257223834990d05b68ee30b79850d76b1552aff449cfa5970e2d4998bb",
    "businessman": "f50a22d464f1a5a4d72422d5db5edd82b6f709c59d94789fc560e31c1bdff19b",
    "firefighter": "ecf3080c8cb37b7020111bd848e1bf6dca95254b785d11dde28de069bc8dfd1f",
    "nurse": "5d4125b7e3e8e95a69658c5de980fb2dd525d30e2654d42f94ee7e157d993bf6",
    "woman": "a9f2bcf774e3e9d19416c99c68a6d73041b17808def97fddf72c50d71a8b2b8c",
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
RUNNERS = {
    "construction-worker",
    "female-mechanic",
    "hiker",
    "hoodie-teen",
    "teen-girl",
    "jungle-explorer",
}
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
    """Retain an even grid of original vertices on the face, cuffs and shoes.

    A purely geometric error metric collapses small, smooth skin surfaces at
    the same rate as a flat trouser panel. Preserve nearby landmarks instead.
    """
    pos = attributes["POSITION"]
    joints = attributes["JOINTS_0"]
    weights = attributes["WEIGHTS_0"]
    wrists = (((joints == 15) | (joints == 23)) * weights).sum(axis=1)
    head = pos[:, 1] > min(pivots[17, 1] - 0.015, pivots[16, 1])
    locked = np.zeros(len(pos), np.uint8)
    cuffs = (wrists > 0.18) & (pos[:, 1] > min(pivots[[15, 23], 1]) - 0.092)
    shoes = pos[:, 1] < 0.155
    for mask, spacing in ((head, 0.0085), (cuffs, 0.0055), (shoes, 0.008)):
        vertices = np.flatnonzero(mask)
        voxels = np.rint(pos[vertices] / spacing).astype(np.int32)
        representatives = np.unique(voxels, axis=0, return_index=True)[1]
        locked[vertices[representatives]] = 1
    return locked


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
        # Some cuffs have only shin influence. Give the heel a slot by
        # borrowing a zero-weight channel; never create a second ankle.
        need = np.flatnonzero((moved > 0) & ~heel.any(axis=1))
        free = weights[need].argmin(axis=1)
        assert np.all(weights[need, free] == 0)
        joints[need, free] = ankle
        heel[need, free] = True
        shin[need, free] = False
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


def plant(walk, pivot):
    """Roll onto the heel, hold the entire tread, then leave on the toe.

    Capture the foot's heading at mid stance. Several source animations
    leave the shoe on its inside edge even when it carries the full load.
    Blend to a level sole during that part of the step. A toe joint still
    flexes independently on the way into and out of contact.
    """
    from scipy.spatial.transform import Rotation

    load = []
    for ankle, start in ((3, 8), (7, 20)):
        frame = (np.arange(len(walk)) - start + 6) % len(walk) - 6
        t = np.clip(1.0 - np.maximum(-frame, frame - 7) / 3.0, 0.0, 1.0)
        t = t * t * (3.0 - 2.0 * t)
        load.append(t)
        forward = Rotation.from_quat(walk[start + 3, ankle, 3:]).as_matrix()[:, 2]
        flat = Rotation.from_euler("y", np.arctan2(forward[0], forward[2]))
        for joint in (ankle, ankle + 1):
            source = Rotation.from_quat(walk[:, joint, 3:])
            delta = (flat * source.inv()).as_rotvec()
            result = Rotation.from_rotvec(delta * t[:, None]) * source
            walk[:, joint, 3:] = result.as_quat()
        shoe = Rotation.from_quat(walk[:, ankle, 3:])
        walk[:, ankle + 1, :3] = walk[:, ankle, :3] + shoe.apply(
            pivot[ankle + 1] - pivot[ankle]
        )
    return np.array(load)


def lift_shoe(walk, ankle, offsets):
    """Bend the knee to lift a trailing toe. Preserve both bone lengths."""
    from scipy.spatial.transform import Rotation

    for row in np.flatnonzero(offsets > 1e-6):
        chain = walk[row, ankle - 2 : ankle + 2]
        hip, knee, heel = chain[:3, :3].copy()
        thigh = knee - hip
        shin = heel - knee
        raised = heel + [0.0, offsets[row], 0.0]
        axis = raised - hip
        span = np.linalg.norm(axis)
        axis /= span
        pole = thigh - axis * (axis @ thigh)
        pole /= max(np.linalg.norm(pole), 1e-8)
        along = (thigh @ thigh - shin @ shin + span**2) / (2.0 * span)
        target = hip + along * axis + np.sqrt(max(0.0, thigh @ thigh - along**2)) * pole
        for j, start, end in ((0, thigh, target - hip), (1, shin, raised - target)):
            adjust = np.cross(start, end)
            angle = np.arctan2(np.linalg.norm(adjust), start @ end)
            adjust *= angle / max(np.linalg.norm(adjust), 1e-8)
            q = Rotation.from_rotvec(adjust) * Rotation.from_quat(chain[j, 3:])
            chain[j, 3:] = q.as_quat()
        chain[1, :3] = target
        chain[2:, 1] += offsets[row]


def footprint(poses, pos, joints, weights, pivot):
    """Apply the same ankle and toe skin weights used by the vertex shader."""
    from scipy.spatial.transform import Rotation

    rot = Rotation.from_quat(poses[:, :, 3:].reshape(-1, 4)).as_matrix()
    rot = rot.reshape(len(poses), len(pivot), 3, 3)
    local = (pos[:, None, :] - pivot[joints]) * weights[..., None]
    feet = np.einsum("tmnji,mni->tmj", rot[:, joints], local)
    feet += np.einsum("tmnj,mn->tmj", poses[:, joints, :3], weights)
    return feet


def sprint(run, feet):
    """Recover the running step from the two short contacts per cycle.

    There is no standing pose in the middle of a run. Keep both aerial
    phases and lower the body just as the forefoot starts carrying weight.
    """
    lowest = feet[:, :, 1].min(axis=1)
    air = np.clip((lowest - 0.029) / 0.035, 0.0, 1.0)
    air = air * air * (3.0 - 2.0 * air)
    run[:, :, 1] -= (lowest * (1.0 - air) + 0.010 * air)[:, None]
    nxt = np.roll(feet, -1, axis=0)
    y = (feet[:, :, 1] + nxt[:, :, 1]) * 0.5
    w = np.clip(1.0 - (y - y.min(axis=1, keepdims=True)) / 0.007, 0.0, 1.0)
    advance = np.sum((feet[:, :, 2] - nxt[:, :, 2]) * w, axis=1) / np.sum(w, axis=1)
    contact = (air == 0.0) & (np.roll(air, -1) == 0.0)
    speed = np.median(advance[contact])
    delta = np.where(contact, advance, speed)
    stride = delta.sum()
    run[:, :, 2] += np.roll((delta - delta.mean()).cumsum(), 1)[:, None]
    assert run.shape == (15, 24, 7) and np.isfinite(run).all()
    assert 2.0 < stride < 4.3
    return struct.pack("<f", stride) + run.astype("<f4").tobytes()


def head_landmarks(name, pos, pivot):
    """Locate the cup lid on the face and leave space for the crown in a cab."""
    center, _, _, _, level, _ = LANDMARKS[name]
    x, y, z = ((pos - pivot[17]) * 1000.0).T
    depth = z[(abs(x - center) < 12.0) & (abs(y - level) < 7.0)].max()
    # The hip joint is 71 mm above the cushion. Include hair and headwear.
    seated = pos[:, 1].max() - pivot[1, 1] + 0.079
    return struct.pack(
        "<4f", center * 0.001, level * 0.001, (depth + 1.0) * 0.001, seated
    )


def pavement_walk(name, walk, run, attributes, pivot):
    """Measure travel at the soles, keeping the support foot on the pavement."""
    # Use weighted shoe vertices, since the heel and toe on these rigs roll
    # independently and the ankle joint never touches the ground.
    load = plant(walk, pivot)
    mask = attributes["POSITION"][:, 1] < 0.061
    pos = attributes["POSITION"][mask]
    joints = attributes["JOINTS_0"][mask]
    weights = attributes["WEIGHTS_0"][mask]
    feet = footprint(walk, pos, joints, weights, pivot)
    running = b""
    patches = feet
    if run is not None:
        ground = footprint(run, pos, joints, weights, pivot)
        patches = np.concatenate([feet, ground])
        running = sprint(run, ground)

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
    on_ground = np.maximum(*load)
    raised = np.zeros((2, len(walk)))
    for i, ankle in enumerate((3, 7)):
        side = pos[:, 0] * (1 - 2 * i) > 0
        floor = feet[:, side, 1].min(axis=1)
        # During weight transfer lift the trailing toe if the new support
        # would send it under the pavement. Otherwise move the body as one.
        lift = (floor - feet[:, :, 1].min(axis=1)) * load[i]
        raised[1 - i] += lift
        pinned = (load[i] == 1.0) & (np.roll(load[i], -1) == 1.0)
        ankle_delta = walk[:, ankle, :3] - np.roll(walk[:, ankle, :3], -1, axis=0)
        delta[pinned] = ankle_delta[pinned]
    # A complete stride must end on the same centreline. Distribute the
    # sideways correction only over weight transfers, never the flat tread.
    moving = 1.0 - np.minimum(on_ground, np.roll(on_ground, -1))
    delta[:, 0] -= delta[:, 0].sum() * moving / moving.sum()
    for i, ankle in enumerate((3, 7)):
        lift_shoe(walk, ankle, raised[i])
        feet[:, pos[:, 0] * (1 - 2 * i) > 0, 1] += raised[i, :, None]
    stride = delta[:, 2].sum()

    # The game advances its root at a constant rate. Retain cyclic sway,
    # absorbing only deviations from that travel into the whole body.
    correction = np.roll((delta - delta.mean(axis=0)).cumsum(axis=0), 1, axis=0)
    correction[:, 1] = -feet[:, :, 1].min(axis=1)
    walk[:, :, :3] += correction[:, None, :]
    assert walk.shape == (25, 24, 7) and np.isfinite(walk).all()
    assert 1.25 < stride < 1.70
    samples = outsole(pos, joints, weights, patches, pivot)
    head = head_landmarks(name, attributes["POSITION"], pivot)
    return (
        struct.pack("<f", stride)
        + walk.astype("<f4").tobytes()
        + samples
        + head
        + running
    )


def body_joints(doc, attributes):
    """Keep the canonical body even when the source includes rigid fingers."""
    ids = doc["skins"][0]["joints"]
    names = [doc["nodes"][j]["name"] for j in ids]
    keep = [names.index(name) for name in JOINTS]
    if names != JOINTS:
        # The auburn-haired character already has 30 finger bones. Retire
        # them with the hands they drove and retain both original wrists.
        for k in (15, 23):
            del doc["nodes"][ids[keep[k]]]["children"]
        mapping = []
        for name in names:
            for hand in ("LeftHand", "RightHand"):
                if name.startswith(hand):
                    name = hand
            mapping.append(JOINTS.index(name))
        joints = np.array(mapping, dtype=np.uint16)[attributes["JOINTS_0"]]
        weights = attributes["WEIGHTS_0"]
        for column in range(1, 4):
            for slot in range(column):
                same = joints[:, column] == joints[:, slot]
                weights[same, slot] += weights[same, column]
                weights[same, column] = 0.0
        joints[weights == 0] = 0
        attributes["JOINTS_0"] = joints
    return keep


def gait(doc, read, offset, joint_ids, name, attributes, pivot):
    """Bake source animation channels in the body's metre-scale rest basis."""
    from scipy.spatial.transform import Rotation

    skin = doc["skins"][0]
    joints = [skin["joints"][k] for k in joint_ids]
    root = next(n for n in doc["nodes"] if joints[0] in n.get("children", []))
    scale = root["scale"][0]
    origin = np.array(root.get("translation", [0.0, 0.0, 0.0])) - offset
    inverse = (
        read(skin["inverseBindMatrices"])
        .reshape(-1, 4, 4)[joint_ids]
        .transpose(0, 2, 1)[:, :3, :3]
    )
    inverse = Rotation.from_matrix(inverse).as_matrix()

    def sample(animation):
        props = {}
        keys = len(read(animation["samplers"][0]["input"]))
        # The final key on customer walks is still in stance. Dropping it
        # would skip about 5 cm of travel at every loop boundary.
        count = keys if animation["name"] == "walk" else keys - 1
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

    clips = {a["name"]: a for a in doc["animations"]}
    run = sample(clips["run"]) if name in RUNNERS else None
    return pavement_walk(name, sample(clips["walk"]), run, attributes, pivot)


def seam_anchors(attributes, indices, pivot, projection, locked):
    """Protect narrow UV islands when a collapse would cut across a bend.

    Check the proposed low-poly skin against the full model in the exact
    texel grid used for painting. Only anchor near a mismatch. Locking all
    seam vertices can more than double the skinning cost of a busy rig.
    """
    p = attributes["POSITION"]
    uv = attributes["TEXCOORD_0"]
    size = projection.shape[1]
    points = uv * np.float32(size)
    relative = (p - pivot[17]) * 1000.0
    tree = None
    old = locked.sum()
    for y, x, ids, w in raster(indices.reshape(-1, 3), points, size):
        xyz = np.einsum("njk,nj->nk", relative[ids], w)
        delta = xyz - projection[y, x]
        cross = np.einsum("ij,ij->i", delta, delta) > 15.0**2
        if not cross.any():
            continue
        if tree is None:
            tree = cKDTree(np.column_stack((p, uv)))
        query = np.column_stack(
            (
                xyz[cross] * 0.001 + pivot[17],
                (x[cross] + 0.5) / size,
                (y[cross] + 0.5) / size,
            )
        )
        distance, near = tree.query(query, k=6)
        locked[near[distance < 0.019]] = 1
    return old < locked.sum()


def reduce_body(attributes, indices, pivot, space):
    """Keep the anatomical landmarks and finish with clean texture edges."""
    pos = attributes["POSITION"]
    locked = anatomy(attributes, pivot)
    target = np.empty_like(indices)
    features = np.hstack((attributes["NORMAL"], attributes["TEXCOORD_0"]))
    projection = np.stack(space[:3], axis=-1)
    for attempt in range(3):
        n = meshoptimizer.simplify_with_attributes(
            target,
            indices,
            pos,
            features,
            np.array([0.012] * 3 + [0.04] * 2, np.float32),
            vertex_lock=locked,
            target_index_count=3 * 44000,
            target_error=ctypes.c_float(0.015),
        )
        if attempt == 2 or not seam_anchors(
            attributes, target[:n], pivot, projection, locked
        ):
            break
    assert 110000 < n < 255000
    return np.unique(target[:n], return_inverse=True)


def compile_model(name, cache):
    doc, read, texture = source(name, cache)
    out = Output(name)
    p = doc["meshes"][0]["primitives"][0]
    attributes = {k: read(i) for k, i in p["attributes"].items()}
    indices = read(p["indices"]).flatten()
    skin = doc["skins"][0]
    joint_order = body_joints(doc, attributes)
    # The runtime solves absolute joint rotations in metres. Strip the authoring
    # hierarchy, bind rotations and animation clips, keeping the original pivots.
    matrices = read(skin["inverseBindMatrices"]).reshape(-1, 4, 4)[joint_order]
    pivot = np.linalg.inv(matrices)[:, 3, :3].copy()
    offset = pivot[0] * [1, 0, 1]
    pivot -= offset
    pos = attributes["POSITION"]
    pos -= offset
    reshape(name, pos, attributes["NORMAL"], pivot[17])
    space = project(attributes, indices, pivot, 1536)
    keep, remap = reduce_body(attributes, indices, pivot, space)
    assert len(keep) < 84500
    assert np.allclose(
        np.linalg.norm(attributes["NORMAL"][keep], axis=1), 1, atol=0.001
    )
    assert attributes["JOINTS_0"][keep].max() < len(JOINTS)
    shoe_weights(attributes, pivot)
    attributes["JOINTS_0"][attributes["WEIGHTS_0"] == 0] = 0
    material = doc["materials"][0]
    pbr = material["pbrMetallicRoughness"]
    reference = None
    if name in ("hoodie-teen", "construction-worker", "firefighter", "nurse", "woman"):
        rig = {"nurse": "woman-in-sweater", "woman": "female-mechanic"}.get(
            name, "man-in-t-shirt"
        )
        reference = brow_reference(source(rig, cache), rig)
        out.doc["asset"]["extras"]["detailSource"] = (
            f"https://grab3d.com/models/characters/{rig}/"
        )
    uniforms, normal_map, surface_map = finish(
        name,
        space,
        texture(pbr["baseColorTexture"]["index"], 1536),
        texture(material["normalTexture"]["index"], 1024),
        texture(pbr["metallicRoughnessTexture"]["index"], 768),
        reference,
    )
    body = Body(
        name, {k: a[keep] for k, a in attributes.items()}, remap, pivot, uniforms
    )
    hands.attach(body)
    surface_map = shoes.attach(body, surface_map)
    detailed, triangles, pivot, uniforms, normal_map, surface_map = body.finish(
        normal_map, surface_map
    )
    # Walk references the authored 24 body joints only. Capture contacts
    # on the final soles, including the new rubber tread at heel and toe.
    (DEST / f"{name}.gait").write_bytes(
        gait(doc, read, offset, joint_order, name, detailed, pivot[:24])
    )

    names = (
        JOINTS
        + ["LeftKnuckles", "LeftFingers", "RightKnuckles", "RightFingers"]
        + hands.extra_names()
    )
    assert np.isfinite(pivot).all() and len(names) == len(pivot) == 58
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

    attrs = {}
    for key, a in detailed.items():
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
        "indices": out.accessor(
            triangles.ravel(), 5123 if triangles.max() < 65535 else 5125, "SCALAR"
        ),
        "material": 0,
    }
    out.doc["meshes"] = [{"primitives": [primitive]}]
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
    print(
        f"{name}: {len(triangles)} triangles, {len(detailed['POSITION'])} split vertices"
    )


if __name__ == "__main__":
    cache_dir = Path(sys.argv[1])
    cache_dir.mkdir(parents=True, exist_ok=True)
    DEST.mkdir(parents=True, exist_ok=True)
    for model in SOURCES:
        compile_model(model, cache_dir)
