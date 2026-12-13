"""Antonia's work clothes, including the stopwatch on her coverall zip.

Measurements are in millimetres. Trims are sampled on the same curved
panels as the tailoring so the silhouette holds through a full rotation.
"""
from math import sin, cos, tau, pi, exp
import numpy as np
from bisect import bisect_right
import studio as st
from studio import Vector
from surfaces import mapped, uv_map, wrapped_noise


def sample(rows, z):
    """Cubic interpolation of a garment section at a given height."""
    i = min(len(rows)-2, max(0, bisect_right(rows,(z,float("inf")))-1))
    a,b,c,d = rows[max(0,i-1)], rows[i], rows[i+1], rows[min(len(rows)-1,i+2)]
    h = c[0]-b[0]
    u = (z-b[0])/h
    values = []
    for k in range(1,len(b)):
        da = h*(c[k]-a[k])/(c[0]-a[0])
        db = h*(d[k]-b[k])/(d[0]-b[0])
        values.append(b[k]+u*(da+u*((3.-2.*u)*(c[k]-b[k])+(u-2.)*da+(u-1.)*db)))
    return values


def panel(f, name, rows, material, depth=0, sub=0):
    """A curved rectangular patch laid on a sleeve, pocket or lapel."""
    n = len(rows[0])
    points = [f.world(p) for row in rows for p in row]
    faces = [(i,i+1,i+1+n,i+n) for j in range(len(rows)-1) for i in range(n*j,n*j+n-1)]
    obj = st.mesh(name, points, faces, material, sub=sub)
    if depth:
        thick = obj.modifiers.new('Turned cloth', 'SOLIDIFY')
        thick.thickness = .001*depth
        thick.offset = 0.
    return obj


def stitch(f, path, mat, radius=.76, spacing=6.8):
    """Lockstitch along a polyline with a continuous thread pitch."""
    # Each short length of thread pinches back down to the cloth at both
    # ends. Batch an entire seam together, rather than a cylinder per stitch.
    vertices,faces = [],[]
    carry = 0.
    for a,b in zip(path,path[1:]):
        a,b = Vector(a),Vector(b)
        length = (b-a).length
        direction = (b-a).normalized()
        while carry < length:
            p = a+direction*carry
            midpoint = p+direction*(.31*spacing)
            u = direction.orthogonal().normalized()*radius
            v = direction.cross(u)
            n = len(vertices)
            vertices.extend(f.world(midpoint+d) for d in (u,v,-u,-v))
            vertices.extend((f.world(p),f.world(p+direction*(.62*spacing))))
            for i in range(4):
                x,y = n+i,n+(i+1)%4
                faces.extend(((x,y,n+5),(y,x,n+4)))
            carry += spacing
        carry -= length
    if vertices:
        st.mesh('Topstitch',vertices,faces,mat)


def dial(f, c):
    # The timer hangs just ahead of the zipper. Its large dial shows 14
    # minutes on a 60-minute scale, the first 20-minute job after the perk.
    for y,r,d,m in [(13,38,16,c.brass),(6,42,14,c.ochre),(-7,39,4,c.brass),
                    (-11,35,2,c.dark),(-13,33.8,1.4,c.ivory)]:
        f.cyl('Stopwatch case',(0,y,0),(0,y-d,0),r,m,n=56,bevel=min(2.5,d*.25))
    for j in range(60):
        big = j%5==0
        tick = f.local((0,-14.6,0),(0,tau*j/60,0))
        tick.box('Timer index',(0,0,28.7 if big else 30.1),(1.8 if big else .69,.48,6.8 if big else 3.6),c.frame)
    for x,z,label in [(0,19,'60'),(19,0,'15'),(0,-19,'30'),(-19,0,'45')]:
        f.label(label,(x,-14.93,z),8.6,c.frame)
    f.local((0,-15.4,0),(0,14*tau/60,0)).plate(
        'Minute hand',[(-1.5,-6),(-1.25,12),(0,27),(1.25,12),(1.5,-6)],-.4,.35,c.frame)
    st.part('SecondHand',f.world((0,-16.6,0)))
    f.box('Sweep second',(0,-16.6,10),(1.25,.7,37),c.red)
    st.part('Chest')
    f.cyl('Hand rivet',(0,-14,0),(0,-18,0),3.4,c.brass,n=18,bevel=.5)
    f.cyl('Timer stem',(0,3,38),(0,3,49),5,c.brass)
    f.cyl('Crown',(0,3,46),(0,3,53),9,c.ochre,bevel=1)
    for j in range(12):
        a = tau*j/12
        f.cyl('Knurl',(9*sin(a),3+9*cos(a),47),(9*sin(a),3+9*cos(a),52),.56,c.brass,n=6)
    f.wire('Bail',[(-11,3,38),(-14,3,49),(-11,3,59),(0,3,64),
                   (11,3,59),(14,3,49),(11,3,38)],2.4,c.brass)


# z, centre y, half width, half depth and half angle of the open jacket.
JACKET = [
    (1015,0,148,112,.54),(1048,1,147,110,.54),(1067,0,153,115,.52),
    (1087,0,151,112,.50),(1110,-2,158,116,.48),(1160,-9,168,124,.45),
    (1210,-17,185,138,.41),(1252,-14,193,135,.38),(1300,-4,203,114,.35),
    (1343,1,203,101,.33),(1363,2,182,95,.38),(1382,0,114,86,.47),
    (1390,0,76,70,.48)
]


def tailored(z, a, extra=0):
    y,w,d,_ = sample(JACKET,z)
    fold = (1.7*sin(7*a+.043*z)+.92*cos(13*a-.05*z)+1.1*sin(3*a-.095*z))
    fold *= min(1.,max(0.,(z-1046)/25))
    return ((w+fold+extra)*sin(a), y-(d+fold+extra)*cos(a), z+2.4*sin(3*a+z*.026))


def flap(f,c,s):
    # Box-pleated patch pockets with a pitched flap and a metal snap.
    def at(u,z,thickness):
        a = s*(.51+.6*u)
        return tailored(z+u*4,a,thickness)
    for bottom,top,offset,m in [(1152,1268,4,c.red),(1230,1272,10,c.edge),(1234,1273,12,c.red)]:
        def point(t,u):
            drop = 13*(1-abs(2*u-1)) if bottom>1200 else 2
            return at(u,(bottom-drop)*(1.-t)+top*t,
                      offset+2*sin(pi*u)+1.92*sin(pi*t))
        panel(f,'Bellows pocket',[[point(j/7,i/10) for i in range(11)] for j in range(8)],m,4)
        if m == c.red:
            for u in (.04,.96):
                stitch(f,[Vector(point(j/10,u))+Vector((s*1.4,-1.85,0)) for j in range(11)],c.seam,.63)
            stitch(f,[Vector(point(.07,i/15))+Vector((s*1.5,-1.86,0)) for i in range(16)],c.seam,.64)
    stud = f.local(at(.5,1240,15),(0,0,s*.63))
    stud.cyl('Pocket snap',(0,4,0),(0,-5,0),8,c.brass,bevel=1.5)
    stud.cyl('Cap',(0,-3,0),(0,-6,0),6,c.nickel,bevel=1.4)


def chest(f,c):
    # Navy coveralls, visible down the middle of the open jacket.
    st.loft('Coveralls',[(z*.001,0,y*.001,w*.001,d*.001) for z,y,w,d in [
        (895,0,112,81),(948,0,126,94),(985,0,134,104),(1019,0,138,100),
        (1045,0,130,94),(1072,0,142,105),(1098,0,134,97),(1137,-6,143,105),
        (1202,-14,171,126),(1244,-12,173,124),(1282,-6,180,110),
        (1334,0,167,92),(1375,0,93,76),(1385,0,65,65)
    ]],c.navy,36,1)
    st.loft('Knit neck',[(z*.001,0,0,w*.001,d*.001) for z,w,d in [
        (1343,80,77),(1363,74,72),(1389,62,57),(1405,61,56),
        (1410,60,55),(1410,50,43),(1368,47,41)
    ]],c.navy,36,1)
    for z in (1388,1394,1400):
        f.wire('Rib knit',[(61.8*sin(i*tau/40),-56.5*cos(i*tau/40),z) for i in range(41)],
               .87,c.denim,n=6,steps=1)
    zipline = [(0,y,z) for y,z in [(-99,955),(-104,993),(-99,1049),(-104,1076),
        (-102,1100),(-114,1140),(-136,1197),(-136,1241),(-120,1284),(-96,1331),(-82,1365)]]
    f.wire('Coverall zip',zipline,4.8,c.denim)
    f.wire('Slider track',[(x,y-4.1,z) for x,y,z in zipline],1.5,c.alloy)
    f.box('Zip pull',(0,-96,1356),(15,6,28),c.alloy,2)
    f.box('Tab cutout',(0,-99,1354),(9,1.5,13),c.navy,1)
    f.wire('Timer clip',[(0,-113,1307),(0,-138,1290),(0,-153,1264),
                          (0,-159,1252),(0,-143,1246),(0,-126,1264)],3.6,c.brass)
    dial(f.local((0,-156,1190)),c)

    # Bands of cloth wrap continuously across the back between the two
    # free edges of the jacket. The lower band is gathered under the ribs.
    for lo,hi,n,m,offset in [(1015,1049,7,c.edge,1.8),(1046,1390,51,c.red,0.)]:
        rows = []
        for j in range(n):
            z = lo+(hi-lo)*j/(n-1)
            a = sample(JACKET,z)[-1]
            rows.append([tailored(z,a+(tau-2*a)*i/68,offset) for i in range(69)])
        panel(f,'Pit jacket',rows,m,5)
    for z in (1018,1046,1052):
        a = sample(JACKET,z)[-1]
        f.wire('Waistband piping',[tailored(z,a+(tau-2*a)*i/64,4.2) for i in range(65)],
               1.6,c.red if z!=1052 else c.edge,n=7,steps=1)
    for j in range(86):
        a = .55+(tau-1.1)*j/85
        f.wire('Knitted hem',[tailored(z,a,4.3) for z in (1021,1030,1044)],.94,c.red,n=6,steps=1)
    for s in (-1,1):
        def at(z,theta=0,lift=0):
            return tailored(z,s*(sample(JACKET,z)[-1]+theta),lift)
        edge = [at(z,0,2) for z in range(1015,1377,7)]
        f.wire('Zip tape',edge,6.8,c.edge,n=9,steps=1)
        f.wire('Brass track',[at(z,-.022,7) for z in range(1015,1377,7)],2.3,c.brass,n=7,steps=1)
        for z in range(1020,1374,6):
            f.local(at(z,-.018,7),(0,0,s*.27)).box('Zip tooth',(0,0,0),(7.8,4,3.8),c.brass,.65,1)
        stitch(f,[at(z,.076,3.3) for z in range(1019,1366,9)],c.seam,radius=.71)
        stitch(f,[tailored(z,s*1.29,3.2) for z in range(1058,1280,8)],c.edge,radius=.83)
        f.wire('Welt pocket',[tailored(z,s*(.66+.0033*(z-1065)),5) for z in range(1065,1142,9)],4.55,c.edge)
        flap(f,c,s)

    # Stand collar tipped back behind the neck, open under the chin.
    def collar(a,t):
        return ((108+6*t)*sin(a),4-(94+7*t)*cos(a),1350+22*sin(a)**2+12*(1-cos(a))+44*t)
    panel(f,'Raised collar',[[collar(.51+(tau-1.02)*i/48,j/6) for i in range(49)]
                              for j in range(7)],c.red,8)
    f.wire('Collar binding',[collar(.51+(tau-1.02)*i/48,1.) for i in range(49)],4.5,c.edge)
    for s in (-1,1):
        f.wire('Collar point',[collar(.51*s,j/5) for j in range(6)],4.3,c.edge)
    f.wire('Yoke seam',[tailored(1284+9*cos(tau*i/32),pi+1.22*(i/16-1),3.2)
                         for i in range(33)],2,c.edge)


def trousers(f,c,legs):
    # Join both leg tubes along the inseam. From there a single belt line
    # carries the hip weights across the waist with no overlapping shells.
    hip = [(800,3,185,114),(826,5,184,117),(858,5,182,119),
           (897,2,175,118),(933,0,162,114),(949,0,155,111),
           (987,0,142,106),(1006,0,135,96)]
    def waist(z,a,lift=0.):
        y,w,d = sample(hip,z)
        def signed(u):
            return u*max(.0001,abs(u))**-.13
        fold = lift+1.65*cos(5*a+.087*z)+.97*sin(9*a-.13*z)
        return ((w+fold)*signed(sin(a)),y-(d+fold)*signed(cos(a)),z)

    verts, faces = [], []
    def vertex(p):
        verts.append(f.world(p))
        return len(verts)-1
    def strip(first,second):
        for j in range(len(first)):
            i = j-1
            faces.append((first[i],first[j],second[j],second[i]))
    rings = [[vertex(waist(z,i*tau/48)) for i in range(48)] for z,*_ in hip]
    for a,b in zip(rings,rings[1:]):
        strip(a,b)
    faces.append(tuple(rings[-1]))
    # The two thighs share the same seven vertices from the back to the fly.
    seam = [vertex((0,y,z)) for y,z in [(106,775),(70,757),(30,749),
            (-9,744),(-43,748),(-74,756),(-97,774)]]
    for s,rows in legs.items():
        prev = None
        for row in rows:
            ids = [vertex(p) for p in row]
            if prev is None:
                faces.append(tuple(ids))
            else:
                strip(prev,ids)
            prev = ids
        end = [rings[0][s*(i+4)%48] for i in range(21)]+seam+[rings[0][s*i%48] for i in range(4)]
        strip(prev,end)
    st.mesh('Cargo coveralls',verts,faces,c.denim,sub=1)
    fly = [waist(z,0.,.28) for z in range(816,950,9)]
    f.wire('Covered fly',fly,1.46,c.navy,n=7,steps=1)
    stitch(f,[waist(z,.013+.097*min(1.,(z-817)/37),1.36)
              for z in range(817,942,7)],c.thread,.58)
    st.loft('Tool belt',[(z*.001,0,0,w*.001,d*.001) for z,w,d in [
        (940,156,111),(943,163,120),(950,161,117),(983,152,112),
        (989,147,107),(990,136,101)
    ]],c.hide,48,1,.86)
    f.box('Belt buckle',(0,-119,965),(81,14,48),c.brass,5)
    f.box('Buckle window',(0,-126,965),(64,3,33),c.hide,3)
    f.box('Buckle pin',(-19,-130,965),(38,5,6),c.alloy,2)
    for s in (-1,1):
        for x,y,turn in [(84,-106,.36),(156,4,1.57),(79,107,2.79)]:
            loop = f.local((s*x,y,965),(0,s*-.11,turn*s))
            loop.box('Belt loop',(0,1,0),(20,13,61),c.navy,3.1)
            for h in (-25,25):
                loop.box('Bar tack',(0,-5.6,h),(16,1.6,2.4),c.thread)
        def back(u,t,lift):
            z = 825+94*t-11*(1.-t)*(1.-abs(u))
            return waist(z,s*(pi-.49-.337*u),lift)
        panel(f,'Rear pocket',[[back(i/8,j/9,3.) for i in range(-8,9)]
                                for j in range(10)],c.navy,6.)
        f.wire('Pocket binding',[back(i/9,.973,6.) for i in range(-9,10)],3.4,c.denim,n=8,steps=1)
        for edge in (-1,1):
            stitch(f,[back(.874*edge,j/12,6.24) for j in range(1,12)],c.thread,.65)
        stitch(f,[back(i/9,.077,6.24) for i in range(-8,9)],c.thread,.65)
        if s>0:
            f.local(back(.92,.8,6.5),(0,0,-.56)).box('Red tab',(0,0,0),(11,5,21),c.red,1.5)


def leg(f,c,s,ankle,knee):
    # Wide at the boot cuff. Gather around the knee and heel. The rear leg
    # has a shallower crease and fewer compression folds above the ankle.
    dx,dy,_ = ankle
    ky = knee.y
    sections = [
        (144,dx,dy,50,51,0),(168,dx,dy,52,56,2),
        (189,dx,dy,53,56,2),(198,dx,dy,62,60,6),
        (208,dx,dy,70,67,10),(222,dx,dy-1,69,69,15),
        (239,dx-s*4,dy-5,58,60,16),(254,dx-s*4,dy-7,66,65,11),
        (270,dx-s*7,dy-10,58,61,7),(307,dx-s*9,dy-14,62,61,7),
        (363,s*174,.38*dy+.62*ky,67,70,13),
        (407,s*169,ky+16,63,62,9),(423,s*167,ky+8,60,63,14),
        (440,s*165,ky+6,65,68,17),(453,s*163,ky,65,65,13),
        (471,s*162,ky,61,64,4),(489,s*157,ky+1,65,70,-6),
        (507,s*155,ky+6,70,67,-12),(523,s*151,ky+12,64,66,-17),
        (542,s*149,ky*.85,70,69,-21),(559,s*144,ky*.79,71,76,-12),
        (648,s*124,ky*.51,79,86,-3),(697,s*109,ky*.30,88,96,4),
        (728,s*98,ky*.19,94,104,6)
    ]
    def position(row,a,lift=0):
        z,x,y,w,d,fold = row
        u,v = sin(a), -cos(a)
        drape = lift + 1.4*cos(6*a+.025*z)+1.76*sin(3*a-.047*z)
        return (x+s*u*(w+drape),y+v*(d+drape),
                z+fold*(.74*u-.43*v+.25*sin(3*a+z*.02)))
    rows = [[position(row,tau*i/32) for i in range(32)] for row in sections]
    for a in (1.46,1.55):
        f.wire('Felled seam',[position(row,a,.22) for row in sections[4:]],1.46,c.navy,n=7,steps=2)
    def patch(name,lo,hi,angle,span,extra,m):
        def point(u,t,lift=extra):
            a = angle + span*(u-.5)
            row = [lo+(hi-lo)*t]
            row.extend(sample(sections,row[0]))
            return position(row,a,lift+1.74*sin(pi*t))
        panel(f,name,[[point(i/10,j/14) for i in range(11)] for j in range(15)],m,3.8)
        # The sides of a bellows pocket fold back into the trouser leg.
        # Close the upper edge too so the flap joins the leg from above.
        rim = [(i/10,0.) for i in range(11)]+[(1.,j/14) for j in range(1,15)]
        rim += [(1.-i/10,1.) for i in range(1,11)]+[(0.,1.-j/14) for j in range(1,15)]
        panel(f,'Gusset',[[point(u,t,d) for u,t in rim] for d in (-3.,extra)],m)
        for h in (.045,.952):
            stitch(f,[Vector(point(i/12,h))+Vector((s*sin(angle),-cos(angle),0))*2.2
                      for i in range(13)],c.thread,.49,6.)
        for u in (.038,.962):
            a = angle+span*(u-.5)
            stitch(f,[Vector(point(u,j/14))+Vector((s*sin(a),-cos(a),0))*2.1
                      for j in range(15)],c.thread,.58,6.)
    patch('Knee reinforcement',420,535,.0,1.91,3.6,c.navy)
    patch('Map pocket',572,716,1.05,1.41,9,c.navy)
    patch('Folded pocket lid',679,723,1.05,1.47,15,c.denim)
    for angle in (.63,1.47):
        p = position([693,*sample(sections,693)],angle,17)
        tab = f.local(p,(0,0,s*angle))
        tab.cyl('Pocket popper',(0,3,0),(0,-3,0),5.9,c.frame,n=16,bevel=1.4)
    return rows


def toe_finish():
    """One atlas with independent wear for the two safety toes.

    The toe rolls under at the bottom, receives dust from the ground, and
    bears the deepest cuts across the high forward edge of the leather.
    """
    v,u = (np.mgrid[:512,:512].astype(np.float32)+.5)/512
    rng = np.random.default_rng(413)
    field = wrapped_noise(rng,u,v)
    x,y = 2*u-1, (v*2)%1
    grain = rng.standard_normal(u.shape,dtype=np.float32)
    pebble = field(109,97)
    speckle = .56*grain+.44*pebble
    wax = .37*field(9,9)+.35*field(24,22)+.22*field(57,62)
    wear = np.exp(-((y-.474+.052*x*x)/.198)**2-(x/.68)**4)
    old = np.maximum(0.,.46*field(13,9)+.52*field(49,37)+.66*pebble+.38*grain-.88)
    peel = np.clip(wear*old,0.,.93)
    dust = np.clip(1.-2.7*y+.12*wax+.13*speckle,0.,1.)
    scratches = np.zeros_like(x)
    for _ in range(37):
        # Taper the width and break up the paint along the scratch.
        cx,cy = rng.uniform(-.62,.62),rng.uniform(.31,.63)
        q = rng.uniform(-1.1,1.1)
        dx,dy = x-cx, y-cy
        along = (dx*cos(q)+dy*sin(q))/rng.uniform(.024,.088)
        across = (dy*cos(q)-dx*sin(q)+.003*wax)/rng.uniform(.0024,.008)
        scratches += np.exp(-along**2-across**2)*np.maximum(0.,.73+.31*speckle)
    cuts = np.minimum(1.,scratches*wear)
    scuff = np.clip(.095*wear+.57*cuts+.59*peel+.35*dust,0.,1.)
    base = np.array([.157,.191,.234],np.float32)
    raw = np.array([.656,.481,.314],np.float32)
    rgb = (base + scuff[:,:,None]*(raw-base)) * (1.+.086*wax+.046*speckle)[:,:,None]
    relief = .032*grain+.051*pebble+.038*wax-.177*cuts-.13*peel
    rough = .686+.039*wax+.025*grain+.173*scuff
    return mapped('Abraded safety toe','Toecap',rgb,np.clip(rough,.52,.94),
                  np.roll(relief,1,1)-np.roll(relief,-1,1),
                  np.roll(relief,1,0)-np.roll(relief,-1,0))


# Boot section number, elevation, front, heel, half width, roundness.
# Section numbers follow the surface distance up the front of the boot.
# This keeps fine control of the curve across the nearly horizontal vamp.
LAST = [
    (0,37,-199,85,69,.62),(1,48,-203,86,70,.62),
    (2,62,-201,84,68,.65),(3,75,-197,81,66,.68),
    (4,86,-188,79,65,.72),(5,94,-173,77,64,.78),
    (6,99,-155,75,63,.82),(7,102,-134,73,62,.86),
    (8,106,-116,72,61,.9),(9,116,-99,71,59,.94),
    (10,132,-84,72,57,.97),(11,150,-75,74,57,.99),
    (12,169,-72,75,59,1.),(13,188,-71,75,61,1.),
    (14,201,-69,73,57,1.)
]


def boot(f,c,s):
    def point(t,a):
        z,front,heel,w,power = sample(LAST,t)
        def curved(u):
            return u*max(abs(u),.0001)**(power-1.)
        u,v = curved(sin(a)),curved(cos(a))
        # Wider across the ball, a little extra room for the big toe.
        foot = max(0.,1.-t/10)
        x = w*u*(1.+.068*v*foot)-s*4*v*v*foot
        y = (front+heel)/2.-v*(heel-front)/2.
        # The leather folds along the instep, above the rigid toe.
        crease = exp(-((t-9.35)/1.78)**2)*max(0.,cos(a))
        ripple = .63*sin(4.3*t-1.6*s*u+.6*cos(3*a))*crease
        return Vector((x+u*ripple,y-.74*v*ripple,z+ripple))

    def normal(t,a):
        da = point(t,a+.003)-point(t,a-.003)
        dt = point(t+.003,a)-point(t-.003,a)
        return da.cross(dt).normalized()

    def at(t,a,lift=0):
        return point(t,a)+normal(t,a)*lift

    # One continuous, sealed mesh from the welt to the collar. As the toe
    # recedes, its material boundary sweeps back over the top of the foot.
    def edge(t):
        return sample([(0,1.15),(3,1.12),(5,1.036),(6,.919),
                       (6.67,.743),(7,.51),(8,.586),(10,.93),(14,1.06)],t)[0]
    def arc(t,i):
        a = edge(t)
        return a*i/12 if abs(i)<=12 else (1 if i>0 else -1)*(a+(pi-a)*(abs(i)-12)/24)
    vertices,uv = [],[]
    n = 72
    for j in range(43):
        t = j/3.
        for i in range(-36,36):
            a = arc(t,i)
            raised = 1.24*min(1.,max(0.,(7.-t)*3.))*min(1,max(0,12-abs(i)))
            p = at(t,a,raised) if raised else point(t,a)
            vertices.append(f.world(p))
            uv.append((.5+a/2.6,(.5 if s>0 else 0.)+.5*(t+.31)/7.62))
    upper = st.mesh('Lace-up work boot',vertices,st._strips(n,43),c.uppers)
    upper.data.materials.append(c.toe)
    for j in range(21):
        for i in range(24,48):
            upper.data.polygons[j*n+i].material_index = 1
    uv_map(upper,uv)

    def toe_border(inset,lift):
        path = []
        for side in (-1,1):
            flank = [at(i/3.,side*(edge(i/3.)-inset),lift) for i in range(3,21)]
            if side < 0:
                path += flank
                path += [at(7.-inset*3.2,(edge(7)-inset)*j/12,lift) for j in range(-12,13)]
            else:
                path += flank[::-1]
        return path
    f.wire('Toe roll',toe_border(0.,.55),1.5,c.quarter,n=8,steps=2)
    stitch(f,toe_border(.068,1.56),c.welt,.8,6.2)

    def band(z,lift):
        ring = []
        for j in range(72):
            a = tau*j/72
            p = at(.66,a,lift)
            p.z = z+2.8*cos(a)**8
            ring.append(p)
        return ring
    # A tan welt with a dark rubber return. Stitch through the upper lip.
    welt = [band(z,lift) for z,lift in [(32,-6),(35,1),(37,4.8),(41,5.2),
                                      (48,5.3),(51,4.8),(52,2.4),(50,-2)]]
    st.mesh('Leather welt',[f.world(p) for row in welt for p in row],
            st._strips(72,len(welt)),c.welt)
    rim = band(37,4)
    f.wire('Sole rand',rim+rim[:1],2.65,c.boot,n=8,steps=2)
    rubber = [band(z,d) for z,d in [(27,-8),(31,1.7),(34,3.2),(38,2)]]
    st.mesh('Rubber midsole',[f.world(p) for row in rubber for p in row],
            st._strips(72,len(rubber)),c.boot)
    seam = band(51.6,3.6)
    stitch(f,seam+seam[:1],c.hide,.89,7.2)

    # Two pieces of thicker hide support the ankle. Their leading seams
    # turn down at the instep and meet the welt just behind the toecap.
    for sign in (-1,1):
        def quarter(t,u,r=1.92):
            a = .344+u*(pi-.344)
            start = sample([(.344,7.92),(.74,7.72),(.96,7.06),(1.13,5.2),
                            (1.28,1.53),(1.41,.62),(pi,.5)],a)[0]
            return at(start+(13.4-start)*t,sign*a,r)
        panel(f,'Quarter',[[quarter(j/16,i/29) for i in range(30)]
                            for j in range(17)],c.quarter,4.)
        stitch(f,[quarter(.036,i/72,3.97) for i in range(32)],c.welt,.64,5.8)
        stitch(f,[quarter(.075,i/72,3.97) for i in range(32)],c.hide,.54,5.8)

    def heel(u,t,r):
        a = pi+u*(1.35-.52*t*t)
        h = 1.16+t*(7.93-3.6*u*u)
        return at(h,a,r-1.55*max(0.,1.-5*t))
    panel(f,'Heel counter',[[heel(i/11,j/11,5.15) for i in range(-11,12)]
                            for j in range(12)],c.uppers,3.4)
    stitch(f,[heel(i/18,.9,7.) for i in range(-18,19)],c.welt,.71)
    for sign in (-1,1):
        stitch(f,[heel(sign*.952,j/16,7.) for j in range(2,16)],c.welt,.68)

    # Rolled, padded collar. Only the pull tab reaches above the trouser hem.
    cuff = []
    for z,w,d in [(167,59,71),(171,64,76),(177,69,81),(192,69,81),
                  (201,66,79),(204,62,74),(203,53,63),(192,47,55)]:
        cuff.append([(w*sin(a),3-d*cos(a),z-6*cos(a))
                     for a in [.51+(tau-1.02)*i/44 for i in range(45)]])
    panel(f,'Padded ankle',cuff,c.glove,3.4)
    f.wire('Collar piping',cuff[4],2.5,c.welt,n=8,steps=2)
    panel(f,'Heel tape',[[(x,y,z) for x in (-9,0,9)] for y,z in [
        (80,132),(80,157),(88,181),(92,215),(87,224),(76,226),(66,216),(66,189)
    ]],c.edge,4.2,1)
    f.box('Heel tab',(0,81.5,149),(28,11,40),c.quarter,3.2)
    for z in [138,143,158]:
        f.box('Bar tack',(0,87.3,z),(19,1.4,2.1),c.welt,.6,1)

    # The tongue and lace stays are cut from the same curved sections as the
    # vamp. The first row of eyelets faces upward, the last faces forward.
    tongue = []
    for j in range(24):
        t = 7.48+.30*j
        tongue.append([at(t,.49*i/5,4.3+.75*cos(pi*i/10)) for i in range(-5,6)])
    panel(f,'Padded tongue',tongue,c.glove,6.3)
    f.wire('Tongue binding',tongue[-1],3.4,c.quarter,n=8,steps=2)

    levels = [8.14,9.07,10.01,11.01,11.99,12.98]
    def spacing(t):
        return .525+.034*cos((t-8)*pi/2.84)
    for sign in (-1,1):
        def stay(t,u,h):
            turn = max(0.,1.-abs(t-7.65)/.28)
            return at(t,sign*(spacing(t)+u*(.19-.052*turn)),h+.75*(1.-u*u))
        panel(f,'Eye stay',[[stay(7.65+.29*j,i/3,7.7) for i in range(-3,4)]
                             for j in range(21)],c.uppers,5.)
        stitch(f,[stay(7.83+.27*j,.76,10.85) for j in range(21)],c.hide,.62,5.6)
        for t in levels:
            a = sign*spacing(t)
            f.cyl('Brass eyelet',at(t,a,8),at(t,a,13.25),6.55,c.brass,n=16,bevel=.68)
            f.cyl('Eyelet inset',at(t,a,13.1),at(t,a,13.48),3.97,c.dark,n=14)

    # Arc each crossover over the padded tongue. The alternation of which
    # strand runs on top gives the two laces room to pass one another.
    def lace(lo,hi,sign,over):
        start = at(lo,sign*spacing(lo),13.42)
        end = at(hi,-sign*spacing(hi),13.42)
        mid = (lo+hi)*.5
        top = at(mid,0.,15.2+2.65*over)
        arch = top-(start+end)*.5
        path = []
        for u in (0.,.045,.14,.31,.5,.69,.86,.955,1.):
            shoulder = 3.4*(1.-abs(2*u-1)**24)*(2*u-1)**2
            path.append(start.lerp(end,u)+4*u*(1-u)*arch+shoulder*normal(mid,0.))
        f.wire('Braided lace',path,2.33,c.red,n=7,steps=2)
    lace(levels[0],levels[0],1,-1)
    for j,(lo,hi) in enumerate(zip(levels,levels[1:])):
        for sign in (-1,1):
            lace(lo,hi,sign,sign*(-1)**j)
    for sign in (-1,1):
        # Ends tuck under the cuff to keep them clear of the cable.
        f.wire('Lace end',[at(t,sign*a,h) for t,a,h in [
            (12.98,spacing(12.98),13.3),(13.28,.58,16),(13.63,.68,15),
            (13.62,.83,11),(13.37,.98,6)]],2.22,c.edge,n=8)
