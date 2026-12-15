"""Sculpt and skin the hands shared by the human cast.

The working frame is in millimetres, across toward the thumb, along the
middle finger, and out through the back of the hand. The wrist section is
fitted to each sleeve separately. The two hands share a pair of UV charts.
"""

import ctypes
from functools import lru_cache

import meshoptimizer as opt
import numpy as np
from people_surface import raster, smooth
from scipy.interpolate import PchipInterpolator
from scipy.ndimage import gaussian_filter
from skimage.measure import marching_cubes

# Index to little finger. Base, pip, dip, nail edge, breadth, rest splay.
# The middle knuckle leads the arch. The ulnar two fingers sweep back
# toward the wrist rather than sharing a straight hinge with the index.
FINGERS = (
    (30.3, 106.0, 149.0, 173.0, 193.0, 10.0, 2.7),
    (9.3, 109.0, 155.0, 181.0, 202.0, 10.2, 0.6),
    (-11.3, 105.0, 148.0, 173.0, 193.0, 9.6, -1.3),
    (-30.0, 97.0, 131.0, 150.0, 169.0, 8.3, -4.0),
)
THUMB = np.float32([[40.0, 68.0, -12.0], [53.0, 101.0, -19.0], [61.0, 127.0, -22.0]])
PALM_ROOT = 28.0
GUIDE = 108.0
WIDTH, HEIGHT = 512, 704
UV_ORIGIN = np.float32([-54.0, 23.0])
UV_STEP = np.float32([3.83, 3.76])


def unit(v):
    return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1.0e-8)


def mix(a, b, t):
    return a + (b - a) * t


def union(a, b, radius):
    overlap = np.maximum(0.0, radius - np.abs(a - b))
    return np.minimum(a, b) - overlap**2 / (4.0 * radius)


def bell(t):
    return np.exp(-(t * t))


def profile(x, controls):
    u, v = np.float32(controls).T
    return PchipInterpolator(u, v)(np.clip(x, u[0], u[-1])).astype(np.float32)


def ridge(x, y, xa, ya, xb, yb, width):
    t = np.clip(
        ((x - xa) * (xb - xa) + (y - ya) * (yb - ya))
        / ((xb - xa) ** 2 + (yb - ya) ** 2),
        0.0,
        1.0,
    )
    return bell((x - mix(xa, xb, t)) / width) * bell((y - mix(ya, yb, t)) / width)


def digit(index, d):
    x, base, _pip, _dip, tip, _radius, splay = FINGERS[index]
    t = (d - base) / (tip - base)
    z0 = (1.5, 2.8, 1.0, -2.2)[index]
    return x + splay * t, z0 - t * (2.0 + index) - 2.4 * t**2


def nail(across, distance, radius, length):
    # Flattened oval with a squarer free edge and a recessed cuticle.
    u = across / radius
    y = (distance - 2.0) / length
    return (np.abs(u) ** 2.55 + np.abs(y * 2.0 - 1.0) ** 3.1) ** 0.34


def finger_field(i, x, d, z):
    _, start, middle, end, tip, r, _ = FINGERS[i]
    # A tapered elliptical loft with pads and two distinct joints.
    cy = np.clip(d, start - 13.0, tip - 6.5)
    u, back = digit(i, cy)
    u = x - u
    radial = r * profile(
        cy,
        [
            (start - 13.0, 1.13),
            (start, 1.04),
            (start + 17.0, 0.95),
            (middle - 9.0, 0.911),
            (middle, 0.953),
            (middle + 10.0, 0.832),
            (end - 6.0, 0.781),
            (end + 1.0, 0.827),
            (end + 7.0, 0.78),
            (tip - 6.5, 0.743),
        ],
    )
    pads = 1.18 * bell((cy - (tip - 10.0)) / 7.3) + 0.53 * bell(
        (cy - (middle + 12.0)) / 6.3
    )
    depth = radial * 0.947 + pads * 0.4
    crease = 0.24 * bell((cy - middle - 3.0) / 1.1) + 0.18 * bell((cy - end) / 0.94)
    plate = nail(u, tip - cy, 0.574 * r, 1.28 * r)
    bed = 0.47 * smooth(1.055, 0.86, plate) - 0.24 * bell((plate - 1.114) / 0.112)
    crown = back + 0.61 * bell((cy - middle) / 5.5) + bed
    qz = z - crown + 0.49 * pads
    return (
        np.sqrt(u**2 + ((d - cy) * 1.1) ** 2 + (qz * (radial / depth)) ** 2)
        - radial
        + crease
    )


def field(x, d, z):
    width = profile(
        d,
        [
            (28, 28.3),
            (42, 32.3),
            (71, 38.8),
            (93, 40.8),
            (104, 39.8),
            (109, 36.0),
            (116, 26.0),
            (121, 8.0),
        ],
    )
    thickness = profile(
        d,
        [
            (28, 19.9),
            (50, 20.4),
            (78, 16.8),
            (95, 13.5),
            (107, 10.2),
            (116, 6.0),
            (121, 1.1),
        ],
    )
    # The metacarpals fan out from the wrist. Small differences in height
    # leave the individual tendons visible at grazing angles.
    back = 1.1 - 0.0028 * x**2 + np.zeros_like(d)
    for i, (px, py, *_) in enumerate(FINGERS):
        t = smooth(38.0, py, d)
        dx = x - px * (0.43 + 0.57 * t)
        back += 0.68 * bell(dx / 4.52) * bell((d - 73.0) / 30.0)
        back += (1.68 if i == 1 else 1.31) * bell(dx / 6.5) * bell((d - py + 4.0) / 7.1)
    palm = (
        (np.abs(x / width) ** 3.1 + np.abs((z - back) / thickness) ** 2.45) ** 0.396
        - 1.0
    ) * thickness
    # End the palm along the curved finger web, keeping the first joint
    # free of the palm mass even at a tight grip.
    end = 116.1 + 0.135 * x - 0.0059 * x**2
    palm = -union(-palm, end - d, 11.7)
    pad = (
        np.sqrt(((x + 21.0) * 1.08) ** 2 + ((d - 62.0) * 0.50) ** 2 + (z + 8.0) ** 2)
        - 14.0
    )
    palm = union(palm, pad, 11.0)
    # Thumb saddle and thenar eminence are part of the palm, not an
    # additional round cylinder sitting on top of it.
    thenar = (
        np.sqrt(
            ((x - 20.0 - 0.43 * (d - 53.0)) * 1.17) ** 2
            + ((d - 53.0) * 0.69) ** 2
            + (z + 9.0) ** 2
        )
        - 16.6
    )
    palm = union(palm, thenar, 11.0)
    ty = np.clip(d, 48.0, 127.0)
    tx = profile(ty, [(48, 22), (68, 40), (101, 53), (127, 61)])
    tz = profile(ty, [(48, -11), (68, -12), (101, -19), (127, -22)])
    rad = profile(
        ty,
        [
            (48, 13.6),
            (62, 13.8),
            (71, 13.2),
            (92, 10.2),
            (101, 11.4),
            (111, 9.45),
            (122, 9.92),
            (127, 9.0),
        ],
    )
    thumb = np.sqrt(((x - tx) * 0.94) ** 2 + (z - tz) ** 2 + (ty - d) ** 2) - rad
    palm = union(palm, thumb, 9.7)
    for i in range(4):
        branch = finger_field(i, x, d, z)
        palm = union(palm, branch, 0.31 + 7.9 * smooth(125.0, 99.0, d))
    return palm


def normals(p, t):
    f = p[t]
    n = np.cross(f[:, 1] - f[:, 0], f[:, 2] - f[:, 0])
    out = np.zeros_like(p)
    for k in range(3):
        np.add.at(out, t[:, k], n)
    return unit(out)


@lru_cache(1)
def sculpture():
    step = 0.83
    origin = np.float32([-50.0, PALM_ROOT, -39.0])
    axes = [
        np.arange(lo, hi, step, dtype=np.float32)
        for lo, hi in zip(origin, (77.0, 208.0, 30.0))
    ]
    values = field(*np.ix_(*axes))
    p, tri, _, _ = marching_cubes(values, 0.0, allow_degenerate=False)
    p = np.ascontiguousarray(origin + np.float32(step) * p)
    tri = np.ascontiguousarray(tri, np.uint32)
    n = normals(p, tri)
    # Enforce a consistent outward winding independent of the mesher.
    if np.sum(p[:, 2] * n[:, 2]) < 0:
        tri = tri[:, ::-1].copy()
        n = -n
    # Preserve the silhouette of nails, webs and tips. Smooth areas of
    # the palm need fewer triangles than the finger flexion zones.
    small = np.empty(tri.size, np.uint32)
    count = opt.simplify_with_attributes(
        small,
        tri.ravel(),
        p,
        n,
        np.full(3, 0.007, np.float32),
        target_index_count=3 * 7150,
        target_error=ctypes.c_float(0.0036),
    )
    keep, faces = np.unique(small[:count], return_inverse=True)
    p, n, tri = p[keep], n[keep], faces.reshape(-1, 3)
    assert np.all(np.isfinite(p)) and 5000 < len(tri) < 13000
    return p, n, tri


def grain(rng, shape, blur):
    g = gaussian_filter(rng.standard_normal(shape, dtype=np.float32), blur)
    return g / max(g.std(), 1.0e-6)


@lru_cache(6)
def paint(kind):
    """Pigment, occlusion, roughness and tangent relief in the unrolled charts.

    The pigments are offsets from the sampled skin on this actor's forearms.
    Wrinkles, lunulae and tendons follow the same joints as the sculpture.
    """
    rng = np.random.default_rng(6821)
    y, x = np.mgrid[: 2 * HEIGHT, :WIDTH].astype(np.float32)
    d = (y % HEIGHT + 0.5) / UV_STEP[1] + UV_ORIGIN[1]
    x = (x + 0.5) / UV_STEP[0] + UV_ORIGIN[0]
    top = (y < HEIGHT).astype(np.float32)
    bottom = 1.0 - top
    fine = grain(rng, d.shape, 0.55)
    speck = grain(rng, d.shape, 1.47)
    cloud = grain(rng, d.shape, 8.0)
    veins = grain(rng, d.shape, 21.0)
    flex = np.zeros_like(d)
    knuckle = np.zeros_like(d)
    folds = np.zeros_like(d)
    plates = np.zeros_like(d)
    free = np.zeros_like(d)
    moons = np.zeros_like(d)
    wells = np.zeros_like(d)
    groove = np.zeros_like(d)
    leather = np.zeros_like(d)
    pads = np.zeros_like(d)
    stitching = np.zeros_like(d)
    for i, (cx, base, pip, dip, tip, r, _) in enumerate(
        FINGERS + ((40.0, 65.0, 73.0, 101.0, 136.0, 12.0, 0.0),)
    ):
        if i == 4:
            u = (x - 63.0 - 0.27 * (d - 125.0)) * 0.96
            finger = (
                smooth(40.0, 50.0, x) * smooth(66.0, 86.0, d) * smooth(140.0, 130.0, d)
            )
        else:
            u = x - digit(i, d)[0]
            finger = smooth(r * 1.22, r * 0.73, abs(u)) * smooth(
                base - 25.0, base + 2.0, d
            )
        dist = tip - d
        bed = nail(u, dist, r * 0.582, r * 1.298)
        plate = smooth(1.06, 0.957, bed) * top * finger
        plates += plate
        wells += bell((bed - 1.085) / 0.117) * top * finger
        free += smooth(4.1, 2.98, dist + 0.021 * u**2) * plate
        moons += smooth(1.1, 0.55, np.hypot(u * 0.19, (dist - r * 1.62) * 0.34)) * plate
        pads += finger * bell((d - tip + 10.0) / 9.0)
        knuckle += top * bell((x - cx) / 8.0) * bell((d - base + 2.0) / 8.0)
        leather += (
            finger
            * top
            * smooth(7.4, 6.6, abs(u))
            * smooth(15.0, 13.0, abs(d - pip - 9.0))
        )
        patch = smooth(1.8, 0.5, np.abs(np.abs(u) - (r - 2.54)))
        stitching += top * patch * finger * smooth(0.0, 0.12, np.sin(2.37 * d))
        for line, widen in [(base, 1.0), (pip, 0.79), (dip, 0.67)]:
            v = (d - line + 0.032 * u**2) / widen + speck * 0.096
            f = finger * bell(u / (r * 0.88))
            folds += f * bell(v / 7.6)
            flex += f * (
                bell((v - 2.0) / 0.74)
                + 0.83 * bell((v + 0.45) / 0.54)
                + 0.68 * bell((v + 3.21) / 0.42)
            )
            groove += f * bell(v / 1.15)
    # Broad volar creases and faint oblique folds below the thumb.
    for points in (
        (-35, 91, -7, 98),
        (-7, 98, 18, 101),
        (-25, 70, 22, 87),
        (22, 87, 35, 94),
        (30, 84, 5, 64),
        (5, 64, 3, 50),
        (3, 50, 12, 31),
    ):
        flex += 0.76 * bottom * ridge(x, d, *points, 0.51)
    vessel = np.zeros_like(d)
    tendon = np.zeros_like(d)
    for i, (cx, base, *_) in enumerate(FINGERS):
        line = x - cx * (0.43 + 0.57 * smooth(38.0, base, d))
        tendon += top * bell(line / 3.66) * bell((d - 75.0) / 22.0)
        vessel += (
            top
            * bell((line + 5.4 * np.sin(0.077 * d + i * 7.9)) / 1.2)
            * bell((d - 61.0) / 24.0)
        )
    pores = np.maximum(0.0, fine - 1.16) ** 1.4
    warm = (
        0.86 * knuckle
        + 0.66 * folds
        + 0.86 * pads
        + 0.72 * bell((x - 26.0) / 21.0) * bell((d - 52.0) / 28.0)
    )
    ambient = fine * 2.1 + speck * 1.45 + cloud * 2.16 + veins * 1.13
    # Cuff-to-palm transition, including a woven edge on work gloves.
    if kind:
        weave = np.cos(5.74 * x + 0.44 * d) * np.sin(6.19 * d - 0.23 * x)
        rib = 0.46 + 0.54 * np.sin(d * 1.01)
        inset = smooth(58.0, 56.0, d - 0.003 * x * x)
        tab = smooth(15.0, 14.0, abs(x)) * smooth(10.0, 8.3, abs(d - 49.0)) * top
        stripe = smooth(2.3, 1.43, abs(d - 43.7)) * tab
        ridge_pad = (
            bell((d - 100.0 + 0.013 * x * x) / 6.74) * top * smooth(31.0, 27.0, abs(x))
        )
        patch = np.clip(0.86 * leather + ridge_pad + 0.5 * pads, 0.0, 1.0)
        tint = np.float32(
            ([27, 31, 37], [46, 53, 61], [28, 31, 35], [36, 47, 48])[kind - 1]
        )
        trim = np.float32(
            ([162, 182, 179], [237, 146, 61], [115, 125, 124], [105, 193, 150])[
                kind - 1
            ]
        )
        band = tint + (14.0 if kind == 2 else 6.0)
        rubber = bottom + patch
        rgb = np.broadcast_to(tint, d.shape + (3,)).copy()
        rgb += (
            ambient * 0.72 + 6.0 * weave - 8.0 * rubber + 3.0 * speck - 10.0 * flex
        )[..., None]
        rgb = mix(rgb, band + (rib * 9.0 + weave * 5.0)[..., None], inset[..., None])
        rgb = mix(rgb, [0.38 * t for t in tint], tab[..., None])
        rgb = mix(rgb, trim, (stripe + 0.35 * stitching)[..., None])
        high = (
            0.076 * weave
            + 0.63 * patch
            + 0.32 * tab
            + 0.20 * stitching
            + 0.078 * speck
            - 0.25 * flex
        )
        rough = 0.67 - 0.21 * rubber + 0.05 * weave
        ao = 0.93 - 0.125 * flex
        if kind == 4:
            # Conductive patches on the tablet gloves. The green binding
            # follows the index and thumb tips, with stipple on the palm.
            seam = np.maximum(
                smooth(12.0, 9.0, abs(x - digit(0, d)[0]))
                * smooth(3.4, 0.9, abs(d - 174.0 + 0.16 * (x - 30.0))),
                smooth(48.0, 55.0, x)
                * smooth(3.1, 0.7, abs(d - 114.0 - 0.43 * (x - 59.0))),
            )
            touch = np.clip(pads * (0.67 + 0.33 * bottom), 0.0, 1.0)
            dots = smooth(1.24, 1.74, np.cos(2.7 * x) + np.cos(2.5 * d)) * bottom
            rgb = mix(
                rgb,
                np.float32([67.0, 74.0, 77.0]) + (speck * 3.0)[..., None],
                touch[..., None],
            )
            rgb = mix(rgb, trim, seam[..., None] * 0.68)
            high += 0.18 * dots + 0.26 * seam + 0.06 * touch
            rough = rough * (1.0 - 0.19 * dots) + 0.11 * touch
    else:
        # Fleshy pads, cooler veins, warm cuticles and independent nail gloss.
        age = 1.0 if kind is None else 0.58
        hue = (
            ambient
            - 6.6 * age * pores
            + 3.0 * tendon
            + 3.0 * speck * age
            - 18.0 * flex * age
            - 14.0 * wells
            - 4.0 * age * np.maximum(veins, 0.0)
        )
        rgb = np.repeat(hue[..., None], 3, axis=2)
        rgb += warm[..., None] * [4.0, -8.0, -6.0]
        rgb += (bottom * smooth(28.0, 86.0, d))[..., None] * [9.0, 8.0, 6.0]
        rgb += (vessel * age)[..., None] * [-13.0, -4.0, -1.0]
        rgb += plates[..., None] * [14.0, 8.0, 10.0] + (free + moons * 0.42)[
            ..., None
        ] * [18.0, 35.0, 31.0]
        rgb -= (wells * 0.53)[..., None] * [1.0, 12.0, 11.0]
        high = (
            0.017 * fine
            - 0.034 * pores
            + 0.036 * speck
            + 0.06 * cloud
            + 0.17 * tendon
            - 0.132 * flex
            - 0.187 * wells
            + 0.231 * plates
            + 0.114 * age * vessel
        )
        rough = 0.58 + 0.047 * fine + 0.04 * cloud - 0.204 * plates + 0.064 * wells
        ao = 0.979 - 0.113 * flex - 0.092 * wells - 0.033 * pores
    fade = smooth(28.0, 45.0, d)
    if not kind:
        rgb *= fade[..., None]
    dy, dx = np.gradient(gaussian_filter(high, 0.60) * fade)
    normal = unit(np.stack((-dx * UV_STEP[0], dy * UV_STEP[1], np.ones_like(dx)), -1))
    orm = np.stack((ao, rough, np.zeros_like(d)), -1)
    return rgb.astype(np.float32), normal * 127.5 + 127.5, orm * 255.0


# Additional skinned joints in the GLB. Keep the first 28 landmarks used
# by the full-body solver independent of individual digital proportions.
def extra_names():
    names = []
    for side in ("Left", "Right"):
        names += [side + "Thumb" + k for k in ("Base", "IP", "Pad")]
        for finger in ("Index", "Middle", "Ring", "Little"):
            names += [side + finger + k for k in ("MCP", "PIP", "DIP")]
    return names


def skeleton(hand):
    points = list(THUMB)
    for i, (_, start, pip, dip, *_) in enumerate(FINGERS):
        for d in (start, pip, dip):
            x, z = digit(i, d)
            points.append([x, d, z])
    return np.float32(points), 28 + 15 * hand


def skin_weights(hand, p):
    # Wrist, metacarpophalangeal, proximal and distal joints. Keep
    # overlapping weights in the web and let the distal pad follow the DIP.
    wrist = 15 if hand == 0 else 23
    origin = 28 + 15 * hand
    x, d, z = p.T
    finger = np.argmin([abs(x - digit(i, d)[0]) for i in range(4)], axis=0)
    mcp, pip, dip = np.float32(FINGERS)[finger, 1:4].T
    a, b, c = (
        smooth(j - width, j + width, d)
        for j, width in ((mcp, 15.0), (pip, 10.5), (dip, 8.4))
    )
    id0 = origin + 3 + finger * 3
    joints = np.stack([np.full_like(id0, wrist), id0, id0 + 1, id0 + 2], axis=-1)
    weights = np.stack([1.0 - a, a - b, b - c, c], axis=-1)
    # The saddle pivots on the radial edge, with its thumb pad on the IP.
    web = profile(d, [(45, 26.0), (67, 31.0), (88, 40.0), (103, 44.0), (131, 49.0)])
    thumb = smooth(-4.0, 4.0, x - 0.43 * z - web)
    a = smooth(53.0, 83.0, d)
    b = smooth(90.0, 111.0, d)
    amount = np.clip(thumb * a, 0.0, 1.0)
    weights *= (1.0 - amount)[:, None]
    # Keep skin, never bone 0, across the web.
    ranked = np.column_stack([weights, amount * (1.0 - b), amount * b])
    ids = np.column_stack(
        [joints, np.full(len(p), origin), np.full(len(p), origin + 1)]
    )
    keep = np.argsort(-ranked, axis=1)[:, :4]
    weights = np.take_along_axis(ranked, keep, axis=1)
    joints = np.take_along_axis(ids, keep, axis=1)
    weights /= weights.sum(axis=1, keepdims=True)
    return joints.astype(np.uint16), weights.astype(np.float32)


# Distal edge of the sleeve, and palm breadth, finger length, palm depth
# relative to the neutral model. Keep the wrist contacts above each palm.
FIT = {
    "man-in-t-shirt": (8, 0.99, 0.99, 0.98),
    "woman-in-sweater": (24, 0.87, 0.91, 0.88),
    "business-woman": (36, 0.86, 0.93, 0.87),
    "teacher": (33, 1.05, 1.01, 1.01),
    "construction-worker": (43, 1.09, 1.04, 1.08),
    "female-mechanic": (6, 0.96, 0.92, 0.98),
    "hiker": (34, 1.04, 1.01, 1.03),
    "hoodie-teen": (34, 0.94, 0.95, 0.96),
    "female-athlete": (13, 0.92, 0.93, 0.93),
    "elderly-woman": (23, 0.85, 0.90, 0.84),
    "fisherman": (60, 1.04, 1.02, 1.04),
    "guitarist": (51, 0.975, 0.99, 0.966),
    "female-pilot": (41, 0.89, 0.92, 0.90),
    "mechanic": (6, 1.04, 0.99, 1.04),
    "teen-girl": (38, 0.855, 0.887, 0.875),
    "jungle-explorer": (17, 0.94, 0.936, 0.925),
    "firefighter": (-12, 1.06, 1.015, 1.06),
    "businessman": (-6, 0.984, 1.0, 0.99),
    "nurse": (-15, 0.86, 0.91, 0.87),
    "woman": (-13, 0.88, 0.93, 0.895),
}


def section(body, wrist, y, eligible, cut):
    """Section a triangle mesh, keeping original UV islands at the seam."""
    a = body.a
    d = y - cut
    remove = eligible & (d > 0.0)
    select = remove[body.tri]
    faces = body.tri[select.any(1) & ~select.all(1)]
    inside = body.tri[~select.any(1)]
    pieces = []
    crossings = {}
    for tri in faces:
        polygon = []
        for m, n in zip(tri, np.roll(tri, -1)):
            if not remove[m]:
                polygon.append(m)
            if remove[m] != remove[n]:
                pair = (m, n) if m < n else (n, m)
                assert d[m] * d[n] <= 0.0, (body.name, "wrist mask", d[m], d[n])
                v = crossings.setdefault(pair, len(a["POSITION"]) + len(crossings))
                polygon.append(v)
        pieces.extend(
            (polygon[0], polygon[k], polygon[k + 1]) for k in range(1, len(polygon) - 1)
        )
    body.tri = np.vstack((inside, pieces)).astype(np.int32)
    u, v = np.array(list(crossings)).T
    blend = (d[u] / (d[u] - d[v]))[:, None]
    for key, value in list(a.items()):
        add = np.zeros((len(blend), value.shape[1]), value.dtype)
        if key == "WEIGHTS_0":
            add[:, 0] = 1.0
        elif key == "JOINTS_0":
            add[:, 0] = wrist
        else:
            add[:] = mix(value[u], value[v], blend)
            if key == "NORMAL":
                add = unit(add)
        a[key] = np.vstack((value, add))
    return np.array(list(crossings.values()))


def zipper(first, second):
    """Triangulate between two ordered wrist contours of unequal density."""
    a = np.r_[first, first[0] + 2 * np.pi]
    b = np.r_[second, second[0] + 2 * np.pi]
    i = j = 0
    triangles = []
    while i < len(first) or j < len(second):
        lower = i % len(first)
        upper = j % len(second) + len(first)
        if i == len(first) or (j < len(second) and b[j + 1] < a[i + 1]):
            j += 1
            triangles.append((lower, upper, j % len(second) + len(first)))
        else:
            i += 1
            triangles.append((lower, upper, i % len(first)))
    return np.array(triangles)


def cuff_tint(body, dist, near):
    # Find the original forearm pixels in a narrow band on the sleeve
    # side of the join. Fit in surface space, including across UV seams.
    selection = body.tri[near[body.tri].any(axis=1)]
    uv = body.a["TEXCOORD_0"]
    for pixels, kind, edges in zip(body.images, body.glove, body.cuffs):
        if kind:
            continue
        for y, x, ids, bary in raster(selection, uv * pixels.width, pixels.width):
            t = np.sum(bary * dist[ids], axis=1)
            edges.append((y, x, smooth(18.0, 2.0, t)))


def fit(body, hand, cut, scale):
    wrist = (15, 23)[hand]
    side = 1 if hand == 0 else -1
    a = body.a
    center = body.b[wrist]
    pts = (a["POSITION"] - center) * 1000.0
    weight = (a["WEIGHTS_0"] * (a["JOINTS_0"] == wrist)).sum(axis=1)
    inside = (weight > 0.45) & (pts[:, 1] < -73.0) & (pts[:, 1] > -128.0)
    target = np.mean(np.percentile(pts[inside], [7.0, 93.0], axis=0), axis=0)
    target[2] -= 15.0
    forward = unit(target)
    across = unit(np.cross(forward, [1.0, 0.0, 0.0]))
    back = np.cross(across, forward) * side
    axes = np.stack([across, forward, back])
    projected = pts @ axes.T
    y = projected[:, 1]
    # Sample the back of this person's hand in their own colour map.
    # Exclude the jacket cuff and deep occlusion inside the finger web.
    source = np.asarray(body.images[0])
    ids = inside & (projected[:, 2] > 6.0) & (y > cut + 9)
    uv = (a["TEXCOORD_0"][ids] * np.array(source.shape[:2])[::-1]).astype(int)
    hand_tone = np.median(
        source[uv[:, 1] % len(source), uv[:, 0] % source.shape[1]], axis=0
    )
    # A rapidly rotating wrist needs full hand weight by the split line.
    near = (weight > 0.001) & (y > cut - 35.0)
    joints, weights = a["JOINTS_0"][near], a["WEIGHTS_0"][near]
    amount = smooth(cut - 35.0, cut - 4.0, y[near])[:, None]
    weights = mix(weights, (joints == wrist).astype(np.float32), amount)
    a["WEIGHTS_0"][near] = weights / weights.sum(axis=1, keepdims=True)
    # The guard distance prevents the plane from picking up the jacket,
    # thigh, or equipment carried by the other hand.
    eligible = (weight > 0.01) | (
        (y > 0.0) & (np.linalg.norm(projected[:, [0, 2]], axis=1) < 104.0) & (y < 282.0)
    )
    rim = section(body, wrist, y, eligible, cut)
    dist = np.r_[cut - y, np.zeros(len(rim))]
    close = np.r_[eligible, np.ones(len(rim), bool)] & (dist < 19.0)
    cuff_tint(body, dist, close)
    uv = (a["TEXCOORD_0"][rim] * np.array(source.shape[:2])[::-1]).astype(int)
    ring_tone = np.median(
        source[uv[:, 1] % len(source), uv[:, 0] % source.shape[1]], axis=0
    )
    if np.linalg.norm(ring_tone - hand_tone) > 55.0:
        ring_tone = hand_tone
    body.tones.append((ring_tone, hand_tone))
    local = (a["POSITION"][rim] - center) * 1000.0 @ axes.T
    offset = 0.5 * (local.max(axis=0) + local.min(axis=0))
    offset[1] = 0.0
    spread = np.ptp(local, axis=0)[[0, 2]] * 0.5
    size = np.float32([30.2, 21.8]) * scale[[0, 2]]
    # The waterproof jacket ends in a thick elastic hem. Keep the
    # fabric full and taper only the exposed wrist below the hem.
    oilskin = body.name == "fisherman"
    rim_scale = np.clip(size / spread, 0.54 if oilskin else 0.76, 1.08)
    ids = np.flatnonzero((weight > 0.02) & (y > cut - 34.0))
    gain = smooth(cut - (19.0 if oilskin else 34.0), cut - 1.0, y[ids])
    delta = (
        (projected[ids][:, [0, 2]] - offset[[0, 2]]) * (rim_scale - 1.0) * gain[:, None]
    )
    a["POSITION"][ids] += (delta @ axes[[0, 2]]) * 0.001
    local[:, [0, 2]] = (local[:, [0, 2]] - offset[[0, 2]]) * rim_scale + offset[[0, 2]]
    a["POSITION"][rim] = local @ axes * 0.001 + center
    # Join UV-split duplicates geometrically. Retain their individual UVs
    # on the forearm side of the cuff.
    _, first = np.unique(
        np.rint(local * 1000.0).astype("i4"), axis=0, return_index=True
    )
    angles = np.arctan2(local[first, 2] - offset[2], local[first, 0] - offset[0])
    order = np.argsort(angles)
    angles = angles[order]
    ring = rim[first[order]]
    assert 10 < len(ring) < 420 and np.diff(angles).max() < 1.4
    assert np.isfinite(body.tones[-1]).all()
    # Model the actual wrist rather than shifting the hand to its cuff.
    # A thick jacket may cover the first few centimetres of the palm.
    guide = max(GUIDE * scale[1], cut + 70.0 * scale[1])
    # Compensate for different sleeve lengths only in the wrist. A
    # uniform refit all the way to the fingers changes the thumb span.
    cuff = cut + 7.0 - guide - scale[1] * (PALM_ROOT - GUIDE)

    def warp(p):
        d = p[:, 1]
        out = p * scale
        out[:, 1] = guide + scale[1] * (d - GUIDE) + cuff * smooth(68.0, PALM_ROOT, d)
        t = smooth(73.0, PALM_ROOT, d)
        out += offset * t[:, None]
        for k, (i, r) in enumerate(((0, 28.3), (2, 19.9))):
            radius = spread[k] * rim_scale[k]
            out[:, i] += (radius - r * scale[i]) * p[:, i] / r * t * 0.78
        return out

    p, clean, tri = sculpture()
    shape = warp(p)
    n = normals(shape, tri)
    # Use an inverse-transpose on the original gradient. This keeps
    # the nail beds smooth and the webs well rounded after decimation.
    jac = np.stack(
        [(warp(p + axis * 0.15) - warp(p - axis * 0.15)) / 0.3 for axis in np.eye(3)],
        axis=1,
    )
    gradient = np.linalg.solve(jac, clean[:, :, None])[:, :, 0]
    n = unit(0.25 * n + 0.75 * unit(gradient))
    outer = np.flatnonzero(p[:, 1] < PALM_ROOT + 0.001)
    phase = np.arctan2(shape[outer, 2] - offset[2], shape[outer, 0] - offset[0])
    rank = np.argsort(phase)
    outer = outer[rank]
    bridge = zipper(angles, phase[rank])
    # The generated contours are duplicated at the UV seam only.
    points = np.vstack((shape, local[first[order]]))
    seam_n = a["NORMAL"][ring] @ axes.T
    normal = np.vstack((n, seam_n))
    tri = np.vstack((tri, np.r_[np.arange(len(ring)) + len(p), outer][bridge]))
    coord = np.vstack(
        (p[:, :2], np.column_stack((np.cos(angles) * 28.0, np.full(len(ring), 24.0))))
    )
    ids, weights = skin_weights(hand, p)
    ids = np.vstack((ids, np.tile([wrist, 0, 0, 0], (len(ring), 1))))
    weights = np.vstack((weights, np.tile([1.0, 0.0, 0.0, 0.0], (len(ring), 1))))
    positions = center + (points @ axes) * 0.001
    positions[len(p) :] = a["POSITION"][ring]
    for i, selection in enumerate(
        (normal[tri, 2].mean(1) >= 0, normal[tri, 2].mean(1) < 0)
    ):
        take, remap = np.unique(tri[selection], return_inverse=True)
        uv = (coord[take] - UV_ORIGIN) * UV_STEP
        uv[:, 1] += HEIGHT * i
        faces = remap.reshape(-1, 3)
        body.add(
            positions[take],
            normal[take] @ axes,
            uv,
            ids[take],
            weights[take],
            faces if side > 0 else faces[:, ::-1],
        )
    points, start = skeleton(hand)
    body.b[start : start + len(points)] = center + (warp(points) @ axes) * 0.001
    body.b[24 + 2 * hand : 26 + 2 * hand] = (
        center + np.array([guide, guide + 45.0 * scale[1]])[:, None] * forward * 0.001
    )


def attach(body):
    cut, *scale = FIT[body.name]
    body.b = np.vstack((body.b[:24], np.zeros((4 + len(extra_names()), 3))))
    for hand in (0, 1):
        fit(body, hand, cut, np.float32(scale))
