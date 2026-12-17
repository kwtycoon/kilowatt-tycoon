"""Antonia's head, built from transverse sections in millimetres.

The shell, eye openings, brow ridges and jaw share a surface. The two lid
poses are sampled on the cornea, so the lashes follow the lens through a
blink. Only the earpiece sits on the left side of the head.
"""
from bisect import bisect_right
from math import cos, exp, pi, sin, sqrt, tau
import numpy as np
import studio as st
from studio import Vector
from surfaces import mapped, uv_map, wrapped_noise

# Height, half width, front and rear of each transverse section. The jaw
# projects forward and tucks under the cheeks, leaving the neck free to turn.
SECTIONS = [
    (1429,  5, -102, -92), (1432, 29, -130, -61), (1441, 53, -147, -19),
    (1456, 77, -158, 27), (1475, 102, -165, 72), (1495, 121, -167, 107),
    (1515, 135, -159, 129), (1540, 144, -151, 148), (1566, 147, -146, 157),
    (1593, 144, -141, 156), (1616, 136, -132, 146), (1637, 123, -115, 129),
    (1656, 102, -91, 104), (1671, 73, -64, 79), (1680, 40, -34, 47),
    (1683, 16, -11, 22), (1683.6, 3, 3, 9)
]
LEVELS = [row[0] for row in SECTIONS]
SIDES = (-1, 1)


def metres(p):
    return Vector(p)*.001


def wire(name, path, sizes, mat, sides=12, steps=3):
    widths = sizes*.001 if isinstance(sizes, (int,float)) else [r*.001 for r in sizes]
    return st.tube(name, [metres(p) for p in path], widths, mat, sides=sides, steps=steps)


def ellipsoid(name, p, axes, mat, rot=(0,0,0), n=24):
    return st.ball(name, metres(p), metres(axes), mat, rot, n, n//2)


def section(z):
    i = min(len(LEVELS)-2, max(0, bisect_right(LEVELS,z)-1))
    a,b,c,d = SECTIONS[max(i-1,0)], SECTIONS[i], SECTIONS[i+1], SECTIONS[min(i+2,len(LEVELS)-1)]
    h = c[0]-b[0]
    u = (z-b[0])/h
    out = []
    for k in (1,2,3):
        left = (c[k]-a[k])*h/(c[0]-a[0])
        right = (d[k]-b[k])*h/(d[0]-b[0])
        out.append(b[k]+u*(left+u*((3.-2.*u)*(c[k]-b[k])+(u-2.)*left+(u-1.)*right)))
    return out


def smile(x):
    return 1471.5 + 13.5*(x/57)**2 + 2.5*(x/57)**3


def relief(x, z):
    # An unbroken arch from the cheek to the mouth, with a short dimple
    # and a small central ridge above the split mandibles.
    def mound(cx, cz, w, h):
        return exp(-((abs(x)-cx)/w)**2-((z-cz)/h)**2)

    return (13*mound(0,1496,48,35) + 7*mound(82,1519,32,22)
            - 6*mound(73,1567,46,22) + 6*mound(78,1605,44,16)
            + 4*mound(0,1542,16,35) - 4*mound(56,1487,9,6)
            - 3*exp(-((z-smile(x))/3)**2 - (x/57)**12))


def front(x, z):
    w,near,far = section(z)
    t = sqrt(max(0.,1.-(x/w)**2))
    return near + (far-near)*.5*(1.-t) - relief(x,z)*t


def shell_finish():
    """A natural matte cuticle, with pores registered to the pigment.

    The atlas wraps at the back. Sample the actual head sections to keep
    the malar patches and tiny pits below the lids. The arc length across
    the cheeks is about twice that of a vertical texel.
    """
    size = 1024
    v,u = (np.mgrid[:size,:size].astype(np.float32)+.5)/size
    z = 1420+272*v
    t = tau*(u-.5)
    angle = np.abs(t)
    rng = np.random.default_rng(713)

    field = wrapped_noise(rng,u,v)
    cloud = .62*field(19,11)+.36*field(53,29)+.21*field(118,68)
    fine = field(313,151)
    grain = rng.standard_normal(z.shape,dtype=np.float32)
    # Irregular rows of fine punctures follow the cheeks round to the temples.
    # A dark centre with a raised rim breaks the broad forehead highlight.
    row = 107*v+.29*field(28,14)+.13*field(120,45)+.72*np.cos(7*t)
    col = 221*u+.25*np.cos(pi*row)+.21*field(56,23)+.15*field(182,71)
    radius = np.hypot(np.sin(pi*col),np.sin(pi*row))
    pores = np.exp(-4.4*radius**2)*np.clip(.86+.18*fine,.12,1.4)
    lip = np.exp(-22*(radius-.59)**2)
    # A few short, faint tangential striations interrupt the finer grain.
    fibres = np.maximum(0.,field(73,289)+.39*fine-1.04)
    cheek = np.exp(-((z-1508-23*(angle-.64)+1.3*cloud)/32)**2-((angle-.91)/.54)**4)
    muzzle = np.exp(-((z-1488)/48)**2-(angle/.69)**4)
    warm = np.exp(-((z-1607)/47)**2-(angle/1.25)**4)
    crown = np.exp(-((z-1666)/53)**2)
    temples = np.exp(-((angle-1.52)/.34)**2-((z-1556)/63)**2)
    # These are sRGB pigment values. Lift the body colour in shadow while
    # keeping the crown matte and the warmth local to the cheeks.
    pigment = np.array([.299,.129,.088],np.float32)
    rgb = (pigment + cheek[:,:,None]*[.195,.105,.033] + muzzle[:,:,None]*[.102,.054,.029]
           + warm[:,:,None]*[.072,.035,.019] - crown[:,:,None]*[.059,.024,.015]
           - temples[:,:,None]*[.033,.012,.008])
    rgb *= (1.+.061*cloud+.042*fine+.038*grain-.226*pores+.039*lip-.047*fibres)[:,:,None]
    # Small groups of freckles, different on each cheek. Leave the forward
    # edge of the muzzle clear so her smile survives the small picker crop.
    for s in SIDES:
        for _ in range(28):
            a = s*rng.uniform(.36,1.08)
            h = rng.uniform(1501,1525)+8*(abs(a)-.67)
            spot = np.exp(-((t-a)/rng.uniform(.005,.015))**2-((z-h)/rng.uniform(.68,1.78))**2)
            rgb *= 1.-rng.uniform(.16,.46)*spot[:,:,None]
    height = .016*grain+.031*fine-.143*pores+.021*lip-.021*fibres
    rough = .743+.032*cloud+.027*grain-.033*cheek+.08*pores+.023*fibres
    return mapped('Chestnut carapace','Carapace',rgb,np.clip(rough,.59,.92),
                  np.roll(height,1,1)-np.roll(height,-1,1),
                  1.52*(np.roll(height,1,0)-np.roll(height,-1,0)))


def shell(c, neck):
    st.part('Jaw',metres(neck))
    n = 152
    levels = [a+(b-a)*j/7 for a,b in zip(LEVELS,LEVELS[1:]) for j in range(7)] + [LEVELS[-1]]
    vertices, uv = [], []
    for z in levels:
        w,near,far = section(z)
        for j in range(n):
            angle = tau*(j/n-.5)
            x = w*sin(angle)
            y = near+.5*(far-near)*(1-cos(angle))-relief(x,z)*max(0.,cos(angle))
            vertices.append(metres((x,y,z)))
            uv.append((j/n,(z-1420)/272))
    obj = st.mesh('Clypeus and crown',vertices,st._strips(n,len(levels)),shell_finish())
    uv_map(obj,uv)
    # Split only the UVs at the back, preserving smooth normals across the join.
    layer = obj.data.uv_layers.active.data
    for j in range(len(levels)-1):
        for i in obj.data.polygons[n*(j+1)-1].loop_indices:
            if layer[i].uv.x < .5:
                layer[i].uv.x = 1.
    # Deform just the lower face. Keeping the whole shell continuous avoids
    # a lighting seam across both cheeks when she speaks.
    articulate(obj)
    jaw(c)
    st.part('Head')
    # The ecdysial seam forks behind the antenna sockets.
    crown = []
    for z in [1613,1626,1643,1650,1662,1671,1680,1683]:
        crown.append((0,front(0,z),z))
    wire('Crown seam',crown,[.25,.55,.8,.95,.9,.84,.69,.24],c.umber,7)
    for s in SIDES:
        path = []
        for j in range(36):
            t = j/35
            z = 1682 - 147*t*t
            w,near,far = section(z)
            a = .07 + 1.68*t**.48
            x = s*w*sin(a)
            y = near+.5*(far-near)*(1-cos(a))-relief(x,z)*max(0.,cos(a))
            path.append((x,y,z))
        wire('Temple suture',path,.88,c.umber,7,1)
    st.loft('Flexible neck',[tuple(.001*v for v in row) for row in [
        (1326,0,0,72,64),(1373,0,0,50,47),(1406,0,-2,41,43),
        (1449,0,-4,44,48),(1470,0,-12,60,65),(1508,0,-4,73,84)
    ]],c.chitin,32,2)


def opening(u):
    """Lower and upper margins from the inner corner to the temple."""
    span = np.maximum(0., np.sin(pi*u))**.80
    line = 1530 + 31*u
    return line - (14+5*u)*span, line + (50-11*u)*span


def lens_finish():
    # Map in the same coordinates as the aperture. The iris stays nearly
    # circular in a front view even as the outer corner wraps round the head.
    v,u = (np.mgrid[:256,:256].astype(np.float32)+.5)/256
    u,v = np.clip((u-.04)/.92,0.,1.), (v-.04)/.92
    low,high = opening(u)
    x,z = 94*u-43, low+(high-low)*v-1560.
    r = np.hypot(x,z)
    a = np.arctan2(z,x)
    def ramp(v, lo, hi):
        t = np.clip((v-lo)/(hi-lo),0.,1.)
        return (t**2*(3-2*t))[:,:,None]
    def blend(b,c,alpha):
        return b + (c-b)*alpha
    # A faceted amber rim, chocolate iris and very dark, round pupil.
    facets = .048*np.cos(2.1*x)*np.cos(2.6*z) + .036*np.sin(3.3*z)
    rim = np.array([.497,.34,.271])*(.89+facets*1.5)[:,:,None]
    rays = .11*np.sin(a*38+np.cos(.57*r))+.081*np.sin(a*92+.27*r)+.063*np.sin(a*139)
    iris = blend(np.array([.375,.18,.081]), np.array([.096,.033,.019]),ramp(r,18.,31.))
    iris *= (1.+rays-.37*np.sin(a))[:,:,None]
    dark = np.array([.013,.004,.006])
    iris = blend(dark,iris,ramp(r,18.,20.))
    iris = blend(iris,dark,ramp(r,28.,31.))
    tint = blend(iris,rim,ramp(r,31.1,32.3))
    tint *= (.48+.52*np.maximum(0.,np.sin(v*pi))**.64)[:,:,None]
    tint *= 1.-.58*ramp(v,.61,1.)
    arc = np.exp(-.00135*r*r)
    return mapped('Amber compound eyes','Ommatidium',tint,.34+.23*(1-arc),
                  .007*x*arc,.007*z*arc)


def cornea(x, z, low, high, u):
    # Keep the edge embedded and the centre proud of the cheek.
    t = (z-low)/(high-low)
    sag = 10.3*max(0.,sin(pi*u))**.68*max(0.,4*t*(1.-t))
    return front(x,z)-1.65-sag


def quad_grid(width, height):
    return [(i,i+1,i+width+1,i+width) for j in range(height-1)
            for i in range(j*width,(j+1)*width-1)]


def eye(s,c,lens):
    # Sample more closely at the corners to keep the cat's-eye taper.
    columns,rows = 52,26
    coords,uv,orbit = [],[],[]
    for i in range(columns+1):
        u = .5-.499*cos(pi*i/columns)
        x = s*(23+94*u)
        low,high = (float(a) for a in opening(u))
        orbit.append((x,u,low,high))
        for k in range(rows+1):
            t = k/rows
            z = low+(high-low)*t
            coords.append(metres((x,cornea(x,z,low,high,u),z)))
            uv.append((.04+.92*u,.04+.92*t))
    obj = st.mesh('Compound eye',coords,quad_grid(rows+1,columns+1),lens)
    uv_map(obj,uv)
    # Both catchlights look towards the same source, including in the shade.
    for dx,dz,r in [(-8,8,3.69),(4,-9,1.08)]:
        patch = []
        for i in range(20):
            t = tau*i/20
            x,z = s*66+dx+r*cos(t),1560+dz+r*1.25*sin(t)
            u = (s*x-23.)/94.
            patch.append(metres((x,cornea(x,z,*opening(u),u)-.48,z)))
        st.mesh('Pin light',patch,[tuple(range(20))],c.glint)
    # A single tapered ridge traces the brow. The higher arch on the
    # radio side is lifted as if she just heard the next job come in.
    path,radii = [],[]
    for i in range(25):
        t = i/24
        x = s*(31+87*t)
        z = 1599 + 1*t + (22+3*s)*sin(pi*t)**.91 + 5*s*(1-t)
        path.append((x,front(x,z)+.7,z))
        radii.append(.57+5.8*sin(pi*t)**.77*(1.37-.69*t))
    wire('Raised brow',path,radii,c.brow,14,2)
    return orbit


def lids(eyes,c):
    """Sweep both lid bands across each lens while keeping the creases fixed.

    Sample a middle pose to limit chord error during linear interpolation.
    Shape keys are stored as offsets until studio assembles the mesh.
    """
    st.part('Lids',(0.,-.119,1.564))
    rows = 14

    def pose(blink):
        bands = []
        for s,orbit in zip(SIDES,eyes):
            for sign in (1,-1):
                strip = []
                for x,u,low,high in orbit:
                    span = sin(pi*u)**.66
                    start = high if sign > 0 else low
                    meet = low+.29*(high-low)
                    margin = start+blink*(meet-start)
                    crease = start+sign*(1.5+(14 if sign>0 else 6)*span)
                    column = []
                    for j in range(rows+1):
                        t = j/rows
                        z = margin+(crease-margin)*t
                        y = cornea(x,z,low,high,u)
                        # Extra clearance at the centre of an unfolded lid.
                        y -= (.78+1.9*span+1.6*blink*span)*(1-t**4)
                        y += 2.52*t**6
                        column.append(metres((x,y,z)))
                    # Continuous upper margin with a pointed outer flick.
                    thickness = (.44+(3.4+2*u)*span if sign>0 else .26+1.1*span)
                    q = column[0]
                    for a,b in ((1.2,-.21),(.88,.78),(.07,1.),(-.44,.46),(-.54,-.24)):
                        column.append(q+metres((0,-b*thickness,sign*a*thickness)))
                    strip.append(column)
                bands.append(strip)
            # A narrow turned extension of the upper margin at the temple.
            # Its tip stays clear of the surface at the closed pose.
            for j in range(15):
                t = j/14
                x = s*(117+14*t)
                z = 1561+11*t-3*t*(1-t)-2.5*blink*t
                p = Vector((x,front(x,z)-1.9*(1-t),z))
                r = (1.-t)*3.15+.08
                bands[-2].append([None]*(rows+1) + [
                    metres(p+Vector((0,-b*r,a*r))) for a,b in
                    ((1.,-.21),(.81,.78),(.0,1.),(-.42,.46),(-.61,-.24))])
        return bands

    open_pose,half,closed = map(pose,(0.,.5,1.))
    for mat, indices in [(c.lid,range(rows+1)), (c.lash,range(rows+1,rows+6))]:
        def points(bands):
            return np.array([col[i] for strip in bands for col in strip
                             if col[indices.start] is not None for i in indices],dtype=np.float32)
        faces,count = [],0
        for band in open_pose:
            size = sum(col[indices.start] is not None for col in band)
            faces += [tuple(j+count for j in face) for face in quad_grid(len(indices),size)]
            count += size*len(indices)
        basis = points(open_pose)
        obj = st.mesh('Blink',basis,faces,mat)
        if mat == c.lid:
            # Unwrap on the extended lid. Projecting its folded rest shape
            # stretches each pore into a streak as the eye closes.
            x,y,z = points(closed).T
            uv_map(obj,np.stack((x+np.sign(x)*.56*y,z),axis=1),'Lay')
        for key,target in [('Pose.1.HalfBlink',half),('Pose.2.Blink',closed)]:
            attr = obj.data.attributes.new(key,'FLOAT_VECTOR','POINT')
            attr.data.foreach_set('vector',(points(target)-basis).ravel())
    st.part('Head')


def articulate(obj, mandible=False):
    """Store neutral-relative displacements on all parts of the lower face.

    The two poses share the same hinge and can be blended with each other.
    Round narrows the corners and pushes the centre of the mouth forward.
    """
    mesh = obj.data
    mesh.transform(obj.matrix_basis)
    obj.matrix_basis.identity()
    pts = np.empty((len(mesh.vertices),3),dtype=np.float32)
    mesh.vertices.foreach_get('co',pts.ravel())
    x,y,z = (1000*pts).T
    def smooth(t):
        u = np.clip(t,0.,1.)
        return u*u*(3.-2.*u)
    # Vanishing influence at the temples, eyes and back of the skull.
    mask = smooth((1513-z)/22)*smooth((-y-44)/68)*smooth((102-np.abs(x))/38)
    lower = smooth((smile(x)-z+2.9)/5.8)
    for name,rounding in [('Pose.1.Speak',False),('Pose.2.Round',True)]:
        if mandible:
            tip = smooth((1457-z)/25)
            dx = np.sign(x)*((-3.+tip) if rounding else (2.4+6.5*tip))
            dy = -3.6 if rounding else 1.35
            dz = -6.5 - 1.85*tip
        else:
            width = 30 if rounding else 56
            aperture = np.exp(-(x/width)**4)
            corner = np.exp(-((np.abs(x)-50)/22)**2)
            dx = mask*x*(-.212 if rounding else .042)*(.44+.56*corner)
            dy = mask*(-4.2 if rounding else 1.5)*(.46+.54*aperture)
            dz = mask*((2.8-11.5*lower)*aperture - (4.8 if rounding else 1.8)*corner)
            dz -= mask*smooth((1461-z)/16)*(1.-aperture)*5.5
        motion = np.broadcast_arrays(dx,dy,dz)
        delta = np.stack(motion,axis=1).astype(np.float32)*.001
        mesh.attributes.new(name,'FLOAT_VECTOR','POINT').data.foreach_set('vector',delta.ravel())


def jaw(c):
    # The dark recess follows the curved shell even at full articulation.
    surface = []
    for j in range(65):
        t = j/32-1
        x = t*57
        for k in range(9):
            v = k/4.-1
            z = smile(x) + (1.06+2.01*(1.-t*t))*v
            # Bridge the little groove in the shell. Following its steep
            # outer lip would catch a bright line of sky at grazing angles.
            w,_,_ = section(z)
            groove = 3*exp(-((z-smile(x))/3)**2-t**12)*sqrt(1.-(x/w)**2)
            surface.append(metres((x,front(x,z)-groove-.23-.51*v*v,z)))
    mouth = st.mesh('Smile',surface,quad_grid(9,65),c.mouth)
    if mouth.data.polygons[0].normal.y > 0:
        mouth.data.flip_normals()
    articulate(mouth)
    for s in SIDES:
        x,z = 56*s,smile(56*s)
        side = [(x+s*dx,z+dz) for dx,dz in [(-4,2),(0,1),(3,-1),(6,-4)]]
        articulate(wire('Dimple',[(a,front(a,b),b) for a,b in side],[.42,1.96,1.54,.24],c.umber,9))
        x,z = 15*s,1502
        articulate(ellipsoid('Sensory pit',(x,front(x,z),z),(3.6,1.47,1.56),c.umber,(0,-.18*s,.21*s),16))
        x,z = 54*s,1457
        y = front(x,z)
        articulate(ellipsoid('Mandible socket',(x,y+2,z),(13,10,12),c.umber,(0,0,s*.55)),True)
        points = [(x,y+5,z+1),(52*s,y-5,z-2),(48*s,y-16,z-9),(40*s,y-24,z-16),
                  (31*s,y-30,z-22),(24*s,y-33,z-24)]
        articulate(wire('Short curved mandible',points,[6.8,10.5,8.4,6.1,3.45,.32],c.copper,18,6),True)


def antenna(s,c):
    start = Vector((s*62,-64,1659))
    high = Vector((s*(134+6*s),-99+14*s,1785+9*s))
    end = Vector((s*(234+12*s),-157-26*s,1693+40*s))
    ellipsoid('Scape socket',start,(18,17,14),c.umber,(.19,.38*s,0))
    st.part('AntennaL' if s>0 else 'AntennaR',metres(start))
    ellipsoid('Scape saddle',start+Vector((s*2,-1,6)),(16,14,12),c.copper)
    wire('Scape',[start,(s*81,-78,1702),(s*106,-90,1752+5*s),high],
         [11.4,9.1,8.2,8.9],c.chitin,16,7)
    ellipsoid('Pedicel',high,(10.3,10.4,10.2),c.umber)
    mid = high.lerp(end,.5)+Vector((4*s,-5,11))
    def at(t):
        return high.lerp(end,t)+(mid-high.lerp(end,.5))*(4*t*(1-t))
    for j,(a,b) in enumerate([(0,.32),(.32,.58),(.58,.78),(.78,1.)]):
        r = 10-j*.92
        size = [r*.82,r,r*.94,r*.79] if j!=3 else [6.2,6.8,4.82,.68]
        wire('Sensitive flagellum',[at(a+(b-a)*t) for t in (0,.13,.56,1.)],
             size,c.tip if j==3 else c.chitin,16,4)
        if j:
            ellipsoid('Flexure',at(a),(r*.86,)*3,c.umber,n=16)
    st.part('Head')


def radio(h,c):
    # An oval wireless receiver follows the curve of her left temple.
    f = h.local((140,-39,1550),(0,-.23,1.19))
    for y,w,d,r,m in [(5,43,18,49,c.umber),(-6,41,12,47,c.frame),(-12,39,10,45,c.navy)]:
        ellipsoid('Radio cushion',f.at((0,y,0)),(w,d,r),m,f.q,36)
    f.local((1,-22,4),(0,-.57,0)).box('Push to talk',(0,0,0),(29,6,7),c.ochre,2.4)
    for a in (.53,2.58,4.69):
        f.screw((28*cos(a),-18.2,34*sin(a)),c,3.)
    f.cyl('Boom anchor',(-14,-9,-27),(-15,-23,-29),8,c.alloy,bevel=1.6)
    wire('Boom mic',[f.at((-15,-22,-29)),(156,-91,1495),(133,-133,1477),
                     (109,-156,1465),(85,-174,1461)],4.75,c.frame,12,6)
    ellipsoid('Microphone ferrule',(89,-172,1462),(10,7,7),c.alloy,(0,-.15,.55))
    ellipsoid('Foam windscreen',(79,-178,1460),(13,10,10),c.boot,(0,-.15,.55))


def build(frame,c,neck):
    st.part('Head',metres(neck))
    shell(c,neck)
    iris = lens_finish()
    eyes = [eye(s,c,iris) for s in SIDES]
    lids(eyes,c)
    for s in SIDES:
        antenna(s,c)
    radio(frame,c)
