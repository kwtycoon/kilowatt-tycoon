"""Antonia Watts, pit chief and fleet dispatcher.

Drafting dimensions are in millimetres. The pose, grip, boot contacts and
service sleeves are shared with the walking and charging rigs in Bevy.
"""
import studio as st
from studio import Vector, Matrix, Quaternion, Euler, bpy, sin, cos, tau, pi, sqrt
from types import SimpleNamespace
import ant_head
import workwear


def finishes():
    def finish(name, rgb, roughness, kind="plain", metal=0, glow=0):
        m = st.mat(name, rgb, roughness, metal, glow)
        m["finish"] = kind
        return m

    return SimpleNamespace(
        chitin=finish("Mahogany cuticle", "9F6345", .73, "chitin"),
        copper=finish("Copper tips", "A85731", .66, "chitin"),
        tip=finish("Amber sensilla", "C3723B", .68, "chitin"),
        umber=finish("Dark chitin crease", "4D221C", .79),
        brow=finish("Swept brow ridges", "46201B", .7, "chitin"),
        lid=finish("Chestnut eyelids", "9D6046", .76, "chitin"),
        lash=finish("Espresso lash line", "281519", .78),
        mouth=finish("Mouth recess", "321419", .96),
        glint=finish("Eye catchlights", "E7DBC7", .5, glow=.32),
        red=finish("Vermilion crew jacket", "C4422E", .76, "twill"),
        edge=finish("Garnet binding", "8F2C21", .78, "twill"),
        seam=finish("Waxed red thread", "E26847", .78),
        stripe=finish("Cream sleeve tape", "F4D9AE", .67, "twill"),
        navy=finish("Midnight workwear", "243246", .74, "twill"),
        denim=finish("Indigo cargo canvas", "323E55", .78, "canvas"),
        thread=finish("Faded blue stitching", "647086", .78),
        boot=finish("Oil resistant rubber", "151C23", .59, "rubber"),
        hide=finish("Worn safety leather", "443B38", .52, "saddle"),
        uppers=finish("Navy boot leather", "343D4B", .66, "saddle"),
        quarter=finish("Waxed quarters", "283343", .62, "leather"),
        welt=finish("Leather welt", "915B36", .56, "leather"),
        glove=finish("Graphite work gloves", "252C36", .72, "leather"),
        grip=finish("Burnt orange suede", "BA5B2A", .78, "suede"),
        frame=finish("Graphite casting", "26323F", .35, "metal", .52),
        dark=finish("Recesses and vents", "070E16", .59),
        alloy=finish("Bead blasted aluminium", "849097", .34, "metal", .74),
        nickel=finish("Turned stainless steel", "C7D2D4", .23, "metal", .84),
        brass=finish("Antique brass", "BA894F", .31, "metal", .67),
        cream=finish("Warm grey reinforced polymer", "D5D3C9", .38, "plastic", .12),
        ochre=finish("Safety yellow enamel", "F6AC26", .33, "paint", .19),
        ivory=finish("Ivory dial", "FCF1CF", .32),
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


def beam(a, b, transverse=X):
    d = Vector(b)-Vector(a)
    w = d.normalized()
    v = w.cross(transverse).normalized()
    return Frame(a, Matrix((v.cross(w), v, w)).transposed().to_quaternion()), d.length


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
    section([(-202,27,-4,24,39),(-197,46,-4,17,39),(-190,56,-4,12,38),(-168,68,-2,10,38),
             (-135,71,0,10,39),(-116,69,0,12,41)])
    section([(-109,67,0,11,41),(-76,64,1,11,38),(-55,56,5,16,39),
             (-39,52,6,24,43),(-21,55,3,13,39),(7,63,0,11,39),
             (53,62,0,10,38),(77,51,0,12,38),(85,37,0,17,38),(88,26,0,20,38)])
    # A recessed impact sensor sits above the arch rather than taking weight.
    f.cyl("Arch sensor",(0,-37,23),(0,-37,17),18,c.frame,n=16)
    f.cyl("Sensor plug",(0,-37,18),(0,-37,16),11,c.alloy,n=12)
    f.cyl("Hex recess",(0,-37,17),(0,-37,15),5,c.dark,n=6)


# Shared local frame for the connector, cable, hand pads and articulated fingers.
GRIP = Frame((0,-359,968), Euler((0,-.145,-.255)).to_quaternion())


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




def sleeve(c,side,f,length):
    """Loose twill gathered over the elbow, with inset racing tape."""
    # Distance from elbow, offset towards torso, sleeve radii, fold bias.
    sections = [
        (-56,0,20,22,0),(-45,0,44,42,2),(-20,2,65,66,5),
        (-4,1,69,70,10),(14,-1,63,68,10),(25,0,69,73,10),
        (33,2,73,78,9),(46,3,65,70,11),(55,5,60,65,12),
        (67,5,72,73,10),(77,4,74,76,7),(89,3,65,69,3),
        (111,1,63,69,3),(148,0,64,71,7),(181,0,66,74,6),
        (length-64,4,68,79,6),(length-33,11,73,83,4),
        (length-3,18,75,83,1),(length+28,25,66,76,0),
        (length+49,34,54,64,0),(length+58,40,38,49,0),
        (length+61,47,15,26,0),
    ]
    def cloth(row,t,lift=0):
        z,offset,w,d,fold = row
        u,v = cos(t),sin(t)
        wave = 1.75*sin(5*t+z*.026)+1.36*cos(7*t-z*.042)+lift
        return (side*((w+wave)*u-offset),(d+wave)*v,z+fold*(.75*v-.52*u+.19*sin(t*3)))
    # Inlay the tape on the same cloth grid. Its width stays nearly constant
    # through the folds, and it cannot float above the sleeve at the elbow.
    n = 38
    def panel(row):
        span = min(.49,17.5/row[2])
        start = -.52-span
        band = [cloth(row,start+span*i/3.,1.28 if 0<i<6 else .12) for i in range(6)]
        return band+[cloth(row,start+2*span+(tau-2*span)*i/(n-6)) for i in range(n-6)]
    rings = [panel(row) for row in sections]
    obj = st.mesh('Rumpled sleeve',[f.world(p) for row in rings for p in row],
                  st._strips(n,len(rings)),c.red,sub=1)
    obj.data.materials.append(c.stripe)
    for j in range(len(rings)-1):
        for i in range(6):
            obj.data.polygons[j*n+i].material_index = 1
    f.wire('Sleeve seam',[cloth(row,-1.43,.34) for row in sections[2:-2]],1.32,c.edge,n=8)


def forearm(c,s,b,length):
    """The rolled cuff bridges the elbow on the interchangeable sleeves."""
    def rings(name,profile,material):
        rows = []
        for z,w,d,fold in profile:
            ring = []
            for i in range(28):
                a = tau*i/28
                r = 1.+.014*sin(3*a+.043*z)
                ring.append((w*cos(a)*r,d*sin(a)*r,z+fold*(.82*sin(a)+.42*s*cos(a))))
            rows.append(ring)
        return st.mesh(name,[b.world(p) for row in rows for p in row],
                       st._strips(28,len(rows)),material,sub=1)
    k = length
    rings('Forearm',[
        (-14,29,29,0),(12,33,33,0),(55,36,36,0),(.46*k,42,41,0),
        (.68*k,49,46,0),(.84*k,53,50,0),(k,49,46,0),(k+20,38,37,0)
    ],c.chitin)
    rings('Folded cuff',[
        (k-81,45,44,5),(k-81,57,58,5),(k-75,66,65,6),(k-53,71,72,8),
        (k-45,72,72,8),(k-38,65,64,8),(k-20,66,64,5),
        (k-7,61,61,3),(k+5,42,50,1)
    ],c.red)
    rings('Cuff hem',[(k-82,55,55,5),(k-81,61,61,5),(k-75,67,67,6),
                      (k-71,67,67,6),(k-69,64,64,6)],c.edge)
    hem = []
    for i in range(41):
        a = i*tau/40
        r = 66.68*(1.+.014*sin(3*a+.043*(k-74)))
        hem.append((r*cos(a),r*sin(a),k-74+6*(.82*sin(a)+.42*s*cos(a))))
    workwear.stitch(b,hem,c.seam,.77,6.4)
    # Slim seam along the outside of the cuticle.
    b.wire('Arm ridge',[(s*w,0,z) for w,z in [(35,36),(37,70),(44,.5*k),(48,.68*k)]],1.5,c.copper)
    rings('Gauntlet',[
        (-13,31,32,0),(-10,43,39,0),(7,44,40,0),(26,43,40,1),
        (34,41,41,1),(41,40,41,0),(44,32,34,0)
    ],c.glove)
    rings('Cuff binding',[(27,42,39,1),(28,44,42,1),(33,44,42,1),(34,41,39,1)],c.boot)
    # The hook-and-loop tab wraps over the outside of each wrist.
    def tab(a,z):
        return (s*44.3*cos(a),41.6*sin(a),z+1.6*sin(a))
    rows = [[tab((.69-.033*abs(j))*i/6,13+j*5) for i in range(-6,7)] for j in range(-2,3)]
    workwear.panel(b,'Suede wrist closure',rows,c.grip,2.8,1)
    for z in (6,20):
        workwear.stitch(b,[(x*1.037,y*1.037,h) for x,y,h in
                          [tab(i*.095,z) for i in range(-6,7)]],c.welt,.54,5.1)


def arm(c,s,*,service=False):
    left = s>0
    shoulder = Vector((s*SHOULDER[0], *SHOULDER[1:]))
    elbow = Vector((s*289,-57 if left else -43,1049 if left else 1029))
    wrist = GRIP.at((147,98,-102) if left else (-181,94,-37))
    st.part('ArmL' if left else 'ArmR', shoulder*.001)
    sleeve(c,s,*beam(elbow,shoulder))
    if service:
        # The right hand is replaced by the shared articulated work glove.
        st.part('ForearmL' if left else 'ForearmR', elbow*.001)
    forearm(c,s,*beam(wrist,elbow))
    if not service or left:
        hand(c,s)


def digit(f,c,points,size,thumb=False,barrel=False):
    """Sweep an oval glove finger along its grip, including the pad bevels.

    For the cylindrical handle, interpolate angle instead of chord length.
    The leather stays in contact around the bend right through the knuckles.
    Each orange patch shares its boundary vertices with the surrounding hide.
    """
    path = [(j,*point) for j,point in enumerate(points)]
    def thickness(t):
        return (12.3-.84*t-.14*t*t)*size

    def centre(t):
        p = workwear.sample(path,t)
        if not barrel:
            return Vector(p)
        x,degrees = p
        a = degrees*pi/180
        radius = 29.25+thickness(t)
        return Vector((x,radius*cos(a),-radius*sin(a)))

    # More loops at the flex creases and around the rounded corners of the
    # pads. Lay the UV seam down the underside, out of sight on the prop.
    half = [0.,.27,.49,.67,.81,.95,1.29,1.68,2.1,2.47,2.82,pi]
    angles = [-a for a in reversed(half[1:])] + half[:-1]
    steps = [0.,.081,.155,.203,.34,.46,.51,.56,.71,.824,.872,.935]
    sides = len(angles)
    rows, lengths, suede = [], [], []
    previous = None

    def section(t,tip=0.):
        nonlocal previous
        p = centre(t)
        tangent = (centre(t+.001)-centre(t-.001)).normalized()
        outward = (-X if thumb else X).cross(tangent).normalized()
        across = tangent.cross(outward)
        p += tangent*thickness(t)*sin(tip)
        width = (11.72-.56*t-.073*t*t)*size*cos(tip)
        depth = thickness(t)*cos(tip)
        j = t%1.
        row = []
        for a in angles:
            # Recess the soft leather between the three slightly domed pads.
            edge = min(1.,max(0.,(.81-abs(a))/.14))
            end = min(j-.155,.872-j)
            pad = min(1.,max(0.,end/.048))
            turn = max(0.,1.-abs(end)/.108)
            angle = a*(1.-.155*turn) if abs(a)<.96 else a
            furrow = max(0.,1.-abs(j-.51)*20) if 1.<t<2. else 0.
            lift = (1.36-.72*furrow)*pad*edge
            lift -= .74*max(0.,1.-min(j,1.-j)*13)*max(0.,cos(a))*cos(tip)
            row.append(p + across*(width*sin(angle)) + outward*((depth+lift)*cos(angle)))
        lengths.append(lengths[-1]+(p-previous).length if rows else 0.)
        rows.append(row)
        previous = p

    for k in range(3):
        for j,t in enumerate(steps):
            if 2 <= j < 10:
                suede.extend(len(rows)*sides+i for i,a in enumerate(angles) if -.81 <= a < .81)
            section(k+t)
    for t in (0.,.32,.68,1.,1.29,1.49):
        section(3.,t)
    obj = st.mesh('Articulated glove finger',[f.world(p) for row in rows for p in row],
                  st._strips(sides,len(rows)),c.glove)
    obj.data.materials.append(c.grip)
    for face in suede:
        obj.data.polygons[face].material_index = 1
    uv = obj.data.uv_layers.new(name='Lay')
    for j,face in enumerate(obj.data.polygons):
        for i in face.loop_indices:
            row,col = divmod(obj.data.loops[i].vertex_index,sides)
            a = pi if col == 0 and j%sides == sides-1 else angles[col]
            uv.data[i].uv = ((pi+a)*.011*size,.001*lengths[row])


def gauntlet(f,c,s):
    """Palm and wrist share a taper. The back patch wraps around the knuckles."""
    # Distance back from palm centre, lateral offset, height, width, depth.
    profile = [
        (-43,0,6,31,5),(-36,0,5,43,12),(-28,0,3,47,16),
        (-18,0,1,49,19),(0,0,0,48,21),(18,3,-1,46,23),
        (35,8,0,42,25),(48,12,1,40,26),(64,16,4,36,26),(76,17,5,29,20)
    ]
    def at(y,a,r=0.):
        x,z,w,d = workwear.sample(profile,y)
        def flat(u):
            return u*max(.001,abs(u))**(-.26)
        return (s*x+(w+r)*flat(sin(a)),y,z-(d+r)*flat(cos(a)))
    rows = [[at(row[0],j*tau/32) for j in range(32)] for row in profile]
    st.mesh('Glove back and heel',[f.world(p) for ring in rows for p in ring],
            st._strips(32,len(rows)),c.glove,sub=1)
    # Soft, rounded corners with an inset row of matching topstitching.
    def patch(u,t,r):
        y = 6+28*t
        w = (.76-.052*t)*(1.-.18*t**6)
        return at(y,w*u,r+.6*cos(pi*t/2)*cos(pi*u/2))
    workwear.panel(f,'Back reinforcement',[[patch(i/8,j/7,1.25) for i in range(-8,9)]
                   for j in range(-7,8)],c.grip,2.6,1)
    for side in SIDES:
        workwear.stitch(f,[patch(side*.88,j/9,2.63) for j in range(-8,9)],c.welt,.62,4.9)
        workwear.stitch(f,[patch(i/9,side*.87,2.63) for i in range(-8,9)],c.welt,.62,4.9)
        f.wire('Bound glove seam',[at(y,side*1.13,1) for y in range(-30,57,7)],1.07,c.boot,n=7,steps=2)


def hand(c,s):
    # Palm centres and finger arcs register to the actual connector housing.
    left = s>0
    f = GRIP.local((128 if left else -168,0,0))
    py,pz = (27,-106) if left else (34,-44)
    palm = f.local((0,py,pz))
    gauntlet(palm,c,s)
    pad = palm if left else f.local((0,32,-42),(.651,0,0))
    pad.box('Inside palm pad',(0,-4,15),(81,48,14),c.boot,5)
    for i,(x,k) in enumerate([(35,1.),(11,1.04),(-13,.963),(-35,.862)]):
        u = x*s
        if left:
            y = -12 + (0,-5,1,8)[i]
            yz = [(y,-96),(-54,-94.3),(-61-10*k,-74),(-62-8.5*k,(-39,-34,-40,-49)[i])]
            pts = [(u*(1.+j*.013),y,z) for j,(y,z) in enumerate(yz)]
            start = Vector(pts[0])
        else:
            angles = [(91,143,187,222),(95,148,190,224),
                      (99,150,187,218),(103,149,181,207)][i]
            pts = [(u*(1.+j*.013),a) for j,a in enumerate(angles)]
            a = angles[0]*pi/180
            start = Vector((u,41*cos(a),-41*sin(a)))
        f.wire('Metacarpal',[(u*.81,py+15,pz),(u,py-14,pz-1),start],
               12.25*k,c.glove,n=12)
        digit(f,c,pts,k,barrel=not left)
    if left:
        thumb = [(36,49,-106),(52,76,-75),(43,78,-34),(17,80,-6)]
    else:
        thumb = [(-33,50,-11),(-49,38,24),(-38,11,44),(-16,-5,43)]
    x,y,z = thumb[0]
    st.tube('Thumb web',[f.world(p) for p in [
        (.76*x,py,pz+1),(.93*x,(py+y)/2,(z+pz)*.5+2),thumb[0],
        Vector(thumb[0]).lerp(Vector(thumb[1]),.38)
    ]],[.018,.017,.016,.012],c.glove,sides=16)
    digit(f,c,thumb,1.25,True)


def lead(c):
    # A compact display loop. Both ends return to the handle so the entire
    # assembly can tilt with the hands without pulling on the jacket.
    f = GRIP
    path = [(-243,0,0),(-292,2,-8),(-351,8,-55),(-373,16,-146),
            (-347,28,-231),(-293,40,-248),(-240,44,-206),(-226,46,-118),
            (-222,44,-63),(-213,31,-36),(-204,19,-16)]
    f.wire('Insulated cable',path,19.5,c.boot,n=20,steps=9)
    for k in (2,4,6):
        p = Vector(path[k])
        axis = (Vector(path[k+1])-Vector(path[k-1])).normalized()
        f.cyl('Cable band',p-axis*5,p+axis*5,20.4,c.frame,bevel=.7)
    f.local((-210,28,-25),(.62,0,0)).box('Lead clip',(0,0,0),(31,44,48),c.frame,6)


def build():
    c = finishes()
    st.part('Base')
    lower(c)
    st.part('Chest', Vector(WAIST)*.001)
    workwear.chest(Frame(),c)
    ant_head.build(Frame(),c,NECK)
    for s in SIDES:
        arm(c,s)
    plug(c)


def lower(c):
    f = Frame()
    legs = {}
    c.toe = workwear.toe_finish()
    for s in SIDES:
        knee = Vector((167*s,-96 if s<0 else -1,478))
        ankle = Vector((188*s,-45 if s<0 else 83,121))
        legs[s] = workwear.leg(f,c,s,ankle,knee)
        shoe = f.local((ankle.x,ankle.y,0),(0,0,.174*s))
        outsole(shoe,s,c)
        workwear.boot(shoe,c,s)
    workwear.trousers(f,c,legs)
