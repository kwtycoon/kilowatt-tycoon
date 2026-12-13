"""Doc Volt Raccoon, field engineer. Metres, Z up, front toward -Y.

A continuous sculpt from occiput to rhinarium carries the mask. The same
surface supplies roots and tangents for the guard hairs. All grooming is
deterministic, ordinary mesh geometry and follows the existing rigid joints.
"""
from studio import *
from random import Random
from bisect import bisect_right

V = Vector
X, Y, Z = V((1, 0, 0)), V((0, 1, 0)), V((0, 0, 1))
rng = Random(7104)
rand, uni = rng.random, rng.uniform


def finish(name, col, kind, rough=.62, metal=0., glow=0.):
    m = mat('Doc / ' + name, col, rough, metal, glow)
    m['finish'] = kind
    return m


def palette():
    global sable, ash, pewter, silver, cream, chalk, hide, ebony, iris, glass
    global coat, seam, jersey, indigo, boot, rubber, steel, enamel, amber, lcd, glove, twine
    sable = finish('Sable guard hairs', '211F20', 'fur', .83)
    ash = finish('Charcoal undercoat', '464343', 'fur', .8)
    pewter = finish('Pepper fur', '736D65', 'fur', .8)
    silver = finish('Silver ticking', 'A6A298', 'fur', .82)
    cream = finish('Warm ivory fur', 'D4CBB8', 'fur', .79)
    chalk = finish('Grizzled white', 'ECEAE2', 'fur', .78)
    hide = finish('Inner ear', '745853', 'leather', .75)
    ebony = finish('Wet nose and cornea', '151518', 'plain', .30)
    iris = finish('Hazel', '4F3625', 'plain', .22)
    glass = finish('Mineral green glass', '74D9BA', 'plain', .12)
    glass.surface_render_method = 'BLENDED'
    glass.node_tree.nodes.get('Principled BSDF').inputs['Alpha'].default_value = .037
    coat = finish('Field coat', 'E2E1D5', 'twill', .79)
    seam = finish('Felled seams', 'B7B8AE', 'canvas', .74)
    jersey = finish('Petrol merino', '165159', 'wool', .79)
    indigo = finish('Storm work trousers', '34414A', 'twill', .78)
    boot = finish('Waxed umber', '593F31', 'leather', .53)
    glove = finish('Kipskin', '794D33', 'leather', .69)
    twine = finish('Waxed thread', 'C8A779', 'canvas', .69)
    rubber = finish('Graphite rubber', '23292E', 'rubber', .62)
    steel = finish('Brushed nickel', 'A5AAA5', 'metal', .29, .84)
    enamel = finish('Green alloy', '1E5049', 'metal', .26, .62)
    amber = finish('Ochre shell', 'E6A339', 'paint', .43, .08)
    lcd = finish('Backlit LCD', '9CE4CE', 'plain', .28, .03, .35)


def sat(x):
    return min(1., max(0., x))


def curve(table, t):
    """Interpolate a section using tangents in physical units."""
    i = max(0, min(len(table)-2, bisect_right(table, (t, math.inf))-1))
    a, b, c, d = (table[max(0, min(len(table)-1, j))] for j in (i-1, i, i+1, i+2))
    h = c[0]-b[0]
    u = sat((t-b[0])/h)
    k = u*u*(3-2*u)
    l = h*u*(1-u)**2/(c[0]-a[0])
    r = h*u*u*(u-1)/(d[0]-b[0])
    return tuple(y+(z-y)*k+(z-x)*l+(w-y)*r for x,y,z,w in zip(a[1:],b[1:],c[1:],d[1:]))


def strips(rows, n, loop=True, cap=False):
    faces = [(i*n+j, i*n+(j+1)%n, i*n+(j+1)%n+n, i*n+j+n)
             for i in range(rows-1) for j in range(n if loop else n-1)]
    if cap:
        faces += [tuple(reversed(range(n))), tuple(range(n*(rows-1), n*rows))]
    return faces


def surface(name, rows, m, loop=True, cap=False, thickness=0., sub=0):
    obj = mesh(name, [v for row in rows for v in row],
               strips(len(rows), len(rows[0]), loop, cap), m, sub=sub)
    if thickness:
        edge = obj.modifiers.new('Cloth thickness', 'SOLIDIFY')
        edge.thickness = thickness
        edge.offset = 0.
    return obj


def colors(obj, mats):
    mats = list(mats)
    arr = obj.data.materials
    for m in mats:
        if m.name not in arr:
            arr.append(m)
    index = {m: i for i,m in enumerate(arr)}
    for f,m in zip(obj.data.polygons,mats):
        f.material_index = index[m]


class Groom:
    """Three triangles per curved, tapered strand. Interpolate the surface
    normals across the fan to keep the coat soft in raking studio light."""
    def __init__(self):
        self.v, self.norm, self.faces, self.mats = [], [], [], []

    def add(self, p, n, tangent, length, width, m, lift=.38):
        n = n.normalized()
        a = tangent.normalized()
        b = n.cross(a).normalized()
        t = (a + uni(-.19, .19)*b).normalized()
        l = length*uni(.44, 1.24)
        w = width*uni(.52, 1.19)
        lean = uni(-.85,.85)
        side = (b+n*lean).normalized()
        p = p - n*.00035
        k = lift*uni(.65,1.35)
        mid = p + (t*.52 + n*k*.8)*l
        tip = p + (t + n*k + b*uni(-.09, .09))*l
        j = len(self.v)
        self.v.extend((p-side*w, p+side*w, mid-side*w*.57, mid+side*w*.57, tip))
        self.faces.extend(((j,j+2,j+1),(j+1,j+2,j+3),(j+2,j+4,j+3)))
        self.mats.extend([m]*3)
        base = (n-b*lean*.24-a*.12).normalized()
        self.norm.extend((base, base, base, base, (base+a*.22).normalized()))

    def done(self, name):
        data = bpy.data.meshes.new(name)
        data.from_pydata(self.v, [], self.faces)
        data.update()
        data.polygons.foreach_set('use_smooth', [True]*len(data.polygons))
        data.normals_split_custom_set_from_vertices(self.norm)
        obj = bpy.data.objects.new(name, data)
        bpy.context.collection.objects.link(obj)
        colors(obj, self.mats)
        return obj


# Distance toward nose, half breadth, cheek height, vertex, mandible.
SKULL = [
    (-.111,.008,1.622,1.635,1.613),
    (-.105,.046,1.627,1.673,1.579),
    (-.081,.086,1.626,1.707,1.544),
    (-.040,.113,1.621,1.733,1.523),
    (-.005,.124,1.615,1.741,1.509),
    ( .037,.129,1.611,1.738,1.502),
    ( .072,.127,1.606,1.722,1.504),
    ( .103,.116,1.604,1.699,1.514),
    ( .126,.097,1.603,1.676,1.525),
    ( .143,.079,1.599,1.655,1.530),
    ( .157,.063,1.595,1.632,1.535),
    ( .177,.049,1.588,1.615,1.539),
    ( .197,.044,1.582,1.604,1.541),
    ( .216,.038,1.579,1.598,1.545),
    ( .231,.025,1.578,1.592,1.556),
    ( .239,.006,1.577,1.586,1.571),
]


def skull(t, a):
    w, c, h, chin = curve(SKULL, t)
    v = cos(a)
    # Slightly flared zygoma, flattened brow and mobile whisker pads.
    flare = sat((.148-t)*18.)*.096*math.exp(-((v+.23)*3.9)**2)
    x = w*sin(a)*(1+flare)
    z = c + (h-c if v > 0 else c-chin)*v
    u = abs(x)
    socket = math.exp(-((u-.050)/.025)**2-((z-1.633)/.017)**2)
    t -= .006*socket*sat((t-.07)*22)
    pad = math.exp(-((t-.207)/.020)**2-((v+.22)/.59)**2)
    x *= 1+.093*pad
    return V((x,-t,z))


def pattern(p, jitter):
    x, y, z = p
    x = abs(x)
    h = z+jitter+.0013*sin(115*x+45*y)
    x += .55*jitter
    if y < -.181 or (y < -.065 and h < 1.58-.18*x):
        return cream
    # A dark band narrows beneath the temples and around the outer eyes.
    if y < -.009:
        middle = 1.632 - max(0,x-.06)*.38
        reach = sat((-y-.007)*15)*sat((x-.014)*50)
        if middle-.029*reach-.002 < h < middle+.025*reach and reach > .04:
            return sable
        if middle+.021*reach <= h < middle+.042*reach and x > .020+.10*(h-1.655)+.75*jitter and y < -.063:
            return cream
        if h < middle-.026*reach and h > 1.532-.04*x:
            return cream if y < -.053 else silver
        if x < .018+.13*(h-1.65)+.75*jitter and h < 1.668+.015*sat(1.-x/.024) and y < -.095:
            return ash
    if h > 1.704-.056*sat((y+.093)*7)-.011*cos(51*x)+.004*sin(121*x)+jitter:
        return chalk if x < .092 else silver
    if h < 1.558:
        return silver
    return pewter


def head_fur():
    rows, cols = 64, 88
    pts = [[skull(-.111+.35*i/(rows-1), tau*j/cols)
            for j in range(cols)] for i in range(rows)]
    obj = surface('Malar arch to nasal bridge', pts, pewter, cap=True)
    colors(obj, (pattern(p.center, uni(-.0014,.0014)) for p in obj.data.polygons))
    groom = Groom()
    tones = {
        sable: [sable]*10+[ash,ash,pewter],
        ash: [ash]*5+[pewter, sable, sable],
        pewter: [pewter]*5+[ash, ash, sable, silver, silver, cream],
        silver: [silver]*4+[ash, pewter, cream, cream, chalk],
        cream: [cream]*7+[chalk]*4+[silver, silver, pewter],
        chalk: [chalk]*6+[silver, silver, cream, cream],
    }
    for i in range(35500):
        t = uni(-.1109,-.095) if i < 2300 else uni(-.109,.231)
        a = uni(-pi, pi)
        p = skull(t,a)
        x, y, z = p
        if t > .137 and ((abs(x)-.051)/.017)**2+((z-1.631)/.013)**2 < 1:
            continue
        lateral = (skull(t, a+.001)-p).normalized()
        aft = (skull(t-.0001, a)-p).normalized()
        n = lateral.cross(aft).normalized()
        # Sweep out from the nose. Crown follows the sagittal curve.
        side = 1 if x > 0 else -1
        crown = sat((z-1.683)*24.)
        cheeks = sat((abs(x)-.079)*23.)*sat((1.64-z)*21.)
        length = .008 + .006*sat((.182-t)*15.) + .016*cheeks + .021*crown
        lift = .265 + .25*cheeks + .15*crown
        if t > .174:
            length *= .65
        d = aft + lateral*(side*(.18+.22*sin(a*side*1.6))*(1.-crown) + .33*crown)
        if y > .012 and z < 1.68:
            down = -Z+Z.dot(n)*n
            d = d.lerp(down,.53)
        m = pattern(p, uni(-.0036,.0036))
        col = rng.choice(tones[m])
        groom.add(p, n, d, length, .00022 + length*.009, col, lift)
        if rand() < .161:
            # Shorter secondary hairs spread from the same follicle.
            k = pattern(p, uni(-.006,.006))
            groom.add(p + lateral*.0005, n, d, length*.89,
                      .00013 + length*.006, rng.choice(tones[k]), lift*1.07)
    groom.done('Directional silver and sable guard hairs')


def ears():
    for s in (-1,1):
        # Anterior and posterior surfaces meet in a curled, thickened helix.
        def ear(a, r, depth):
            h = cos(a)
            w = (.044-.010*h)*sin(a)
            x = .090 + r*(w+.020*h)
            z = 1.722 + r*(.059*h-.004*sin(a))
            return V((s*x, -.016 + .32*(x-.088) + depth, z))
        profile = [(.012,.025),(.28,.022),(.46,.011),(.57,.0),
                   (.68,-.012),(.80,-.019),(.91,-.017),(.99,-.008),
                   (1.,.003),(.92,.016),(.68,.034),(.35,.045),(.01,.049)]
        rings = [[ear(tau*j/44,r,d) for j in range(44)] for r,d in profile]
        e = surface('Auricle', rings, ash, cap=True, sub=1)
        colors(e, (c for c in [hide, hide, ash, sable, ash, cream, chalk, cream,
                               silver, pewter, ash, ash] for _ in range(44)))
        g = Groom()
        for _ in range(1630):
            a = uni(0,tau)
            r = uni(.36,1.)
            d = curve(profile[:9],r)[0]
            p = ear(a,r,d)
            n = V((s*.34,-1,.05))
            outside = (ear(a,1,d)-ear(a,0,d)).normalized()
            if r > .89:
                n += outside*1.8
            if r > .71:
                m = rng.choice((chalk,cream,cream,silver,pewter))
                g.add(p, n, outside*.77+Z*.23, .0082, .00037, m, .28)
            else:
                m = rng.choice((ash,ash, sable, sable, pewter, cream))
                g.add(p,n, -outside+.3*Z,.010,.00053, m,.4)
        g.done('Frosted ear tufts')


def throat():
    g=Groom()
    for _ in range(2700):
        a=rand()*tau
        h=uni(1.485,1.572)
        n=V((sin(a),-cos(a),-.12))
        r=.078 + .245*(h-1.475)
        p=V((r*sin(a),-.008-(r+.008)*cos(a),h))
        d=V((.2*sin(a),.06,-1))
        tone = (silver,cream,chalk,cream) if abs(sin(a))<.6 and cos(a)>0 else (ash,silver,pewter,cream)
        g.add(p,n,d,.020,.00046,rng.choice(tone),.33)
    g.done('Throat ruff')


def muzzle():
    # Restrained lip seam and paired whisker pads. No exposed teeth.
    for s in (-1,1):
        ball('Vibrissal pad', (s*.019,-.206,1.573), (.027,.029,.020),
             cream, (0,s*.13,s*.1),20,12)
        tube('Lip seam', [(s*u,-v,z) for u,v,z in [
            (.000,.234,1.562),(.009,.232,1.557),(.023,.227,1.556),
            (.036,.213,1.556),(.042,.197,1.554),(.045,.188,1.553)]],
             [.001,.0013,.0016,.0014,.0009,.0001],sable,sides=6,steps=3)
        for i in range(14):
            u = uni(.016,.038)
            z = 1.569+uni(-.006,.011)
            y = -.208-.029*sqrt(max(.1,1-((u-.019)/.027)**2-((z-1.573)/.020)**2))
            path = [(s*u,y,z)]
            length = uni(.065,.12)
            rise = uni(-.024,.023)
            back = uni(.02,.1)
            for t in (.18,.48,.76,1.):
                path.append((s*(u+length*t),y-.030*sin(pi*t)+back*t*t,
                             z+rise*t-.013*t*t))
            tube('Vibrissa', path,[.00044,.00031,.00019,.00011,.00004],
                 rng.choice((cream,cream,silver,sable)),steps=3,sides=5)
            ball('Follicle',path[0],.001,pewter,segments=6,rings=4)
        g = Groom()
        for _ in range(1150):
            a = uni(-.94, 1.63)
            h = uni(-.81, .84)
            n = V((s*sin(a)*sqrt(1-h*h),-cos(a)*sqrt(1-h*h),h))
            p = V((s*.019+n.x*.027,-.206+n.y*.029,1.573+h*.020))
            d = V((s*cos(a),sin(a),-.16))
            g.add(p,n,d,.0058,.00019,rng.choice((cream,cream,cream,silver,chalk)),.33)
        g.done('Vibrissal underfur')

    # Model the nostrils as depressions with rolled cartilaginous rims.
    bridge = [(1.562,.238,.003,.004),(1.567,.239,.011,.009),
        (1.577,.238,.024,.014),(1.590,.236,.028,.017),
        (1.599,.235,.022,.013),(1.601,.233,.012,.010)]
    def cavity(x,z):
        return math.hypot((abs(x)-.014)/.0067,(z-1.583-.26*(abs(x)-.014))/.0046)
    def nose(a,z):
        c,w,r = curve(bridge,z)
        x = w*math.copysign(abs(sin(a))**.79,sin(a))
        y = -c-r*math.copysign(abs(cos(a))**.79,cos(a))
        if cos(a) > 0.:
            d = cavity(x,z)
            y += .005*sat(1-(d/.93)**3) - .0012*math.exp(-((d-1.1)/.36)**2)
        return V((x,y,z))
    obj = surface('Rhinarium',[[nose(tau*i/72,1.562+.039*j/32)
                  for i in range(72)] for j in range(33)],ebony,cap=True)
    colors(obj, (sable if p.center.y<-.24 and cavity(p.center.x,p.center.z)<.90 else ebony
                 for p in obj.data.polygons))
    tube('Philtrum',[(0,-.238,1.563),(0,-.241,1.567),(0,-.248,1.572)],
         [.001,.0015,.002],sable,sides=6)


def eyes():
    for s in (-1,1):
        loc = V((s*.051,-.148,1.631))
        turn = Quaternion(Z,s*.32)
        def at(x,y,z):
            return loc+turn @ V((s*x,y,z))
        ball('Cornea',loc,(.019,.0165,.016),ebony,turn,26,16)
        ball('Iris',at(-.001,-.0144,.0004),(.011,.0028,.0112),iris,turn,24,12)
        ball('Pupil',at(-.002,-.0161,.0005),(.0081,.0023,.0084),ebony,turn,24,12)
        ball('Catchlight',at(-s*.004,-.0183,.005),(.00135,.0006,.0012),cream,turn,12,7)

        for upper in (1,-1):
            path = [at(x,-.006-y,upper*z+.16*x-.001) for x,y,z in [
                (-.02,-.006,0),(-.012,.004,.007),
                (0,.007,.009),(.012,.004,.008),(.020,-.005,.001)]]
            tube('Eyelid',path,[.001,.002,.0024,.002,.0005],sable,sides=8)
            tube('Periorbital fur',[p+Z*(upper*.005) for p in path],
                 [.002,.004,.0045,.004,.001],sable,sides=9)
            g = Groom()
            for _ in range(520):
                x = uni(-.019,.019)
                dz = .013-.007*(x/.019)**2+uni(-.003,.003)
                y = -.0175+.013*(x/.019)**2
                p = at(x,y,upper*dz+.16*x-.001)
                g.add(p,turn @ -Y,turn @ V((s,.18,upper*.93)),.0067,.00022,
                      rng.choice((sable,sable,sable,ash)),.16)
            g.done('Short orbital fur')


def glasses():
    # Slight wrap and pantoscopic tilt. Thin optics preserve a clear view of
    # the eyes and are mounted above the narrow bridge of the snout.
    def pt(s,x,y,z):
        return V((s*x,-.183 + (x-.05)*.38 + y - .07*z,1.633+z))
    for s in (-1,1):
        def lens(a, r):
            h = sin(a)
            x = .0605 + r*.041*cos(a)*(1+.08*h)
            return pt(s,x,.004*(r*r-1),.0305*r*h+.0015*cos(a)*r)
        outline = [lens(i*tau/48,1.) for i in range(48)]
        surface('Safety glass',[[lens(i*tau/48,r) for i in range(48)]
                for r in (.001,.25,.50,.8,1.)],glass)
        tube('Green titanium rims',outline,.00225,enamel,sides=8,cyclic=True,smooth=False)
        tube('Brow bar',[lens(i*pi/24,1.)+Z*.0015 for i in range(25)],
              .0013,steel,sides=6,smooth=False)
        start=pt(s,.1005,0,.006)
        box('Hinge', start, (.010,.010,.010),enamel,.0015,(0,0,s*.35),2)
        tube('Temple',[start, (s*.115,-.14,1.637), (s*.13,-.084,1.64),
                        (s*.139,-.032,1.651),(s*.125,-.001,1.647),
                        (s*.119,.024,1.619)],
             [.003,.0036,.003,.003,.004,.004],enamel,sides=8,steps=3)
        rod('Pivot screw',start-.006*Y,start-.002*Y,.0018,steel,segments=10)
        box('Insulated temple',(s*.129,-.085,1.642),(.006,.040,.011),
            rubber,.002,(.1,0,s*.17),2)
        box('Index stripe',(s*.132,-.097,1.641),(.0015,.004,.009),
            amber,.0005,(.1,0,s*.17),1)
    tube('Bridge',[pt(-1,.023,0,.011),(-.014,-.194,1.648),
         (0,-.195,1.650),(.014,-.194,1.648),pt(1,.023,0,.011)],
         .00275,enamel,sides=10)
    for s in (-1,1):
        tube('Pad arm',[pt(s,.021,0,-.006),(s*.018,-.184,1.625),
              (s*.017,-.164,1.619)],.0017,steel,sides=7)


def head():
    part('Head',(0,0,1.50))
    head_fur()
    ears()
    throat()
    eyes()
    muzzle()
    glasses()



# Drop the left heel slightly back and let the right elbow drift forward.
# Ankle pivot, yaw and sole profile are shared by toes, laces and welts.
LEGS = {1: (.135,.056,.235), -1: (-.144,-.051,-.118)}
SHOE = [
    (.000,.057,.131,-.054),(.009,.060,.136,-.054),
    (.023,.061,.138,-.054),(.032,.061,.137,-.054),
    (.041,.059,.134,-.054),(.059,.059,.133,-.054),
    (.072,.057,.127,-.052),(.081,.056,.119,-.049),
    (.088,.0555,.108,-.042),(.095,.055,.098,-.032),
    (.103,.054,.091,-.024),(.115,.053,.081,-.013),
    (.134,.051,.069,-.003),(.153,.053,.065,.001),
    (.171,.052,.063,.003),(.182,.051,.061,.004)]


def foot(s):
    x,y,yaw = LEGS[s]
    axis = Quaternion(Z,yaw)
    def pt(u,v,z):
        return V((x,y,z)) + axis @ V((u,v,0))

    def sole(u,v,h):
        # Toe spring and the open shank keep the ball and heel on the
        # ground. Forefoot splays to the outside of the instep.
        spring=.009*sat((-.154-v)/.04)**2
        bridge=.012*math.exp(-((v+.0035)/.025)**2)
        medial=sat(u*(-s)*17.2)
        arch=math.exp(-((v+.007)/.048)**2)
        u *= 1-(.058+.114*medial)*arch
        u += .0051*s*sat((-v-.043)*14.)
        return u,v,h+(spring+bridge)*(1-sat((h-.026)/.076))

    def at(a,z,off=0.):
        w,d,c=curve(SHOE,z)
        u=signed_power(sin(a),.778)
        v=signed_power(-cos(a),.706)
        p=c+(d+off)*v
        # Flex lines form at the ball of the foot and fan out from
        # the ankle. The boot on the forward leg is more compressed.
        bend=p+.119-.013*u*s-.011*u*u
        wrinkle=math.exp(-(bend/.022)**2)*sat((z-.047)*33.)
        crease=.0013*sin(293*bend)*wrinkle
        ankle=z+.011*sin(2*a+s)+.004*u
        crease+=(.0017 if s<0 else .0013)*sin(303*ankle)*math.exp(-((z-.119)/.034)**2)*sin(a)**2
        u*=(w+off+crease)*(1-v*.057)
        return pt(*sole(u,p+v*crease,z+wrinkle*.00061*sin(293*bend)))

    def normal(a,z):
        return (at(a+.043,z)-at(a-.043,z)).cross(at(a,z+.004)-at(a,z-.004)).normalized()

    def layer(a,z,t):
        return at(a,z)+normal(a,z)*t

    def band(name,levels,m,n=40):
        rings=[[at(tau*i/n,z,off) for i in range(n)] for z,off in levels]
        return surface(name,rings,m,cap=True)

    band('Moulded outsole',[(.007,0.),(.011,.003),(.018,.003),
         (.021,.002),(.024,.003)],rubber,56)
    band('Cut welt',[(.023,.003),(.025,.004),(.03,.004),(.033,.002)],boot,56)
    band('Midsole piping',[(.024,.004),(.025,.0044)],glove,56)

    def stitches(name,path,n,thick=.00054):
        # Sample along each seam in metres, for an even machine stitch.
        lengths=[0.]
        for i in range(1,len(path)):
            lengths.append(lengths[-1]+(path[i]-path[i-1]).length)
        def p(t):
            i=min(len(path)-2,bisect_right(lengths,t)-1)
            return path[i].lerp(path[i+1],(t-lengths[i])/(lengths[i+1]-lengths[i]))
        delta=lengths[-1]/n
        for i in range(n):
            tube(name,[p((i+.06)*delta),p((i+.78)*delta)],thick,twine,sides=4,smooth=False)
    stitches('Goodyear stitches',[at(tau*i/92,.029,.0042) for i in range(93)],73,.00065)

    # Individually chamfered cleats in the heel and toe contact patches.
    # Separate inside chevrons leave channels across the sole.
    def lug(u,v,w,d,shear):
        outline=[(-1.,-.65),(-.71,-1.),(.81,-1.),(1.,-.57),(1.,.68),(.68,1.),
                 (-.771,1.),(-1.,.72)]
        rings=[]
        for h,k in [(0.,.882),(.002,1.),(.009,1.),(.014,.936)]:
            levels=[]
            for i,j in outline:
                a,b=u+i*w*k,v+(j*d+i*shear)*k
                x1,y1,z1=sole(a,b,h)
                grounded=0. if -.158<b<-.041 or .027<b<.08 else z1-h
                levels.append(pt(x1,y1,h+grounded))
            rings.append(levels)
        obj=surface('Tread',rings,rubber,cap=True)
        obj.data.polygons.foreach_set('use_smooth',[False]*len(obj.data.polygons))
    for side in [-1,1]:
        for i,(v,w) in enumerate([(-.169,.033),(-.143,.05),(-.116,.054),
                                  (-.087,.053),(-.057,.051),(.034,.045),(.059,.034)]):
            lug(side*w,v,.0108,.0109,side*(-1 if i%2==1 else 1)*.004)
            lug(side*.014,v,.0112,.009,side*(.005 if v>0 else -.005))
    # Structured upper, panelled vamp and cupped heel.
    levels=[.031,.037,.042,.051,.059,.065,.069,.073,.077,.081,.084,.086,.088,.09,.092,
            .094,.096,.098,.10,.102,.104,.107,.11,.114,.118,.122,.126,.13,.136,.143,
            .153,.163,.174,.18]
    band('Greased leather upper',[(z,0.) for z in levels],boot,48)
    band('Rolled collar',[(.146,.0005),(.151,.004),(.159,.005),(.174,.004),(.18,.001)],rubber)
    band('Collar piping',[(.149,.0031),(.151,.0044)],glove)

    # Toe cap is an actual second layer, stitched across the flex line.
    def cap(a,k):
        h=.033+(.056*(1-(abs(a)/1.02)**3.6))*k
        return layer(a,h,.00123)
    arc=[-.99+i*.066 for i in range(31)]
    rows=[[cap(a,k) for a in arc] for k in (0.,.14,.38,.58,.732,.83,.9,.95,.98,1.)]
    surface('Reinforced toe',rows,boot,loop=False,thickness=.00185)
    tube('Toe cap roll',[r[0] for r in rows[:-1]]+rows[-1]+[r[-1] for r in rows[-2::-1]],.00104,glove,sides=6,smooth=False)
    stitches('Toe stitches',[cap(a,.93)+normal(a,.079)*.00099 for a in arc],21)
    heel=[[layer(pi+a*.052,z-.021*(abs(a)/21.)**2*sat((z-.033)/.03),.002)
           for a in range(-21,22)] for z in (.032,.038,.044,.052,.062,.07,.08,.09,.097,.103)]
    surface('Heel counter',heel,boot,loop=False,thickness=.001)
    tube('Heel binding',heel[-1],.0013,glove,sides=6,smooth=False)
    stitches('Counter seam',heel[-2],23)
    for side in (-1,1):
        path=[layer(side*a,z,.002) for a,z in [(2.05,.034),(2.04,.047),(2.05,.063),
              (2.05,.083),(1.897,.093),(1.49,.105),(1.01,.11),(.797,.119),(.663,.134)]]
        tube('Counter seam',path,.0014,glove,sides=6,steps=3)
        last=layer(side*1.948,.101,.001)
        rod('Counter rivet',last,last+normal(side*1.948,.101)*.002,.0031,steel,segments=10)
    # Padded tongue and two heavy leather eye stays with individually
    # seated metal rings. Each lace rises over the tongue to its next pair.
    zz=[.097,.101,.106,.111,.117,.124,.132,.14,.148,.157,.169]
    tongue=[[layer(a*.045,z,.0026) for a in range(-9,10)] for z in zz]
    surface('Tongue',tongue,glove,loop=False,thickness=.0017)
    eyes=[(.102,.389),(.109,.426),(.119,.463),(.134,.487),(.15,.471)]
    for side in [-1,1]:
        profile=[(.035,1.181,1.356),(.044,1.09,1.297),(.056,.977,1.22),(.072,.811,1.094),
                 (.081,.664,.999),(.091,.429,.897),(.097,.313,.79),(.102,.254,.73),
                 (.108,.237,.699),(.117,.267,.692),(.124,.288,.714),(.13,.298,.748),
                 (.137,.304,.796),(.148,.3,.781),(.157,.299,.764)]
        rows=[[layer(side*(a+(b-a)*i/8),z,.0017+.0021*sat((z-.078)/.024))
               for i in range(9)] for z,a,b in profile]
        surface('Eye stay',rows,boot,loop=False,thickness=.0018)
        tube('Quarter piping',[r[0] for r in rows],.0011,glove,sides=6,steps=2)
        tube('Quarter edge',[r[-1] for r in rows],.0011,boot,sides=6,steps=2)
        stitches('Stay topstitch',[r[-2] for r in rows],20)
        for i,(z,a) in enumerate(eyes):
            n=normal(side*a,z)
            p=layer(side*a,z,.0043)
            rod('Eyelet',p,p+n*.0017,.0052,steel,segments=14)
            rod('Bore',p+n*.0016,p+n*.00192,.0028,rubber,segments=12)
            if i+1<len(eyes):
                zz,aa=eyes[i+1]
                path=[]
                for k in range(9):
                    t=k*.125
                    radius=.0069+(.0027 if side>0 else -.0005)*sin(t*pi)
                    path.append(layer(side*(a-(a+aa)*t),z+(zz-z)*t,radius))
                tube('Waxed lace',path,.0021,rubber,sides=6,smooth=False)
    tube('Base cross',[layer(.0389*i,.102,.0065) for i in range(-10,11)],
         .0021,rubber,sides=6,smooth=False)
    for sign in [-1,1]:
        tube('Knot',[layer(sign*a,z,.008+t) for a,z,t in
            [(.471,.15,0.),(.17,.15,.002),(0.,.148,.004),(.206,.146,.007),
             (.37,.138,.006),(.501,.141,.0065),(.346,.15,.005),(.01,.154,.003),
             (.04,.158,.001)]],.002,rubber,sides=6,steps=3)
    tube('Heel loop',[pt(0,v,z) for v,z in [(.072,.11),(.075,.13),(.084,.162),
         (.082,.183),(.072,.18),(.062,.152)]],.0043,boot,sides=7,steps=3)
    box('Heel tab',pt(0,.071,.123),(.022,.008,.038),boot,.002,axis,2)


def legs():
    part('Base')
    loft('Seat', [(.795,0,.015,.136,.095),(.844,0,.009,.166,.109),
         (.942,0,.002,.164,.119),(1.009,0,0,.149,.110)], indigo,24)
    for s in (-1,1):
        foot(s)
        x,y,yaw = LEGS[s]
        def leg(a,z):
            cx, cy, w, d = curve([
                (.102,abs(x),y,.037,.043),(.151,abs(x),y,.042,.049),
                (.176,abs(x),y,.071,.070),(.207,abs(x),y,.067,.072),
                (.239,abs(x),y,.062,.066),(.330,.128,y*.93,.069,.083),
                (.393,.119,y*.82,.074,.087),(.466,.115,y*.96-.026,.070,.079),
                (.510,.114,y-.031,.073,.086),(.546,.111,y-.026,.077,.090),
                (.590,.108,y*.72-.012,.076,.090),(.704,.098,y*.35,.085,.098),
                (.81,.089,y*.175,.088,.102),(.925,.074,0,.084,.093)],z)
            # Bunched fabric against the boot, angled tension at the knee.
            h = z + .013*sin(a*2+z*13+s) + .008*cos(a-2*z)
            wrinkle = (.006*cos(h*155+s) + .004*cos(h*93+1.4))*math.exp(-((z-.209)/.070)**2)
            knee = .5+.5*sin(3*a+3*z+s)
            wrinkle += (.012*knee*sin(h*144+s)+.005*cos(h*96))*math.exp(-((z-.486)/.092)**2)
            wrinkle += .0023*sin(7*a+z*6) + .0014*cos(4*a-z*12+s)
            return V((s*cx+(w+wrinkle)*sin(a),cy-(d+wrinkle)*cos(a),z))
        zz = [.113,.139,.159]+[.166+.008*i for i in range(18)]+[
              .32,.348,.395]+[.407+.009*i for i in range(22)]+[.635,.704,.81,.908]
        rows = [[leg(tau*i/30,z) for i in range(30)] for z in zz]
        surface('Engineer trousers',rows,indigo,cap=True)
        for a in [1.46,1.525]:
            tube('Outseam',[leg(s*a,z)+s*X*.0004 for z in zz],.0014,indigo,sides=5,smooth=False)


def tail():
    part('Tail',(0,.118,.877))
    # Dense guard hairs continue into the next ring. Real tails have a
    # terminal dark band and diffuse, rather than painted, transitions.
    path = [(0,0,.104,.872,.049),(.13,.052,.216,.798,.061),
            (.30,.133,.255,.667,.073),(.51,.260,.228,.561,.080),
            (.72,.416,.183,.488,.078),(.89,.491,.128,.389,.063),
            (.975,.504,.107,.321,.031),(1,.503,.105,.305,.007)]
    def locate(t):
        return V(curve(path,t)[:3])
    def frame(t,a):
        x,y,z,r = curve(path,t)
        tangent = (locate(t+.0002)-locate(t-.0002)).normalized()
        u = Y.cross(tangent).normalized()
        v = tangent.cross(u)
        n = u*cos(a)+v*sin(a)
        return V((x,y,z))+n*r,n,tangent
    def band(t):
        return int(10*t+.56)%2==0 or t>.91
    ts = 66
    rings = [[frame(i/ts,tau*j/32)[0] for j in range(32)] for i in range(ts+1)]
    base = surface('Caudal rings',rings,ash,cap=True)
    colors(base,(ash if band(i/ts) else silver for i in range(ts) for _ in range(32)))
    g = Groom()
    for _ in range(12300):
        t, a = uni(.038,1.), rand()*tau
        p,n,d = frame(t,a)
        ring = band(t+uni(-.012,.012)+.007*sin(3*a+12*t))
        m = rng.choice((sable,sable,sable,ash,ash,pewter) if ring else
                       (silver,silver,cream,cream,chalk,pewter,ash))
        g.add(p,n,d,.044,.0011,m,uni(.23,.58))
    g.done('Ringtail brush')


# The white coat is made from shaped front and back panels. Every separate
# pocket, lapel and seam projects onto the same body pattern.
BODY = [
    (.624,.227,.186,.118),(.643,.227,.180,.109),
    (.738,.218,.163,.065),(.842,.203,.143,.023),
    (.917,.183,.139,.002),(1.045,.174,.133,.0),
    (1.14,.18,.134,.0),(1.21,.189,.139,.019),
    (1.308,.201,.144,.052),(1.376,.217,.130,.072),
    (1.42,.199,.111,.072),(1.451,.137,.092,.064),
    (1.465,.091,.085,.057)]


def pattern_point(s, a, z, out=0.):
    w,d,gap = curve(BODY,z)
    hem = sat((.993-z)*3.)
    # Suppress fluting on pockets. Add small compression folds at the waist.
    fold = hem*(.0053*sin(8*a+z*2+s*sin(a))+.0048*cos(4*a-2*z))
    fold += .0028*cos(7*a+z*5)*sat((1.391-z)*7.)
    fold += math.exp(-((z-1.069)/.089)**2) * .0044*sin(75*z+s*.8+4*a)*sin(2*a)
    fold += .0035*sin(84*z+7*a)*math.exp(-((z-1.309)/.098)**2)*math.exp(-((a-1.2)/.46)**2)
    return V((s*(w+out+fold)*sin(a),-(d+out+fold)*cos(a)-.026*hem*max(0.,cos(a)),
              z+hem*.004*sin(3*a+1.2*s*sin(a))))


def front_angle(z):
    w,d,gap = curve(BODY,z)
    return math.asin(gap/w)


def jacket():
    part('Chest',(0,0,.96))
    loft('Neck',[(1.385,0,.0,.083,.068),(1.424,0,-.006,.082,.072),
        (1.491,0,-.011,.077,.088),(1.547,0,.0,.098,.107),
        (1.566,0,.0,.084,.085)],silver,22)
    loft('Knit midlayer',[(.896,0,0,.133,.094),(1.085,0,0,.154,.116),
        (1.211,0,0,.167,.129),(1.308,0,0,.174,.133),
        (1.385,0,0,.174,.113),(1.423,0,0,.118,.094),
        (1.443,0,-.006,.082,.083),(1.463,0,-.009,.09,.090),
        (1.481,0,-.009,.092,.088),(1.492,0,-.009,.086,.084)],jersey,28,1)
    for k in range(3):
        tube('Neck ribbing',[(.089*sin(a),-.009-.087*cos(a),1.466+.009*k-.005*cos(a))
             for a in [i*tau/28 for i in range(28)]],.0025,jersey,cyclic=True,sides=6,steps=2)
    zipline = [(0,-d,z) for d,z in [( .122,1.151),(.130,1.253),(.133,1.304),
                  (.115,1.383),(.094,1.435),(.093,1.451),(.098,1.481)]]
    tube('Quarter zip',zipline,.0055,rubber,sides=8)
    tube('Zipper',[(0,y-.004,z) for x,y,z in zipline],.002,steel,sides=6)
    box('Zipper pull',(0,-.116,1.393),(.011,.007,.027),steel,.0015,(-.21,0.,0.),2)
    levels = [.624,.631]+[.646+.014*i for i in range(58)]+[1.452,1.459,1.465]
    for s in (-1,1):
        sections = []
        for z in levels:
            a = front_angle(z)
            sections.append([pattern_point(s, a+(pi-a)*i/36,z) for i in range(37)])
        surface('Tailored coat',sections,coat,loop=False,thickness=.004)
        for edge in [[row[0] for row in sections], sections[0]]:
            tube('Facing edge',edge,.0026,seam,smooth=False,sides=7)
        for a in (.89,1.66,2.49):
            tube('Panel seam',[pattern_point(s,a,z,.0017) for z in levels],
                  .0013,seam if a>2 else coat,sides=5,smooth=False)
        # Back half-belt.
        surface('Waist strap',[[pattern_point(s,a,z,.009)
                for a in [2.08+i*(pi-2.08)/21 for i in range(22)]]
                for z in (1.01,1.048)],coat,loop=False,thickness=.003)
        p=pattern_point(s,2.27,1.029,.009)
        rod('Belt snap',p,p+V((s,.8,0))*.004,.008,steel,segments=14)
        lapel(s)
        pocket(s)
    for z in (.882,.972,1.064,1.152):
        x = .018
        y = pattern_point(1,.10,z,.006).y
        rod('Button', (x,y,z), (x,y-.004,z),.008,coat,bevel=.0006,segments=16)
        for sign in (1,-1):
            rod('Button thread',(x+sign*.002,y-.0043,z),(x+sign*.002,y-.003,z),
                .0009,seam,segments=6)
    tube('Spinal seam', [pattern_point(1,pi,z,.002) for z in levels],
          .0016,seam,sides=6,smooth=False)
    credential()


def lapel(s):
    path=[(1.13,.015,.055),(1.165,.035,.177),(1.208,.103,.358),
        (1.25,.175,.476),(1.309,.247,.620),(1.365,.306,.785),
        (1.372,.318,.60),(1.402,.347,.88),(1.433,.422,.811),
        (1.452,.61,1.023),(1.463,.736,1.52)]
    rows = []
    for z,a,b in path:
        rows.append([pattern_point(s,a+(b-a)*i/8,z,.008+.012*(1-i/8)**2)
                     for i in range(9)])
    surface('Notched lapel',rows,coat,loop=False,thickness=.004)
    tube('Lapel roll',[r[0] for r in rows],.0033,coat,sides=7,steps=3)
    tube('Lapelled facing',[r[-1] for r in rows],.0015,seam,sides=6,smooth=False)
    # Collar wrapping around the back of the neck.
    arc = [.81+i*(pi-.81)/20 for i in range(21)]
    rows = [[pattern_point(s,a,1.456,.005-h*.18)
             + Z*(h-.018*sat((1.51-a)*1.32)) for a in arc] for h in (-.022,.0,.03)]
    surface('Standing collar',rows,coat,loop=False,thickness=.005)
    tube('Collar seam',rows[-1],.0026,coat,sides=6,smooth=False)


def pouch(s,u,v):
    # The same cloth surface is used to fit the gloved fingertips. A local
    # dip and two tension creases gather at the thumb, inside the opening.
    a = .37 + .92*u
    z = .750 + .188*v + .01*u + .009*(1-v)*(abs(u-.5)*2)**9
    bulge = .007
    if s>0:
        k = u-.319-.355*(1-v)
        bulge = .032+.022*math.exp(-(k/.163)**2)
        bulge += .0052*cos(48*k)*math.exp(-(k/.19)**2)*v**3
        z -= .012*math.exp(-((u-.266)/.118)**2)*v**4
    return pattern_point(s,a,z,.003+bulge*sin(pi*u)**.6*v**1.75)


def pocket(s):
    rows = [[pouch(s,i/40,j/16) for i in range(41)] for j in range(17)]
    surface('Patch pocket',rows,coat,loop=False,thickness=.003)
    tube('Hem piping',rows[-1],.0033,coat,sides=6,smooth=False)
    tube('Pouch seam', [r[0] for r in rows[::-1]]+rows[0][1:]+[r[-1] for r in rows[1:]],
         .0011,seam,sides=5,smooth=False)
    tube('Welt stitch',rows[-2],.0011,seam,sides=5,smooth=False)


def credential():
    # Dipped photo ID and two clipped drafting pens.
    yaw = .50
    frame = Quaternion(Z,yaw)
    pos = V((.108,-.134,1.262))
    def card(name, x,y,z,w,d,h,m,bevel=.001):
        box(name,pos+frame@V((x,y,z)),(w,d,h),m,bevel,frame,2)
    card('Badge',0,0,0,.091,.007,.061,rubber,.003)
    card('Printed card',0,-.004,0,.086,.003,.056,coat)
    card('Band',0,-.006,.021,.085,.001,.012,jersey)
    card('Photo',-.026,-.006,-.003,.023,.001,.029,indigo)
    for i,l in enumerate([.040,.030,.034,.022]):
        card('ID lines',.013,-.006,.009-i*.005,l,.001,.002,indigo,.0001)
    for i in range(19):
        card('Code',-.010+i*.0025,-.006,-.017,.0009+.0003*(i%3),.001,.008,rubber,0)
    card('Badge clip',0,-.006,.034,.013,.007,.024,steel)
    card('ID colour code',-.033,-.007,.021,.013,.001,.006,amber)
    for i in (0,1):
        x = -.139-.014*i
        y = -.107+.011*i
        rod('Pen', (x,y+.011,1.212),(x,y-.004,1.317-i*.016),.0055,indigo if i else amber,segments=12)
        box('Pen clip',(x,y-.014,1.29-i*.016),(.003,.004,.036),steel,.0007,steps=1)
    rows = [[pattern_point(-1,.319+.755*i/12,z,.008)
             for i in range(13)] for z in (1.153,1.196,1.235,1.257)]
    surface('Pen pocket',rows,coat,loop=False,thickness=.003)
    tube('Pen welt',rows[-1],.0024,seam,sides=6,smooth=False)


def sleeve(s, shoulder, elbow, wrist):
    start, bend, end = map(V,(shoulder, elbow, wrist))
    part('ArmL' if s>0 else 'ArmR',start)
    # The sleeve is one continuous tube. Ease the sleeve cap and compress
    # the cloth on the inside of the elbow.
    frames = [
        (-.23,.003),(-.21,.023),(-.17,.046),(-.105,.066),(-.03,.072),
        (.08,.078),(.2,.076),(.4,.069),(.52,.072),(.61,.065),
        (.715,.063),(.8,.069),(.88,.061),(.936,.068),
        (1.,.060),(1.08,.061),(1.17,.068),(1.24,.062),
        (1.31,.065),(1.40,.061),(1.66,.055),(1.76,.05),
        (1.82,.048),(1.89,.047),(1.96,.039),(2.,.038)]
    def bone(t):
        k = .22
        if t < 1-k:
            return start+(bend-start)*t
        if t > 1+k:
            return bend.lerp(end,t-1)
        q = (t-1+k)/(2*k)
        return start.lerp(bend,1-k)*(1-q)**2 + bend*(2*q*(1-q)) + bend.lerp(end,k)*(q*q)
    def cross(t, a, out=0.):
        center = bone(t)
        tangent = (bone(t+.001)-bone(t-.001)).normalized()
        u = (X - tangent*tangent.x).normalized()
        v = tangent.cross(u)
        z = t + .047*cos(2*a-3*t)*sat((t+.03)*6.)
        r = curve(frames,z)[0] + out
        r += .0019*sin(6*a+5*t)+.0011*sin(3*a-5*t)
        r += (.0047*sin(37*z)+.002*cos(4*a-z*24))*math.exp(-((t-.994)*3)**2)
        return center + (u*cos(a)+v*sin(a))*r
    levels = [-.23,-.22,-.2,-.177,-.144,-.11,-.075,-.04,0]+[i/25 for i in range(1,51)]
    rows=[[cross(t,tau*j/26) for j in range(26)] for t in levels]
    surface('Sleeve',rows,coat,cap=True)
    tube('Outer seam',[cross(t,.03 if s>0 else pi,.001) for t in levels],
         .0011,seam,sides=5,smooth=False)
    axis = (end-bend).normalized()
    rod('Sleeve cuff',end-axis*.046,end+axis*.003,.054,coat,.046,.003,28)
    rod('Cuff seam',end-axis*.04,end-axis*.038,.0537,seam,segments=26)
    rod('Knitted cuff',end,end+axis*.019,.039,jersey,.035,.0015,24)
    for t in (.006,.011,.016):
        rod('Ribbing',end+axis*t,end+axis*(t+.0016),.04-.21*t,jersey,segments=22)
    side = (X-axis*axis.x).normalized()*s
    point = end-axis*.022+side*.05
    rod('Cuff snap', point-side*.004,point+side*.003,.008,steel,segments=14)


def signed_power(x,exponent):
    return math.copysign(abs(x)**exponent,x)


def finger(name,controls,breadth,scale=1.):
    """Fit tapered leather panels along the digit through both knuckles.
    The lateral reference fixes the roll as the pad curls over an edge.
    Controls are (center, half breadth, dorsal depth) at the root, first
    knuckle, proximal shaft, hinge, second shaft, hinge, pad and tip.
    """
    profile=[(*p,w*scale,d*scale) for p,w,d in controls]
    # Arc-length spacing avoids kinks where the short distal pad meets
    # the longer phalanges. Cluster stations at each joint for flex folds.
    stations=[0.]
    for i in range(1,len(profile)):
        stations.append(stations[-1]+(controls[i][0]-controls[i-1][0]).length)
    table=[(t,*r) for t,r in zip(stations,profile)]
    def point(t):
        return V(curve(table,t)[:3])
    def section(i,a,out=0.):
        j=min(int(i),len(table)-2)
        t=stations[j]+(i-j)*(stations[j+1]-stations[j])
        p=point(t)
        tangent=(point(t+.0005)-point(t-.0005)).normalized()
        n=tangent.cross(breadth).normalized()
        side=n.cross(tangent)
        w,d=curve(table,t)[3:]
        bend=sum(math.exp(-((i-u)/.48)**2)*cos(13.5*(i-u)) for u in (3.,5.))
        crease=.00052*bend*abs(cos(a))**1.5
        return p+side*((w+out)*signed_power(sin(a),.86))+n*((d+out+crease)*signed_power(cos(a),.824))
    count=12
    levels=[0.,.6,1.,1.5,2.,2.49,2.77,3.,3.23,3.55,4.,4.62,4.8,5.,5.2,5.44,5.7,6.,6.42,6.72,7.]
    rings=[[section(i,tau*j/count) for j in range(count)] for i in levels]
    tip=controls[-1][0]+(controls[-1][0]-controls[-2][0]).normalized()*.0014
    rings.append([tip.lerp(v,.38) for v in rings[-1]])
    obj=surface(name,rings,glove,cap=True)
    def panel(i,j):
        if i>=6. or (i>=5.2 and cos(tau*(j+.5)/count)<.39):
            return rubber
        if cos(tau*(j+.5)/count)<.03 or 2.77<=i<=3.:
            return boot
        return glove
    colors(obj,[panel(i,j) for i in levels for j in range(count)]+[boot,rubber])
    for s in [-1,1]:
        tube('Fourchette',[section(i,s*1.126,.00021) for i in levels[2:-3]],
             .00047,boot,sides=4,smooth=False)
    for i,m in [(3.23,boot),(6.,twine)]:
        tube('Finger binding',[section(i,k*tau/count,.00008) for k in range(-2,3)],
             .00039,m,sides=4,smooth=False)


def wrist(pivot,axis,across):
    # A leather gauntlet overlaps the sweater on both sides of the pivot.
    # The webbing can rotate through +/-10 degrees without breaking contact.
    q=axis.cross(across).normalized()
    u=q.cross(axis)
    def pt(a,t,r):
        return pivot+axis*t+(u*cos(a)+q*sin(a)*.883)*r
    levels=[(-.022,.030),(-.009,.033),(-.004,.033),(.003,.035),
            (.008,.034),(.01,.034),(.018,.036),(.022,.036),(.033,.034)]
    obj=surface('Glove cuff',[[pt(tau*i/24,t,r) for i in range(24)] for t,r in levels],boot,cap=True)
    colors(obj,[m for m in (boot,boot,boot,boot,glove,rubber,rubber,boot) for _ in range(24)])
    for t,r in ((.009,.0343),(.021,.036)):
        tube('Cuff welt',[pt(i*tau/24,t,r) for i in range(24)],.00084,
             glove,cyclic=True,sides=6,smooth=False)
    return pt


def pocket_glove():
    # Tangent across the curved lip of the pocket. Distances below the
    # opening follow the pressed fold rather than a flat plane.
    def at(u,h,d):
        p=pouch(1,u,1+min(0.,h)/.188)
        a=.37+.92*u
        return p+Z*max(h,0.)+V((sin(a),-cos(a),0))*d
    pivot=at(.544,.101,.028)
    elbow=V((.301,-.028,1.158))
    axis=(pivot-elbow).normalized()
    across=V((.69,.724,0))
    sleeve(1,(.201,.009,1.378),elbow,pivot-axis*.014)
    cuff=wrist(pivot,axis,across)
    # Dorsum arcs across the metacarpals. Back panels edge into the
    # protective cuff and taper to four articulated finger stalls.
    shape=[(.113,.555,.163,.028,.021),(.102,.543,.169,.028,.024),
           (.082,.511,.196,.028,.023),(.062,.477,.232,.025,.022),
           (.048,.474,.226,.023,.019),(.038,.484,.218,.021,.017),
           (.028,.488,.215,.023,.015),(.018,.492,.199,.022,.013),
           (.012,.504,.16,.022,.005)]
    def palm(row,a,out=0.):
        h,c,w,n,d=row
        u=c+w*signed_power(sin(a),.845)
        radial=(d+out)*signed_power(cos(a),.83)
        rib=cos(59*(u-.449))*math.exp(-((h-.029)/.018)**2)
        body=at(u,h+.008*sin(a),n+radial+.0017*rib*max(0.,cos(a)))
        throat=cuff(pi*.5-a,.1-h,.032+out)
        return body.lerp(throat,sat((h-.038)/.059))
    hand=surface('Resting palm',[[palm(row,j*tau/32) for j in range(32)] for row in shape],
                 glove,cap=True,sub=1)
    colors(hand,[glove if cos((j+.5)*tau/32)>.296 else boot
                 for _ in shape[:-1] for j in range(32)])
    # Flexible cap over the metacarpals, sewn down at both ends.
    def panel(row,a,extra):
        return palm(row,a,.0023+extra)
    panel_rows=[[panel(row,k*.122,0.) for k in range(-9,10)] for row in shape[3:7]]
    surface('Knuckle reinforcement',panel_rows,boot,loop=False,thickness=.0009,sub=1)
    for row in (3,6):
        for i in range(-6,6):
            tube('Topstitch',[panel(shape[row],(i+t)*.163,.00046) for t in (.1,.42,.76)],
                .00029,twine,sides=4,smooth=False)
    # Palm is visible outside the pocket and the thumb disappears inside.
    finger('Hooked thumb',[
        (at(.416,.049,.02),.011,.01),
        (at(.349,.044,.018),.015,.014),
        (at(.268,.035,.016),.016,.015),
        (at(.231,.026,.009),.014,.013),
        (at(.236,.016,-.005),.012,.012),
        (at(.254,.004,-.016),.012,.011),
        (at(.283,-.013,-.018),.011,.009),
        (at(.299,-.019,-.017),.006,.004)],across)
    for i,(u,h,reach,scale,drift) in enumerate([
            (.34,.019,.047,.975,-.044),(.449,.02,.057,1.,-.015),
            (.552,.023,.05,.958,.003),(.653,.025,.032,.839,.029)]):
        breadth=V((cos(.37+.92*u),sin(.37+.92*u),0))
        finger('Pocket finger '+str(i),[
            (at(u,.043,.019),.009,.009),(at(u,h+.007,.021),.012,.011),
            (at(u+.24*drift,h-.009,.019),.011,.011),
            (at(u+.48*drift,-.014+.006*i,.015),.0114,.0116),
            (at(u+.76*drift,-reach*.58,.012),.0097,.010),
            (at(u+.89*drift,-reach*.775,.011),.0098,.0101),
            (at(u+drift,-reach,.008),.0094,.0084),
            (at(u+drift,-reach-.006,.007),.005,.004)],breadth,scale)


def meter():
    # The right hand holds an insulated EV tester by its rubber side rails.
    origin=V((-.246,-.304,1.195))
    q = Euler((.155,-.13,-.096)).to_quaternion()
    def at(x,y,z):
        return origin+q@V((x,y,z))
    def panel(name,x,y,z,w,d,h,m,b=.001,r=0.):
        box(name,at(x,y,z),(w,d,h),m,b,q@Quaternion(Y,r),2 if b<.006 else 4)
    def dial(name,x,y,z,w,h,m,n=20):
        rod(name,at(x,y,z),at(x,y-h,z),w,m,segments=n)
    panel('Overmould',0,0,0,.105,.055,.198,rubber,.014)
    panel('High voltage insulation',0,-.014,0,.104,.037,.197,amber,.009)
    panel('Sealed fascia',0,-.032,.002,.090,.009,.178,indigo,.004)
    panel('Bezel',0,-.036,.052,.084,.007,.051,rubber,.003)
    panel('Readout',0,-.040,.052,.076,.003,.038,lcd)
    # A resting voltmeter, with a decimal point and V indicator.
    for i in range(4):
        x = -.026+i*.014
        for sign in (-1,1):
            panel('Segment',x,-.042,.052+sign*.012,.008,.001,.0016,rubber,0.)
            for side in (-1,1):
                panel('Segment',x+side*.0047,-.042,.052+sign*.006,.00165,.001,.010,rubber,0.)
    panel('Decimal point',-.005,-.042,.040,.002,.001,.002,rubber,0.)
    for s in (-1,1):
        panel('Volts',.028+s*.0017,-.042,.058,.0013,.001,.008,rubber,0.,s*.39)
    for i in range(4):
        panel('Mode pad',-.03+.020*i,-.039,.016,.015,.006,.007,
              amber if i==0 else rubber,.002)
    for i in range(12):
        a=i*pi/6.
        panel('Index',.028*sin(a),-.037,-.021+.028*cos(a),.0018,.001,.004,coat,.0,a)
    dial('Selector',0,-.036,-.021,.022,.009,rubber,28)
    panel('Knob',0,-.046,-.021,.013,.009,.043,rubber,.003,-.52)
    panel('Dial legend',-.008,-.051,-.007,.002,.001,.006,amber,.0003,-.52)
    for x in (-.035,.035):
        dial('Mounting screw',x,-.036,-.047,.002,.001,steel,10)
    for i in range(3):
        x = -.026+.026*i
        dial('Shroud',x,-.036,-.07,.008,.002,amber if i==2 else rubber)
        dial('Banana jack',x,-.037,-.07,.005,.004,sable,14)
    # Probe leads continue to the docked probes on the back. All pieces
    # travel with the hand so the flexible loops follow the idle motion.
    for i in range(2):
        x=.026*i
        m = amber if i else rubber
        dial('Probe plug', x,-.039,-.07,.006,.015,m,15)
        rod('Strain relief',at(x,-.049,-.068),at(x,-.049,-.094),.006,m,.0035,segments=14)
        tube('Silicone lead',[at(x,-.049,-.091), at(x+.008,-.048,-.139),
            at(.007,-.033,-.193-i*.027),at(-.049-i*.008,.015,-.184-i*.028),
            at(-.062-i*.009,.025,-.119),at(-.042+i*.014,.031,-.071)],
             .0025,m,sides=7,steps=7)
        x=-.042+i*.014
        rod('Probe handle',at(x,.031,-.075),at(x,.031,.046),.0055,rubber,segments=12)
        rod('Probe grip',at(x,.031,.026),at(x,.031,.058),.006,m,segments=12)
        rod('Sleeve',at(x,.031,.058),at(x,.031,.082),.004,m,.002,segments=12)
        rod('Tip',at(x,.031,.082),at(x,.031,.095),.0015,steel,segments=10)
    panel('Holster',-.035,.031,.060,.033,.015,.017,rubber,.004)
    panel('Probe clip',-.035,.031,-.062,.033,.016,.013,rubber,.004)
    # Four oblique fingers wrap the insulated edge. The pads bear against
    # the fascia, with the forefinger above the controls, not on the display.
    rings=[]
    for x,y,z,d,w in [(-.056,.047,-.007,.006,.031),(-.049,.053,-.009,.014,.043),
                      (-.034,.057,-.009,.021,.049),(-.008,.055,-.011,.027,.054),
                      (.016,.054,-.014,.026,.051),(.027,.053,-.015,.024,.043),
                      (.042,.047,-.016,.016,.032),(.049,.045,-.012,.008,.018)]:
        rings.append([at(x,y+d*signed_power(cos(a),.82),z+w*signed_power(sin(a),.81))
                      for a in (i*tau/24 for i in range(24))])
    palm=surface('Meter palm',rings,glove,cap=True,sub=1)
    colors(palm, [boot if 1<=i<=3 and cos((j+.5)*tau/24)>.419 else glove
                  for i in range(len(rings)-1) for j in range(24)])
    for i,(z,reach,bend,scale) in enumerate([
            (.024,.038,.007,.971),(.003,.033,-.002,1.01),
            (-.019,.035,-.006,.942),(-.036,.045,-.011,.812)]):
        k=scale*.0105
        finger('Gripping finger '+str(i),[
            (at(-.025,.056,z+bend-.007),.011,.012),
            (at(-.047,.049,z+bend),.0136,.0146),
            (at(-.059,.03,z+bend+.002),.011,.0115),
            (at(-.054-k,.009,z+bend),.0117,.0119),
            (at(-.054-k,-.011,z+bend*.55),.0101,.0103),
            (at(-.048-k,-.031,z+bend*.28),.0105,.0105),
            (at(-reach-.006,-.036-k*.87,z),.0099,.0093),
            (at(-reach,-.037-k*.84,z),.0056,.0049)],q@Z,scale)
    finger('Opposing thumb',[
         (at(.006,.063,-.036),.023,.021),
         (at(.033,.044,-.022),.021,.02),
         (at(.054,.023,-.002),.017,.016),
         (at(.064,.003,.009),.015,.014),
         (at(.063,-.015,.014),.013,.013),
         (at(.056,-.035,.012),.013,.0125),
         (at(.042,-.046,.005),.011,.0105),
         (at(.034,-.047,.001),.006,.005)],q@-Z)


def arms():
    pivot=V((-.228,-.225,1.140))
    elbow=V((-.287,-.021,1.089))
    axis=(pivot-elbow).normalized()
    sleeve(-1,(-.202,.002,1.378),elbow,pivot-axis*.015)
    part('WristR',pivot)
    wrist(pivot,axis,X)
    meter()
    pocket_glove()


def build():
    palette()
    legs()
    tail()
    jacket()
    arms()
    head()
