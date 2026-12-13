"""Material baking for the live crowd. All dimensions are in skin bind metres."""

import numpy as np
from PIL import Image
from scipy.ndimage import distance_transform_edt, gaussian_filter, maximum_filter


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def raster(triangles, points, size):
    """Yield covered pixel centers and their weights in the original mesh."""
    for start in range(0, len(triangles), 8192):
        ids = triangles[start : start + 8192]
        face = points[ids] - np.float32(0.5)
        lo = np.ceil(face.min(axis=1)).astype(np.int32).clip(0, size)
        hi = np.floor(face.max(axis=1)).astype(np.int32).clip(-1, size - 1)
        boxes = np.maximum(hi - lo + 1, 0)
        counts = boxes[:, 0] * boxes[:, 1]
        k = np.repeat(np.arange(len(counts)), counts)
        if not len(k):
            continue
        local = np.arange(len(k)) - (np.cumsum(counts) - counts)[k]
        y, x = np.divmod(local, boxes[k, 0])
        x += lo[k, 0]
        y += lo[k, 1]
        a = face[:, 1] - face[:, 0]
        b = face[:, 2] - face[:, 0]
        det = a[:, 0] * b[:, 1] - b[:, 0] * a[:, 1]
        inv = np.divide(1.0, det, where=abs(det) > 1e-8, out=np.zeros_like(det))[k]
        u = x.astype(np.float32) - face[k, 0, 0]
        v = y.astype(np.float32) - face[k, 0, 1]
        f = (u * b[k, 1] - v * b[k, 0]) * inv
        g = (v * a[k, 0] - u * a[k, 1]) * inv
        h = 1.0 - f - g
        keep = (f >= 0) & (g >= 0) & (h >= 0) & (inv != 0)
        yield (
            y[keep],
            x[keep],
            ids[k[keep]],
            np.stack((h[keep], f[keep], g[keep]), axis=1),
        )


# Visual landmarks on the full-resolution models, measured relative to the
# head joint (mm). The eye positions are distinct from the animation pivot.
# Centerline, half separation, height, depth, lip height, iris RGB.
LANDMARKS = {
    "man-in-t-shirt": (-1, 34, 134, 170, 50, (85, 66, 49)),
    "woman-in-sweater": (3, 33, 101, 90, 42, (77, 48, 30)),
    "business-woman": (4, 33, 117, 105, 43, (74, 57, 38)),
    "teacher": (4, 40, 144, 178, 62, (90, 69, 47)),
    "construction-worker": (0, 32, 133, 179, 65, (76, 59, 39)),
    "female-mechanic": (3, 32, 112, 129, 50, (100, 85, 63)),
    "hiker": (-2, 34, 112, 136, 43, (74, 99, 107)),
    "hoodie-teen": (4, 33, 97, 100, 39, (64, 47, 36)),
}


def accessibility(pos, normal):
    """Short-range sky visibility from depth samples in a Fibonacci sphere.

    The source rigs have a single flat white occlusion channel. Exclude
    distant occluders so a swinging arm never leaves a shadow on a jacket.
    """
    n = 36
    blocked = np.zeros(len(pos), np.float32)
    total = np.zeros_like(blocked)
    for k in range(n):
        yaw = k * 2.39996322973
        c, s = np.cos(yaw), np.sin(yaw)
        h = 1 - 2 * (k + 0.5) / n
        r = np.sqrt(1 - h * h)
        basis = np.array(
            [[c, 0, -s], [-s * h, r, -c * h], [s * r, h, c * r]], np.float32
        )
        # Use matrix components directly to avoid varying BLAS thread counts.
        u, v, d = np.einsum("ij,nj->in", basis, pos)
        cosine = np.maximum(np.einsum("j,nj->n", basis[2], normal), 0)
        x = np.floor((u - u.min()) * 286).astype(np.int32)
        y = np.floor((v - v.min()) * 286).astype(np.int32)
        plane = np.full((y.max() + 1, x.max() + 1), -10.0, np.float32)
        np.maximum.at(plane, (y, x), d)
        front = maximum_filter(plane, 3)[y, x]
        gap = front - d - 0.0043 / np.maximum(cosine, 0.25)
        blocked += cosine * smooth(0, 0.009, gap) * smooth(0.155, 0.058, gap)
        total += cosine
    return np.clip(blocked / np.maximum(total, 1.0), 0, 1)


def project(attributes, indices, pivot, size):
    """Map texels back to body space, padding the edges of UV islands."""
    p = attributes["POSITION"]
    uv = attributes["TEXCOORD_0"] * np.float32(size)
    ao = accessibility(p, attributes["NORMAL"])
    channels = np.column_stack(((p - pivot[17]) * 1000.0, ao)).astype(np.float32)
    out = np.zeros((size, size, 4), np.float32)
    empty = np.ones((size, size), bool)
    for y, x, t, w in raster(indices.reshape(-1, 3), uv, size):
        out[y, x] = np.einsum("njk,nj->nk", channels[t], w)
        empty[y, x] = False
    assert not empty.all()
    row, col = distance_transform_edt(
        empty, return_distances=False, return_indices=True
    )
    out[empty] = out[row[empty], col[empty]]
    return np.moveaxis(out, -1, 0)


def reshape(name, positions, normals, head):
    """Refine exaggeration on the stylized heads using a smooth local cage.

    Keep the jaw hinge, neck, animation pivots, eye line and all UVs fixed.
    Transform normals by the inverse transpose of the local deformation.
    """
    if name not in (
        "construction-worker",
        "hoodie-teen",
        "teacher",
        "woman-in-sweater",
    ):
        return
    middle, separation, level, depth, _, _ = LANDMARKS[name]
    mask = positions[:, 1] > head[1] - 0.02
    points = (positions[mask] - head) * 1000.0
    strength = {
        "construction-worker": 0.88,
        "hoodie-teen": 1.0,
        "teacher": 0.42,
        "woman-in-sweater": 0.38,
    }[name]

    def deform(p):
        x, y, z = p.T
        side = x - middle
        face = smooth(depth - 34, depth - 4, z)
        upper = smooth(-18, 45, y)
        height = y - level
        eye = face * np.exp(-(((abs(side) - separation) / 24.0) ** 4))
        brow = height - 21.0
        # Narrow over-wide eye openings and reduce the thickness of
        # blocklike brows. Leave glasses, hair and the hardhat untouched.
        dy = -height * np.exp(-((height / 13.5) ** 2)) * eye * (0.28 * strength)
        if name in ("construction-worker", "hoodie-teen"):
            dy -= brow * np.exp(-((brow / 10.0) ** 2)) * eye * (0.38 * strength)
        dz = -np.exp(-((height / 17.0) ** 2)) * eye * (2.5 * strength)
        dx = -side * upper * strength * (0.067 if name != "hoodie-teen" else 0.018)
        if name == "hoodie-teen":
            jaw = face * np.exp(-(((y - 34.0) / 33.0) ** 2))
            dx += side * jaw * 0.108

            # Give the brow, nose, philtrum, lip and chin independent
            # planes in profile. A single rounded wedge reads poorly
            # under the strong sun and from the tilted game camera.
            def plane(u, v, w, h):
                return face * np.exp(
                    -(((abs(side) - u) / w) ** 2) - (((y - v) / h) ** 2)
                )

            dz += 5.9 * plane(0, 96, 17, 21) + 5.2 * plane(31, 115, 25, 15)
            nose = plane(0, 69, 17, 19)
            dy -= 2.2 * nose
            dz -= 6.2 * nose
            dz += 2.0 * plane(14, 61, 7.5, 7.0)
            dz -= 4.9 * plane(0, 47, 26, 13)
            dz += 1.3 * plane(0, 40, 17, 5) + 1.7 * plane(0, 34, 16, 5)
            dz -= 2.8 * plane(0, 26, 22, 9.0)
            dz += 2.7 * plane(0, 12, 24, 12)
            ear = (
                smooth(53.0, 91.0, abs(side))
                * smooth(71.0, 27.0, z)
                * smooth(127.0, 73.0, y)
                * smooth(17.0, 59.0, y)
            )
            dx -= np.sign(side) * 4.2 * ear
            dy += 1.9 * ear
            # Pull the exaggerated silhouette back toward the scalp. Use
            # the same position function on both sides of every UV seam.
            crown = smooth(82.0, 139.0, y)
            dx -= np.sign(side) * np.maximum(abs(side) - 79.0, 0.0) * 0.49 * crown
            dy -= np.maximum(y - 136.0, 0.0) * 0.184
            dz -= np.maximum(z - 114.0, 0.0) * 0.38 * crown
            dz += np.maximum(-z - 50.0, 0.0) * 0.065 * crown
        return p + np.stack((dx, dy, dz), axis=-1)

    jacobian = np.stack(
        [
            (deform(points + v) - deform(points - v))
            for v in np.eye(3, dtype=np.float32) * 0.5
        ],
        axis=1,
    )
    n = np.linalg.solve(jacobian, normals[mask, :, None])[:, :, 0]
    normals[mask] = n / np.linalg.norm(n, axis=1, keepdims=True)
    positions[mask] = deform(points) * 0.001 + head


def brow_reference(source):
    """Project a brow, orbital and nasal skin sample from the CC0 shirt rig."""
    doc, read, texture = source
    mesh = doc["meshes"][0]["primitives"][0]
    a = mesh["attributes"]
    bind = read(doc["skins"][0]["inverseBindMatrices"]).reshape(-1, 4, 4)
    xyz = (read(a["POSITION"]) - np.linalg.inv(bind[17])[3, :3]) * 1000.0
    uv = read(a["TEXCOORD_0"])
    triangles = read(mesh["indices"]).reshape(-1, 3)
    triangles = triangles[np.max(xyz[triangles, 1], axis=1) > 64]
    size = 320
    points = xyz[:, :2] * 2.0 + np.array([162.0, -108.0], np.float32)
    photo = np.asarray(
        texture(
            doc["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["index"],
            2048,
        )
    )
    depth = np.full((size, size), -512.0, np.float32)
    patch = np.zeros((size, size, 3), np.float32)
    for y, x, t, w in raster(triangles, points, size):
        front = (xyz[t, 2] * w).sum(axis=1)
        np.maximum.at(depth, (y, x), front)
        visible = depth[y, x] == front
        u, v = (np.einsum("njk,nj->nk", uv[t], w).T * 2048).astype(int).clip(0, 2047)
        patch[y[visible], x[visible]] = photo[v[visible], u[visible]]
    return gaussian_filter(patch, (0.8, 0.8, 0.0))


def brows(name, rgb, x, y, z, reference):
    """Blend natural crease and hair detail onto two overly smooth scans."""
    center, sep, level, depth, _, _ = LANDMARKS[name]
    area = (abs(x - center) < 72) & (abs(y - level) < 64) & (z > depth - 44)
    h = y[area] - level
    side = x[area] - center
    v = (
        np.round(160.0 + np.where(h > 0, h * 0.87, h * 1.24) * 2.0)
        .astype(int)
        .clip(0, 319)
    )
    u = np.round(160.0 + side * (68.0 / sep)).astype(int).clip(0, 319)
    dye = reference[v, u]
    # Match the two complexions. Preserve the existing gaze, temple, lips,
    # beard and hairline with transitions outside the central brow ridge.
    teen = name == "hoodie-teen"
    strength = 0.85 if teen else 0.69
    dye = dye * np.array([1.09, 1.045, 1.00] if teen else [1.18, 1.07, 0.97])
    outer = smooth(67.0, 52.0, abs(side)) * smooth(43.0, 25.0, h)
    bridge = smooth(-55.0, -41.0, h) * smooth(44.0, 21.0, abs(side))
    mask = (
        outer
        * np.maximum(smooth(-36.0, -11.0, h), bridge)
        * smooth(depth - 42.0, depth - 21.0, z[area])
    )
    if teen:
        mask *= smooth(depth + 48.0, depth + 19.0, z[area])
    rgb[area] += (dye - rgb[area]) * (mask * strength)[:, None]


def eye_detail(name, rgb, x, y, z, roughness):
    """Restore lid, sclera, iris and pupil detail on the actual orbital surface."""
    middle, separation, level, depth, _, iris = LANDMARKS[name]
    area = (abs(x - middle) < 61) & (abs(y - level) < 17) & (abs(z - depth) < 12)
    if not area.any():
        return
    rel = x[area] - middle
    dx = abs(rel) - separation
    dy = y[area] - level
    dz = z[area] - depth
    # These scans have an elliptical lid opening beneath the upper lash.
    width = 13.0
    arch = np.maximum(0, 1.0 - (dx / width) ** 2) ** 0.78
    aperture = (
        smooth(-4.5 * arch - 1.0, -4.5 * arch + 0.8, dy)
        * smooth(5.2 * arch + 0.8, 5.2 * arch - 1.0, dy)
        * smooth(width + 0.7, width - 1.0, abs(dx))
    )
    radius = np.hypot(dx, dy - 0.6)
    ring = smooth(6.85, 5.55, radius)
    shade = 1.0 - 0.31 * smooth(0.35, 5.0, dy) - 0.22 * smooth(6.0, 14.5, abs(dx))
    light = np.array([161, 149, 138], np.float32)
    pupil = np.array([23, 21, 22], np.float32)
    colour = pupil + smooth(2.4, 3.3, radius)[:, None] * (
        np.array(iris, np.float32) - pupil
    )
    colour *= (1.0 - 0.52 * smooth(4.2, 6.1, radius))[:, None]
    surface = (light + (colour - light) * ring[:, None]) * shade[:, None]
    # Small, soft catchlight. The ocular roughness receives the dynamic key.
    catch = np.exp(-(((dx * np.sign(rel) + 2) / 0.86) ** 2) - ((dy - 1.7) / 0.87) ** 2)
    surface += 142 * catch[:, None]
    amount = aperture * smooth(12.0, 7.0, abs(dz))
    rgb[area] += (surface - rgb[area]) * amount[:, None] * 0.64
    roughness[area] += (0.385 - roughness[area]) * amount


def garment(name, rgb, x, y, z):
    """Separate the target fabric from adjacent skin, trim and lower layers."""
    r, g, b = np.moveaxis(rgb, -1, 0)
    if name == "hoodie-teen":
        # Green cotton and the lining of the hood. White print is preserved.
        return (
            smooth(-1.0, 10.0, g - np.maximum(r, b)),
            [[0.25, 0.76, 0.58], [0.62, 0.45, 0.85]],
            g,
        )
    if name == "hiker":
        face = smooth(54.0, 92.0, z) * smooth(-39.0, -12.0, y)
        hood = np.maximum(smooth(18.0, -8.0, y), smooth(69.0, 26.0, z))
        red = smooth(0.0, 31.0, r - 1.60 * g)
        shell = red * hood * (1.0 - face)
        return shell, [[0.236, 0.29, 0.36], [1.06, 0.29, 0.57]], r
    if name == "woman-in-sweater":
        wool = (
            smooth(0.38, 0.505, (g - b) / np.maximum(r - b, 1.0))
            * smooth(5.0, 35.0, r - b)
            * smooth(12.0, -25.0, y)
        )
        return wool, [[0.25, 0.71, 0.694]], r
    if name == "teacher":
        # A second, cool slate tweed. Keep the warm waistcoat and collar.
        coat = smooth(-47.0, -76.0, y) * smooth(-741.0, -729.0, y)
        coat *= 1.0 - smooth(-655.0, -683.0, y) * smooth(250.0, 211.0, z) * smooth(
            140.0, 70.0, abs(x)
        )
        coat *= 1.0 - smooth(-28.0, -94.0, y) * smooth(86.0, 55.0, abs(x)) * smooth(
            0.0, 108.0, z
        ) * smooth(-350.0, -200.0, y)
        coat *= 1.0 - smooth(-540.0, -595.0, y) * smooth(291.0, 443.0, abs(x))
        return coat, [[0.60, 0.77, 0.90]], g
    if name in ("man-in-t-shirt", "business-woman"):
        upper = (
            smooth(-640.0, -592.0, y) * smooth(-16.0, -48.0, y)
            if name == "man-in-t-shirt"
            else smooth(0.0, -114.0, y)
        )
        lapel = smooth(138.0, 99.0, g) if name == "business-woman" else 1.0
        cotton = upper * lapel * smooth(35.0, 15.0, r - b) * smooth(29.0, 12.0, b - r)
        return (
            cotton,
            (
                [[0.40, 0.77, 1.05]]
                if name == "man-in-t-shirt"
                else [[1.34, 0.73, 0.97]]
            ),
            g,
        )
    return None, [], g


def face_shading(name, rgb, x, y, z, skin):
    center, eye, h, depth, lips, _ = LANDMARKS[name]
    face = (abs(z - depth) < 47) & (abs(x - center) < 108) & (abs(y - h) < 136)
    side = abs(x[face] - center)
    up = y[face]

    def wash(xc, yc, w, d):
        return np.exp(-(((side - xc) / w) ** 2) - ((up - yc) / d) ** 2)

    # Warm cheeks, nose and lips, with cooler light around the socket.
    cheek = wash(47, h - 26, 22, 19) + 0.88 * wash(0, lips + 23, 13, 12)
    mouth = wash(0, lips, 24, 5)
    eye = wash(eye, h - 1, 19, 12)
    factor = {"hoodie-teen": 1.0, "construction-worker": 0.82, "hiker": -0.22}.get(
        name, 0.47
    )
    if name == "hiker":
        rgb[face] += wash(0, lips + 27, 31, 21)[:, None] * np.array([-13.0, 11.0, 9.0])
    else:
        tone = cheek[:, None] * np.array([7.0, -12.0, -7.0]) + mouth[
            :, None
        ] * np.array([13.0, -22.0, -13.0])
        tone -= eye[:, None] * np.array([12.0, 18.0, 16.0])
        rgb[face] += tone * (skin[face] * factor)[:, None]
    if name == "hoodie-teen":
        line = np.exp(-(((up - 38.0 - side * 0.067) / 1.83) ** 2)) * smooth(
            28.0, 19.0, side
        )
        rgb[face] -= line[:, None] * np.array([37.0, 30.0, 28.0])
        rgb[face] -= wash(8.0, 56.0, 5.0, 2.1)[:, None] * np.array([43.0, 36.0, 31.0])
        rgb[face] -= wash(0.0, 19.0, 27.0, 12.0)[:, None] * np.array([14.0, 9.0, 5.0])


def sweep(rgb, x, y, z, hair):
    """Continuous strand flow around the head and across texture islands."""
    area = (hair > 0.01) & (y > 52.0)
    u = x[area] - 4.0
    h = y[area] - 116.0
    v = z[area] - 28.0
    # Tilt the axis from the crown into the fringe. Neighbouring strands
    # clump into wisps, with colour variation along and across each lock.
    theta = np.arctan2(h, v)
    a = np.arctan2(u, np.hypot(h, v)) * 108.0
    a += 14.0 * np.cos(theta * 2.0 - a * 0.008) + 4.1 * np.cos(theta * 4.0 + a * 0.067)
    band = np.sin(a * 0.5 + np.sin(a * 0.07) * 2.0) + 0.5 * np.cos(a * 0.32 - theta)
    strand = np.sin(a * 1.63 + band) + 0.66 * np.cos(a * 2.13 + theta * 2.0)
    texture = band * 4.97 + strand * 8.17
    mix = hair[area] * np.maximum(
        smooth(98.0, 133.0, y[area]), smooth(68.0, 34.0, z[area])
    )
    tint = np.array([0.74, 0.706, 0.693])
    rgb[area] += mix[:, None] * (rgb[area] * (tint - 1.0) + texture[:, None])
    result = np.zeros_like(hair)
    result[area] = texture * mix
    return result


def fibres(rgb, normal, light, hair, skin):
    """Align directional fibre detail with the existing flow of the hair."""
    rng = np.random.default_rng(3803)
    grain = rng.standard_normal(light.shape, dtype=np.float32)
    texture = gaussian_filter(grain, 0.48)
    # The local image gradient is perpendicular to fine strands. Smooth
    # its structure tensor before choosing a direction for new grooves.
    dv, du = np.gradient(gaussian_filter(light, 1.3))
    a = gaussian_filter(du * du - dv * dv, 3.2)
    b = gaussian_filter(2.0 * du * dv, 3.2)
    angle = 0.5 * np.arctan2(b, a)
    col = np.cos(angle)
    row = np.sin(angle)
    strand = np.zeros_like(grain)
    for dy, dx in ((0, 1), (1, 1), (1, 0), (-1, 1)):
        line = np.cos(np.arctan2(dy, dx)) * row - np.sin(np.arctan2(dy, dx)) * col
        fibre = texture.copy()
        for step in (-2, -1, 1, 2):
            fibre += np.roll(texture, (dy * step, dx * step), axis=(0, 1))
        strand += fibre * (line**4 / 1.5)
    rgb += (strand * 4.6 * hair + texture * (1.72 + skin * 0.51))[:, :, None]
    height = texture * (0.65 - skin * 0.29) + strand * hair * 2.7
    dv, du = np.gradient(height)
    maps = np.asarray(normal, dtype=np.float32) / 127.5 - 1.0
    for channel, delta in enumerate((du, -dv)):
        tangent = Image.fromarray(delta).resize(normal.size, Image.Resampling.LANCZOS)
        maps[:, :, channel] = maps[:, :, channel] * 1.13 + np.asarray(tangent) * 0.102
    maps /= np.maximum(np.linalg.norm(maps, axis=2, keepdims=True), 0.001)
    return as_texture((maps + 1.0) * 127.5)


def as_texture(value):
    return Image.fromarray(np.clip(value + 0.5, 0.0, 255.0).astype(np.uint8))


def rider_coats(rgb, x, y, z):
    """Light padded riding layers with integrated cuffs and leather gloves.

    Work in bind-space millimetres so the zipper, yoke and wrist straps run
    across UV seams and follow the same folds as the underlying fabric.
    """
    lateral = np.abs(x + 4.0)
    arm = smooth(194.0, 223.0, lateral) * smooth(-166.0, -218.0, y)
    hem = smooth(-597.0, -571.0, y + 0.08 * (z - 39.0))
    jacket = np.maximum(hem, arm) * smooth(-4.0, -25.0, y)
    cuff = 0.58 * (lateral - 474.0) - 0.815 * (y + 558.0)
    glove = smooth(-54.0, -48.0, cuff) * arm
    front = smooth(58.0, 94.0, z)
    center = lateral - np.maximum(-y - 175.0, 0.0) * 0.008
    yoke = -y - 126.0 - 0.0016 * (lateral - 132.0) ** 2
    panel = smooth(34.0, 26.0, yoke) * smooth(75.0, 102.0, lateral)
    # Compensate for the warmer, brighter skin between each sleeve and
    # glove. Preserve the source's seams, wrinkles, stitching and shading.
    value = rgb[:, :, 1] / (106.0 + 52.0 * arm * smooth(-229.0, -312.0, y))
    value = np.clip(value, 0.15, 1.36)
    fabric = np.array([47, 54, 64], np.float32)
    for colour in ([61, 96, 138], [185, 84, 50]):
        coat = fabric + panel[:, :, None] * (np.array(colour, np.float32) - fabric)

        def inset(mask, tint, coat=coat):
            coat[:] += mask[:, :, None] * (np.array(tint, np.float32) - coat)

        # Tailored side panels, zip track and narrow retroreflective piping.
        inset(
            smooth(154.0, 168.0, lateral) * (1.0 - arm) * smooth(-181.0, -223.0, y),
            [28, 34, 42],
        )
        inset(
            smooth(0.0, 4.0, yoke)
            * smooth(23.0, 19.0, yoke)
            * smooth(69.0, 89.0, lateral),
            [179, 190, 196],
        )
        inset(smooth(12.0, 8.0, center) * front, [16, 22, 28])
        inset(smooth(5.0, 2.0, center) * front, [115, 122, 127])
        inset(smooth(8.0, 5.0, abs(cuff + 128.0)) * arm, [142, 151, 159])
        inset(glove, [32, 34, 39])
        inset(smooth(18.0, 13.0, abs(cuff + 23.0)) * arm, [56, 62, 70])
        inset(smooth(4.0, 2.0, abs(cuff + 37.0)) * arm, colour)
        # Reinforced knuckle ridge on the outside only, inset wrist keeper.
        inset(
            smooth(17.0, 9.0, abs(cuff - 91.0)) * glove * smooth(526.0, 541.0, lateral),
            [71, 79, 88],
        )
        inset(
            smooth(12.0, 8.0, abs(cuff + 23.0))
            * arm
            * smooth(31.0, 17.0, abs(z - 36.0)),
            [26, 28, 32],
        )
        patch = rgb + jacket[:, :, None] * (coat * value[:, :, None] - rgb)
        sole = smooth(-1347.0, -1356.0, y)
        toe = smooth(155.0, 173.0, z)
        boots = rgb[:, :, 1, None] * np.array([0.78, 0.88, 0.97], np.float32)
        boots *= 1.0 - 0.182 * toe[:, :, None]
        patch += sole[:, :, None] * (boots - patch)
        yield as_texture(patch).resize((1024, 1024), Image.Resampling.LANCZOS)


def finish(name, attributes, indices, pivot, albedo, normal, surface, reference):
    """Bake skin, hair, fibre, hardware and crevice response into shared maps."""
    size = albedo.width
    x, y, z, blocked = project(attributes, indices, pivot, size)
    rgb = np.array(albedo, dtype=np.float32)
    r, g, b = np.moveaxis(rgb, -1, 0)
    # Favour material colour over a joint cutoff: a sweater cuff extends
    # past the wrist, and backpack straps pass the shoulder and the neck.
    mask, tints, value = garment(name, rgb, x, y, z)
    skin = (
        smooth(8.0, 33.0, r - b)
        * smooth(52.0, 115.0, r)
        * smooth(0.45, 0.72, g / np.maximum(r, 1.0))
    )
    skin *= smooth(0.35, 0.60, b / np.maximum(g, 1.0))
    if mask is not None:
        skin *= 1.0 - mask
    head = smooth(-18.0, 45.0, y)
    hair = head * smooth(120.0, 63.0, r) * (1.0 - skin)
    if name == "construction-worker":
        hair *= smooth(192.0, 165.0, y)
    if name == "hoodie-teen":
        # Correct the near-white complexion continuously to the sleeve,
        # eliminating the old hard seam at the throat.
        rgb *= 1.0 - skin[:, :, None] * np.array([0.192, 0.254, 0.292], np.float32)
    if reference is not None:
        brows(name, rgb, x, y, z, reference)
    # Deepen lower midtones, retaining warm reflected light in crevices.
    occlusion = gaussian_filter(blocked, 1.12)
    rgb *= 1.0 - occlusion[:, :, None] * np.array([0.274, 0.305, 0.34], np.float32)
    rgb *= 1.0 - skin[:, :, None] * np.array([0.035, 0.032, 0.021], np.float32)
    roughness = np.asarray(surface.resize((size, size)), np.float32)[:, :, 1] / 255.0
    roughness = np.clip(roughness, 0.4, 0.91)
    roughness += skin * (0.632 - roughness) + hair * (0.653 - roughness)
    # A small contrast increase on the natural texture keeps hair strands,
    # hems and knit ribs readable after the game camera's reconstruction.
    luminance = (r + g + b) / 3.0
    detail = luminance - gaussian_filter(luminance, 1.28)
    rgb += (detail * (0.38 + 0.23 * hair - 0.12 * skin))[:, :, None]
    if name == "hoodie-teen":
        luminance += sweep(rgb, x, y, z, hair)
    normal = fibres(rgb, normal, luminance, hair, skin)
    face_shading(name, rgb, x, y, z, skin)
    eye_detail(name, rgb, x, y, z, roughness)
    # Colour the alternate garments only, preserving the shading of the
    # underlying weave. The outlines of the masks follow actual fabric.
    dyed = [] if name in ("hiker", "hoodie-teen") else [as_texture(rgb)]
    for tint in tints:
        alt = value[:, :, None] * np.array(tint, np.float32)
        layer = as_texture(rgb + (alt - rgb) * mask[:, :, None])
        if name == "teacher":
            layer = layer.resize((1024, 1024), Image.Resampling.LANCZOS)
        dyed.append(layer)
    if name == "man-in-t-shirt":
        dyed.extend(rider_coats(rgb, x, y, z))
    # Reuse the unused red channel of the roughness texture for ambient
    # occlusion. The green and blue channels retain their glTF meanings.
    metal = np.asarray(surface.resize((size, size)), np.float32)[:, :, 2]
    orm = np.dstack((255.0 * (1.0 - 0.79 * occlusion), 255.0 * roughness, metal))
    orm = as_texture(orm).resize(surface.size, Image.Resampling.LANCZOS)
    return dyed, normal, orm
