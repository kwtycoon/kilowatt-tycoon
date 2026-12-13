"""Mallard McCharge, in metres. Z is up, the drake looks down the -Y axis.

The feather lay, keratin bill, suit pattern, footwear and hand-held objects
are all modelled here. Run studio.py mallard --preview to inspect the GLB.
"""
from studio import *
from bisect import bisect_right
from random import Random


def surface(name, rings, material, sub=0, bevel=0, smooth=True):
    """Connect a stack of closed outlines with a quad skin and cap both ends."""
    n = len(rings[0])
    faces = [tuple(reversed(range(n)))]
    for start in range(0, n * (len(rings)-1), n):
        for i in range(n):
            a, b = start + i, start + (i+1) % n
            faces.append((a,b,b+n,a+n))
    faces.append(tuple(range(n*(len(rings)-1),n*len(rings))))
    return mesh(name,[p for ring in rings for p in ring],faces,material,
                smooth=smooth,sub=sub,bevel=bevel)


def sweep(name, stations, material, up=(0,0,1), segments=14, sub=1):
    """Tapered elliptical sections along a feather, bill curl or fold."""
    pts = [Vector(s[:3]) for s in stations]
    rings = []
    for i, (_,_,_,a,b) in enumerate(stations):
        axis=(pts[min(i+1,len(pts)-1)]-pts[max(i-1,0)]).normalized()
        u=Vector(up).cross(axis).normalized()
        v=axis.cross(u)
        rings.append([pts[i]+u*(a*cos(tau*k/segments))+v*(b*sin(tau*k/segments))
                      for k in range(segments)])
    return surface(name,rings,material,sub=sub)

def pill(name, p, scale, material, rot=(0,0,0), n=16):
    return ball(name,p,scale,material,rot,n,n//2)


def plaque(name, points, y, material, depth=.006, bevel=.002):
    """Relief on a curved front surface, described in the XZ plane."""
    return surface(name,[[(x,y(x,z)+d,z) for x,z in points] for d in (0,depth)],
                   material,bevel=bevel,smooth=False)


def fillet(name, pts, radius, material):
    return tube(name,pts,radius,material,sides=7,steps=3)


def turn(group, pivot, angle, pitch=0.):
    bpy.context.view_layer.update()
    p=Vector(pivot)
    m=Matrix.Translation(p) @ Matrix.Rotation(radians(angle),4,'Z')
    m=m @ Matrix.Rotation(radians(pitch),4,'X') @ Matrix.Translation(-p)
    for o in set(bpy.context.scene.objects)-group:
        o.matrix_world=m @ o.matrix_world

def material(name, rgb, rough, finish, metal=0):
    value = mat(name, rgb, rough, metal)
    value['finish'] = finish
    return value


def palette():
    global pine, spruce, jade, collar, bib, beak, amber, ink, rim, glass, brass
    global suit, facing, chalk, seam, shirt, silk, oxblood, gloves, calf, sole, hide, piping, cup
    pine = material('Midnight blue crown', '0A282B', .47, 'feathers', .08)
    spruce = material('Bottle green plumage', '0B4239', .49, 'feathers', .13)
    jade = material('Iridescent drake barbs', '155745', .44, 'feathers', .18)
    collar = material('White neck ring', 'EBE6D8', .66, 'feathers')
    bib = material('Chestnut mantle', '533332', .59, 'feathers')
    beak = material('Ochre keratin', 'D6A538', .41, 'plain')
    amber = material('Warm lower mandible', '98602C', .46, 'plain')
    ink = material('Horn nail and nares', '211C1B', .3, 'plain')
    rim = material('Espresso acetate', '251D1B', .22, 'plastic')
    glass = material('Smoky polarised glass', '101922', .115, 'plain', .33)
    brass = material('Antique brass fittings', 'C19C60', .29, 'metal', .84)
    suit = material('Aubergine worsted', '3E2A48', .73, 'wool')
    facing = material('Plum grosgrain', '513555', .54, 'twill')
    chalk = material('Muted lavender thread', '73617B', .68, 'plain')
    seam = material('Bound buttonholes', '201725', .62, 'plain')
    shirt = material('White poplin', 'F0EDE6', .65, 'twill')
    silk = material('Burgundy jacquard', '822137', .42, 'twill', .075)
    oxblood = material('Knotted silk', '541422', .48, 'twill')
    gloves = material('Espresso nappa', '35231F', .41, 'leather')
    calf = material('Burnished calfskin', '2F1E19', .279, 'leather')
    sole = material('Stacked heel and sole', '1D191C', .57, 'rubber')
    hide = material('Chestnut bridle leather', '76412A', .43, 'leather')
    piping = material('Saddle stitch', 'AF8053', .55, 'plain')
    cup = material('Unbleached paper', 'C59A70', .78, 'paper')


def sample(rows, z):
    """Non-uniform Hermite interpolation, retaining the original landmarks."""
    n = len(rows)
    i = max(0, min(n-2, bisect_right(rows, (z, math.inf))-1))
    a, b, c, d = (rows[max(0, min(n-1, j))] for j in range(i-1,i+3))
    h = c[0]-b[0]
    t = max(0., min(1., (z-b[0])/h))
    return tuple((1-t*t*(3-2*t))*v + t*t*(3-2*t)*w
                 + (1-t)*t*((1-t)*(w-u)*h/(c[0]-a[0]) - t*(x-v)*h/(d[0]-b[0]))
                 for u,v,w,x in zip(a[1:],b[1:],c[1:],d[1:]))


def seamline(name, pts, radius, mat, loop=False):
    return tube(name, pts, radius, mat, smooth=False, cyclic=loop, sides=5)


# The head is a continuous surface through the lean throat, cheek, eye
# socket and domed skull. Neck ring and chin remain attached while turning.
SKULL = [
    # height, centre y, lateral and longitudinal radii
    (1.405,.011,.069,.071), (1.435,.008,.065,.066),
    (1.463,.007,.060,.062), (1.485,.006,.057,.061),
    (1.514,.005,.058,.066), (1.538,.003,.063,.077),
    (1.557,-.001,.073,.098), (1.577,-.010,.084,.117),
    (1.603,-.017,.095,.130), (1.632,-.022,.100,.134),
    (1.661,-.026,.098,.134), (1.688,-.029,.094,.131),
    (1.708,-.029,.092,.124), (1.733,-.026,.089,.114),
    (1.757,-.023,.080,.099), (1.778,-.020,.063,.078),
    (1.791,-.017,.043,.054), (1.797,-.016,.025,.034),
    (1.800,-.016,.009,.011), (1.8005,-.016,.001,.001),
]


def skull(a, z):
    cy, rx, ry = sample(SKULL, z)
    t = abs(a)
    # Flesh at the rear of the gape and around the orbital ridge.
    cheek = math.exp(-((t-.87)/.45)**2 - ((z-1.623)/.032)**2)
    socket = math.exp(-((t-.96)/.29)**2 - ((z-1.696)/.016)**2)
    relief = .006*cheek - .0036*socket
    return Vector(((rx+relief)*sin(a), cy-(ry+relief)*cos(a), z))


def head_frame(a,z):
    p = skull(a,z)
    u = (skull(a+.002,z)-skull(a-.002,z)).normalized()
    n = u.cross(skull(a,z+.0004)-skull(a,z-.0004)).normalized()
    return p,u,n.cross(u),n


def plumage():
    rng = Random(231)
    def boundary(a):
        return 1.483 + .0024*cos(3*a+.17) + .0012*sin(7*a)
    segments = 88
    for lo, hi, color in ((1.405,1.483,bib), (1.483,1.499,collar),
                          (1.499,1.72,spruce), (1.72,1.8005,pine)):
        rings = []
        cuts = max(2, round((hi-lo)/.005))
        for i in range(cuts+1):
            z = lo+(hi-lo)*i/cuts
            def vertex(a):
                dz = (boundary(a)-1.483)*min(1,max(0.,(1.54-z)*38))
                return skull(a,z+dz)
            rings.append([vertex(-pi+tau*k/segments) for k in range(segments)])
        surface('Contour plumage',rings,color)

    # Each vane has two softly angled webs. They overlap in the direction
    # the feather tracts grow, from the bill across the crown to the nape.
    batches = {m:([],[]) for m in (pine,spruce,jade,collar,bib)}
    z=1.439
    while z < 1.800:
        _,rx,ry=sample(SKULL,z)
        count=max(8,round(pi*(rx+ry)/.00565))
        progress=(skull(0,min(1.8005,z+.001))-skull(0,z)).length/.001
        step=.0051/max(1.,progress)
        phase=rng.uniform(0.,1.)
        for j in range(count):
            a=-pi+(j+phase+rng.uniform(-.37,.37))*tau/count
            h=min(1.7998,z+rng.uniform(-.54,.54)*step)
            if abs(a)<.43 and 1.596<h<1.663:
                continue
            if ((abs(a)-.86)/.134)**2 + ((h-1.695)/.011)**2 < 1:
                continue
            p,u,v,n = head_frame(a,h)
            long=sin(a)
            high=min(1., max(0., (h-1.62)*18))
            slope=high*(1.03*cos(a)-.08) - (1.-high)*(.91+.07*cos(a))
            angle=math.atan2(slope, long)+rng.uniform(-.19,.19)
            d = u*cos(angle)+v*sin(angle)
            w = n.cross(d)
            ring = h-boundary(a)
            if ring<.002:
                color=bib
            elif ring<.017:
                color=collar
            else:
                r = rng.random()
                deep = .12 + .55*min(1.,max(0.,(h-1.69)*17)) + .09*cos(a)
                color=pine if r<deep else (jade if r>.75 else spruce)
            size = (1.-.45*min(1.,max(0., (h-1.76)*24)))
            length=rng.uniform(.009,.016)*size
            width=rng.uniform(.0019,.0038)*size
            lift=rng.uniform(.0009,.0019)*size
            verts,faces=batches[color]
            idx=len(verts)
            a0=p-.42*length*d-.00065*n
            m=p+lift*.65*n
            tip=p+length*d+n*lift+w*rng.uniform(-.0009,.0009)
            verts.extend((a0, m-width*w, m+.00043*n, m+width*w,
                         m+length*.57*d-width*.8*w, m+length*.55*d+lift*.55*n,
                         m+length*.57*d+width*.8*w, tip))
            faces.extend(tuple(idx+i for i in f) for f in (
                (0,1,2),(0,2,3),(1,4,5,2),(2,5,6,3),(4,7,5),(5,7,6)))
        z+=step
    for color,(verts,faces) in batches.items():
        mesh('Overlapping feather webs',verts,faces,color)


# Stations run outwards along the beak. The culmen falls steeply at the
# face, flattens along its length and widens into a rounded spatulate tip.
BILL = [
    # length, half breadth, commissure height, culmen rise, lower depth
    (.082,.059,1.614,.038,.017), (.108,.066,1.610,.056,.022),
    (.132,.062,1.605,.074,.023), (.154,.054,1.599,.072,.020),
    (.173,.048,1.595,.059,.018), (.194,.045,1.591,.047,.016),
    (.224,.045,1.586,.035,.013), (.257,.049,1.581,.028,.012),
    (.289,.054,1.577,.024,.011), (.309,.054,1.575,.023,.010),
    (.324,.047,1.574,.021,.009), (.334,.031,1.573,.018,.007),
    (.339,.014,1.571,.015,.005), (.341,.003,1.570,.010,.003)
]


def bill_top(y, x):
    w,z,d,_=sample(BILL,y)
    t=max(.0,1-(x/w)**2)
    return z+.004+(d-.004)*t**(1.+7.*d)


def bill():
    top, bite, lower=[],[],[]
    stations=[a[0]+(b[0]-a[0])*j/3 for a,b in zip(BILL,BILL[1:]) for j in range(3)]+[.341]
    for y in stations:
        w,z,d,low=sample(BILL,y)
        a,b,c=[],[],[]
        for k in range(44):
            t=tau*k/44
            x=w*cos(t)
            a.append((x,-y,bill_top(y,x) if sin(t)>0 else z+.004+.0037*sin(t)))
            b.append((x*.986,-y+.0005,z-.0006+.0031*sin(t)))
            c.append((x*.958,-y+.0013,z-.003+(low-.001)*min(0.,sin(t))+.0021*max(0.,sin(t))))
        top.append(a); bite.append(b); lower.append(c)
    surface('Culmen and maxilla',top,beak)
    surface('Closed commissure',bite,ink)
    surface('Lower jaw',lower,amber)
    for sign in (-1,1):
        # A low annular ridge around each shallow elliptical naris.
        rings=[]
        for r,dz in ((1.27,-.0003),(1.18,.0007),(.99,.0012),(.89,.00065)):
            loop=[]
            for k in range(20):
                t=tau*k/20
                y=.195+.0108*cos(t)*r
                x=sign*(.019+.0038*sin(t)*r-.15*(y-.195))
                loop.append((x,-y,bill_top(y,x)+dz))
            rings.append(loop)
        surface('Nostril ridge',rings,amber)
        surface('Naris',[[(x,y,z+d) for x,y,z in rings[-1]] for d in (.0002,.00055)],ink)
        for i in range(27):
            y=.15+i*.0057
            w,z,_,_=sample(BILL,y)
            seamline('Lamella',[(sign*w*.96,-y,z-.003),(sign*w*.94,-y-.0014,z-.005)],
                     .00032,beak)
    # The nail conforms to the broad tip rather than projecting from it.
    rings=[]
    for y,w in ((.317,.003),(.318,.009),(.322,.014),(.331,.017),
                (.337,.015),(.339,.012),(.34,.007),(.341,.0028)):
        strip=[(w*i/8,-y-.00045,bill_top(y,w*i/8)+.0012) for i in range(-8,9)]
        rings.append(strip+[(x,y,z-.0022) for x,y,z in strip[::-1]])
    surface('Black horn nail',rings,ink,sub=1)
    pill('Nail curl',(0,-.339,1.574),(.011,.0038,.0067),ink)


def shades():
    for sign in (-1,1):
        p,u,v,n = head_frame(sign*.86,1.695)
        p+=n*.0025
        pill('Orbital globe',p,.0109,ink,n=18)
        pill('Cornea',p+n*.005,.0085,glass,n=18)
        lid=[p+(u*cos(t)*.0117+v*sin(t)*.0098)+n*.002
             for t in [tau*j/24 for j in range(24)]]
        seamline('Orbital margin',lid,.00165,pine,True)

    def face(x,z):
        return -.173+3*x*x+378*x**4+.07*(z-1.696)
    for s in (-1,1):
        def outline(scale,depth=0.):
            loop=[]
            for i in range(44):
                t=tau*i/44
                u=math.copysign(abs(cos(t))**.66,cos(t))
                v=math.copysign(abs(sin(t))**.70,sin(t))
                x=s*(.061+scale*(.045*u*(.964+.061*v)+.0023*v))
                z=1.699+scale*(.031*v+.0021*u)
                loop.append((x,face(x,z)+depth,z))
            return loop
        surface('Dark smoke lens',[outline(size,depth) for size,depth in
                ((.10,-.003),(.6,-.0015),(1.,0),(1.,.002),(.15,.002))],glass)
        tube('Hand polished acetate',outline(1.),.00385,rim,False,True,9)
        seamline('Rim bevel',outline(1.01,-.0027),.0011,rim,True)
        a=(s*.107,-.088,1.718)
        box('Hinge',a,(.010,.012,.015),rim,.003)
        temple=[a,(s*.114,-.078,1.716),(s*.115,-.064,1.711),
                (s*.111,-.020,1.708),(s*.102,.022,1.703),(s*.077,.061,1.679)]
        sweep('Folded temples',[(*p,.0032,h) for p,h in zip(temple,(.006,.006,.0047,.004,.004,.003))],
              rim,segments=10)
        for z in (1.715,1.721):
            pill('Brass pin',(s*.107,-.094,z),.0014,brass,n=8)
    tube('Saddle bridge',[(-.021,-.176,1.711),(-.010,-.179,1.715),
         (0,-.180,1.716),(.010,-.179,1.715),(.021,-.176,1.711)],.0042,rim)


def head():
    pivot=(0.,.003,1.488)
    part('Head',pivot)
    start=set(bpy.context.scene.objects)
    plumage()
    bill()
    shades()
    turn(start,pivot,-9.,-.9)


def signed(x, exponent):
    return math.copysign(abs(x)**exponent,x)


def cloth(name, rings, stripes):
    """Drape individual pinstripes along the shared garment sections."""
    surface(name,rings,suit)
    n=len(rings[0])
    verts,faces=[],[]
    for i in range(stripes):
        j=(n*i//stripes+1)%n
        start=len(verts)
        for k,r in enumerate(rings):
            pos=Vector(r[j])
            along=Vector(r[(j+1)%n])-Vector(r[j-1])
            up=Vector(rings[min(k+1,len(rings)-1)][j])-Vector(rings[max(0,k-1)][j])
            normal=along.cross(up).normalized()
            mid=pos+normal*.00033
            thread=along.normalized()*.00041
            verts.extend((mid-thread,mid+thread))
            if k:
                u=start+2*k
                faces.append((u-2,u-1,u+1,u))
    mesh('Single woven pinstripes',verts,faces,chalk)


def sections(profile, count, shape):
    rings=[]
    for i,a in enumerate(profile):
        heights=[a[0]] if i==len(profile)-1 else [a[0],.5*(a[0]+profile[i+1][0])]
        for z in heights:
            row=sample(profile,z)
            rings.append([shape(tau*j/count,z,*row) for j in range(count)])
    return rings


def oxfords(sign,x,y):
    """A closed-lace Oxford built on an asymmetric last, toe toward -Y."""
    group=set(bpy.context.scene.objects)
    # Station in mm, half girth, crown height, inside offset. The big toe
    # side is straighter and the waist is cut in on the inside of the shoe.
    last=[
        (-213,0,29,7),(-212,10,37,7),(-208,21,46,7),
        (-199,33,53,6),(-181,44,60,4),(-156,52,66,1),
        (-128,55,71,-1),(-105,53,78,-1),(-91,50,86,-2),
        (-74,46,97,-3),(-46,42,120,-3),(-18,41,131,-2),
        (6,42,132,0),(36,44,123,0),(57,40,118,0),
        (72,29,116,0),(79,17,113,0),(81,9,107,0),(82,0,98,0)]
    def ground(v):
        if v < -158:
            return 7*((v+158)/55)**2
        u = min(1.,max(0.,(v+93)/91))
        return 15*u*u*(3-2*u)
    def world(u,v,h):
        return Vector((x+u*.001,y+v*.001,h*.001))

    # A single continuous perimeter around toe, waist and heel. Each layer
    # shares the curve, including the lifted toe spring and tapered waist.
    contour=[]
    for s in (1,-1):
        for j in range(36):
            a=pi*j/36
            v=-65.5-s*147.5*cos(a)
            width,_,medial=sample(last,v)
            contour.append((s*width-sign*medial,v))
    def edge(u,v,scale,h):
        return world(u*scale,-65.5+(v+65.5)*(1.+(scale-1.)*.48),ground(v)+h)
    def layer(name, mat, cross):
        rings=[[edge(u,v,scale,h) for u,v in contour] for scale,h in cross]
        # Pair the two sides at each station to preserve toe and arch
        # curvature on the underside rather than n-gon triangulating it.
        n=len(contour)
        faces=[]
        for j in range(1,len(rings)):
            for i in range(n):
                a,b=j*n+i,j*n+(i+1)%n
                faces.append((a-n,b-n,b,a))
        for j in (0,n*(len(rings)-1)):
            for i in range(n//2):
                face=[j+k%n for k in (i,i+1,-i-1,-i)]
                faces.append(tuple(dict.fromkeys(face)))
        mesh(name,[p for ring in rings for p in ring],faces,mat)
    layer('Bevelled outsole',sole,[(1.01,2.),(1.049,2.45),(1.064,3.74),(1.064,9.41),(1.05,10.4)])
    layer('Oak bark midsole',gloves,[(1.044,10.1),(1.06,11.4),(1.06,13.22),(1.044,14.2)])
    layer('Channelled welt',hide,[(1.048,13.9),(1.071,14.85),(1.071,16.9),(1.053,17.42),(.986,17.67)])
    seamline('Welt channel',[edge(u,v,1.031,17.49) for u,v in contour],.00043,gloves,True)
    stitches([edge(u,v,1.036,17.69) for u,v in contour+[contour[0]]],.00039,step=.0047)
    # Rounded heel seat, stacked lifts, and a rubber contact piece. The
    # heel and forefoot tread both stop exactly on the floor.
    def heel(t,k,z):
        return world((39.7-1.8*sin(t))*signed(cos(t),.76)*k,
                     37.4+41.7*signed(sin(t),.74)*k,z)
    for name,mat,steps in [
        ('Heel lift',sole,[(.951,1.7),(.987,2.55),(1,4.),(1,8.15),(.985,8.61)]),
        ('Stacked heel',gloves,[(.98,8.21),(1,8.99),(1.008,16.4),(.981,17.7)])]:
        surface(name,[[heel(tau*i/32,k,z) for i in range(32)] for k,z in steps],mat)
    for z in (10.,13.6):
        seamline('Heel stack',[heel(tau*i/32,1.005,z) for i in range(32)],.00039,hide,True)
    for j in range(8):
        v=6.+j*9.1
        length=48+21*sin(pi*(j+.25)/8)
        box('Heel tread',world(0,v,1.15),(length*.001,.0069,.00230),sole)
    for j in range(11):
        v=-184+j*8.42
        width,_,medial=sample(last,v)
        for s in (-1,1):
            # Short chevron bars with a clear flex channel at the centre.
            pts=[]
            for w,t in [(4,-5),(width-6,0),(width-6,5.5),(4,.5)]:
                pts.append(world(s*w-sign*medial,v+t,ground(v+t)))
            surface('Forepart tread',[pts,[p+Vector((0,0,.0026)) for p in pts]],sole,smooth=False)

    # Coordinate on the calfskin. Arcs are measured from the instep, going
    # down either side to the welt. The cap and quarters have skived edges.
    def upper(v,a):
        width,h,medial=sample(last,v)
        u=signed(sin(a),.82)
        bottom=ground(v)+16.6
        crown=max(0.,cos(a))**.78
        dx=width*u-sign*medial
        dz=bottom+(h-bottom)*crown
        # Bent vamp. A soft break before the laces and finer diagonal
        # creasing where the leather folds around the balls of the feet.
        for center,depth,tilt in [(-128,1.38,-7),(-119,2.1,8),(-112,.93,14)]:
            t=(v-center+tilt*u*sign-6*u*u)/2.66
            dz+=depth*crown*(.45*math.exp(-(t-1.44)**2)-math.exp(-t*t))
        # Pull the heel counter in under the trouser break.
        heel=max(0.,(v-35)/47)**1.4
        v-=24.*heel*min(1.,max(0.,(dz-52)/46))**1.65
        return world(dx,v,dz)
    def point(v,a,lift=0):
        p=upper(v,a)
        if lift:
            du=upper(v,a+.002)-upper(v,a-.002)
            dv=upper(v+.1,a)-upper(v-.1,a)
            p+=du.cross(dv).normalized()*(lift*.001)
        return p
    # Smooth longitudinal strips behind a separate polished cap.
    def skin(name,mat,start,end,m,n,lift=0):
        verts,faces=[],[]
        for j in range(m+1):
            t=j/m
            for k in range(n+1):
                a=pi*(k/n-.5)
                v=start(a)*(1-t)+end(a)*t
                verts.append(point(v,a,lift))
                if k and j:
                    q=j*(n+1)+k
                    faces.append((q-n-2,q-n-1,q,q-1))
        mesh(name,verts,faces,mat)
    cap=lambda a: -147.-9.*sin(a)**2
    skin('Burnished toe',calf,lambda a:-212.99,cap,16,26)
    skin('Flexed vamp',gloves,cap,lambda a:-86.,30,26)
    skin('Leather quarters',gloves,lambda a:-86.,lambda a:81.99,28,26)
    for v0 in (-212.99,81.99):
        seamline('Centre seam',[upper(v0,t*pi/24) for t in range(13)],.00026,calf)
    angles=[pi*(i/38-.5) for i in range(39)]
    seamline('Skived cap edge',[point(cap(a),a,.16) for a in angles],.0008,calf)
    for offset in (-2.25,-4.57):
        stitches([point(cap(a)+offset,a,.29) for a in angles],.00035,step=.0039,thread=hide)
    for s in (-1,1):
        q=[(-96,.011),(-96,.17),(-95,.34),(-92,.455),(-86,.528),(-80,.59),
           (-75,.67),(-70,.772),(-67,.91),(-67,1.03),(-70,1.21),(-77,1.38),(-82,1.55)]
        seamline('Facing edge',[point(v,s*a,.34) for v,a in q],.00082,calf)
        for offset in (2.1,4.36):
            stitches([point(v+offset,s*a,.28) for v,a in q],.00038,step=.0038,thread=hide)
        for v in (39.,43.):
            stitches([point(v+10*cos(a),a*s,.23) for a in angles[19:]],.0004,thread=hide)
        seamline('Side seam',[point(v,s*1.46,.57) for v in range(-77,48,4)],.00069,calf)

    # Separate quarter facings and recessed eyelets with waxed cotton
    # laces. Each bar lifts at the crossing instead of occupying one plane.
    seamline('Throat',[point(v,0,.2) for v in range(-96,-26,5)],.00121,sole)
    for i in range(5):
        v=-89.7+i*11.
        for s in (-1,1):
            a=s*(.211+i*.016)
            rod('Blind eyelet',point(v,a,.41),point(v,a,1.18),.00312,sole,segments=12)
            if i:
                lace=[point(v-11*t,a*(1.-2.*t),1.31+(1.34+s*1.12)*sin(pi*t))
                      for t in (0,.11,.25,.38,.5,.62,.75,.89,1)]
                seamline('Waxed laces',lace,.00126,sole)
            else:
                seamline('Toe bar',[point(v-1.4*sin(pi*j/5),a*j/5,1.12) for j in range(6)],.00125,sole)
    pill('Knot',point(-41,0,2.9),(.005,.0046,.003),sole,rot=(0,.06,.27),n=12)
    for s in (-1,1):
        arc=[(-41,.015,3.6),(-45,.182,5.47),(-52,.405,5.24),(-56,.558,4.0),
             (-53,.619,3.5),(-47,.542,3.08),(-39,.32,2.21),(-41,.06,2.11)]
        tube('Bowed shoelaces',[point(v+2*s,a*s,h) for v,a,h in arc],.00124,sole,sides=7,steps=2)
        end=point(-71+6*s,.63*s,2.)
        tail=[point(-41,0,3.41),point(-53,.24*s,6.54),point(-61,.45*s,4.73),end]
        tube('Lace end',tail,.00117,sole,sides=6,steps=3)
        rod('Aglet',end,point(-79+6*s,.674*s,1.69),.00125,calf,segments=9)
    turn(group,(x,y,0.),sign*(13 if sign>0 else 11))


def legs():
    part('Base')
    for s in (-1,1):
        x,y=s*.114,s*.046
        oxfords(s,x,y)
        # Raised front creases and compressed cloth at the shoe and knee.
        leg=[
            (.091,x,y,.065,.070),(.096,x,y,.067,.071),
            (.117,x,y-.004,.068,.074),(.141,x,y+.001,.064,.067),
            (.161,x,y-.003,.069,.073),(.184,x,y+.001,.063,.069),
            (.214,x,y,.064,.066),(.279,x*.98,y*.97,.066,.070),
            (.339,x*.96,y*.92,.071,.076),(.399,x*.94,y*.8-.005,.073,.073),
            (.456,x*.93,y*.72-.016,.071,.074),(.479,x*.94,y*.75-.014,.074,.078),
            (.504,x*.935,y*.71-.015,.070,.075),(.535,x*.93,y*.68-.008,.073,.077),
            (.594,x*.90,y*.6,.077,.082),(.704,x*.87,y*.45+.008,.085,.098),
            (.781,x*.775,y*.17+.004,.083,.089),(.854,x*.72,y*.08+.004,.080,.083),
            (.91,x*.705,y*.06+.003,.074,.078)]
        def sample_leg(t,z,cx,cy,a,b):
            crease=.005*abs(sin(t))**32
            breakage=math.exp(-((z-.15)/.07)**2)
            knee=math.exp(-((z-.48)/.053)**2)
            wrinkle=(breakage*.0034+knee*.0025)*sin(4*t+z*87)+.0014*cos(3*t+z*12)
            dz=breakage*(.010*sin(t*2+s)+.012*cos(t-.9)) + knee*.009*sin(t*2.5)
            hem=math.exp(-((z-.095)/.079)**2)
            dz+=.036*max(0.,-sin(t))**3*hem
            b-=(.013*max(0.,-sin(t))-.006*max(0.,sin(t)))*hem
            a-=.008*hem
            return (cx+(a+wrinkle)*signed(cos(t),.91),cy+(b+crease+wrinkle)*sin(t),z+dz)
        rings=sections(leg,56,sample_leg)
        cloth('Pressed trouser',rings,22)
        seamline('Trouser break',rings[1],.0012,seam,True)
        seamline('Side seam',[row[0 if s==1 else 28] for row in rings],.0011,seam)
    loft('Trouser rise',[(.782,0,.015,.122,.084),(.831,0,.010,.162,.100),
                         (.90,0,.012,.17,.112),(.96,0,.01,.155,.097)],suit)


COAT=[
    (.757,0,.009,.193,.133),(.762,0,.009,.195,.135),
    (.783,0,.009,.196,.136),(.824,0,.011,.195,.136),
    (.897,0,.009,.187,.130),(.964,0,.006,.178,.126),
    (1.02,0,.004,.170,.121),(1.064,0,.002,.165,.117),
    (1.114,0,.001,.165,.116),(1.175,0,.0,.175,.125),
    (1.241,0,.002,.188,.134),(1.304,0,.003,.199,.137),
    (1.355,0,.003,.203,.128),(1.388,0,.004,.203,.113),
    (1.413,0,.003,.192,.102),(1.431,0,.002,.152,.091),
    (1.449,0,.003,.095,.077),(1.456,0,.003,.071,.065)
]
POWER = .852


def coat_surface(t,z,x,y,rx,ry):
    u,v=cos(t),sin(t)
    split=.068*max(0,1-(z-.757)/.16)**2*abs(v)**32
    waist=math.exp(-((z-1.062)/.078)**2)
    tension=waist*(.0016*sin(z*78+4*t)+.0012*cos(z*49-4*t))
    fullness=.002*cos(t*12)*max(0.,1-(z-.757)/.37)
    return x+(rx+tension)*signed(u,POWER), y+(ry+tension+fullness)*signed(v,POWER), z+split


def front(x,z):
    cx,cy,rx,ry=sample(COAT,z)
    u=max(-.997,min(.997,signed((x-cx)/rx,1/POWER)))
    t=tau-math.acos(u)
    return coat_surface(t,z,cx,cy,rx,ry)[1]


def panel(name, pattern, mat, gap=.012, roll=.0035, thickness=.006, edge=False):
    """Cut a curved cloth panel across the breast, with a soft roll."""
    rings=[]
    for z,a,b in pattern:
        row=[]
        for i in range(11):
            f=i/10
            x=a+(b-a)*f
            row.append((x,front(x,z)-gap-roll*sin(pi*f),z))
        rings.append(row+[(x,y+thickness,z) for x,y,z in row[::-1]])
    surface(name,rings,mat)
    if edge:
        for j in (0,10):
            seamline('Pick stitching',[r[j] for r in rings],.00093,suit)


def bow():
    for s in (-1,1):
        # Two pleated silk wings sit over the studs of the shirt.
        sweep('Bow wing',[(s*.004,-.146,1.389,.009,.012),(s*.017,-.149,1.39,.010,.013),
              (s*.041,-.148,1.390,.013,.023),(s*.059,-.144,1.392,.009,.028),
              (s*.063,-.144,1.392,.007,.028),(s*.064,-.144,1.392,.004,.025)],silk,segments=16)
        for u in (-1,1):
            sweep('Tucked silk fold',[(s*.013,-.155,1.39,.003,.002),
                  (s*.036,-.158,1.39+.004*u,.003,.0027),
                  (s*.058,-.151,1.392+.012*u,.0005,.0005)],oxblood,segments=8)
    box('Knotted bow',(0,-.15,1.389),(.027,.030,.031),silk,.008,rot=(.005,.08,-.017),steps=4)


def chain():
    # A tailored Albert chain, with the dollar motif as a small pendant.
    def curve(t):
        x=.003-.133*t
        z=1.037-.073*sin(t*pi)-.134*t
        return Vector((x,front(x,z)-.012,z))
    lengths=[0.]
    for i in range(1,161):
        lengths.append(lengths[-1]+(curve(i/160)-curve((i-1)/160)).length)
    for i in range(39):
        t=min(1.,bisect_right(lengths,lengths[-1]*i/38)/160)
        pos=curve(t)
        u=(curve(t+.001)-curve(t-.001)).normalized()
        v=Quaternion(u,radians(42*(-1)**i)) @ Vector((0,-1,0)).cross(u).normalized()
        tube('Curb link',[pos+u*(.0044*cos(k*tau/12))+v*(.0028*sin(k*tau/12))
             for k in range(12)],.001,brass,False,True,5)
    x,y,z=curve(.57)
    seamline('Pendant bail',[(x,y,z),(x,y-.003,z-.009)],.0017,brass)
    rod('Dollar stem',(x,y-.003,z-.036),(x,y-.003,z-.006),.0013,brass,segments=8)
    tube('Dollar scroll',[(x+a*.0003,y-.004,z-.020+b*.0003) for a,b in
         ((25,22),(16,31),(-9,33),(-24,24),(-24,10),(-11,2),(13,-4),
          (25,-14),(23,-24),(8,-33),(-14,-33),(-27,-21))],.0021,brass,sides=7,steps=2)


def jacket():
    part('Chest',(0,.003,1.012))
    rings=sections(COAT,112,coat_surface)
    cloth('Two-button jacket',rings,52)
    seamline('Centre back seam',[r[28] for r in rings],.0012,seam)
    seamline('Bound hem',rings[1],.0014,seam,True)
    panel('Shirt',[(z,-w,w) for z,w in [
          (1.063,.005),(1.142,.033),(1.227,.065),(1.325,.093),
          (1.39,.105),(1.421,.088),(1.446,.063)]],shirt,.005,.002)
    panel('Pleated placket',[(z,-w,w) for z,w in [
          (1.071,.0005),(1.091,.005),(1.125,.013),(1.215,.013),(1.265,.013),
          (1.335,.013),(1.395,.013)]],shirt,.008,.0008)
    for z in (1.167,1.24,1.313):
        pill('Horn stud',(0,front(0,z)-.011,z),(.0054,.003,.0054),rim,n=12)
    loft('Starched collar',[(1.40,0,.003,.075,.079),(1.444,0,.003,.079,.081),
        (1.461,0,.004,.076,.078),(1.463,0,.005,.072,.073),
        (1.463,0,.005,.060,.061)],shirt,36,1)
    for s in (-1,1):
        def pair(name,pts,color,*args):
            panel(name,[(z,s*a,s*b) for z,a,b in pts],color,*args)
        pair('Spread collar',[(1.337,.057,.06),(1.379,.024,.075),(1.416,.009,.077),
            (1.445,.025,.068),(1.459,.046,.056)],shirt,.021,.003,.021)
        pair('Rolled notch lapel',[(1.054,-.004,.004),(1.094,.008,.035),
            (1.165,.028,.079),(1.245,.049,.119),(1.311,.068,.146),
            (1.333,.074,.154),(1.351,.077,.108),(1.372,.079,.082)],
            facing,.014,.005,.014,True)
        pair('Gorge',[(1.344,.076,.084),(1.355,.076,.104),(1.368,.074,.146),
              (1.392,.073,.133),(1.413,.072,.113),(1.438,.067,.088),
              (1.451,.061,.072)],facing,.0145,.0045,.014,True)
        for z,mid,wide in ((.908,.121,.123),(1.236,.133,.082)):
            if z>1. and s<0:
                continue
            half=wide*.5
            h=.012 if z>1. else .044
            flap=[(z+d,s*(mid-half),s*(mid+half)) for d in (-h,-h*.96,-.008,0)]
            panel('Pocket flap',flap,suit,.009,.003,.009,True)
            seamline('Pocket welt',[(x,front(x,z)-.01,z) for x in
                                    [s*(mid+k*half/6) for k in range(-6,7)]],.0024,facing)
    for i,x in enumerate((.114,.133,.153)):
        panel('Handkerchief',[(1.235,x-.015,x+.015),(1.25,x-.010,x+.013),
              (1.266+.007*(i==1),x+.004,x+.006)],silk,.007,.002)
    seamline('Overlap',[(.003,front(.003,z)-.0014,z) for z in
              (.824,.875,.914,.991,1.035,1.076)],.0017,seam)
    for z in (.953,1.037):
        y=front(.001,z)-.006
        rod('Horn button',(.001,y,z),(.001,y-.005,z),.010,rim,bevel=.0015,segments=18)
        for s in (-1,1):
            pill('Buttonhole',(.001+s*.002,y-.0053,z),.0011,seam,n=8)
    bow()
    chain()


def sleeve(sign, shoulder, elbow, wrist):
    top,mid,end=map(Vector,(shoulder,elbow,wrist))
    upper=(mid-top).normalized()
    lower=(end-mid).normalized()
    bend=upper.angle(lower)
    # The elbow is one continuous tube. Several diagonal tucks follow the
    # inside of the bend rather than letting the stripes intersect there.
    rows=[]
    def section(p,d,r,fold=0.):
        u=Vector((1,0,0))
        u=(u-d*d.dot(u)).normalized()
        v=d.cross(u)
        row=[]
        for i in range(60):
            t=tau*i/60
            slack=.0011*sin(4*t+len(rows)*.55)
            tuck=fold*(.008*cos(t*2+len(rows)*1.14)+.003*sin(t*5))
            row.append(p+u*(r+slack+tuck)*cos(t)+v*(r*1.09+slack+tuck)*sin(t)
                       +d*fold*.009*sin(t*2.0+len(rows)*.23))
        rows.append(row)
    # Fit an arc between the two tangents. A tightly bent elbow needs
    # enough radius to avoid turning the inner seam back through itself.
    radius=max(.084,.074/math.tan(.5*bend))
    reach=radius*math.tan(.5*bend)
    axis=upper.cross(lower).normalized()
    lead=mid-upper*reach
    center=lead+axis.cross(upper)*radius
    run=(mid-top).length-reach
    for dist,r in ((-.065,.013),(-.061,.029),(-.05,.047),(-.032,.064),(-.007,.073),
                   (.017,.075),(.047,.075),(.084,.073),(.127,.070),(.169,.066),(.201,.066)):
        if dist<run-.009:
            section(top+upper*dist,upper,r)
    for i in range(13):
        t=i/12.
        turn=Quaternion(axis,bend*t)
        p=center+turn @ (lead-center)
        section(p,turn @ upper,.064+.002*sin(pi*t)-.003*t,.28+.38*sin(t*pi))
    cuff=(end-mid).length
    for dist,r in ((.114,.062),(.137,.061),(.159,.0585),(.177,.056),(.20,.054),
                   (cuff-.046,.052),(cuff-.028,.052),(cuff-.022,.0515)):
        if dist>reach+.007:
            section(mid+lower*dist,lower,r)
    cloth('Tailored sleeve',rows,20)
    seamline('Sleeve seam',[row[14] for row in rows],.001,seam)
    seamline('Sleeve hem',rows[-2],.0013,seam,True)
    rod('French cuff',end-lower*.044,end,.0485,shirt,bevel=.0024,segments=28)
    normal=Vector((sign,0,0))
    normal=(normal-lower*normal.dot(lower)).normalized()
    pill('Cufflink',end-lower*.012+normal*.048,.0055,brass,n=12)
    for j in range(4):
        p=end-lower*(.046+.017*j)+normal*(.053+j*.0013)
        rod('Kissing sleeve button',p-normal*.001,p+normal*.002,.0067,
            rim,bevel=.001,segments=12)


def bolt(cx,cy,cz,scale,material):
    pts=[(-.04,.94),(-.55,-.08),(-.12,-.08),(-.34,-.94),
         (.53,.12),(.09,.12),(.46,.94)]
    plaque('Charge insignia',[(cx+x*scale,cz+z*scale) for x,z in pts],
           lambda x,z:cy,material,.0018,.0003)


def coffee():
    x,y,z=-.259,-.389,1.274
    rod('Rolled paper cup',(x,y,z-.068),(x,y,z+.069),.0318,shirt,.044,
        bevel=.001,segments=40)
    rod('Foot',(x,y,z-.069),(x,y,z-.064),.032,shirt,.033,.001,segments=32)
    rod('Heat sleeve',(x,y,z-.035),(x,y,z+.037),.0369,cup,.0439,.0009,segments=40)
    # Burgundy coffee stamp pressed on the centre of the sleeve.
    rod('Cafe seal',(x+.002,y-.0395,z+.00012),(x+.002,y-.0415,z-.00008),
        .019,silk,segments=36)
    bolt(x+.002,y-.043,z,.014,shirt)
    loft('Rolled sip lid',[(z+h,x,y,r,r) for h,r in
         ((.061,.043),(.062,.046),(.064,.0465),(.066,.0465),(.066,.045),
          (.068,.045),(.069,.046),(.070,.046),(.071,.044),(.073,.041),
          (.079,.040),(.080,.039),(.080,.032),(.075,.028),(.074,.020))],
         rim,36,1)
    pill('Drinking slot',(x+.016,y+.031,z+.079),(.007,.0027,.0011),
         sole,rot=(0,0,-.45),n=14)
    nappa((x,y,z), holding_cup=True)


def nappa(origin, holding_cup):
    """Glove pattern in mm. The palm, knuckles and all four fingers
    share one continuous skin, split at the webs. A separate thumb gusset
    wraps around the opposite side of the cup or the curled index finger.
    """
    def world(p):
        return Vector(origin)+Vector(p)*.001
    # Wrist inside cuff through heel of hand to the metacarpal heads.
    # Each station specifies the centre, across, dorsal, half girth and depth.
    if holding_cup:
        palm=[
          ((-33,118,-62),(0,-.57,-.82),(-1,.06,-.04),34,28),
          ((-34,102,-51),(0,-.57,-.82),(-1,.06,-.04),33,27),
          ((-34,94,-46),(0,-.55,-.83),(-1,.04,0),34,27.4),
          ((-34,89,-42),(0,-.53,-.85),(-1,.07,0),33,25.6),
          ((-34,84,-38),(0,-.49,-.88),(-1,.10,0),36,26.8),
          ((-34,72,-25),(0,-.39,-.93),(-1,.27,-.04),41,25),
          ((-35,60,-14),(.04,-.27,-.96),(-.93,.42,-.11),44,23.4),
          ((-38,49,-7),(.08,-.11,-.99),(-.87,.52,-.14),44,20.5),
          ((-42,38,-3),(.11,.04,-.99),(-.82,.58,-.06),43,18.5)]
        thumb=[(-18,74,-20,21,25),(-8,66,-10,29,24),(4,60,1,24,22),
               (17,56,10,19,19),(28,48,15,17,17),(37,41,19,15,15),
               (42,34,22,13,13),(46,29,24,15,14),(51,23,26,13,12),
               (53,16,28,12,11),(53,8,28,11,10),(51,3,28,8,7),
               (51,0,27,4,3),(50,-.5,27,1,1)]
    else:
        palm=[
          ((-3,5,99),(-.04,.95,-.30),(1,.02,.18),34,28),
          ((0,0,82),(-.04,.96,-.28),(1,.02,.17),33,26.5),
          ((1,-2,75),(-.02,.98,-.21),(1,.04,.17),34,27.3),
          ((2,-2,71),(-.02,.98,-.18),(1,.04,.15),33.7,25.6),
          ((3,-1,66),(0,.99,-.09),(1,.04,.11),36,26.2),
          ((5,0,60),(0,1,-.06),(1,.06,.1),40,25),
          ((8,0,50),(0,1,-.05),(.98,.05,.24),43,22),
          ((10,0,40),(0,1,-.04),(.91,.03,.42),44.4,19.1),
          ((12,0,31),(0,1,0),(.82,.03,.6),44,17.6)]
        thumb=[(-4,2,60,21,21),(-10,-10,54,24,23),(-12,-24,46,22,19),
               (-12,-34,36,18,17),(-18,-39,29,16,15),(-22,-41,24,15,15),
               (-23,-42,18,14,13),(-25,-43,13,13,14),(-27,-41,8,12,12),
               (-29,-38,2,12,11),(-30,-32,-3,11,10),(-31,-28,-6,9,9),
               (-31,-24,-8,6,6),(-30,-23,-9,1.6,1.8)]

    verts,faces=[],[]
    def row(points):
        first=len(verts)
        verts.extend(world(p) for p in points)
        return list(range(first,len(verts)))
    def bridge(a,b):
        for i in range(len(a)):
            faces.append((a[i-1],a[i],b[i],b[i-1]))

    def seam_path(rows,k):
        # Locate the actual subdivided skin. The regular Catmull-Clark
        # stencil at a control vertex is [1 6 1] / 8 in each direction.
        across=[(verts[r[k-1]]+6*verts[r[k]]+verts[r[(k+1)%len(r)]])/8 for r in rows]
        path=[]
        for j in range(1,len(across)-1):
            path.append((across[j-1]+6*across[j]+across[j+1])/8)
            if j<len(across)-2:
                path.append((across[j]+across[j+1])/2)
        return path
    def turn_seam(name,rows,k,r):
        path=seam_path(rows,k)
        widths=[.17*r,.65*r]+[r]*(len(path)-4)+[.69*r,.18*r]
        seamline(name,path,widths,gloves)

    # Forty vertices around the glove. Sixteen on each broad face, four
    # on either edge. Each dorsal group of four leads into one finger.
    palm_rows=[]
    for j,(p,u,v,span,depth) in enumerate(palm):
        u,v=Vector(u).normalized(),Vector(v).normalized()
        p=Vector(p)
        outline=[]
        for sign in (1,-1):
            for i in range(16):
                t=sign*.91*(i/8.-1)
                h=sign*(1.-abs(t)**2.58)**(1./2.58)
                ridge=max(0.,(j-4)/4)*cos(i*pi/2)*-1.37 if sign>0 else 0.
                crease=(.91*sin(i*.93+j*2.86)+.53*cos(.73*i+j*3.46))*max(0.,1.-abs(j-3.)/2.)
                if j>=5:
                    crease+=.32*cos(i*1.93+3.06*j)
                outline.append(p+u*span*t+v*(h*depth+ridge+crease))
            for i in range(4):
                h=sign*(1.-.91**2.58)**(1./2.58)*(1.-i*.5)
                t=sign*(1.-abs(h)**2.58)**(1./2.58)
                outline.append(p+u*span*t+v*h*depth)
        ring=row(outline)
        if palm_rows:
            bridge(palm_rows[-1],ring)
        else:
            faces.append(tuple(reversed(ring)))
        palm_rows.append(ring)

    base=palm_rows[-1]
    webs=[[base[k] for k in (0,39,38,37,36)]]
    for i in (4,8,12):
        top,bottom=base[i],base[36-i]
        mid=[]
        for t in (.25,.5,.75):
            mid.append(len(verts))
            verts.append(verts[top].lerp(verts[bottom],t))
        webs.append([top,*mid,bottom])
    webs.append(base[16:21])
    # Individual poses around each load. Taper from a full proximal
    # knuckle to a flattened contact patch, with folds over both joints.
    shape=[
        (0,11.8,14.3),(.158,11.1,11.67),(.282,10.3,10.3),
        (.375,10.5,11.5),(.406,10.6,12.4),(.439,10.4,10.9),
        (.486,10.4,11.7),(.589,9.8,9.37),(.674,9.6,9.05),
        (.72,9.74,10.),(.751,9.46,9.07),(.796,9.24,9.97),
        (.843,9,8.97),(.919,8.83,8.25),(.965,7.62,7.04),
        (.993,4.85,4.86),(1.,1.34,1.37)]
    for i in range(4):
        root=base[4*i:4*i+5]+webs[i+1][1:-1]+base[32-4*i:37-4*i]+webs[i][3:0:-1]
        prior=root
        profiles=[]
        for t,r,d in shape:
            scale=(1.,1.018,.96,.852)[i]
            r,d=r*scale,d*scale
            if holding_cup:
                begin=(64,69,66,55)[i]
                end=(147,155,147,134)[i]
                angle=radians(begin+t*(end-begin))
                transverse=Vector((0,0,-1))
                dorsal=Vector((-sin(angle),cos(angle),0))
                z=(27.,5.4,-15.9,-35.4)[i]+(2.7,-.1,-2.2,-2.5)[i]*sin(pi*t)
                z+=(3.6,3.1,3.6,3.7)[i]*t*t
                radius=max(31.8+(z+68)*.089,36.9+(z+35)*.097 if z>-35 else 0.)
                radial=radius+max(d*.85,7.6)+3.1*max(0.,1.-t*3.)
                center=Vector((0,0,z))+dorsal*radial
            else:
                angle=radians((30,32,29,28)[i]+t*(257,275,260,238)[i])
                transverse=Vector((0,1,0))
                dorsal=Vector((sin(angle),0,cos(angle)))
                offset=(-31.6,-9.7,11.7,31.4)[i]*(1.-.074*t)
                radial=13+max(d*.89,7.97)+5.32*max(0.,1.-t*3.)
                center=Vector((0,offset,0))+dorsal*radial
            profile=[]
            for j in range(16):
                a=pi*(.75-j/8.)
                side=signed(cos(a),.89)
                back=signed(sin(a),.87)
                # Compression across the phalangeal folds and shallow
                # longitudinal seams where the back meets the gussets.
                pinch=.67*sin((t+.013*i)*57+side*1.4)*max(0.,back)
                fold=pinch*(math.exp(-((t-.423)/.083)**2)+.77*math.exp(-((t-.731)/.074)**2))
                if j in (0,4):
                    fold+=.23
                p=center+transverse*(r*side)+dorsal*(d*back+fold)
                if holding_cup:
                    limit=max(31.8+(p.z+68)*.089,36.9+(p.z+35)*.097 if p.z>-35 else 0.)
                else:
                    limit=13.
                distance=p.dot(dorsal)
                if distance<limit-.56:
                    p+=dorsal*(limit-.56-distance)
                profile.append(p)
            ring=row(profile)
            bridge(prior,ring)
            prior=ring
            profiles.append(ring)
        faces.append(tuple(prior))
        # Fourchette seams follow the turning finger, terminating at the pad.
        for edge in (0,4):
            turn_seam('Leather fourchette',profiles[:-1],edge,.00043)
    mesh('Nappa glove',verts,faces,gloves,sub=1)
    # Three raised points on the back of each glove. The three seams
    # diverge as the wrist widens into the knuckle line.
    for k in (4,8,12):
        turn_seam('Glove point',palm_rows[2:],k,.00121)
    cuff=[seam_path(palm_rows[1:4],k)[0] for k in range(40)]
    seamline('Bound wrist',cuff,.00101,gloves,True)
    rows=[]
    back=Vector((0,0,1) if holding_cup else (1,0,0))
    for i,(x,y,z,w,d) in enumerate(thumb):
        ahead=Vector(thumb[min(len(thumb)-1,i+1)][:3])
        behind=Vector(thumb[max(0,i-1)][:3])
        axis=(ahead-behind).normalized()
        u=back.cross(axis).normalized()
        v=axis.cross(u)
        ring=[]
        for j in range(16):
            a=j*tau/16
            r=w+.46*sin(2*a+2.77*i)
            ring.append(Vector((x,y,z))+u*(r*cos(a))+v*(d*sin(a)))
        rows.append(row(ring))
    for k in (2,10):
        turn_seam('Thumb gusset seam',rows[1:],k,.00057)
    surface('Thumb gusset',[[verts[i] for i in r] for r in rows],gloves,sub=1)


def stitches(points, radius=.0005, step=.0062, thread=None):
    """Short lengths of waxed linen along the welt."""
    pts=[Vector(p) for p in points]
    verts,faces=[],[]
    for a,b in zip(pts,pts[1:]):
        d=(b-a).normalized()
        u=d.orthogonal().normalized()*radius
        v=d.cross(u)
        n=max(1,round((a-b).length/step))
        for j in range(n):
            root=len(verts)
            for t in ((j+.12)/n,(j+.88)/n):
                p=a.lerp(b,t)
                verts.extend([p+u,p+v,p-u,p-v])
            for i in range(4):
                k=(i+1)%4
                faces.append((root+i,root+k,root+4+k,root+4+i))
    mesh('Linen saddle stitching',verts,faces,thread or piping)


def attache():
    x,y,z=.294,-.069,.755
    start=set(bpy.context.scene.objects)
    box('Soft leather gusset',(x,y,.529),(.097,.391,.274),gloves,.018,steps=5)
    for s in (-1,1):
        ox=x+s*.0485
        box('Case panel',(ox,y,.529),(.012,.393,.276),hide,.006)
        box('Reinforced mouth',(ox+s*.005,y,.627),(.014,.396,.083),hide,.005)
        piping_path=[]
        for a,b,t0 in ((1,1,0),(-1,1,.5),(-1,-1,1),(1,-1,1.5)):
            for j in range(5):
                t=(t0+j/8)*pi
                piping_path.append((ox+s*.006,y+a*.183+.012*cos(t),.529+b*.124+.012*sin(t)))
        seamline('Leather welt',piping_path,.0023,gloves,True)
        stitches([(ox+s*.0065,y+dy,.529+dz) for dy,dz in [
              (-.189,.055),(-.189,-.124),(-.181,-.130),(.181,-.130),(.189,-.124),(.189,.055)]])
        stitches([(ox+s*.012,y-.189,.594),(ox+s*.012,y+.189,.594)])
        for k in (-1,1):
            # Rolled strap, brass loops and box lock.
            v=y+k*.124
            box('Roll strap',(ox+s*.010,v,.600),(.013,.035,.146),gloves,.005)
            box('Slide clasp',(ox+s*.019,v,.583),(.008,.029,.041),brass,.003)
            box('Spring lock',(ox+s*.024,v,.583),(.009,.020,.024),rim,.002)
            pill('Rivet',(ox+s*.030,v,.583),.003,brass,n=10)
            for dz in (.544,.641):
                pill('Stud',(ox+s*.017,v,dz),.003,brass,n=10)
            box('Corner foot',(x+s*.032,y+k*.156,.388),(.012,.029,.009),brass,.003)
    for k in (-1,1):
        box('End pleat',(x,y+k*.197,.532),(.017,.007,.242),hide,.003)
        box('Handle anchor',(x,y+k*.071,.667),(.052,.048,.013),gloves,.004)
        box('Brass shackle',(x,y+k*.071,.677),(.032,.022,.018),brass,.004)
        for side in (-1,1):
            pill('Head stud',(x+side*.020,y+k*.071,.673),.0033,brass,n=10)
    path=[(x,y+v,w) for v,w in ((-.071,.684),(-.070,.711),(-.065,.742),(-.050,.754),
                   (-.026,.755),(.026,.755),(.050,.754),(.065,.742),(.070,.711),(.071,.684))]
    tube('Wrapped handle',path,.013,gloves,sides=14,steps=3)
    tube('Natural edge',[(x+.012,v,w) for _,v,w in path],.0015,hide,sides=6,steps=3)
    # Embossed maker's device on the gusset beside the brass key tag.
    rod('Key medallion',(x,y-.201,.614),(x,y-.205,.614),.019,brass,segments=24)
    bolt(x,y-.206,.614,.013,gloves)
    nappa((x,y,z), holding_cup=False)
    turn(start,(x,y,z),-13.)


def arms():
    r=(-.198,.007,1.355)
    part('ArmR',r)
    sleeve(-1,r,(-.275,-.039,1.049),(-.293,-.287,1.223))
    part('WristR',(-.293,-.287,1.223))
    coffee()
    l=(.198,.004,1.354)
    part('ArmL',l)
    sleeve(1,l,(.267,.018,1.087),(.294,-.069,.837))
    part('WristL',(.294,-.069,.837))
    attache()


def tail():
    # Curled black drake feathers emerge through the vent at the rear.
    part('Chest')
    for sign in (-1,1):
        for i in range(4):
            a=sign*(.013+i*.014)
            sweep('Tail covert',[(.6*a,.099,.85,.023,.011),
                 (a,.140,.854,.021,.013),(1.13*a,.190-i*.005,.868-i*.005,.019,.009),
                 (1.08*a,.234-i*.010,.888-i*.005,.012,.006),
                 (.95*a,.245-i*.010,.896-i*.005,.001,.001)],
                  pine if i<3 else collar,segments=10)
        sweep('Curled drake feather',[(sign*.01,.121,.844,.019,.007),
              (sign*.012,.178,.858,.021,.009),(sign*.014,.233,.883,.018,.008),
              (sign*.018,.266,.924,.012,.005),(sign*.018,.252,.952,.010,.004),
              (sign*.017,.220,.953,.006,.003),(sign*.013,.211,.928,.0007,.001)],
              pine,segments=10)


def build():
    palette()
    legs()
    jacket()
    tail()
    arms()
    head()
