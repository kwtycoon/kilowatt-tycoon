"""Fit laces, eyelets, welts and tread to each rig's own boots or shoes.

Positions in this module use millimetres in an ankle-centred frame, +Z
toward the toe and +X toward the outside of either shoe. All attachment
vertices inherit the adjacent upper's ankle-to-toe skinning.
"""

import numpy as np
from people_hands import grain, mix, unit
from people_surface import raster, smooth
from PIL import Image
from scipy.ndimage import (
    distance_transform_edt,
    gaussian_filter,
    gaussian_filter1d,
    map_coordinates,
)
from scipy.spatial import cKDTree

# Rows, lace colour, rubbed edge, rubber, toe seam, eyelet metal, altitude
# of the welt on the source shoe, and where the tongue crosses the slope.
STYLES = {
    "man-in-t-shirt": (
        6,
        "805038",
        "dfd2b7",
        "765e48",
        "af8054",
        "877057",
        30,
        -41,
        36,
    ),
    "woman-in-sweater": (
        5,
        "ebe9e5",
        "d3cec6",
        "aaa49c",
        "b7ada0",
        "bcbfbd",
        29,
        -32,
        35,
    ),
    "business-woman": (0, "674033", "3c2923", "211c18", "a67454", "b59253", 18, 0, 0),
    "teacher": (4, "452a23", "513729", "302624", "dca96e", "76523b", 27, -41, 18),
    "construction-worker": (
        0,
        "674736",
        "6a4527",
        "392a25",
        "e7b163",
        "8a7858",
        40,
        0,
        0,
    ),
    "female-mechanic": (
        6,
        "876145",
        "69412b",
        "2e2b27",
        "cc9354",
        "a99265",
        36,
        -47,
        30,
    ),
    "hiker": (6, "504333", "886241", "2d2b26", "d69c54", "a78751", 36, -38, 48),
    "hoodie-teen": (6, "e0ddd3", "666e76", "353b41", "838d92", "868987", 39, -56, 37),
    "female-athlete": (
        6,
        "ffe9dc",
        "c45c46",
        "483939",
        "ffb392",
        "bb573b",
        27,
        -72,
        23,
    ),
    "elderly-woman": (5, "765436", "625745", "34302a", "b5a08b", "908060", 30, -48, 32),
    "fisherman": (0, "6f693b", "6c673f", "2d3226", "ae9149", "7a795f", 33, 0, 0),
    "guitarist": (6, "594037", "66412c", "2e2823", "ad885c", "9d8058", 33, -38, 48),
    "female-pilot": (7, "583326", "58392a", "312623", "c39164", "ab845b", 33, -74, 28),
    "mechanic": (0, "684532", "372d23", "25211d", "b48551", "957446", 32, 0, 0),
    "teen-girl": (5, "dfddd4", "999183", "625c59", "d67c66", "b0aaa5", 31, -32, 31),
    "firefighter": (0, "877554", "39363e", "2d2726", "b2894a", "615748", 39, 0, 0),
    "businessman": (5, "3e2722", "774629", "3a2724", "b2814e", "854c38", 27, -32, 34),
    "nurse": (5, "e6e4ef", "e0cfbe", "736768", "aaa49e", "bdc7c9", 31, -51, 38),
    "woman": (6, "eee4d8", "dbd1c5", "a08871", "e0c09e", "ad906f", 28, -38, 36),
    "jungle-explorer": (
        8,
        "966642",
        "684836",
        "433020",
        "c69b63",
        "bb985c",
        32,
        -88,
        45,
    ),
}

LACE, WELT, SOLE, THREAD, METAL, HOLE, EYE, CAP = range(8)


def materials(body):
    # The heel and eyelets occupy the bottom 128 pixels of the hand atlas.
    rng = np.random.default_rng(460)
    style = STYLES[body.name]
    colors = [np.float32(list(bytes.fromhex(v))) for v in style[1:6]]
    colors += [[29.0, 25.0, 21.0], colors[2] * 0.92, colors[4] * 0.89]
    y, x = np.mgrid[:128, :64].astype(np.float32)
    noise = grain(rng, y.shape, 0.6)
    weave = np.sin(0.97 * x + 0.325 * y) * np.cos(0.81 * x - 0.26 * y)
    for i, col in enumerate(colors):
        tile = np.s_[1408:, 64 * i : 64 * (i + 1)]
        height = 0.074 * noise
        shade = 1.0 + 0.069 * noise
        if i == LACE:
            height += 0.27 * weave
            shade += 0.104 * weave
        if i == WELT:
            shade -= 0.33 * smooth(9.0, 3.0, abs(x - 32.0))
        metal = i in (METAL, CAP)
        for image in body.atlas:
            image[tile] = shade[..., None] * col
        dy, dx = np.gradient(height)
        body.normal[tile] = unit(np.dstack((-dx, dy, np.ones_like(y)))) * 127.5 + 127.5
        body.orm[tile] = np.dstack(
            (
                np.full_like(x, 192.0 if i == HOLE else 249.0),
                np.full_like(x, 92.0 if metal else 179.0) + 10.0 * noise,
                np.full_like(x, 205.0 if metal else 0.0),
            )
        )


class Foot:
    def __init__(self, body, side):
        self.body = body
        self.name = body.name
        self.style = STYLES[body.name]
        self.i = 3 if side == 1 else 7
        self.side = side
        a = body.a
        pivot = body.b[self.i]
        self.origin = pivot * [1, 0, 1]
        p = (a["POSITION"] - self.origin) * [1000 * side, 1000, 1000]
        low = (p[:, 1] < 44.0) & (abs(p[:, 0]) < 139.0)
        axis = np.linalg.eigh(np.cov(p[low][:, [0, 2]].T))[1][:, -1]
        if axis[1] < 0:
            axis *= -1
        rot = np.array(
            [[axis[1], 0.0, axis[0]], [0.0, 1.0, 0.0], [-axis[0], 0.0, axis[1]]]
        )
        self.frame = np.array([[side], [1.0], [1.0]]) * rot
        local = p @ rot
        heel = local[low, 2].min()
        toe = local[low, 2].max()
        self.heel, self.toe = heel, toe
        tips = local[low & (local[:, 2] > toe - 74.0)]
        back = local[low & (local[:, 2] < heel + 70.0)]
        self.dx = 0.25 * (
            tips[:, 0].min() + tips[:, 0].max() + back[:, 0].min() + back[:, 0].max()
        )
        local[:, 0] -= self.dx
        self.local = local
        self.region = (abs(local[:, 0]) < 107.0) & (local[:, 1] < 190.0)
        zone = self.region[body.tri].all(1)
        self.tri = body.tri[zone]
        self.search = cKDTree(local[self.region])
        self.points = np.flatnonzero(self.region)
        self.size = np.clip((toe - heel) / 308.0, 0.857, 1.12)

    def add(self, p, n, tri, uv, paint):
        # Interpolate the actual boot's weights instead of assuming a
        # single universal crease across all the footwear in the cast.
        a = self.body.a
        dist, take = self.search.query(p, k=4)
        src = self.points[take]
        w = 1.0 / np.maximum(dist, 0.35) ** 2
        toe = np.sum((a["JOINTS_0"][src] == self.i + 1) * a["WEIGHTS_0"][src], axis=2)
        flex = np.sum(w * toe, axis=1) / w.sum(axis=1)
        ids = np.tile([self.i, self.i + 1, 0, 0], (len(p), 1))
        weights = np.column_stack((1.0 - flex, flex, np.zeros((len(p), 2))))
        uv = np.float32(uv) * [52.0, 114.0] + [6.0 + paint * 64.0, 1415.0]
        pos = (p + [self.dx, 0.0, 0.0]) @ self.frame.T * 0.001 + self.origin
        t = np.asarray(tri).reshape(-1, 3)
        f = pos[t[: min(len(t), 8)]]
        n = unit(n @ self.frame.T)
        dot = np.sum(np.cross(f[:, 1] - f[:, 0], f[:, 2] - f[:, 0]) * n[t[: len(f), 0]])
        self.body.add(pos, n, uv, ids, weights, t if dot > 0 else t[:, ::-1])

    def tube(self, p, normal, r, paint, sides=6, depth=None):
        # Elliptical section for laces and flat leather binding. Tube seams
        # duplicate the vertex so the thread can have a continuous weave.
        p = np.asarray(p, dtype=float)
        stride = sides + 1
        t = unit(np.gradient(p, axis=0))
        normal = np.broadcast_to(normal, p.shape)
        across = unit(np.cross(t, normal))
        out = unit(np.cross(across, t))
        theta = np.linspace(0.0, np.pi * 2.0, stride)[None, :, None]
        a = across[:, None, :] * np.cos(theta)
        b = out[:, None, :] * np.sin(theta)
        h = depth if depth is not None else r
        verts = p[:, None, :] + r * a + h * b
        normals = unit(a / r + b / h)
        y, x = np.mgrid[0 : len(p), 0:stride]
        uv = np.stack((x / sides, y / (len(p) - 1)), axis=-1)
        k = (y * stride + x)[:-1, :-1].ravel()
        tri = k[:, None] + np.array([[0, 1, stride, 1, stride + 1, stride]])
        self.add(
            verts.reshape(-1, 3), normals.reshape(-1, 3), tri, uv.reshape(-1, 2), paint
        )

    def surface(self):
        # Orthographic depth from in front and above. Measuring normal
        # to the instep follows both flat trainers and tall boot tongues.
        unit = np.sqrt(0.5)
        self.slant = np.array([[1.0, 0.0, 0.0], [0.0, -unit, unit], [0.0, unit, unit]])
        origin = np.array([256.0, 256.0])
        slope = self.local @ self.slant
        points = slope[:, :2] * 1.65 + origin
        field = np.full((512, 512), -1.0e4)
        for y, x, ids, weights in raster(self.tri, points, 512):
            value = np.sum(slope[ids, 2] * weights, axis=1)
            np.maximum.at(field, (y, x), value)
        missing = field < 0
        field = field[
            tuple(
                distance_transform_edt(
                    missing, return_distances=False, return_indices=True
                )
            )
        ]
        self.height = gaussian_filter(field, 2.15)

    def top(self, x, v, offset=0.0):
        x, v, offset = np.broadcast_arrays(x, v, offset)
        coords = np.array([v, x]) * 1.65 + 255.5
        y = map_coordinates(self.height, coords, order=1, mode="nearest")
        return np.stack((x, v, y + offset), axis=-1) @ self.slant.T

    def laces(self):
        rows, *_, rear, front = self.style
        if not rows:
            return
        self.surface()
        s = self.size
        up = self.slant[:, 2]
        rows_v = np.linspace(rear, front, rows)
        widths = s * np.linspace(22.3, 17.3, rows)
        # Flat stitched facings on both sides of the tongue.
        for hand in (-1, 1):
            t = np.linspace(-0.04, 1.09, 17)
            x = mix(widths[0], widths[-1], t) * hand
            v = mix(rear, front, t)
            self.tube(self.top(x, v, 0.35), up, 5.5 * s, EYE, 6, 1.18)
            self.tube(self.top(x + hand * 5.7 * s, v, 1.15), up, 0.63 * s, THREAD, 4)
            for w, row in zip(widths, rows_v):
                angle = np.linspace(0.0, 2.0 * np.pi, 11)
                cx = hand * w + 3.36 * s * np.cos(angle)
                cy = row + 3.36 * s * np.sin(angle)
                self.tube(self.top(cx, cy, 2.0), up, 0.99 * s, METAL, 5)
                self.tube(self.top(cx, cy, 1.35), up, 1.48 * s, HOLE, 4)
        # The crossing nearer the viewer goes over its neighbour, with
        # both tips turning down into the corresponding pair of eyelets.
        width = 2.47 * s
        for row in range(rows - 1):
            for hand in (-1, 1):
                t = np.linspace(0.0, 1.0, 11)
                x = mix(widths[row], -widths[row + 1], t) * hand
                v = mix(rows_v[row], rows_v[row + 1], t)
                raised = np.sin(np.pi * t)
                z = 0.32 + 2.32 * s * smooth(0.0, 0.145, raised)
                z += (4.9 if hand > 0 else 1.3) * raised * s
                self.tube(self.top(x, v, z), up, width, LACE, 6, 1.44 * s)
        t = np.linspace(0.0, 1.0, 11)
        self.tube(
            self.top(
                mix(-1.0, 1.0, t) * widths[-1], front, 1.25 + 3.45 * np.sin(np.pi * t)
            ),
            up,
            width,
            LACE,
            6,
            1.35 * s,
        )
        # An asymmetric tied bow, including the folded loop and aglets.
        for hand in (-1, 1):
            t = np.linspace(0.0, 1.0, 18)
            x = hand * (np.sin(t * np.pi) * 24.0 + 1.5) * s
            v = rear + (np.sin(t * 2 * np.pi) * 6.3 + 6.8 + t * (4.0 + 3.0 * hand)) * s
            self.tube(
                self.top(x, v, 9.8 + 1.17 * np.sin(t * 2.0 * np.pi)),
                up,
                1.77 * s,
                LACE,
                6,
            )
            t = np.linspace(0.0, 1.0, 13)
            x = hand * (3.0 + t * 26.0 + np.sin(t * np.pi * 1.2) * 3.0) * s
            v = rear + 8.0 + t * (22.0 - 4.0 * hand)
            tail = self.top(x, v, 10.4 - 6.0 * t + 1.6 * np.sin(t * np.pi))
            self.tube(tail, up, 1.71 * s, LACE, 5)
            self.tube(tail[-3:], up, 1.93 * s, CAP, 6)
        self.tube(
            self.top(np.linspace(-4.0, 4.0, 4), rear + 8.0, 9.4),
            up,
            4.1 * s,
            LACE,
            8,
            3.6 * s,
        )

    def contour(self, signed):
        """Recover actual closed sections across UV and material seams."""
        points = self.local
        tri = self.tri
        f = signed[tri]
        cut = tri[(f.min(1) < 0.0) & (f.max(1) >= 0.0)]
        if not len(cut):
            return []
        # Each cut triangle has two edges crossing the section plane.
        src = cut.ravel()
        dst = np.roll(cut, -1, axis=1).ravel()
        pick = (signed[src] < 0.0) != (signed[dst] < 0.0)
        src, dst = src[pick], dst[pick]
        f = signed[src] / (signed[src] - signed[dst])
        p = mix(points[src], points[dst], f[:, None])
        _, reps, remap = np.unique(
            np.rint(p * 500.0).astype(int),
            axis=0,
            return_index=True,
            return_inverse=True,
        )
        edges = {}
        for a, b in remap.reshape(-1, 2):
            if a != b:
                edges.setdefault(a, set()).add(b)
                edges.setdefault(b, set()).add(a)
        curves = []
        while edges:
            k = next(iter(edges))
            line = []
            while k in edges:
                line.append(k)
                neighbors = edges.pop(k)
                if len(line) > 1:
                    neighbors.discard(line[-2])
                if not neighbors:
                    break
                k = min(neighbors)
            if len(line) < 9 or (
                k != line[0]
                and np.linalg.norm(p[reps[line[0]]] - p[reps[line[-1]]]) > 2.0
            ):
                continue
            q = p[reps[line + [line[0]]]]
            distance = np.r_[0.0, np.cumsum(np.linalg.norm(np.diff(q, axis=0), axis=1))]
            if distance[-1] > 40.0:
                u = np.linspace(
                    0.0,
                    distance[-1],
                    min(120, round(distance[-1] / 6.0)),
                    endpoint=False,
                )
                pts = np.column_stack([np.interp(u, distance, col) for col in q.T])
                pts = gaussian_filter1d(pts, 0.48, axis=0, mode="wrap")
                curves.append(np.vstack((pts, pts[0])))
        return sorted(curves, key=len, reverse=True)

    def welt(self):
        _x, y, z = self.local.T
        v = (z - self.heel) / (self.toe - self.heel)
        # On a block heel the binding curves up through the arch rather
        # than spanning the daylight between the forefoot and the heel.
        rise = 7.0 * smooth(0.82, 1.0, v) + 4.0 * smooth(0.23, 0.0, v)
        if self.name == "business-woman":
            rise += 33.0 * smooth(0.68, 0.27, v)
        if self.name in (
            "hiker",
            "female-mechanic",
            "fisherman",
            "mechanic",
            "guitarist",
            "teacher",
            "jungle-explorer",
            "construction-worker",
        ):
            rise += 8.0 * smooth(0.61, 0.30, v)
        up = np.array([0.0, 1.0, 0.0])
        height = self.style[6] + rise
        for line in self.contour(y - height)[:2]:
            if len(line) < 25:
                continue
            s = self.size
            self.tube(line, up, 1.76 * s, WELT, 6, 2.16 * s)
            # Thin top thread and a recessed line of dark cement.
            self.tube(line + up * 1.6 * s, up, 0.77 * s, THREAD, 5, 0.75 * s)
            self.tube(line - up * 2.2 * s, up, 1.31 * s, SOLE, 5, 1.02 * s)
        # Add raised rubber bars where the outer tread actually meets the
        # floor. Neither the contact patch nor the roll height moves.
        if self.name in ("teacher", "business-woman"):
            return
        for line in self.contour(y - 7.7)[:3]:
            if len(line) < 15:
                continue
            for i in range(1, len(line) - 2, 4):
                q = line[i : i + 3].copy()
                q[:, 1] = [6.1, 7.8, 6.1]
                self.tube(q, up, 1.74, SOLE, 5, 4.7)

    def toe_cap(self):
        # The shoes with pull-on uppers have no laces. Follow their actual
        # rounded or square protective toe caps with two lines of piping.
        if self.style[0]:
            return
        x, _y, z = self.local.T
        work = self.name in ("construction-worker", "mechanic")
        forward = np.array([0.0, 0.0, 1.0])
        plane = self.toe - (0.29 if work else 0.245) * (self.toe - self.heel)
        sections = self.contour(z - plane + x**2 * 0.0036)
        if not sections:
            return
        line = sections[0][:-1]
        # Roll the seam so both ends drop into the existing welt.
        line = np.roll(line, -line[:, 1].argmin(), axis=0)
        edge = line[line[:, 1] > self.style[6] + 0.45]
        if len(edge) < 6:
            return
        self.tube(edge, forward, 2.04, WELT, 6, 1.64)
        self.tube(edge + forward * 2.26, forward, 0.83, THREAD, 5)
        if work:
            self.tube(edge - forward * 3.1, forward, 0.91, THREAD, 5)

    def edge_paint(self, surface):
        # Distinct rubber, welt, heel and upper responses in texture
        # space. These masks follow surface positions, including UV seams.
        a = self.body.a
        name = self.name
        heel, toe = self.heel, self.toe

        def bake(im, channel):
            pixels = np.array(im)
            area = np.zeros(pixels.shape[:2], bool)
            coords = a["TEXCOORD_0"] * im.width
            for py, px, ids, w in raster(self.tri, coords, im.width):
                p = np.sum(self.local[ids] * w[..., None], axis=1)
                x, y, z = p.T
                along = (z - heel) / (toe - heel)
                ground = smooth(11.0, 7.0, y)
                belt = 1.0 - smooth(self.style[6] - 2.0, self.style[6] + 1.0, y)
                crease = smooth(3.0, 0.8, abs(self.style[6] - y - 4.0))
                salt = np.sin(3.7 * z + 0.5 * x) * np.sin(x * 0.93 + 1.31 * y)
                original = pixels[py, px].astype(np.float32)
                color = original.copy()
                if channel == "orm":
                    color[:, 1] = mix(color[:, 1], 184.0, 0.62 * belt + 0.17 * ground)
                    color[:, 2] *= 1.0 - belt
                    color[:, 0] *= 1.0 - 0.22 * crease
                else:
                    if name == "hoodie-teen":
                        # Suede quarters, a fabric tongue, gum midsole
                        # and a contrasting foxing strip wrapping the toe.
                        hue = np.float32([72.0, 84.0, 93.0])
                        if channel == 1:
                            hue = np.float32([110.0, 65.0, 70.0])
                        lum = np.clip(original.mean(axis=1) / 235.0, 0.33, 1.1)[:, None]
                        upper = smooth(119.0, 105.0, y) + smooth(
                            105.0, 118.0, y
                        ) * smooth(35.0, 65.0, z)
                        side = smooth(22.0, 38.0, abs(x))
                        panel = (
                            smooth(0.75, 0.70, along) * smooth(0.18, 0.24, along) * side
                        )
                        textile = mix(hue * 0.83, [178.0, 180.0, 170.0], panel[:, None])
                        stripe = (
                            smooth(6.0, 4.0, abs((z - 28.0) * 0.64 + y - 67.0)) * panel
                        )
                        textile = mix(textile, [235.0, 219.0, 175.0], stripe[:, None])
                        mask = smooth(18.0, 35.0, original.mean(1))
                        color = mix(color, textile * lum, (upper * mask)[:, None])
                        color = mix(color, [209.0, 203.0, 184.0] * lum, belt[:, None])
                    # Smooth leather abrasion, recessed midsole seam and
                    # dark non-slip inserts below the forefoot.
                    scuff = smooth(0.78, 0.985, along) * smooth(85.0, 34.0, y)
                    color *= (1.0 - 0.235 * crease + 0.055 * salt * scuff)[:, None]
                    color += (scuff * 4.1 + salt * 1.7)[:, None]
                    rubber = np.float32(list(bytes.fromhex(self.style[3])))
                    color = mix(color, rubber, (0.73 * ground)[:, None])
                keep = y < 151.0
                pixels[py[keep], px[keep]] = np.clip(color[keep], 0, 255).round()
                area[py[keep], px[keep]] = True
            # Supply a little bleed on the tiny islands at the sole edge.
            if name == "hoodie-teen" and channel != "orm" and area.any():
                y, x = np.nonzero(area)
                region = np.s_[
                    max(0, y.min() - 3) : y.max() + 4, max(0, x.min() - 3) : x.max() + 4
                ]
                dist, index = distance_transform_edt(~area[region], return_indices=True)
                border = (dist > 0.0) & (dist <= 1.6)
                pixels[region][border] = pixels[region][tuple(index[:, border])]
            return Image.fromarray(pixels)

        self.body.images = [bake(im, i) for i, im in enumerate(self.body.images)]
        if surface is not None:
            return bake(surface, "orm")


def attach(body, surface=None):
    materials(body)
    for side in (1, -1):
        foot = Foot(body, side)
        foot.laces()
        foot.welt()
        foot.toe_cap()
        surface = foot.edge_paint(surface)
    return surface
