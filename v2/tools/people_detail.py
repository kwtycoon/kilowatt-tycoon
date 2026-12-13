"""Small skinned geometry using the right quarter of a character's atlas.

All parts feed the same material, skeleton and draw call as the character.
Additional atlas coordinates use pixels measured from the top left of the
512 x 1536 strip. Geometry is in metres unless marked otherwise.
"""

import numpy as np
import people_hands as hands
from PIL import Image
from scipy.ndimage import maximum_filter


def strip_uv(uv):
    return (np.float32(uv) + [1536.0, 0.0]) / [2048.0, 1536.0]


def extend(base, strip):
    base = base.convert("RGB")
    width, height = base.size
    # The denser normal map is kept independent of base colour resolution.
    detail = Image.fromarray(np.rint(strip).clip(0, 255).astype(np.uint8))
    size = round(width / 3.0)
    result = Image.new("RGB", (width + size, height))
    result.paste(base)
    result.paste(detail.resize((size, height), Image.Resampling.LANCZOS), (width, 0))
    return result


class Body:
    def __init__(self, name, attributes, triangles, pivot, uniforms):
        self.name = name
        self.a = attributes
        self.tri = np.array(triangles, dtype=np.int32).reshape(-1, 3)
        self.b = pivot
        self.atlas = [np.zeros((1536, 512, 3), np.float32) for _ in uniforms]
        self.normal = np.empty_like(self.atlas[0])
        self.normal[:] = [127.5, 127.5, 255.0]
        self.orm = np.empty_like(self.normal)
        self.orm[:] = [241.0, 160.0, 0.0]
        self.images = uniforms
        self.cuffs = [[] for _ in uniforms]
        self.pieces = []
        self.index = []
        self.tones = []
        self.glove = [
            1
            if (name == "man-in-t-shirt" and i >= 2)
            or (name == "female-pilot" and i >= 1)
            or (name in ("mechanic", "teen-girl") and i == 2)
            else 2
            if name in ("construction-worker", "female-mechanic", "firefighter")
            else 4
            if name == "hoodie-teen"
            else 3
            if name == "hiker" or (name in ("teen-girl", "jungle-explorer") and i == 1)
            else None
            if name in ("elderly-woman", "teacher", "fisherman", "mechanic")
            else 0
            for i in range(len(uniforms))
        ]

    def add(self, p, n, uv, ids, weights, tri):
        self.pieces.append(
            {
                "POSITION": p,
                "NORMAL": n,
                "TEXCOORD_0": strip_uv(uv),
                "JOINTS_0": ids,
                "WEIGHTS_0": weights,
            }
        )
        self.index.append(np.asarray(tri, dtype=np.int32).reshape(-1, 3))

    def finish(self, normal, surface):
        for i, (kind, image) in enumerate(zip(self.glove, self.images)):
            pigment, relief, properties = hands.paint(kind)
            if not kind:
                # Match the cut line, then bring out the warmer, redder
                # capillaries of the hand over the next four centimetres.
                rim, skin = np.mean(self.tones, axis=0)
                palm = hands.mix(rim, skin, 0.65)
                y = np.arange(len(pigment), dtype=np.float32) % hands.HEIGHT
                fade = hands.smooth(13.0, 186.0, y)[:, None, None]
                pigment = pigment + hands.mix(rim, palm, fade)
                mask = np.zeros((image.height, image.width), np.float32)
                for y, x, f in self.cuffs[i]:
                    np.maximum.at(mask, (y, x), f)
                mask = maximum_filter(mask, size=5)
                y, x = np.nonzero(mask)
                pixels = np.array(image)
                # Stop at an actual jacket or cuff, even if its rig weights
                # include the hand. Retain pores into the transition.
                difference = np.linalg.norm(pixels[y, x] - rim, axis=1)
                a = (mask[y, x] * hands.smooth(112.0, 57.0, difference))[:, None]
                pixels[y, x] = hands.mix(pixels[y, x], rim, a).round()
                self.images[i] = Image.fromarray(pixels)
            self.atlas[i][: len(pigment)] = pigment
            if i == 0:
                self.normal[: len(relief)] = relief
                self.orm[: len(properties)] = properties
        # Discard the source geometry beyond each fitted cuff.
        keep, remap = np.unique(self.tri, return_inverse=True)
        body = {k: v[keep] for k, v in self.a.items()}
        body["TEXCOORD_0"][:, 0] *= 0.75
        parts = [body] + self.pieces
        offset = np.cumsum([0] + [len(a["POSITION"]) for a in parts[:-1]])
        attrs = {
            k: np.concatenate([a[k] for a in parts]).astype(body[k].dtype) for k in body
        }
        indices = np.vstack(
            [t + o for t, o in zip([remap.reshape(-1, 3)] + self.index, offset)]
        )
        assert indices.max() < 99000 and np.isfinite(attrs["POSITION"]).all()
        assert (attrs["WEIGHTS_0"] >= -1.0e-5).all()
        assert np.allclose(attrs["WEIGHTS_0"].sum(axis=1), 1.0, atol=0.001)
        assert attrs["JOINTS_0"].max() < len(self.b)
        assert np.isfinite(attrs["TEXCOORD_0"]).all()
        assert np.allclose(np.linalg.norm(attrs["NORMAL"], axis=1), 1.0, atol=0.003)
        return (
            attrs,
            indices,
            self.b,
            [extend(base, extra) for base, extra in zip(self.images, self.atlas)],
            extend(normal, self.normal),
            extend(surface, self.orm),
        )
