"""Antonia Watts' handheld CCS1 head. Units are millimetres.

The mounted model uses the same contact centres and nominal diameters as
v2/bevy/charger/connector.rs. Here -Y points out of the nose, so the plug's
X coordinates are mirrored relative to the vehicle's inlet.
"""
from math import cos, sin, pi, tau
from mathutils import Vector
from mathutils.geometry import delaunay_2d_cdt
import studio as st

# (name, X, Z relative to upper opening, radius, number of spring leaves)
UPPER = (("L2/N", 13, 9, 5, 0), ("L1", -13, 9, 5, 0),
         ("PE", 0, -15, 4.5, 6), ("CP", 17, -9, 2.4, 4),
         ("CS", -17, -9, 2.4, 4))
LOWER = (("DC-", 19, -64, 9, 8), ("DC+", -19, -64, 9, 8))


def circle(x, z, r, count, span=0):
    # Separate centres on the two half circles make the lower capsule.
    for i in range(count):
        t = tau * (i + .5) / count
        yield Vector((x + cos(t)*r + (span if cos(t) > 0 else -span), z + sin(t)*r))


def turned(f, label, x, z, profile, mat, n, span=0, repeat=1):
    """Sweep a closed profile. Each split finger has two flat cut ends."""
    points, faces = [], []
    for j in range(repeat):
        if repeat == 1:
            ring = list(circle(0, 0, 1, n))
        else:
            arc = tau / repeat
            angles = [arc*j+.027+(arc-.054)*i/n for i in range(n+1)]
            ring = [(cos(t), sin(t)) for t in angles]
        count = len(ring)
        base = len(points)
        for row, (depth, radius) in enumerate(profile):
            for i, (dx, dz) in enumerate(ring):
                offset = span if dx > 0 else -span
                points.append(f.world((x + radius*dx + offset, depth, z + radius*dz)))
                if i == n:
                    continue
                a = base + row*count
                b = base + ((row+1) % len(profile))*count
                k = (i+1) % count
                faces.append((a+i, a+k, b+k, b+i))
        if repeat > 1:
            for index in [0, n]:
                faces.append(tuple(base+i*count+index for i in range(len(profile))))
    obj = st.mesh(label, points, faces, mat)
    if repeat > 1:
        for poly in obj.data.polygons:
            if len(poly.vertices) > 4:
                poly.use_smooth = False


def plate(f, c, pins, radius, z, span=0):
    # Delaunay constraints retain the exact aperture edges. Keep only
    # the outward-facing web, so the wells really open into the moulding.
    verts, loops = [], []
    def boundary(ring):
        a = len(verts)
        verts.extend(ring)
        loops.append(list(range(a, len(verts))))

    boundary(circle(0, z, radius - 1.4, 48, span))
    for _, x, height, r, _ in pins:
        boundary(circle(x, height, r * 1.25, 24))
    v, _, faces, _, _, ids = delaunay_2d_cdt(verts, [], loops, 1, .00001, True)
    web = [face for face, owners in zip(faces, ids) if list(owners) == [0]]
    assert len(web) == len(verts) + 2*len(pins) - 2
    st.mesh("Aperture plate", [f.world((x, 0, h)) for x, h in v], web, c.frame, smooth=False)
    turned(f, "Keyed insulating shell", 0, z,
           [(0, radius-1.4), (.38, radius-.54), (1.3, radius),
            (19.1, radius), (19.1, radius-2.5), (1.2, radius-2.5)],
           c.boot, 48, span)
    # Each bore has its own lined entrance, blind rear wall and, for
    # populated poles, a segmented nickel spring and brass ferrule.
    for name, x, h, r, fingers in pins:
        turned(f, name + " insulator", x, h,
               [(0, 1.25*r), (.28, 1.16*r), (1.3, 1.09*r),
                (16.86, 1.09*r), (16.86, 1.32*r), (1., 1.34*r)],
               c.boot, 24)
        f.cyl(name + " floor", (x,16.8,h), (x,19.1,h), r*1.1, c.dark, n=24)
        if not fingers:
            continue
        turned(f, name + " split contacts", x, h,
               [(2.8,.975*r), (3.18,.939*r), (4.6,.887*r),
                (7.95,.843*r), (9.5,.837*r), (11.85,.875*r),
                (15.1,.938*r), (15.1,1.042*r), (9.5,.965*r),
                (3.2,1.043*r), (2.8,1.006*r)],
               c.nickel, 5, repeat=fingers)
        turned(f, name + " bus", x, h, [(14.8,1.04*r), (16.6,.91*r),
               (16.85,.86*r), (16.85,1.07*r), (14.8,1.07*r)], c.brass, 24)


def build(end, c):
    f = end.local((0,-80,17))
    plate(f, c, UPPER, 33, 0)
    plate(f, c, LOWER, 19.5, -64, 19)
    f.box("Alignment rib", (0,11,33), (6,16,3.1), c.frame, 1.1)
    # Contrasting polarity and earth marks on the raised dielectric.
    for x in [-4,4]:
        f.box("Polarity", (x,-.18,-64), (4.8,.48,.85), c.cream)
    f.box("Positive", (-4,-.19,-64), (.85,.49,4.8), c.cream)
    for j, width in enumerate((7, 5, 3)):
        f.box("Earth", (0,-.18,-2.1-j*1.43), (width,.48,.83), c.alloy)
    f.box("Earth", (0,-.18,-.55), (.82,.48,3.2), c.alloy)
    f.plate("Top index", [(-3,22), (0,27), (3,22)], -.35, .1, c.cream)
