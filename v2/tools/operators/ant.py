"""Optimus Ant, the fleet dispatcher in her powered service suit.

Drafting dimensions below are in millimetres. A local frame follows each
mechanism so that the cladding and all its mounting hardware move together.
The two arms and the charging lead pivot about the SAME shoulder shaft.
"""
import studio as st
from studio import Vector, Matrix, Quaternion, Euler, bpy, sin, cos, tau, pi, sqrt
from types import SimpleNamespace
from math import atan2


def finishes():
    def finish(name, rgb, roughness, metal, kind, glow=0):
        m = st.mat(name, rgb, roughness, metal, glow)
        m["finish"] = kind
        return m

    return SimpleNamespace(
        red=finish("Fireline oxide red polyurethane", "99241F", .31, .39, "paint"),
        edge=finish("Deep red enamel edge returns", "641B19", .38, .34, "paint"),
        navy=finish("Blue steel powder coat", "334860", .36, .51, "paint"),
        frame=finish("Graphite anodized extrusion", "26323F", .35, .65, "metal"),
        boot=finish("Oil resistant cable rubber", "151C23", .59, .04, "rubber"),
        liner=finish("Charcoal aramid stretch panels", "252C35", .84, .01, "twill"),
        dark=finish("Recesses and vent screens", "070E16", .59, .03, "plain"),
        alloy=finish("Bead blasted aluminium", "788895", .34, .74, "metal"),
        nickel=finish("Turned stainless piston", "C7D2D4", .23, .84, "metal"),
        brass=finish("Bronze ferrules", "AE8051", .35, .72, "metal"),
        cream=finish("Warm grey reinforced polymer", "CFD1C8", .38, .16, "plastic"),
        ochre=finish("Safety ochre enamel", "EFA133", .33, .21, "paint"),
        glass=finish("Smoked wraparound sensor shield", "102537", .135, .52, "plain"),
        filter=finish("Optical interference coating", "106080", .14, .49, "plain"),
        light=finish("Cyan status lightguide", "45D8ED", .23, .12, "plain", 1.65),
        hot=finish("Imaging sensor", "CCFFFF", .15, .13, "plain", 2.1),
    )


X, Y, Z = (Vector(v) for v in [(1, 0, 0), (0, 1, 0), (0, 0, 1)])
SIDES = (-1, 1)
WAIST = (0, 0, 941)
SHOULDER = (235, 0, 1312)
NECK = (0, -11, 1428)


class Frame:
    """Right handed part coordinates, usually +Z on the main axis, -Y outside."""
    def __init__(self, origin=(0, 0, 0), rotation=Quaternion()):
        self.p = Vector(origin)
        self.q = rotation

    def at(self, xyz):
        return self.p + self.q @ Vector(xyz)

    def world(self, xyz):
        return self.at(xyz) * .001

    def local(self, xyz, rotation=(0, 0, 0)):
        q = rotation if isinstance(rotation, Quaternion) else Euler(rotation).to_quaternion()
        return Frame(self.at(xyz), self.q @ q)

    def side(self, s, xyz=(0, 0, 0)):
        return self.local(xyz, (0, 0, s*pi/2))

    def box(self, name, p, size, m, r=0, steps=2):
        st.box(name, self.world(p), Vector(size)*.001, m, r*.001, self.q, steps)

    def wire(self, name, path, r, m, n=10, steps=3):
        st.tube(name, [self.world(p) for p in path], r*.001, m, sides=n, steps=steps)

    def cyl(self, name, a, b, r, m, end=None, n=20, bevel=0):
        st.rod(name, self.world(a), self.world(b), r*.001, m,
               end=None if end is None else end*.001, segments=n, bevel=bevel*.001)

    def rings(self, name, rows, m, r=0, smooth=False):
        n = len(rows[0])
        faces = [tuple(reversed(range(n)))]
        for j in range(len(rows)-1):
            for i in range(n):
                a, b = j*n+i, j*n+(i+1)%n
                faces.append((a, b, b+n, a+n))
        faces.append(tuple(range((len(rows)-1)*n, len(rows)*n)))
        obj = st.mesh(name, [self.world(p) for row in rows for p in row],
                      faces, m, smooth=smooth or r > 0)
        if r:
            st._edge(obj, .001*r, 2)

    def plate(self, name, profile, front, back, m, r=0):
        """Laser cut / bent panel as traced from its exposed surface."""
        self.rings(name, [[(x, y, z) for x, z in profile] for y in (front, back)], m, r)

    def shell(self, name, rows, m, r=0):
        """Tapered octagonal casting sections (z, centre y, half width, half depth, cut)."""
        sections = []
        for z, cy, w, d, k in rows:
            sections.append([(x, cy+y, z) for x, y in [
                (-w+k, -d), (w-k, -d), (w, -d+k), (w, d-k),
                (w-k, d), (-w+k, d), (-w, d-k), (-w, -d+k)]])
        self.rings(name, sections, m, r)

    def label(self, text, center, height, m, spacing=1.08):
        # Built-in outline contours survive export as mesh decals, no external font.
        data = bpy.data.curves.new("Transfer", "FONT")
        data.body = text
        data.align_x = data.align_y = "CENTER"
        data.size = height*.001
        data.space_character = spacing
        data.resolution_u = 3
        data.materials.append(m)
        obj = bpy.data.objects.new("Service transfer", data)
        bpy.context.collection.objects.link(obj)
        obj.location = self.world(center)
        obj.rotation_mode = "QUATERNION"
        obj.rotation_quaternion = self.q @ Quaternion(X, pi/2)

    def screw(self, p, c, radius=3.6):
        a = Vector(p)
        self.cyl("Socket head", a+Y, a-Y*1.1, radius, c.alloy, n=10)
        self.cyl("Hex socket", a-Y, a-Y*1.3, radius*.52, c.dark, n=6)

    def hub(self, c, r, depth, accent=None, bolts=5):
        """Reduction drive with a turned bearing, axial cap and bolt circle."""
        for a, b, scale, m in [
            (depth, 4, 1., c.boot), (6, 0, .96, c.alloy), (0, -3, .9, c.frame),
            (-2, -4, .66, c.dark), (-4, -6, .61, accent or c.navy),
            (-6, -7, .34, c.alloy), (-7, -8, .24, c.dark), (-8, -9, .175, c.nickel)
        ]:
            self.cyl("Harmonic drive", (0, a, 0), (0, b, 0), r*scale, m,
                     n=28 if scale > .6 else 16)
        for j in range(bolts):
            t = tau*j/bolts
            self.screw((.778*r*sin(t), -3, .778*r*cos(t)), c, min(3.5, r*.08))

    def ram(self, c, a, b, r):
        a, b = Vector(a), Vector(b)
        for u, v, k, m in [
            (0, .54, 1., c.frame), (.01, .07, 1.1, c.alloy),
            (.47, .54, 1.11, c.alloy), (.54, .58, .87, c.brass),
            (.58, .99, .63, c.nickel), (.91, 1., .91, c.frame),
        ]:
            self.cyl("Linear actuator", a.lerp(b, u), a.lerp(b, v), k*r, m, n=14)


def beam(a, b, transverse=X):
    d = Vector(b)-Vector(a)
    w = d.normalized()
    v = w.cross(transverse).normalized()
    return Frame(a, Matrix((v.cross(w), v, w)).transposed().to_quaternion()), d.length


def gusset(f, c, name, profile, side=1, segments=22):
    """Continuous flexible liner. Ridges lean with the bend so that the
    compressed and extended sides of a joint do not gather identically.
    Sections give height, centre, half-width, half-depth and fold bias.
    """
    rows = []
    for z,x,y,w,d,bias in profile:
        ring = []
        for j in range(segments):
            t = tau*j/segments
            u,v = cos(t),sin(t)
            tension = 1 + .017*sin(3*t + z*.027) + .009*sin(5*t - z*.011)
            crease = bias*(.56*v + .33*u*side + .11*sin(3*t))
            ring.append((x+w*u*tension, y+d*v*tension, z+crease))
        rows.append(ring)
    f.rings(name, rows, c.liner, smooth=True)


def welt(f, c, z, w, d, y=0):
    """Bound edge under a rigid plate, with a narrow raised seam."""
    f.shell("Compression band", [
        (z-5,y,w-2,d-2,17), (z-2,y,w,d,17),
        (z+3,y,w,d,17),(z+5,y,w-2,d-2,17)
    ],c.boot)


def mirror(points):
    return points + [(-x, z) for x, z in reversed(points)]


def warning(f, c, x, y, z, radius):
    p = f.local((x, y, z))
    r = radius
    for k, offset, m in [(1., 0, c.boot), (.83, -.25, c.ochre)]:
        p.plate("HV transfer", [(u*k*r, v*k*r) for u, v in [(-1, -.7), (1, -.7), (0, 1)]],
                offset, offset+.6, m)
    p.plate("High voltage", [(u*r, v*r) for u, v in [
        (.12, .42), (-.18, -.1), (.03, -.1), (-.08, -.44), (.21, .04), (-.014, .04)
    ]], -.58, -.16, c.dark)


def head(c):
    from pilot import headset
    st.part("Head", Vector(NECK)*.001)
    headset(Frame((0,0,1556)), c)


def chest(c):
    st.part("Chest", Vector(WAIST)*.001)
    f = Frame()
    # The jacket overlaps the hip seal throughout the torso's small turn.
    gusset(f,c,"Jacket waist",[
        (918,0,1,102,75,0),(948,0,0,112,87,1),
        (963,0,0,117,91,2),(977,0,2,121,95,5),(988,0,3,114,88,7),
        (1002,0,4,117,93,9),(1010,0,4,112,89,10),
        (1024,0,3,119,95,11),(1036,0,3,114,90,10),
        (1052,0,2,115,84,7),(1066,0,2,117,83,5),
        (1080,0,1,118,80,4),(1113,0,1,119,74,1)
    ],segments=28)
    welt(f,c,1042,124,96)
    f.shell("Load frame", [
        (1042,3,126,97,23), (1110,4,136,88,26), (1246,1,175,102,33),
        (1320,1,180,98,34), (1373,1,113,76,24)
    ], c.navy, 10)
    f.shell("Thoracic mount", [
        (1272,0,171,82,31), (1321,1,187,91,39), (1364,0,158,91,30), (1386,0,96,82,27)
    ], c.frame, 6)
    from pilot import collar
    collar(f,c)
    for s in SIDES:
        # The garment crosses the upper-arm joint inside its lateral bearing.
        underarm=f.local((s*144,0,1300), (0,s*pi/2,0))
        gusset(underarm,c,"Underarm gusset",[
            (0,12*s,0,68,67,0),(25,11*s,0,73,73,3),
            (37,13*s,0,71,69,4),(49,16*s,0,74,74,5),
            (59,17*s,0,68,68,4),(75,18*s,0,67,64,2),(105,0,0,54,53,0)
        ],s)
        f.ram(c, (s*128,-32,947), (s*142,-28,1166), 15)
        f.ram(c, (s*130,31,947), (s*145,42,1167), 17)
        for j in range(2):
            f.wire("Power and ground", [(s*(69+j*17),-13,958),(s*(102+j*17),7,1012),
                                        (s*(114+j*17),12,1114),(s*131,2,1203)],
                   8, c.boot if j == 0 else c.edge)
        f.cyl("Collar damper", (s*95,0,1367), (s*37,0,1445), 12,c.alloy)
        f.wire("Neck power", [(s*107,18,1365),(s*91,13,1406),(s*67,5,1443)], 8, c.boot)
        f.wire("Neck sense", [(s*87,-45,1365),(s*79,-53,1405),(s*37,-38,1435)], 5, c.edge)

        # Wrap the curved frame in two individually removable service doors.
        front = f.local((s*94,-122,1236), (0,0,s*.225))
        plate = [(s*x,z) for x,z in [
            (-69,-42),(-33,-93),(16,-93),(71,-58),(94,18),(94,66),
            (70,90),(33,90),(-8,57),(-58,43),(-68,23)
        ]]
        front.plate("Side cover gasket", plate, -3, 58,c.boot,7)
        front.plate("Side cover return", [(x*.992, z+4) for x,z in plate], -13,20,c.edge,6)
        front.plate("Powertrain cover", [(x*.986,z+10) for x,z in plate], -24,9,c.red,7)
        for x,z in [(69,83),(77,9),(-54,29),(-27,-67),(16,-68)]:
            front.screw((s*x,-24,z),c)
        chamfer = [(s*x,z) for x,z in [(-31,-40),(41,-40),(62,-16),(70,7),(-44,7)]]
        front.plate("Recess shadow",chamfer,-24.8,-19,c.edge,1)
        front.plate("Cooling inlet",[(x*.89,z*.88-2) for x,z in chamfer],-26,-21,c.dark,1.5)
        for j in range(4):
            front.box("Air vanes", (s*(10-j),-27,-4-8.3*j), (88-6*j,4,3.6), c.frame,1)
        front.box("Retroreflector", (s*39,-24.6,69), (40,2,6), c.cream, .8)
        if s < 0:
            front.label("ANT", (-10,-24.8,29), 28, c.cream)
        else:
            front.label("07", (28,-24.8,31), 30, c.cream)
            front.label("FIELD", (-19,-24.8,31), 11, c.cream)
        f.ram(c,(s*120,-68,1102),(s*167,-61,1195),10)
        f.wire("Collar loom",[(s*133,-39,1355),(s*119,-89,1341),(s*60,-106,1334),
                              (s*23,-126,1282)], 10,c.boot)
        f.wire("Sense wire",[(s*124,-38,1356),(s*101,-97,1344),(s*61,-108,1343),
                             (s*26,-132,1295)], 4.5,c.ochre)

    f.plate("Belly shroud", mirror([(23,970),(48,1004),(69,1116),(63,1160)]),
            -99,-60,c.navy,7)
    for i in range(3):
        z = 997+i*44
        f.box("Sliding dust screen", (0,-97-i*4,z), (82+24*i,24,36), c.frame,4)
        f.box("Leading edge", (0,-110-i*4,z+11), (74+24*i,4,7), c.alloy,1)
    f.plate("Chest loom", mirror([(21,1113),(54,1162),(25,1246),(32,1302),(61,1328)]),
            -132,-67,c.boot,4)
    f.box("Monitor frame", (0,-136,1220), (52,41,157), c.frame,6)
    f.box("Monitor seal", (0,-157,1239), (37,7,84), c.dark,3)
    f.box("Charge gauge", (0,-160,1240), (32,5,78), c.glass,2)
    for i in range(6):
        f.box("Fuel bars", (0,-163,1215+i*9), (18,1.5,4),
              c.light if i < 4 else c.filter)
    f.box("Monitor latch", (0,-158,1174), (34,6,36), c.alloy, 2)
    warning(f,c,0,-161.5,1174,14)
    f.plate("Torque bridge", mirror([(41,1106),(86,1127),(117,1150),(102,1163),(29,1136)]),
            -128,-51,c.frame,4)
    f.label("ELECTRIC", (0,-129,1125), 11,c.cream)
    for s in SIDES:
        f.box("Harness retainer", (s*78,-100,1336), (16,32,32), c.frame,4)
        f.screw((s*78,-116,1336),c)
        f.cyl("Neck bush", (s*72,-43,1363), (s*72,-43,1387),11,c.frame)
        f.box("Load transfer", (s*43,-41,1362), (63,60,35),c.navy,6)
        f.wire("Gorget seal", [(s*77,-69,1369),(s*56,-91,1362),
                                (s*31,-98,1354),(0,-98,1353)], 7,c.boot)
    f.box("Service ID", (0,-120,1323), (69,39,30),c.frame,3)
    f.box("Service stamp", (0,-140,1323), (60,2,21),c.alloy,1)
    f.label("SN 018-072", (0,-141.6,1323), 8,c.dark)
    # Vented twin battery cassettes under a rear carrying handle.
    rear = f.local((0,102,1208), (0,0,pi))
    rear.box("Energy pack", (0,9,0), (278,89,277), c.boot,15)
    rear.box("Pack spine", (0,-49,-3), (58,56,275), c.frame,8)
    rear.wire("Pack handle", [(-82,-35,116),(-82,-59,148),(-58,-69,157),
                              (58,-69,157),(82,-59,148),(82,-35,116)], 9,c.alloy)
    for s in SIDES:
        rear.box("Pack gasket", (s*83,-48,0), (107,61,255), c.edge,10)
        rear.box("Pack door", (s*83,-66,0), (99,41,245), c.red,9)
        rear.box("Radiator", (s*83,-85,-41), (74,10,124),c.dark,4)
        for i in range(10):
            rear.box("Radiator vane", (s*83,-91,-91+i*11), (67,9,5),c.frame,1)
        for z in (-123,127):
            rear.box("Retaining catch", (s*76,-77,z), (36,18,20), c.alloy,3)
    warning(rear,c,-83,-87,64,27)
    for i in range(7):
        rear.box("Battery interlock", (0,-79,-74+i*22), (43,15,11), c.alloy,2)
    rear.label("HV  //  07", (0,-77.5,91), 9,c.cream)
    # Captive vertical travel for the return lead during a lift.
    rear.box("Gland slide", (90,-91,50), (89,27,143),c.frame,7)
    rear.box("Travel slot", (90,-105,50),(72,6,128),c.boot,5)
    for x in (50,130):
        rear.cyl("Slide rail", (x,-104,-5), (x,-104,104), 4,c.alloy)



def lower(c):
    st.part("Base")
    f = Frame()
    f.shell("Pelvic cradle", [
        (794, 4, 73, 83, 21), (822, 7, 139, 106, 30),
        (863, 6, 150, 111, 30), (913, 1, 145, 108, 31), (939, 0, 129, 96, 27)
    ], c.navy, 9)
    f.shell("Waist webbing", [(926,1,136,101,28),(934,1,142,104,27),
                             (949,1,140,102,29),(956,1,127,99,27)], c.frame,2)
    welt(f,c,956,127,98)
    gusset(f,c,"Trouser seat",[
        (750,0,3,37,40,0),(768,0,3,69,57,3),
        (794,0,5,101,67,5),(813,0,4,130,79,5),(840,0,6,135,88,0)
    ],segments=26)
    f.plate("Suspended hip fairing", mirror([(37,797),(76,887),(68,921)]), -108,-50,c.edge,6)
    f.plate("Lower door", mirror([(29,800),(60,874),(63,910)]), -117,-99,c.red,5)
    f.box("Waist clasp", (0,-119,900),(86,18,35),c.frame,3)
    f.box("Retention tab", (0,-128,900),(38,7,24),c.alloy,2)
    for s in SIDES:
        f.screw((s*31,-128,900), c)
        f.screw((s*24,-117,831), c)
        f.box("Angle transfer", (s*102,-84,892),(56,40,52), c.frame,5)
        f.box("Amber safety tab", (s*102,-105,892),(33,6,10), c.ochre,1)
        hip = Vector((101*s,0,860))
        knee = Vector((167*s,-96 if s < 0 else -1,478))
        ankle = Vector((188*s,-45 if s < 0 else 83,121))
        f.side(s, (s*163,0,860)).hub(c,51,53,c.navy)
        # Parallel rams behind the removable thigh covers. Outer loom runs
        # down to a captive ferrule on the side of the knee.
        a, length = beam(knee, hip)
        a.box("Femoral rail", (0,3,184), (78,77,343),c.frame,8)
        # Inner leg fills out towards the seat. Leave the outer hip
        # gearbox clear, with the fabric tucked behind the thigh shield.
        gusset(a,c,"Stretch thigh",[
            (139,0,0,50,50,0),(235,-5*s,0,62,55,5),
            (290,-6*s,-1,63,64,2),(301,-8*s,-1,66,69,3),
            (312,-13*s,0,74,80,5),(322,-15*s,1,72,73,7),
            (334,-16*s,1,78,82,9),(345,-19*s,1,75,78,9),
            (length-23,-24*s,0,82,85,8),(length,-26*s,0,79,79,3),
            (length+17,-26*s,0,64,70,0)
        ],s)
        welt(a,c,302,76,77,-5)
        welt(a,c,65,59,61,-4)
        for i in SIDES:
            a.ram(c,(i*30,76,302),(i*30,68,50),15)
            for z in (52,298):
                a.box("Clevis", (i*30,62,z),(37,51,29),c.navy,4)
                a.side(i,(i*49,71,z)).screw((0,0,0),c,6)
        a.shell("Femoral fairing", [
            (63,-6,59,61,17), (103,-6,65,62,16), (233,-8,74,71,24),
            (279,-5,75,74,19), (302,-5,74,74,17)
        ],c.navy,6)
        a.plate("Upper tension rail", [(s*x,z) for x,z in [
            (-41,122), (-25,91), (8,91), (16,248), (43,277),
            (37,293), (-35,293)
        ]], -81,-51,c.frame,3)
        a.box("Inspection plate",(s*22,-81,224),(34,6,64), c.navy,2)
        a.label("L" if s>0 else "R", (s*22,-84.5,231),17,c.cream)
        for j in range(3):
            a.box("Inspection slots",(s*22,-84.5,203+5*j),(22,2,2),c.dark)
        for j in range(2):
            a.box("Thigh rail", (s*(35+11*j),-69,150),(7,12,75),c.frame,2)
        a.box("Armour guide", (-s*17,-82,195), (13,8,156),c.alloy,2)
        for z in (109,278):
            a.screw((-s*17,-81,z),c)
        a.side(s, (s*72,0,205)).box("Thigh fin", (0,0,0),(64,21,111),c.frame,4)
        for i in range(4):
            a.side(s, (s*82,0,171+17*i)).box("Vent fin", (0,0,0),(44,5,8),c.alloy,1)
        for i in range(2):
            a.wire("Servo conduit", [(s*26,-23+i*13,362),(s*70,-37+i*13,299),
                                     (s*(81+i*3),-47+i*12,203),(s*73,-42+i*11,99),
                                     (s*50,-28+i*10,5)], 6 if i else 4,c.boot if i else c.edge)
        a.box("Cable tie", (s*72,-42,125), (21,32,16), c.alloy,2)
        # Axle assembly with a mechanical stop and a replaceable impact guard.
        b, length = beam(ankle,knee)
        k = b.local((0,0,length))
        gusset(k,c,"Knee gusset",[
            (-93,0,10,43,44,0),(-68,0,9,46,46,3),(-54,0,6,47,48,5),
            (-43,0,4,53,54,4),(-29,0,1,60,63,8),
            (-14,0,0,56,57,9),(2,0,1,58,63,8),
            (15,0,4,54,55,6),(29,-s,6,59,61,4),
            (41,-2*s,10,55,55,4),(55,-4*s,14,56,56,2),
            (68,-6*s,19-8*s,47,46,0),(108,-9*s,28-10*s,42,40,1)
        ],s)
        k.side(s,(s*73,0,0)).hub(c,51,33,c.edge)
        k.side(-s,(-s*61,0,0)).hub(c,39,21,c.frame,4)
        k.shell("Knee backing", [
            (-59, -19, 43, 48, 12), (-29,-21,58,56,18), (36,-17,57,53,16),
            (58,-9,42,46,13)
        ], c.boot, 6)
        guard = k.local((0,-81,0), (-.072,0,0))
        guard.plate("Impact guard",mirror([(25,-55),(57,-19),(55,35),(40,59)]), -9,27,c.red,5)
        guard.box("Replaceable bumper", (0,-10,-12), (68,12,34), c.edge,4)
        guard.box("Retroreflective tab", (0,-17,-12), (38,2,6), c.cream)
        for i in SIDES:
            guard.screw((i*38,-9,32),c)
        # Leave clear space around each piston rod, clevis and ankle mount.
        gusset(b,c,"Ankle gaiter",[
            (4,0,0,34,37,1),(33,0,1,42,42,2),(48,0,2,47,46,4),
            (58,0,2,42,42,5),(70,0,3,48,47,6),(80,0,3,44,43,6),
            (93,0,4,50,49,6),(104,0,5,47,46,5),
            (120,0,6,52,52,2),(142,0,6,51,50,2),(182,0,8,50,46,1)
        ],s)
        b.shell("Calf chamber", [
            (120,16,52,42,12), (188,21,63,57,21), (281,18,65,55,23),
            (319,8,57,55,17)
        ], c.navy,6)
        welt(b,c,319,58,57,8)
        b.shell("Shin protector", [
            (83,-35,29,14,8), (148,-41,43,23,9),
            (239,-47,58,28,14), (284,-39,57,32,16),
            (304,-34,39,24,11)
        ], c.edge,4)
        b.plate("Front access plate",mirror([(19,144),(34,161),(46,255),(39,280)]),
                -76,-53,c.red,5)
        for i in SIDES:
            b.screw((i*29,-76,260),c)
        b.label("07", (0,-76.5,227), 29,c.cream)
        b.box("Scuff block", (0,-77,175), (46,5,19),c.frame,2)
        for j in range(3):
            b.local(((j-1)*12,-80,175),(0,.38,0)).box("Caution stripe", (0,0,0),
                                                      (6,1,15),c.ochre)
        b.plate("Lower plate", mirror([(22,61),(28,119),(24,138)]),-56,-16,c.navy,3)
        for i in SIDES:
            b.ram(c,(i*51,-26,254),(i*44,-16,28),13)
            b.ram(c,(i*26,58,177),(i*21,45,19),14)
        for j in range(3):
            b.box("Cooler slat", (0,76,224+j*16), (71,11,9), c.frame, 2)
        b.wire("Motor cable", [(s*27,21,299), (s*64,27,251), (s*67,28,175),
                                (s*55,40,112), (s*38,36,13)],7,c.boot)
        b.cyl("Ankle pivot", (-54,0,0), (54,0,0), 38, c.frame)
        foot(f.local((ankle.x,ankle.y,0),(0,0,.174*s)), s, c)


def outsole(f, s, c):
    """Two moulded contact patches, drain channels and mirrored chevron lugs.
    Foot centres stay 55 mm ahead of each ankle. The two tips and the heel edge
    roll up clear of the pavement, while the load-bearing lugs reach z=0.
    """
    def tread(y, width, rear):
        course = f.local((0,y+2,0), (pi/2,0,0))
        for t in SIDES:
            # Recess the central sipes from the wide, sacrificial shoulder blocks.
            mid = width*.49
            pts = [(t*u,v*rear) for u,v in [
                (3,-11),(mid-3,-3),(mid-3,10),(3,4)
            ]]
            course.plate("Chevron",pts,0,15,c.dark,1.6)
            pts = [(t*u,v*rear) for u,v in [
                (mid+2,-4),(mid+10,-9),(width-3,-9),(width,-5),
                (width,9),(mid+2,9)
            ]]
            course.plate("Shoulder lug",pts,0,17,c.boot,1.4)
    for y,w in [(-178,49),(-154,64),(-130,66),(-97,63),(-74,57)]:
        tread(y,w,1)
    for y,w in [(-11,52),(14,59),(39,58),(64,50)]:
        tread(y,w,-1)
    # The midsole is lofted longitudinally. The waist arcs clear of the ground
    # beneath the ankle, with a narrow instep and a wider lateral support.
    def section(points):
        rows=[]
        for y,w,offset,base,top in points:
            rows.append([(u+s*offset,y,z) for u,z in [
                (-w+7,base),(w-7,base),(w,base+6),(w,top-5),
                (w-5,top),(-w+5,top),(-w,top-5),(-w,base+6)
            ]])
        f.rings("Outsole return", rows,c.boot,2)
    section([(-202,44,-5,24,44),(-190,57,-4,12,41),(-168,68,-2,10,39),
             (-135,71,0,10,39),(-116,69,0,12,41)])
    section([(-109,67,0,11,41),(-76,64,1,11,38),(-55,56,5,16,39),
             (-39,52,6,24,43),(-21,55,3,13,39),(7,63,0,11,39),
             (53,62,0,10,39),(77,53,0,12,41),(88,43,0,19,44)])
    # A recessed impact sensor sits above the arch rather than taking weight.
    f.cyl("Arch sensor",(0,-37,23),(0,-37,17),18,c.frame,n=16)
    f.cyl("Sensor plug",(0,-37,18),(0,-37,16),11,c.alloy,n=12)
    f.cyl("Hex recess",(0,-37,17),(0,-37,15),5,c.dark,n=6)


def foot(f,s,c):
    outsole(f,s,c)
    f.shell("Heel carrier", [
        (34,4,59,77,18),(42,5,61,78,17),(62,11,58,73,18),
        (82,17,52,61,18),(106,18,44,44,16)
    ],c.navy,4)
    # An armoured toe box flexes about a transverse hinge at the ball of the
    # foot. A rubber bellows bridges the joint, separate from its travel stops.
    f.shell("Forefoot carrier",[
        (34,-82,59,29,10),(44,-83,64,28,11),(69,-82,54,29,12),
        (84,-67,42,33,13)
    ],c.frame,3)
    f.cyl("Toe axle",(-62,-113,50),(62,-113,50),14,c.boot,n=24)
    f.shell("Toe rocker",[
        (34,-157,66,40,19),(52,-156,67,38,19),(66,-147,62,26,14)
    ],c.frame,3)
    f.shell("Cap seal",[
        (39,-160,67,39,18),(46,-156,64,37,19),(61,-149,60,27,12)
    ],c.edge,3)
    toe = f.local((-2*s,0,0))
    toe.shell("Toe impact plate",[
        (44,-160,67,40,18),(51,-159,68,41,20),(66,-153,63,35,17),
        (74,-145,53,24,13),(76,-138,44,13,8)
    ],c.red,3)
    toe.box("Toe bumper", (0,-199,43), (85,9,16), c.boot,3)
    for j in range(3):
        toe.box("Bumper fluting", (0,-203.5,39+j*4),(62,1.7,1.9),c.frame,.7)
    top = toe.local((0,-141,76),(-pi/2,0,0))
    for t in SIDES:
        top.screw((t*38,0,1),c,3.3)
    # Two ribs sit on the sloped nose. A flush identification mark goes
    # on the horizontal part of the pressing directly behind them.
    lip = toe.local((0,-178.5,70),(atan2(8,19),0,0))
    for j in SIDES:
        lip.box("Scuff rail", (j*33,0,0),(6,19,4),c.edge,1.6)
        top.box("Lateral grip", (j*21,-.3,1),(11,1.6,3),c.edge,.6)
    top.label("L" if s>0 else "R",(0,-.6,1),12,c.cream)
    # A supple overshoe under the scales, with short metallic retaining bands.
    f.shell("Instep liner",[
        (53,-79,52,47,16),(71,-69,47,51,12),
        (94,-47,44,41,16),(110,-23,40,36,12)
    ],c.boot,6)
    for j in range(5):
        bend = f.local((0,-110+j*13,75+j*7.7),(.46,0,0))
        bend.box("Instep bellows",(0,0,0),(79-4*j,14,13),c.frame,5,3)
    for j in range(2):
        strap = f.local((0,-96+j*28,88+j*17),(.46,0,0))
        strap.box("Instep stay",(0,0,0),(85-7*j,9,6),c.alloy,2)
        for i in SIDES:
            strap.box("Buckle", (i*(40-3*j),-1,-5),(10,13,18),c.navy,2)
            strap.cyl("Retaining link", (i*(40-3*j),0,-7), (i*56,0,-32),4,c.alloy,n=10)
            strap.local((i*(40-3*j),-1,4),(-pi/2,0,0)).screw((0,0,0),c,2.6)
    for i in SIDES:
        # The top and bottom yokes straddle the ankle flexure.
        side = f.side(i)
        cheek = [(i*y,z) for y,z in [
            (-110,42),(-57,39),(-6,53),(28,77),(27,110),
            (-23,116),(-76,71),(-110,66)
        ]]
        side.plate("Outer yoke",cheek,-60,-47,c.navy,3)
        side.plate("Yoke insert",[(i*y,z) for y,z in [
            (-88,49),(-41,48),(-4,66),(-11,81),(-48,64),(-88,61)
        ]],-61,-54,c.frame,2)
        side.screw((i*-79,-61,55),c,3.2)
        side.screw((i*-17,-61,67),c,3.2)
        side.box("Reflective tick",(i*-52,-61,54),(21,3,5),c.ochre,1)
        # Outer toe pin is distinct from the crank pin beside the heel.
        pin = f.side(i,(i*65,-113,50))
        pin.plate("Rocker ear",[(i*y,z) for y,z in [
            (-40,-7),(-2,-19),(18,-11),(18,11),(3,19),(-40,7)
        ]],-1,12,c.frame,2)
        pin.hub(c,16,8,c.edge,0)
        pin.screw((-i*27,-1,0),c,3.3)
        f.side(i,(i*60,0,121)).hub(c,35,28,c.navy,5)
        f.ram(c,(i*58,55,63),(i*57,30,108),7)
        for y,z in [(55,63),(30,108)]:
            f.cyl("Heel lug", (i*40,y,z),(i*64,y,z),10,c.frame,n=16)
            side.screw((i*y,-64,z),c,5)
        f.wire("Achilles hose", [(i*34,49,61),(i*35,59,96),
                                  (i*28,49,123),(i*18,34,158)],5,c.boot)
    f.cyl("Ankle boot",(0,0,74),(0,0,145),41,c.boot,n=28)
    f.box("Heel stop", (0,83,57),(78,11,33),c.frame,4)
    f.box("Rear reflector", (0,89,59),(56,5,10),c.ochre,1.5)
    for t in SIDES:
        f.local((t*28,87,47),(0,0,pi)).screw((0,-1,0),c,2.9)


# Shared local frame for the connector, cable, hand pads and articulated fingers.
GRIP = Frame((0,-359,968), Euler((0,-.145,-.255)).to_quaternion())


def arm(c, s, *, service=False):
    left = s > 0
    shoulder = Vector((s*SHOULDER[0], *SHOULDER[1:]))
    elbow = Vector((s*289,-57 if left else -43,1049 if left else 1029))
    wrist = GRIP.at((147,98,-102) if left else (-181,94,-37))
    st.part("ArmL" if left else "ArmR", shoulder*.001)
    g = Frame(shoulder)
    g.cyl("Shoulder sleeve", (-55,0,0), (55,0,0), 69,c.frame,n=32)
    g.side(s,(s*72,0,0)).hub(c,63,39,c.navy,7)
    g.shell("Sleeve support", [
        (-44,0,59,79,18), (4,0,67,86,29), (44,2,64,80,25),
        (72,2,51,67,22)
    ],c.boot,6)
    # Short rigid shoulder fairing with a cutout around the outward-facing drive.
    cap = g.local((s*13,0,2))
    cap.shell("Outer shoulder shell", [
        (22,0,76,87,26), (41,0,76,88,31), (76,0,58,70,22),
        (85,0,47,58,16)
    ], c.red,6)
    cap.plate("Shoulder guard", [(s*x,z) for x,z in [
        (-46,-21),(38,-21),(63,-7),(54,37),(39,62),(-32,62),(-55,26)
    ]], -93,-59,c.red,6)
    cap.box("Hazard marking", (0,-93,25),(70,4,16), c.edge,2)
    for j in range(5):
        cap.local(((j-2)*12,-95.4,25),(0,.32,0)).box("Reflective slash", (0,0,0),
                                                        (6,1,12), c.cream if j == 0 else c.ochre)
    for i in SIDES:
        cap.screw((i*34,-93,-6),c)
    cap.box("Trailing edge", (0,74,17), (103,24,64),c.edge,6)
    for j in range(3):
        cap.box("Rear inlet",(0,86,6+11*j), (68,4,6),c.boot,1)

    a, length = beam(elbow, shoulder)
    gusset(a,c,"Upper sleeve",[
        (-18,0,3,39,38,0),(0,0,2,45,50,2),
        (22,-2*s,1,48,52,3),(37,-2*s,2,44,45,4),
        (48,-3*s,2,50,51,5),(58,-3*s,1,44,45,5),
        (69,-3*s,1,51,53,6),(79,-4*s,0,47,46,5),
        (97,-4*s,1,44,44,3),(159,-4*s,1,45,47,2),
        (194,-4*s,1,44,46,4),(205,-5*s,0,48,50,5),
        (216,-7*s,0,57,59,6),(226,-9*s,0,53,54,6),
        (238,-12*s,0,60,62,4),(length,-13*s,0,57,58,1)
    ],s)
    welt(a,c,86,54,54,-1)
    welt(a,c,206,56,57,-1)
    a.ram(c,(s*44,-29,117),(s*39,-33,22),12)
    a.shell("Protection shield", [
        (86,-1,53,53,16),(147,-5,57,55,19),
        (182,-4,56,55,18),(206,-1,55,56,13)
    ], c.navy,5)
    a.box("Heat exchanger", (0,-54,148),(42,18,64),c.frame,4)
    for j in SIDES:
        a.screw((j*13,-63,148+j*27),c,2.8)
        a.cyl("Bellows stay", (j*29,-42,16),(j*29,-48,102),5,c.alloy)
        a.cyl("Stay ferrule", (j*29,-41,14),(j*29,-43,31),7,c.frame,n=12)
    for j in range(5):
        a.box("Heat slots", (0,-63,128+10*j),(30,3,5),c.dark,1)
    for i in range(2):
        a.wire("Elbow loom", [(s*25,7+14*i,243),(s*54,9+14*i,192),
                               (s*57,12+14*i,143),(s*52,17+13*i,71),
                               (s*27,14+12*i,14)], 6 if i else 5,c.boot if i else c.edge)
    a.box("Loom clip",(s*54,22,123),(18,33,15),c.alloy,2)

    if service:
        # The service sleeves articulate independently of the demonstration
        # lead. Keep the same bearings, axes and shell dimensions.
        st.part("ForearmL" if left else "ForearmR", elbow*.001)
    # Local X follows the elbow hinge. Local -Y is the outer forearm surface.
    b, length = beam(wrist, elbow)
    e = b.local((0,0,length))
    gusset(e,c,"Elbow insert",[
        (-102,0,0,45,43,0),(-58,0,1,47,46,3),(-44,0,0,50,51,4),
        (-33,0,1,46,47,4),(-18,0,0,50,52,3),
        (-4,0,-1,48,47,2),(16,0,-3,46,46,2),
        (28,0,-4,42,41,2),(40,0,-7,31,31,1),(47,0,-8,17,17,0)
    ],s)
    e.side(s,(s*57,0,0)).hub(c,46,30,c.edge)
    e.side(-s,(-s*49,0,0)).hub(c,33,16,c.frame,4)
    b.cyl("Forearm core",(0,0,-8),(0,0,length-34),35,c.boot)
    for i in SIDES:
        b.ram(c, (i*30,19,length-36), (i*22,19,25), 14)
    b.shell("Forearm chassis", [
        (40,0,39,43,16), (61,-3,47,48,17), (length-92,-2,56,56,19),
        (length-48,0,46,45,13)
    ], c.navy,5)
    b.shell("Forearm door", [
        (72,-19,50,35,16), (length-105,-22,60,41,21),
        (length-38,-18,53,33,14)
    ],c.red,5)
    for i in SIDES:
        b.ram(c,(i*34,-40,length-50),(i*29,-36,44),6)
        b.screw((i*29,-58,length-147),c)
        b.screw((i*29,-60,length-75),c)
    b.box("Accessory slot",(0,-60,length-106),(51,12,77), c.frame,5)
    for j in range(5):
        b.box("Cooling slots",(0,-66,length-126+j*11),(40,4,6),c.dark,1)
    b.side(s,(s*52,-15,length-104)).box("Service latch",(0,0,0),(39,7,66),c.edge,3)
    b.side(s,(s*56,-15,length-104)).box("Close tab",(0,0,0),(21,4,32),c.alloy,2)
    b.side(s,(s*58,-15,length-104)).screw((0,0,0),c,4)
    for z,h,r,m in [(35,12,46,c.alloy),(19,16,43,c.frame),(12,7,41,c.brass),
                    (-10,22,33,c.boot)]:
        b.cyl("Wrist bearing",(0,0,z),(0,0,z+h),r,m,n=24,bevel=1.2)
    for i in range(3):
        b.wire("Flex jumper", [(s*26,11+12*i,95),(s*46,8+11*i,69),
                               (s*49,6+10*i,39),(s*33,3+8*i,0)],4,c.boot)
    if not service or left:
        hand(c,s)


def finger_joint(f, c, size, thumb):
    """Captive clevis pin and two independent bushings, local X axis."""
    r = 8.6*size
    w = 9.1*size
    f.cyl("Knuckle boot",(-w,0,0),(w,0,0),r,c.boot,n=14)
    f.cyl("Actuator roller",(-w*.52,0,0),(w*.52,0,0),r+.5,c.frame,n=14)
    for s in SIDES:
        def bush(a,b,k,m,n=12):
            f.cyl("Knuckle swivel",(s*(w+a),0,0),(s*(w+b),0,0),r*k,m,n=n)
        bush(-4,-.2,1.01,c.alloy)
        bush(-.3,.55,.74,c.frame)
        bush(.46,1,.48,c.brass if thumb else c.nickel)
        bush(.95,1.18,.26,c.dark,6)


def digit(f, c, points, pads, size=1., thumb=False):
    """A gloved finger under three articulated hard-shell links.

    In each link frame +Y is the gripping surface, -Y the dorsal plate.
    The thumb flexes around the reverse axis on the other side of the load.
    """
    for j,(a,b,contact) in enumerate(zip(points, points[1:], pads)):
        tip = j == len(points)-2
        g, length = beam(f.at(a), f.at(b), f.q @ (-X if thumb else X))
        k = size * (1 - .054*j)
        finger_joint(g, c, k, thumb)
        w = 9.5*k
        end = length+2 if tip else length-4.7*k
        g.box("Flex liner", (0,0,(end+1)*.5), (1.71*w,10*k,end-1),c.frame,3.1*k)
        # Pads follow the tangent of the cable jacket or the faceted connector.
        g.box("Conductive palm rubber", (0,(contact+2)*.5,(end+4)*.5),
              (1.86*w,contact-2,end-3),c.boot,min(2.8,contact*.31))
        if tip:
            g.box("Tactile finger pad", (0,(contact-6)*.5,length),
                  (1.71*w,contact+6,12*k),c.boot,4*k)
        # Protective glove shells taper around a socket recess. Leave enough
        # liner at each end that the plates can actually rotate past each other.
        z = 5.8*k
        g.shell("Dorsal link",[
            (z,-4.5*k,.68*w,3.7*k,1.6*k),
            (z+2.4*k,-5.8*k,w,4.8*k,2.7*k),
            (end-2.5*k,-5.9*k,.95*w,4.6*k,2.6*k),
            (end,-4.2*k,.77*w,3.5*k,1.9*k)
        ],c.red if j or thumb else c.navy,1.3*k)
        if end-z > 13:
            g.box("Flexure recess",(0,-10.53*k,end-4.47*k),
                  (1.19*w,1.5*k,2.41*k),c.edge if j or thumb else c.frame,.52*k)
        if end-z > 8:
            g.screw((0,-10.57*k,z+4.5*k),c,1.86*k)


def hand(c,s):
    # Right hand on the 60 mm insulated handle. The left supports the flat
    # lower casing. Both are supinated, so the thumbs sit on the outer edges.
    left = s > 0
    f = GRIP.local((128 if left else -168,0,0))
    py, pz = (27,-106) if left else (34,-44)
    palm = f.local((0,py,pz))
    # The wrist sleeve meets the forearm bearing inside the padded gauntlet.
    palm.box("Wrist liner", (s*14,43,3), (64,66,46), c.boot,13,3)
    palm.box("Palm", (0,5,0), (91,73 if left else 58,33), c.boot,9,3)
    # The cable bears against an inclined saddle, the plug against a flat pad.
    pad = palm if left else f.local((0,32,-42),(.651,0,0))
    pad.box("Inside palm pad", (0,-4,15),(81,48,14),c.dark,5)
    for i in range(4):
        pad.box("Palm rib", (0,-20+i*10,22), (68,4,2.2),c.boot,1)
    glove = palm.local((0,6,-13), (pi/2,0,0))
    glove.plate("Glove back",mirror([(22,-32),(41,-24),(44,12),(32,29)]),
                -10,8,c.navy,4)
    glove.plate("Metacarpal armour",mirror([(22,-25),(36,-19),(36,8),(22,21)]),
                -13,-4,c.red,3)
    for side in SIDES:
        glove.screw((side*27,-13,-13),c,2.7)
    for i in range(3):
        glove.box("Palm vent",(0,-13.4,-11+i*9),(28-4*i,1.8,3.5),c.edge,.81)
    for i in range(2):
        palm.wire("Wrist hose",[(s*(18+i*9),63,-13),(s*(27+i*8),44,-20),
                              (s*(29+i*8),18,-13)],3,c.frame if i else c.boot)
    # Give each metacarpal its own length and abduction. Moving the knuckle
    # sockets along the surface keeps the tips from forming one straight edge.
    for i,(x,k) in enumerate([(35,1.),(11,1.045),(-13,.97),(-35,.864)]):
        u = x*s
        if left:
            y = -12 + (0,-5,1,8)[i]
            yz = [(y,-96),(-58,-96),(-74,-76),(-73.6,(-39,-34,-40,-49)[i])]
            pads = (12.6,7.1,12.55)
        else:
            angles = [(91,143,187,222), (95,148,190,224),
                      (99,150,187,218), (103,149,181,207)][i]
            yz = [(44*cos(a*pi/180),-44*sin(a*pi/180)) for a in angles]
            pads = tuple(44*cos((b-a)*pi/360)-29.9 for a,b in zip(angles, angles[1:]))
        pts = [(u*(1.+j*.016),y,z) for j,(y,z) in enumerate(yz)]
        palm.wire("Metacarpal liner",[(u*.81,15,0),(u,-14,-1),
                                       (u,yz[0][0]-py,yz[0][1]-pz)],9*k,c.boot,n=12)
        digit(f,c,pts,pads,k)
    if left:
        thumb = [(36,49,-106),(52,76,-75),(43,78,-34),(17,80,-6)]
        pads = (9.2,14.9,13.4)
    else:
        thumb = [(-33,50,-11),(-49,38,24),(-38,11,44),(-16,-5,43)]
        pads = (11.6,10.7,13.)
    # The thumb joint sits on a swivelling saddle above the thenar pad.
    x,y,z=thumb[0]
    f.box("Thumb saddle", (x,y,z-6),(31,34,31),c.boot,9,3)
    f.side(s,(x+s*12,y,z-10)).screw((0,0,0),c,5)
    digit(f,c,thumb,pads,1.243,True)


def lead(c):
    f = Frame()
    path = [GRIP.at((-212,0,0)), GRIP.at((-259,0,-2))]
    path += [Vector(p) for p in [
        (-346,-268,884),(-414,-234,800),(-476,-170,612),(-495,-74,366),
        (-465,44,222),(-387,162,185),(-321,233,267),(-270,278,493),
        (-228,295,787),(-206,288,1026),(-168,264,1195),(-112,235,1268),
        (-90,211,1277),(-90,187,1277)
    ]]
    # Sweep over the arc at approximately uniform pitch. Alternating rings
    # produce moulded strain relief, without separate intersecting toroids.
    points = []
    for j, (a,b) in enumerate(zip(path,path[1:])):
        u, v = path[max(j-1,0)],path[min(j+2,len(path)-1)]
        n = max(2,round((b-a).length/16))
        for i in range(n):
            t = i/n
            p = a + (b-u + (u*2-a*5+b*4-v + (a*3-u-b*3+v)*t)*t)*(.5*t)
            points.append(p)
    points.append(path[-1])
    rings = []
    tangent = (points[1]-points[0]).normalized()
    normal = tangent.cross(Z).normalized()
    for j, (a,b) in enumerate(zip(points,points[1:])):
        axis = (points[min(j+2,len(points)-1)]-a).normalized()
        normal = tangent.rotation_difference(axis)@normal
        tangent = axis
        other = tangent.cross(normal)
        for t, r in ((0,17.7),(.18,19.4),(.69,19.4),(.86,17.7)):
            p = a.lerp(b,t)
            rings.append([p+(normal*cos(tau*i/14)+other*sin(tau*i/14))*r for i in range(14)])
    f.rings("Ribbed liquid cooled lead", rings, c.boot, smooth=True)
    for j in [8,9, len(points)-14, len(points)-13]:
        a,b = points[j:j+2]
        f.cyl("Inspection band",a,b,20.2,c.frame if j%2 else c.ochre)
    # This end slides in the vertical slot attached to the pack. The lever
    # arm from the shoulder axis gives 49 mm of travel at maximum extension.
    f.cyl("Flexible outlet",(-90,205,1277),(-101,239,1272),25,c.boot,end=21)
    for a,b,r,m in [(184,214,35,c.frame),(214,223,32,c.alloy),
                    (223,227,30,c.ochre),(227,231,28,c.boot)]:
        f.cyl("Energy pack gland",(-90,a,1277),(-90,b,1277),r,m,bevel=1.5)


def plug(c):
    # Heavy liquid-cooled quick charge connector. The interlock lever and
    # insulated carry handle sit proud of the two lower contact shields.
    f = GRIP

    def barrel(a,b,r,m,end=None,bevel=0):
        f.cyl("Connector", (a,0,0),(b,0,0),r,m,end,n=28,bevel=bevel)

    barrel(-256,-219,21,c.boot,27)
    for j in range(5):
        x = -253+7*j
        barrel(x,x+3,22+j*1.3,c.frame)
    barrel(-225,-217,30,c.alloy)
    barrel(-217,-63,29,c.boot)
    for i in range(15):
        x = -215+i*10
        barrel(x,x+4,30,c.frame)
    barrel(-68,-35,32,c.navy,43,2)
    barrel(-36,-29,44,c.nickel)
    barrel(-29,16,45,c.frame,59,3)
    barrel(8,22,57,c.alloy,bevel=2)
    body = f.local((108,0,0))
    body.shell("Insulated moulding", [
        (-81,0,83,48,12),(-68,0,91,60,13),(-15,0,99,62,14),
        (42,0,97,60,15),(55,0,86,48,12)
    ], c.cream,5)
    body.box("Finger rest", (0,0,-71), (160,122,25), c.frame,5)
    body.box("Slide latch", (15,0,54),(92,36,14),c.frame,4)
    body.box("Thumb release", (3,0,63),(55,29,12),c.ochre,4)
    for x in range(-17,25,7):
        body.box("Raised grip", (x,0,69),(3,24,2),c.edge)
    body.plate("Handle", [(-202,17),(-201,42),(-170,77),(-59,77),(-29,44),
                          (-65,36),(-81,53),(-159,53),(-182,13)], -14,14,c.frame,5)
    body.box("Hand rest", (-120,0,66),(87,33,29),c.boot,5)
    for s in SIDES:
        body.box("Insert", (17,s*62,11), (82,6,36),c.frame,4)
        body.box("Label", (17,s*65,11), (73,3,28),c.ochre,2)
        for i in range(4):
            body.box("Case slits", (-47,s*62,-15+i*11), (18,4,5),c.navy,1)
        if s < 0:
            warning(body,c,-4,-67,10,12)
            body.label("DC", (30,-67,11), 18,c.boot)
        for x in (-67,73):
            body.local((x,s*60,28),(0,0,pi if s>0 else 0)).screw((0,0,0),c)
    end = f.side(1,(198,0,-8))
    end.plate("Nose seal", mirror([(36,-74),(53,-63),(62,26),(42,55),(24,65)]),
              -22,17,c.frame,7)
    end.plate("Contact shield", mirror([(30,-67),(53,-57),(53,-25),(45,-21),(40,30)]),
              -58,-18,c.boot,4)
    # The rounded barrel and lower boot stop at the 19 mm shoulder.
    end.box("Lower boot", (0,-59,-47), (83,4,41), c.boot, 1.8)
    for a,b,r,m in [(15,30,51,c.alloy),(30,40,47,c.boot),(40,56,43,c.frame),
                    (56,59,44,c.boot),(59,61,41,c.dark)]:
        end.cyl("Upper boot", (0,-a,17), (0,-b,17),r,m,n=48)
    for i in range(15):
        t = tau*i/15
        x,z = 43*sin(t),17+43*cos(t)
        end.cyl("Grip ridge", (x,-42,z), (x,-56,z),2,c.boot,n=8)
    import ccs
    ccs.build(end, c)
    lead(c)


def build():
    c = finishes()
    lower(c)
    chest(c)
    head(c)
    for s in SIDES:
        arm(c,s)
    plug(c)
