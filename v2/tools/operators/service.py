"""Working glove, cabinet tester and service sleeves for the operator.

Run with the same environment as studio.py. Joint positions below are measured
in millimetres from the live handle, with the cord down and +Z out of the car.
The sleeves share Antonia's jacket, rolled cuffs and pivots without the display lead.
"""
import tempfile
from pathlib import Path

import ant
import studio as st
from studio import Vector, bpy, cos, pi, sin
from surfaces import finish, finalize


def xyz(point):
    x, y, z = point
    return Vector((x, -z, y)) * 0.001


def join(name, pivot):
    st._PARENTS[name] = None
    st.part(name, xyz(pivot))


def seam(name, path, width, mat, sides=8):
    width = ([r*.001 for r in width] if isinstance(width, list) else width*.001)
    st.tube(name, [xyz(p) for p in path], width, mat, sides=sides)


def patch(pos, size, mat, angle=0., radius=2.):
    x, y, z = size
    st.box("Overlay", xyz(pos), Vector((x, z, y))*.001, mat, radius*.001,
           rot=(0, 0, angle), steps=4)


def glove():
    def fabric(name, tint, texture, rough):
        mat = st.mat(name, tint, rough)
        mat["finish"] = texture
        return mat

    knit = fabric("Graphite stretch knit", "283440", "twill", .78)
    pad = fabric("Black synthetic suede", "171e26", "rubber", .69)
    guard = fabric("Knuckle guard", "465360", "rubber", .51)
    orange = fabric("High visibility binding", "ffab36", "twill", .62)
    thread = st.mat("Light grey lock stitch", "a4a99f", .8)
    st.part("Base")
    # A soft, tapered palm with a raised thenar pad and a turned cuff.
    rings = [(-18,34,0, 6,26), (-10,34,0, 12,39), (2,35,0,15,46),
             (19,35,-1,17,45), (38,33,-2,21,43), (58,33,-3,23,36),
             (75,38,-4,24,34), (91,42,-4,29,34), (107,44,-4,30,32)]
    def palm(name, rows, mat):
        obj = st.loft(name, [[a*.001 for a in row] for row in rows], mat, 36, 2, .79)
        obj.rotation_euler.x = pi*.5

    palm("Palm", rings, knit)
    palm("Cuff", [(69,38,-4,25,33), (73,39,-4,31,38),
                  (89,42,-4,39,42), (112,45,-4,42,44), (116,46,-4,39,42)], pad)
    palm("Binding", [(80,40,-4,35,40), (81,40,-4,37,41),
                     (86,41,-4,39,42), (87,41,-4,38,41)], orange)
    palm("Folded edge", [(108,45,-4,41,43),(112,45,-4,43,45),
                         (116,46,-4,42,44),(117,46,-4,40,43)], guard)
    patch((70,-6,80), (10,46,24), pad, radius=4)
    for z in (72,76,80,84,88):
        patch((75,-6,z), (2,34,1.9), guard, radius=.7)
    seam("Thenar", [(29,6,45),(24,19,45),(26,34,41),(34,39,41)],
         [17,20,17,12], knit, 16)
    for i, y in enumerate([31,10,-11,-31]):
        x = [45,48,48,44][i]
        seam("Extensor", [(x,y,-4),(x+2,y,4),(x+4,y*.88,22),(x+3,y*.66,39)],
             [7.2,9.,7.5,2.2], guard, 14)
        for z in (3,11,19):
            patch((x+9, y*(1-z*.004), z), (4,12,4), pad, radius=1.8)
        seam("Piping", [(x+3,y,27),(x+4,y*.78,38),(x+4,y*.69,48)],
             [.6,.92,.4], orange)
    for y in (-21,0,21):
        for z in range(30,59,5):
            x = 55 - abs(y)*.20
            seam("Stitch", [(x,y*.91,z),(x,y*.9,z+3)], .53, thread, 6)

    # Four slightly staggered fingers around the 42 mm grip. The common
    # hinge opens on approach before the thumb goes anywhere near the pad.
    join("Fingers", (33,0,-5))
    for i,(h,r,angle) in enumerate([(32,11.,2.99),(10.6,11.4,3.23),
                                    (-11.5,10.7,3.09),(-32,9.8,2.67)]):
        def at(t, extra=0., rise=0.):
            radius = 21+r+extra
            return (radius*cos(t), h + rise + sin(t)*(i-1.5)*.74, -radius*sin(t))
        points = [at(t) for t in (-.26,.01,.39,.77,1.22,1.66,2.08,angle-.27,angle-.10,angle)]
        seam("Fourchette", points, [r*s for s in (1.08,1.13,1,.98,.99,.92,.94,.95,.79,.36)],
             pad, 16)
        for a,b in ((.18,.65),(.85,1.39),(1.58,1.97),(2.18,angle-.19)):
            seam("Rib", [at(t, r*.62) for t in (a,(a+b)*.5,b)],
                 [r*.31,r*.56,r*.32], knit, 12)
        seam("Side seam", [at(angle*j/14.,r*.78,r*.54) for j in range(1,14)], .66, guard)
        if i == 0:
            seam("Index flash", [at(t,r*1.147) for t in (.27,.38,.47)], .96, orange)

    join("Thumb", (36,30,43))
    seam("Thumb gusset", [(35,25,43),(35,36,45),(31,51,48),(24,63,48),
                          (15,71,46),(7,74,45),(0,75,45),(-6,76,45),(-9,76,44)],
         [16,16,14,13,12.5,12,11.5,9,4], knit, 20)
    seam("Pressure pad", [(19,63,46),(10,66.4,45),(1,68,45),(-5,70,45)],
         [5.2,5.5,5.2,4.4], pad, 14)
    for z in (39,51):
        seam("Bound seam", [(46,38,z),(42,53,z),(34,66,z),(21,78,z),(6,84,z)],
             .8,guard)
    seam("Flex guard", [(49,36,46),(46,44,47),(41,55,48)], [2,4,3], guard, 14)
    seam("Thumb cap", [(24,74,47),(15,81,46),(5,84,45),(-2,84,45)],
         [3,6.2,6,2], guard, 14)
    seam("Index mark", [(16,85,46),(11,87,45),(6,88,45)], 1.26, orange)


def probe():
    # The boot seals against the reader at (0, 88, -76) mm in palm space.
    # Leave a finger-width between the head and the top of the grip.
    join("Probe", (0, 0, 0))
    grip = st.mat("Overmoulded graphite", "192431", .61)
    grip["finish"] = "rubber"
    shell = st.mat("Safety orange ABS", "f1a230", .36)
    metal = st.mat("Tester fasteners", "abbcc5", .29, .72)
    tile = st.mat("Black instrument glass", "11252c", .2, .12)
    led = st.mat("Probe indicator", "36e5ca", .22, .09, 1.3)
    patch((0, 0, 0), (40, 124, 43), grip, radius=15)
    patch((0, -61, 0), (49, 24, 54), shell, radius=7)
    patch((0, -72, 0), (48, 10, 53), grip, radius=4)
    for y in (-61, -57, -53):
        patch((0, y, 27), (32, 2, 1.2), grip, radius=.5)
    patch((0, 86, -6), (66, 66, 94), shell, radius=11)
    patch((0, 88, -49), (64, 61, 21), grip, radius=6)
    patch((0, 88, -62), (49, 48, 10), metal, radius=4)
    patch((0, 88, -70), (46, 46, 12), grip, radius=4)
    patch((0, 86, 39), (56, 57, 10), grip, radius=5)
    patch((0, 96, 44), (46, 25, 2), tile, radius=1)
    patch((0, 68, 44), (24, 15, 4), grip)
    for i in range(5):
        patch((-14 + 7*i, 93 + i, 45.2), (4, 6+2*i, .7), led, radius=.29)
    for side in (-1, 1):
        patch((33*side, 85, -2), (2, 36, 59), grip, radius=1)
        patch((34*side, 94, -12), (1, 4, 25), led, radius=.45)
        for z in (-22, 18):
            st.rod("Inset bolt", xyz((33*side, 75, z)), xyz((34.6*side, 75, z)),
                   .0025, metal, bevel=.00036, segments=12)


def build():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    for name in ("ArmL", "ArmR", "ForearmL", "ForearmR"):
        st._PARENTS[name] = None
    c = ant.finishes()
    for side in ant.SIDES:
        ant.arm(c,side,service=True)
    glove()
    probe()
    joints = st.assemble(required=('Base', 'Fingers', 'Thumb', 'Probe',
                                   'ArmL', 'ArmR', 'ForearmL', 'ForearmR'))
    finish(joints)
    dest = Path(__file__).resolve().parents[2]/"art/operators/service.glb"
    with tempfile.TemporaryDirectory(dir=dest.parent) as temp:
        path = Path(temp)/dest.name
        bpy.ops.export_scene.gltf(filepath=str(path),export_format="GLB",export_apply=True,
                                  export_normals=True, export_texcoords=True, export_tangents=True,
                                  export_vertex_color="ACTIVE",export_yup=True,export_animations=False,
                                  export_cameras=False,export_lights=False,export_extras=False)
        finalize(path)
        path.replace(dest)


if __name__ == "__main__":
    build()
