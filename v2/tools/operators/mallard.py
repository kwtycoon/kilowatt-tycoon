"""Mallard McCharge, in metres. Z is up, the drake looks down the -Y axis.

The feather lay, keratin bill, suit pattern, footwear and hand-held objects
are all modelled here. Run studio.py mallard --preview to inspect the GLB.
"""
from studio import *
from bisect import bisect_right
from random import Random
import numpy as np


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


def lay(obj, coordinates, name='Lay'):
    """UV distances in metres, preserved through assembly and contact bake."""
    data=obj.data
    indices=np.empty(len(data.loops),np.int32)
    data.loops.foreach_get('vertex_index',indices)
    uv=data.uv_layers.new(name=name)
    uv.uv.foreach_set('vector',np.asarray(coordinates,np.float32)[indices].ravel())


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
    return m

def material(name, rgb, rough, finish, metal=0):
    value = mat(name, rgb, rough, metal)
    value['finish'] = finish
    return value


def hazel():
    """Radial stroma under a smooth cornea. The amber ring is visible
    between the dark pupil and a thin, shaded outer limbus.
    """
    from surfaces import SIZE, _texture
    y,x=(np.mgrid[:SIZE,:SIZE]+.5-SIZE*.5)/(SIZE*.46)
    r=np.hypot(x,y)
    a=np.arctan2(y,x)
    rng=np.random.default_rng(471)
    branches=a+.028*np.sin(9*a+5*r)+.014*np.sin(16*a-2*r)
    fibres=.29*np.cos(47*branches+3.1*r)+.19*np.cos(109*a-7.3*r)
    fibres+=.16*np.sin(67*a+13*r)+.12*np.sin(17*a)+.06*rng.standard_normal(x.shape)
    fringe=np.clip((1.01-r+.009*np.sin(31*a))/.105,0.,1.)
    amber=np.exp(-((r-.807+.009*np.cos(13*a))/.058)**2)
    shadow=1.-.27*np.clip(y+.19,0.,1.)
    light=(1.+fibres)*(.19+.81*fringe)*shadow
    colour=np.stack((.193+.093*amber,.055+.043*amber,.012+.0079*amber),axis=2)
    colour*=light[:,:,None]
    # Byte images store sRGB values. Keep the average close to the original
    # hazel albedo after the texture is decoded in the game.
    colour=np.where(colour<.0031308,12.92*colour,1.055*colour**(1./2.4)-.055)
    orm=np.ones_like(colour)
    orm[:,:,1]=.153+.061*r
    normal=np.zeros_like(colour)
    normal[:,:,0]=.021*x
    normal[:,:,1]=.021*y
    normal[:,:,2]=np.sqrt(1.-.021**2*r*r)
    value=material('Deep hazel iris','FFFFFF',.2,'plain')
    value['authored_uv']=True
    graph=value.node_tree
    shader=graph.nodes.get('Principled BSDF')
    def source(name,data,colour=False):
        node=graph.nodes.new('ShaderNodeTexImage')
        node.image=_texture(name,data,colour)
        return node.outputs['Color']
    graph.links.new(source('Hazel',colour,True),shader.inputs['Base Color'])
    split=graph.nodes.new('ShaderNodeSeparateColor')
    graph.links.new(source('Corneal gloss',orm),split.inputs[0])
    graph.links.new(split.outputs[1],shader.inputs['Roughness'])
    bump=graph.nodes.new('ShaderNodeNormalMap')
    graph.links.new(source('Corneal arc',.5+.5*normal),bump.inputs['Color'])
    graph.links.new(bump.outputs[0],shader.inputs['Normal'])
    return value


def palette():
    global pine, spruce, jade, collar, bib, beak, amber, ink, rim, glass, brass
    global patina, horn, iris, pupil, down, gleam, suede, naris
    global suit, facing, chalk, seam, shirt, silk, oxblood, gloves, calf, sole, hide, piping, cup
    pine = material('Midnight blue crown', '152E34', .74, 'feathers', .015)
    spruce = material('Bottle green plumage', '184034', .70, 'feathers', .022)
    jade = material('Iridescent drake barbs', '2D5843', .68, 'feathers', .034)
    down = material('Soft cheek down', '7D877A', .80, 'feathers', .025)
    collar = material('Ivory neck ring', 'DEDAC7', .66, 'feathers')
    bib = material('Chestnut mantle', '533332', .59, 'feathers')
    beak = material('Ochre keratin', 'BE8D2B', .73, 'keratin')
    amber = material('Warm lower mandible', '754628', .79, 'keratin')
    patina = material('Olive freckles', '5E4828', .77, 'keratin')
    horn = material('Pale worn horn', 'DBC08D', .68, 'keratin')
    ink = material('Orbital margin', '211C1B', .47, 'plain')
    naris = material('Narial lining', '160E08', .94, 'plain')
    rim = material('Espresso acetate', '38251D', .36, 'plastic')
    glass = material('Smoky polarised glass', '18232A', .117, 'plain', .04)
    glass.surface_render_method = 'BLENDED'
    glass.node_tree.nodes.get('Principled BSDF').inputs['Alpha'].default_value = .226
    iris = hazel()
    pupil = material('Corneal reflections', '0B0809', .085, 'plain')
    gleam = material('Corneal catchlight', 'E0E4D7', .075, 'plain')
    brass = material('Antique brass fittings', 'C19C60', .29, 'metal', .84)
    suit = material('Aubergine worsted', '402E4B', .72, 'worsted')
    facing = material('Plum grosgrain', '513555', .54, 'twill')
    chalk = material('Muted lavender thread', '6B5870', .68, 'plain')
    seam = material('Bound buttonholes', '201725', .62, 'plain')
    shirt = material('Ivory poplin', 'E5DFD3', .65, 'twill')
    silk = material('Burgundy jacquard', '822137', .42, 'twill', .075)
    oxblood = material('Knotted silk', '541422', .48, 'twill')
    gloves = material('Espresso nappa', '382821', .43, 'saddle')
    suede = material('Suede repairs', '513739', .74, 'saddle')
    calf = material('Burnished calfskin', '382721', .31, 'saddle')
    sole = material('Stacked heel and sole', '1D191C', .57, 'rubber')
    hide = material('Chestnut bridle leather', '76412A', .43, 'saddle')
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


# The head is a continuous surface through the full throat, cheek, eye
# socket and domed skull. Neck ring and chin remain attached while turning.
SKULL = [
    # height, centre y, lateral and longitudinal radii
    (1.405,.010,.101,.104), (1.435,.010,.097,.102),
    (1.463,.009,.089,.096), (1.485,.009,.085,.095),
    (1.514,.005,.086,.097), (1.538,.003,.088,.103),
    (1.557,-.001,.093,.112), (1.577,-.010,.101,.125),
    (1.603,-.017,.108,.137), (1.632,-.022,.110,.143),
    (1.661,-.026,.106,.145), (1.688,-.029,.102,.143),
    (1.708,-.029,.102,.137), (1.733,-.026,.101,.126),
    (1.757,-.021,.094,.109), (1.778,-.015,.078,.086),
    (1.791,-.009,.058,.061), (1.797,-.007,.037,.041),
    (1.800,-.006,.012,.014), (1.8005,-.006,.001,.001),
]

EYE_ANGLE = .823
EYE_LEVEL = 1.69


def brow(a):
    h=abs(a)-EYE_ANGLE
    # The eye above the cup is slightly hooded. Its partner is raised.
    return EYE_LEVEL + (.014 if a<0 else .022) + .019*h - .017*h*h


def skull(a, z):
    cy, rx, ry = sample(SKULL, z)
    t = abs(a)
    # Flesh at the rear of the gape and around the orbital ridge.
    cheek = math.exp(-((t-.95)/.45)**2 - ((z-1.626)/.032)**2)
    socket = math.exp(-((t-EYE_ANGLE)/.29)**2 - ((z-EYE_LEVEL)/.016)**2)
    orbit = math.exp(-((t-.93)/.42)**2 - ((z-brow(a))/.012)**2)
    nape = math.exp(-((t-pi)/.83)**2 - ((z-1.557)/.073)**2)
    crown = math.exp(-((t-pi)/1.22)**2 - ((z-1.708)/.063)**2)
    crown*=min(1.,max(0.,(1.8-z)/.027))
    relief = .009*cheek - .006*socket + .009*orbit + .007*nape + .014*crown
    return Vector(((rx+relief)*sin(a), cy-(ry+relief)*cos(a), z))


def head_frame(a,z):
    p = skull(a,z)
    u = (skull(a+.002,z)-skull(a-.002,z)).normalized()
    n = u.cross(skull(a,z+.0004)-skull(a,z-.0004)).normalized()
    return p,u,n.cross(u),n


def vane(batch, rng, p, d, w, n, length, width, lift, ruff):
    """Fold a single vane and separate its trailing barbs.

    Keep the centreline on one of 32 illustrated shafts. Independent bend,
    sweep and side widths break up aligned highlights over the skull.
    """
    verts,faces,uv=batch
    start=len(verts)
    u=(rng.randrange(8)+.5)*.008
    v=rng.randrange(4)*.016+.001
    du=.0032*rng.uniform(.94,1.065)
    drift=rng.uniform(-.42,.42)*width
    curl=rng.uniform(-.32,.32)*width
    fold=rng.uniform(.044,.113)*width
    roll=rng.uniform(-.085,.085)
    shaft=[]
    for t,r in ((0.,0.),(.30,1.),(.599,.81),(.803,.51),(1.,0.)):
        # The base is pressed into the undercoat while the free half rides
        # over its neighbour. A slight twist separates the left and right webs.
        turn=t*t*drift+4*t*(1-t)*curl
        arch=lift*(1.55*t-.55*t*t)-.00064*(1.-t)**3
        m=p+d*((t-.284)*length)+w*turn+n*arch
        shaft.append(m)
        for s in ((-1,0,1) if r else (0,)):
            wing=s*r*rng.uniform(.82,1.12)
            edge=wing*width
            verts.append(m+w*edge+n*(edge*roll*t-abs(wing)*fold))
            uv.append((u+s*du*r,v+.014*t))
    faces.extend(tuple(start+i for i in f) for f in (
        (0,1,2),(0,2,3),(1,4,5,2),(2,5,6,3),
        (4,7,8,5),(5,8,9,6),(7,10,8),(8,10,9)))
    # Feather barbs follow the shaft at an acute angle. The narrowest,
    # most flexible ends turn into light-catching strands along the outline.
    for side in (-1,1):
        for j in range(2+(rng.random()<.21+.59*ruff)):
            t=(j+rng.random())*.29
            a=rng.uniform(.20,.45)
            b=rng.uniform(.22,.43)
            root=shaft[1].lerp(shaft[2],t)+w*side*width*a
            tip=shaft[2].lerp(shaft[4],t+.20)+w*side*width*(1.16-.64*t)
            tip+=d*length*rng.uniform(-.02,.135)+n*lift*rng.uniform(.05,.55)
            i=len(verts)
            verts.extend((root-w*width*b*.5,tip,root+w*width*b*.5))
            uv.extend(((u+du*(a*side-b*.5),v+.004+.004*t),
                       (u+du*(.92-.58*t)*side,v+.009+.005*t),
                       (u+du*(a*side+b*.5),v+.004+.004*t)))
            faces.append((i,i+1,i+2))


# Direction and lift of the short overlapping facial tracts.
FEATHER_LIFT = .92


def bell(x):
    return math.exp(-x*x)


def dome(p):
    # Leave room for the free ends of the crown inside the height limit.
    h = min(1.,max(0.,(p.z-1.732)/.068))
    p.z -= .012*h*h*(3.-2.*h)
    return p


def comb(p, a, z, u, v, angle, length, lift):
    # Neighbouring feathers lift and part together.
    cheek = bell((abs(a)-1.36)/.81)*bell((z-1.603)/.058)
    high = bell((z-1.76)/.05)
    curl = .65*sin(18*a+z*203+1.36*sin(a*5+z*71))+.35*sin(33*a-z*361)
    wake = FEATHER_LIFT*(1.13*cheek+.97*high+.21)
    angle += .44*curl*wake
    # The part runs from forehead to nape, so the tip direction
    # remains continuous across the pole of the head.
    d = u*cos(angle)+v*sin(angle)
    if z > 1.73:
        wind = Vector((-.38+.16*curl,1.,.14))
        flow = u*wind.dot(u)+v*wind.dot(v)
        sweep = min(1.,(z-1.73)/.062)
        d = d.lerp(flow.normalized(),sweep*sweep).normalized()
        wave = sin(263*p.x+87*p.y+2.*sin(p.y*54-p.x*42))*.5+.5
        tuft = bell((z-1.789)/.037)*(.27+.73*wave)
        d = (d+u.cross(v)*tuft*.43).normalized()
        lift += FEATHER_LIFT*tuft*(.0032+.0021*curl)
        length += FEATHER_LIFT*tuft*.010
    return d,length*(1.+.45*wake),lift*(1.+wake*(.96+.96*curl))


def coverts(batches):
    """Grouped low fans of split vanes. All fine detail fades with Plumes."""
    rng = Random(71372)

    def fan(a,z,slope,length,lift,count,grey=0,spread=.0034):
        p,u,v,n = head_frame(a,z)
        flow = (u*(1 if a>0 else -1)+v*slope).normalized()
        across = n.cross(flow)
        base = rng.choice((pine,spruce,spruce,jade))
        for j in range(count):
            delta = (j+.5)/count-.5
            q = p+across*(delta*2*spread)+flow*rng.uniform(-.002,.002)
            q += n*rng.uniform(-.0006,.00075)
            d = (flow+across*(delta*.31+rng.uniform(-.08,.08))).normalized()
            colour = down if rng.random()<grey else base
            width = rng.uniform(.00064,.00157)*(1.-.55*abs(delta))
            size = length*(.7+.35*FEATHER_LIFT)*rng.uniform(.75,1.16)
            tip = lift*(.26+.80*FEATHER_LIFT)*(1.-.56*abs(delta))*rng.uniform(.85,1.20)
            vane(batches[colour],rng,q,d,n.cross(d),n,size,width,tip,.93)

    for side in (-1,1):
        # The outer brow sweeps past the hinge, with a break on the
        # coffee side. Keep the ends clear of the moving eyelids.
        for _ in range(27):
            a=side*rng.uniform(.51,1.13)
            h=brow(a)+rng.uniform(.002,.010)+.002*sin(17*a)
            if side<0 and .864<abs(a)<.904:
                continue
            fan(a,h,.13+.16*cos(8*a),.023,.011,4,.16,.0025)

        # Longer, swept cheek tips and patches of winter down.
        for _ in range(68):
            a=side*rng.uniform(.57,2.33)
            z=rng.uniform(1.55,1.666)
            flank=bell((abs(a)-1.45)/.80)*bell((z-1.616)/.051)
            ruffle=sin(22*a+173*z+sin(5*a+47*z))
            stripe=bell((z-1.651+.031*(abs(a)-.78)-.004*sin(a*7))/.012)
            salt=.014+.54*stripe*bell((abs(a)-1.22)/.56)
            fan(a,z,-.55+.39*ruffle,.019+.019*flank,
                .004+(.011+.004*ruffle)*flank,3,salt)

        # Follow the beak down into the throat. Short feathers soften the
        # otherwise straight cut where the bill meets the face.
        for _ in range(18):
            z=rng.uniform(1.577,1.639)
            a=side*rng.uniform(.48,.70)
            fan(a,z,-1.05+.27*sin(z*200),.015,.0065,3,.19,.0018)

    crown(batches)


def crown(batches):
    """Stacked, swept groups with free ends at staggered heights."""
    rng=Random(27136)
    for _ in range(86):
        a=rng.uniform(-3.14,3.14)
        h=rng.uniform(1.739,1.799)
        p,u,v,n=head_frame(a,h)
        p=dome(p)
        side=1 if a>0 else -1
        wind=Vector((-.48+side*.27+.24*sin(12*a),1.,.74))
        flow=(wind-n*wind.dot(n)).normalized()
        across=n.cross(flow)
        fall=bell((h-1.78)/.038)
        amount=(.74+.26*sin(11*a+h*178))*(.66+.34*fall)
        layer=rng.choice((pine,pine,pine,spruce))
        length=(.023+.023*fall)*rng.uniform(.81,1.09)
        bank=rng.uniform(.32,.91)*amount
        for i in range(7):
            sway=(i-3.)/3.
            group=1.-.41*abs(sway)
            root=p+across*(.0062*sway)+flow*rng.uniform(-.004,.004)
            root-=n*rng.uniform(.0004,.0023)
            d=(flow+n*bank*group+across*(sway*.22+rng.uniform(-.09,.09))).normalized()
            scale=length*(.82+.18*group)*rng.uniform(.79,1.16)
            # Separate each tier, keeping space for the loose barbs.
            reach=1.806+.006*amount-root.z
            if d.z*scale*.716>reach:
                scale=reach/(d.z*.716)
            tone=jade if rng.random()<.064 else layer
            vane(batches[tone],rng,root,d,n.cross(d).normalized(),n,scale,
                   rng.uniform(.0013,.0029)*group,rng.uniform(.0023,.0049),.87)


def plumage(pivot):
    rng = Random(231)
    def boundary(a):
        return 1.484 + .0031*cos(3*a+.17) + .0016*sin(7*a) + .0014*cos(a)
    segments = 88
    for lo, hi, color in ((1.405,1.483,bib), (1.483,1.499,collar),
                          (1.499,1.72,spruce), (1.72,1.8005,pine)):
        rings = []
        cuts = max(2, round((hi-lo)/.005))
        for i in range(cuts+1):
            z = lo+(hi-lo)*i/cuts
            def vertex(a):
                dz = (boundary(a)-1.483)*min(1,max(0.,(1.54-z)*38))
                return dome(skull(a,z+dz))
            rings.append([vertex(-pi+tau*k/segments) for k in range(segments)])
        surface('Contour plumage',rings,color)

    # Each vane has two softly angled webs. They overlap in the direction
    # the feather tracts grow, from the bill across the crown to the nape.
    batches = {m:([],[],[]) for m in (pine,spruce,jade,down,collar,bib)}
    z=1.439
    while z < 1.800:
        _,rx,ry=sample(SKULL,z)
        count=max(8,round(pi*(rx+ry)/(.00445 if z>1.69 else .005)))
        progress=(skull(0,min(1.8005,z+.001))-skull(0,z)).length/.001
        step=.00456/max(1.,progress)
        phase=rng.uniform(0.,1.)
        for j in range(count):
            a=-pi+(j+phase+rng.uniform(-.37,.37))*tau/count
            h=min(1.7998,z+rng.uniform(-.54,.54)*step)
            if abs(a)<.36 and 1.595<h<1.653:
                continue
            if ((abs(a)-EYE_ANGLE)/.146)**2 + ((h-EYE_LEVEL)/.011)**2 < 1:
                continue
            p,u,v,n = head_frame(a,h)
            long=sin(a)
            high=min(1., max(0., (h-1.62)*18))
            ridge=math.exp(-((abs(a)-.93)/.43)**2 - ((h-brow(a))/.009)**2)
            ruff=math.exp(-((abs(a)-1.57)/.72)**2 - ((h-1.589)/.055)**2)
            slope=high*(1.03*cos(a)-.05) - (1.-high)*(.91+.07*cos(a))
            slope+=.12*sin(a*5+h*56) - .14*ruff - .43*ridge
            angle=math.atan2(slope, long)+rng.uniform(-.12,.12)
            ring = h-boundary(a)
            if ring<.002:
                color=bib
            elif ring<.016+.002*cos(a*4.) and abs(a)<2.74:
                color=collar
            else:
                r = rng.random()
                # Hue follows tracts rather than uniformly scattered spots.
                dark=.08+.80*min(1.,max(0.,(h-1.673)*16))+.07*cos(a)
                dark+=.15*sin(h*69+a*2.5)+.21*max(.0,cos(a))-.52*ridge
                green=.24*cos(a-h*51)+.12*sin(a*9+h*110)+.31*ruff+.29*ridge
                color=pine if r<dark else (jade if r>.87-green else spruce)
                if rng.random()<.31*ridge+.057*ruff:
                    color=down
            size=(1.-.5*min(1.,max(0., (h-1.76)*24))) * (1.+.62*ruff-.31*ridge)
            forehead=math.exp(-(a/.87)**2 - ((h-1.732)/.061)**2)
            length=rng.uniform(.011,.021)*size*(1.-.22*forehead)
            width=rng.uniform(.00176,.00317)*(1.-.32*forehead)
            lift=rng.uniform(.00086,.00206)*size+.00140*ruff+.00072*ridge
            if h>1.51:
                p=dome(p)
                d,length,lift=comb(p,a,h,u,v,angle,length,lift)
            else:
                d=u*cos(angle)+v*sin(angle)
            w=n.cross(d)
            vane(batches[color],rng,p,d,w,n,length,width,lift,ruff)
        z+=step
    # Short loose tips along the boundary of the ivory neck ring.
    for j in range(1060):
        a=rng.uniform(-pi,pi)
        if j<670:
            if abs(a)>2.72:
                continue
            z=boundary(a)+rng.uniform(.002,.015)
            color=collar
            length=rng.uniform(.0056,.0155)
        else:
            z=boundary(a)+rng.uniform(.018,.027)
            color=rng.choice((spruce,pine,jade,spruce))
            length=rng.uniform(.005,.013)
        p,u,v,n=head_frame(a,z)
        theta=.28*sin(a)+rng.uniform(-.25,.25)
        d=u*sin(theta)-v*cos(theta)
        w=n.cross(d)
        width=rng.uniform(.00050,.00182)
        lift=rng.uniform(.0023,.0064)
        verts,faces,uv=batches[color]
        lane=(rng.randrange(8)+.5)*.008
        row=rng.randrange(4)*.016+.001
        for k in (-2,-1,0,1,2):
            root=p+width*k*.32*w-d*.002+n*.00025
            mid=root+length*d*.42+lift*n*.67
            tip=root+length*d*rng.uniform(.64,1.25)+lift*n+w*width*k*.43
            tip+=n*rng.uniform(-.0012,.0006)
            i=len(verts)
            verts.extend((root,mid-w*width*.28,mid+w*width*.28,tip))
            uv.extend(((lane+.00045*k,row),(lane+.00083*k-.00057,row+.0058),
                       (lane+.00083*k+.00057,row+.0058),(lane+.00139*k,row+.014)))
            faces.extend(((i,i+1,i+2),(i+1,i+3,i+2)))
    gape_fringe(batches,rng)
    coverts(batches)
    # The silhouette, white collar and underlying coat belong to Head.
    # Parent the individual webs separately to hide subpixel geometry
    # from the wide station camera without cutting holes in the drake.
    part('Plumes',pivot)
    for color,(verts,faces,uv) in batches.items():
        lay(mesh('Overlapping feather webs',verts,faces,color),uv)
    part('Head')


def gape_fringe(batches,rng):
    """Trace the skull/bill intersection. Short cheek feathers overlap
    the rear corners, combing gently toward the longer coverts behind."""
    for side in (-1,1):
        for i in range(71):
            h=1.576+.00132*i

            def inside(a):
                x,y,_=skull(side*a,h)
                y=-y
                w,z,_,low=sample(BILL,y)
                depth=math.sqrt(max(0.,1.-(x/w)**2))
                return abs(x)<w and z-.002-low*depth<h<bill_top(y,x)

            if not inside(0.):
                continue
            left,right=0.,.75
            for _ in range(10):
                mid=(left+right)*.5
                if inside(mid):
                    left=mid
                else:
                    right=mid
            corner=math.exp(-((h-1.604)/.013)**2)
            for j in range(3):
                a=side*(left+.022*j+rng.uniform(-.029,.013))
                p,u,v,n=head_frame(a,h+rng.uniform(-.0008,.0008))
                d=(side*u-v*rng.uniform(.26,.95)).normalized()
                p+=n*(.0013+corner*.0015)
                # The innermost pinfeathers point across the seam. Their
                # roots trace the actual bill intersection on either side.
                if j==0:
                    ripple=.5+.5*sin(h*613+side+1.45*sin(h*279))
                    d=(-side*u*(.32+.44*ripple)-v).normalized()
                    p+=n*(.0028+.0017*ripple)+side*.0012*u
                elif j==1:
                    p+=n*.0022
                w=n.cross(d)
                color=rng.choice((pine,spruce,spruce,down))
                vane(batches[color],rng,p,d,w,n,rng.uniform(.0051,.0106),
                     rng.uniform(.00059,.00195),rng.uniform(.0009,.00198),.61)


# Stations run outwards along the beak. The culmen falls steeply at the
# face, flattens along its length and widens into a rounded spatulate tip.
BILL = [
    # length, half breadth, commissure height, culmen rise, lower depth
    (.082,.042,1.614,.038,.017), (.108,.045,1.610,.056,.022),
    (.132,.049,1.605,.081,.024), (.154,.052,1.599,.086,.023),
    (.173,.053,1.595,.072,.020), (.194,.054,1.591,.056,.018),
    (.224,.053,1.586,.040,.016), (.257,.057,1.582,.030,.013),
    (.289,.062,1.579,.024,.012), (.309,.060,1.577,.023,.011),
    (.324,.051,1.575,.020,.010), (.334,.037,1.574,.015,.008),
    (.339,.022,1.572,.011,.006), (.341,.004,1.569,.006,.003)
]


def commissure(y,x):
    # Very slight irregularity of the meeting line, shared by the closed
    # mandibles. It dies away into the continuous nail and central ridge.
    u=(y-.139)/.201
    fade=max(0.,sin(u*pi))*min(1.,(x/.044)**2)
    return fade*(.00177*sin(u*2.32*pi)+.00041*sin(u*7*pi+x*15)+.0002*sin(u*21*pi))


def bill_top(y, x):
    w,z,d,_=sample(BILL,y)
    t=max(.0,1-(x/w)**2)
    furrow=math.exp(-((abs(x)-w*.46)/.011)**2-((y-.206)/.052)**2)
    # Growth of the horn nail lifts a single uninterrupted plate at the tip.
    nail=math.exp(-((x+.0004)/.0111)**2-((y-.333)/.0105)**2)
    lip=math.exp(-((w-abs(x))/.0017)**2)
    return (z+.004+(d-.004)*t**(1.+5.5*d)-.0036*furrow+.0016*nail
            -.0013*lip+commissure(y,x))


def laid_bill(name, rings, material, n, sign):
    """Unwrap each outer face by transverse arc length."""
    uv=[]
    for ring in rings:
        y=-ring[0][1]
        weights=[(x,z) for x,_,z in ring[:n+1]]
        arc=[0.]
        for a,b in zip(weights,weights[1:]):
            arc.append(arc[-1]+math.dist(a,b))
        center=arc[n//2]
        for j in range(len(ring)):
            if j<=n:
                across=center-arc[j]
            else:
                f=(j-n)/(len(ring)-n)
                across=center-arc[-1]*(1.-f)
            uv.append((.14+sign*across,y-.072))
    if sign>0:
        upper_bill(name,rings,material,n,uv)
    else:
        lay(surface(name,rings,material),uv)


def upper_bill(name,rings,material,n,uv):
    """Open two holes in the original maxilla. Bridge the cut edges to
    rolled, irregular lips and taper into the dark cavity under each lip.
    """
    columns=len(rings[0])
    verts=[v for row in rings for v in row]
    faces=[tuple(reversed(range(columns))),tuple(range(len(verts)-columns,len(verts)))]
    lo=next(i for i,r in enumerate(rings) if -r[0][1]>=.186)
    hi=next(i for i,r in enumerate(rings) if -r[0][1]>=.217)
    cuts=((1,29,40),(-1,n-40,n-29))
    for i in range(len(rings)-1):
        for j in range(columns):
            if lo<=i<hi and any(a<=j<b for _,a,b in cuts):
                continue
            a=i*columns+j
            b=i*columns+(j+1)%columns
            faces.append((a,b,b+columns,a+columns))

    lining=[]
    for side,left,right in cuts:
        ring=[lo*columns+j for j in range(left,right)]
        ring.extend(i*columns+right for i in range(lo,hi))
        ring.extend(hi*columns+j for j in range(right,left,-1))
        ring.extend(i*columns+left for i in range(hi,lo,-1))
        angles=[]
        for k in ring:
            x,y,_=verts[k]
            drift=-y-.202
            angles.append(math.atan2(drift/.016,(x-side*(.022-.13*drift))/.008))
        # Keratin turns inward at the upper edge. The underside slopes away
        # from the surface to leave a true recess in grazing light.
        for width,span,depth in ((.0061,.0141,0.),(.0050,.0123,.00082),
                                  (.00394,.0108,.00112),(.00342,.0103,.00084),
                                  (.00316,.0098,-.00029),(.00308,.00955,-.0013),
                                  (.00316,.00914,-.00321),(.00261,.0071,-.00576),
                                  (.0011,.0043,-.00652)):
            new=[]
            for a in angles:
                along=sin(a)
                transverse=cos(a)
                y=.202+span*along
                center=.022-.13*(y-.202)
                radius=width*(1.-.17*along+.032*sin(5*a+side))
                x=side*center+radius*transverse+side*min(0.,depth)*.25
                z=bill_top(y,x)+depth*(1.+.046*cos(6*a)+.081*side*transverse)
                z+=max(0.,depth)*.39*(.5-.5*along)
                new.append(len(verts))
                verts.append((x,-y,z))
                arc=sum(math.hypot(x/16,bill_top(y,x*(j+1)/16)-bill_top(y,x*j/16))
                        for j in range(16))
                uv.append((.14+side*arc,y-.072))
            for k in range(len(ring)):
                if depth<-.0009:
                    lining.append((len(faces),1 if depth<-.002 else 2))
                faces.append((ring[k-1],ring[k],new[k],new[k-1]))
            ring=new
        lining.append((len(faces),1))
        faces.append(tuple(ring))

    # Compact away the former grid points in each opening.
    visible=sorted({j for f in faces for j in f})
    mapped={old:new for new,old in enumerate(visible)}
    top=mesh(name,[verts[k] for k in visible],
             [tuple(mapped[k] for k in f) for f in faces],material)
    top.data.materials.append(naris)
    top.data.materials.append(amber)
    for k,index in lining:
        top.data.polygons[k].material_index=index
    lay(top,[uv[k] for k in visible])


def keratin():
    """Pigment spots, fine growth lines and translucent wear on the rim."""
    rng=Random(295)
    spots={m:([],[]) for m in (amber,patina,horn)}
    for s in (-1,1):
        for i in range(59):
            y=rng.choice((rng.uniform(.157,.324),rng.uniform(.158,.218)))
            w,z,_,_=sample(BILL,y)
            x=s*w*rng.uniform(.07,.93)
            if ((abs(x)-.022)/.006)**2 + ((y-.202)/.015)**2 < 1.25:
                continue
            m=rng.choice((amber,patina,patina,horn))
            r=rng.uniform(.00013,.00066)*(1+.39*(y<.198))
            l=r*rng.uniform(.71,2.21)
            verts,faces=spots[m]
            start=len(verts)
            for k in range(7):
                a=tau*k/7
                u=x+r*cos(a)*rng.uniform(.7,1.15)
                v=y+l*sin(a)
                verts.append((u,-v,bill_top(v,u)+.00019))
            faces.append(tuple(reversed(range(start,start+7))))
        for i in range(12):
            y=rng.uniform(.206,.304)
            w,_,_,_=sample(BILL,y)
            x=s*w*rng.uniform(.32,.87)
            dx,dy=s*rng.uniform(-.002,.003),rng.uniform(.004,.017)
            line=[]
            for j in range(5):
                t=j*.25
                u=x+dx*t+.00053*sin(t*pi)
                v=y+dy*t
                line.append((u,-v,bill_top(v,u)+.00017))
            seamline('Growth line',line,.000117,rng.choice((amber,horn)))
    for m,(verts,faces) in spots.items():
        mesh('Bill freckles',verts,faces,m)


def wear_rim(objects):
    # Shared displacement along the jaw keeps the nail and seam closed.
    for obj in objects:
        for v in obj.data.vertices:
            x,y,_ = v.co
            y=-y
            span=sample(BILL,y)[0]
            rim=bell((abs(x)-span)/.009)
            # A slight lift at one corner, echoed by the lower jaw.
            lift=(.0028 if x<0 else -.001)*bell((y-.155)/.034)
            v.co.z += lift*bell((abs(x)-span)/.016)
            if y<.176:
                continue
            nick=bell((y-(.272 if x<0 else .306))/.009)
            weather=sin(262*y+.7)*.00036+sin(400*y)*.00015-.0016*nick
            v.co.x += (1 if x>0 else -1)*rim*weather
            v.co.z += rim*(.0007*sin(146*y+38*x)+.00048*nick)
        obj.data.update()


def bill():
    start=set(bpy.context.scene.objects)
    top, bite, lower=[],[],[]
    stations=[]
    for a,b in zip(BILL,BILL[1:]):
        count=14 if .17<=a[0]<=.20 else 5
        stations.extend(a[0]+(b[0]-a[0])*j/count for j in range(count))
    stations.append(.341)
    for y in stations:
        w,z,d,low=sample(BILL,y)
        a,b,c=[],[],[]
        for k in range(97):
            x=w*cos(pi*k/96)
            a.append((x,-y,bill_top(y,x)))
        for k in range(1,16):
            t=pi*(1+k/16)
            x=w*cos(t)
            a.append((x,-y,z+.0027-.00285*math.sqrt(-sin(t))+commissure(y,x)))
        for k in range(32):
            t=tau*k/32
            x=w*cos(t)
            b.append((x*.978,-y+.00055,z-.0006+.00225*sin(t)+commissure(y,x)))
        for k in range(65):
            t=pi*(1+k/64)
            x=w*.963*cos(t)
            c.append((x,-y+.0013,z-.002+(low-.0005)*sin(t)+commissure(y,x)))
        for k in range(1,12):
            t=pi*k/12
            x=w*.963*cos(t)
            c.append((x,-y+.0013,z-.002+.0024*sin(t)+commissure(y,x)))
        top.append(a); bite.append(b); lower.append(c)
    laid_bill('Culmen and maxilla',top,beak,96,1)
    surface('Closed commissure',bite,ink)
    laid_bill('Lower jaw',lower,amber,64,-1)
    for sign in (-1,1):
        for i in range(27):
            y=.15+i*.0057
            w,z,_,_=sample(BILL,y)
            z+=commissure(y,sign*w)
            seamline('Lamella',[(sign*w*.964,-y,z-.002),(sign*w*.95,-y-.0014,z-.004)],
                     .00029,beak)
    keratin()
    wear_rim(set(bpy.context.scene.objects)-start)


def upper_lid(s):
    # Use the same opening for the fixed rim and both blink morphs.
    return .00835 if s<0 else .00988


def eye(s):
    p,u,v,n=head_frame(s*EYE_ANGLE,EYE_LEVEL)
    p+=n*.002
    eye_radius=.0151
    pill('Orbital globe',p,eye_radius,ink,n=32)
    # The orbits sit on the sides of the skull. Aim the irises a little
    # forwards, with the corneal cap following the curvature of the eye.
    aim=Vector((s*.379,-.881,.018)).normalized()
    h=Vector((-aim.y,aim.x,0.)).normalized()
    up=aim.cross(h)
    for name,m,r,offset in (('Hazel iris',iris,.0117,.00023),
                            ('Pupil',pupil,.00885,.00046)):
        rings=[]
        for j in range(8):
            d=r*(1.-j*.14)
            depth=math.sqrt(eye_radius**2-d**2)+offset
            rings.append([p+aim*depth+d*(h*cos(a)+up*sin(a))
                          for a in (tau*k/36 for k in range(36))])
        # Open back so a cap never covers the cornea.
        faces=[(j*36+k,j*36+(k+1)%36,(j+1)*36+(k+1)%36,(j+1)*36+k)
               for j in range(7) for k in range(36)]
        vertices=[q for row in rings for q in row]
        obj=mesh(name,vertices,faces,m)
        if m==iris:
            lay(obj,[(.5+.46*(q-p).dot(h)/r,.5+.46*(q-p).dot(up)/r)
                     for q in vertices],'Complexion')
    # The small secondary glint stays visible as the upper lid lowers.
    for x,z,r in ((-.21,.21,.00117),(-.36,.18,.00047)):
        at=p+(aim+h*x+up*z).normalized()*.01556
        pill('Wet eye',at,r,gleam,n=10)
    def lid(t,scale,lift):
        side=cos(t)*.01535
        z=sin(t)*(upper_lid(s) if sin(t)>0 else .0116)+.12*s*side
        depth=math.sqrt(max(.000009,eye_radius**2-side**2-z**2))
        return p+(u*side+v*z)*scale+n*(depth+lift)
    eyelid=[[lid(tau*i/40,k,d) for i in range(40)] for k,d in
            ((.99,-.0005),(1.,.0015),(1.24,.002),(1.58,-.004),(1.81,-.011))]
    faces=[(j*40+k,(j+1)*40+k,(j+1)*40+(k+1)%40,j*40+(k+1)%40)
           for j in range(4) for k in range(40)]
    mesh('Orbital rim',[q for row in eyelid for q in row],faces,pine)
    seamline('Waterline',eyelid[1],.00094,ink,True)
    # A layered, slightly irregular brow, swept back into the temples.
    rng=Random(136+s)
    for i in range(24):
        a=s*rng.uniform(.49,1.02)
        curl=rng.uniform(.17,.33)
        dz=rng.uniform(-.005,.006)
        line=[]
        for t,r in ((0,.0012),(.31,.00265),(.75,.0022),(1.,.00032)):
            b=a+s*curl*t
            point,_,_,normal=head_frame(b,brow(b)+dz+t*.002)
            point+=normal*(.0049*t+.001*sin(pi*t))
            line.append((*point,r*.66,r))
        sweep('Supraorbital feather',line,rng.choice((pine,spruce,spruce,jade,down)),
              segments=6,sub=0)
    return s,p,u,v,n


def eyelids(eyes,pose,pivot):
    """Fold the upper and lower margins onto the cornea together. The
    lower lid rises farther, meeting the hooded upper lid above centre.
    An intermediate pose keeps both arcs clear of the iris.
    """
    part('Lids',pivot)
    skin=material('Feathered eyelids','1D382F',.71,'plain')
    edge=material('Lid margin','33291F',.54,'plain')
    columns,rows=28,10

    def blink(at):
        sides=[]
        for side,p,u,v,n in eyes:
            for upper in (True,False):
                band=[]
                for j in range(columns+1):
                    a=(j/columns-.5)*(pi-.096)
                    x=.01535*sin(a)
                    span=cos(a)
                    slope=side*.12*x
                    boundary=upper_lid(side) if upper else -.0116
                    start=boundary*span+slope
                    contact=span*.00152+slope
                    margin=start+(contact-start)*at
                    crease=start+(1. if upper else -1.)*(.00053+.0026*span)
                    pts=[]
                    for k in range(rows+1):
                        t=k/rows
                        z=margin*(1.-t)+crease*t
                        # Unfold from the anchored crease. At half closure
                        # both rolls ride a little higher for corneal clearance.
                        r=.01669+.00037*sin(pi*at)*(1.-t)
                        depth=sqrt(max(.0037**2,r*r-x*x-z*z))
                        depth+=span*(.00014*cos(13*t)-.00255*t**3)
                        pts.append(p+x*u+z*v+depth*n)
                    base=pts[0]
                    # A narrow rolled edge projects just beyond the skin.
                    lip=(1. if upper else -1.)*v
                    r=.00034+.00029*span
                    pts.extend((base+r*(n+.51*lip),base+r*1.03*n,
                                base+r*(.72*n-.59*lip),base-r*.24*n))
                    band.append([pose @ q for q in pts])
                sides.append(band)
        return sides

    rest,half,closed=map(blink,(0.,.5,1.))
    for m,indices in ((skin,range(rows+1)),(edge,range(rows+1,rows+5))):
        def points(bands):
            return np.asarray([column[k] for band in bands for column in band for k in indices],
                              np.float32)
        basis=points(rest)
        width=len(indices)
        faces=[]
        for j in range((columns+1)*4):
            if j%(columns+1)==columns:
                continue
            for k in range(width-1):
                i=j*width+k
                faces.append((i,i+1,i+1+width,i+width))
        obj=mesh(m.name,basis,faces,m)
        for name,shape in (('Pose.1.HalfBlink',half),('Pose.2.Blink',closed)):
            delta=points(shape)-basis
            obj.data.attributes.new(name,'FLOAT_VECTOR','POINT').data.foreach_set('vector',delta.ravel())
    part('Head')


def shades():
    before=set(bpy.context.scene.objects)
    def face(x,z):
        return -.187+2.58*x*x+328*x**4+.08*(z-1.691)
    for s in (-1,1):
        def outline(scale,depth=0.):
            loop=[]
            for i in range(64):
                t=tau*i/64
                u=math.copysign(abs(cos(t))**.66,cos(t))
                v=math.copysign(abs(sin(t))**.70,sin(t))
                x=s*(.069+scale*(.046*u*(.986+.051*v)+.0023*v))
                z=1.684+scale*(.026*v+.0031*u)+s*.001
                loop.append((x,face(x,z)+depth,z))
            return loop
        # One optical surface avoids doubling the density of the tint.
        lens=[outline(i/12,-.002*(1-(i/12)**2)) for i in range(1,13)]
        faces=[(j+k,j+(k+1)%64,j+64+(k+1)%64,j+k+64)
               for j in range(0,11*64,64) for k in range(64)]
        faces.append(tuple(reversed(range(64))))
        mesh('Polarised lens',[p for ring in lens for p in ring],faces,glass)
        tube('Hand polished acetate',outline(1.),.00315,rim,False,True,9)
        seamline('Worn edge',outline(1.005,-.0025),.00079,gloves,True)
        rng=Random(302+s)
        brim=outline(1.01,-.0032)
        for j in (4,8,18,25,26,42,51,55):
            a,b=Vector(brim[j]),Vector(brim[j+1])
            start=rng.uniform(.04,.69)
            seamline('Rubbed acetate',[a.lerp(b,start),a.lerp(b,start+rng.uniform(.13,.30))],
                     .00027,hide)
        a=(s*.116,-.095,1.701)
        box('Hinge',a,(.010,.014,.015),rim,.003)
        temple=[a,(s*.121,-.084,1.699),(s*.122,-.067,1.697),
                (s*.116,-.020,1.692),(s*.110,.022,1.685),(s*.084,.061,1.667)]
        sweep('Folded temples',[(*p,.0032,h) for p,h in zip(temple,(.006,.006,.0047,.004,.004,.003))],
              rim,segments=10)
        for z in (1.698,1.704):
            pill('Brass pin',(s*.116,-.102,z),.0014,brass,n=8)
        tube('Nose pad arm',[(s*.024,-.184,1.684),(s*.022,-.178,1.681),
             (s*.020,-.170,1.673)],.0017,brass,sides=8)
        pill('Nose pad',(s*.020,-.170,1.671),(.005,.008,.009),rim)
    tube('Saddle bridge',[(-.024,-.185,1.693),(-.012,-.190,1.698),
         (0,-.191,1.699),(.012,-.190,1.698),(.024,-.185,1.693)],.0031,rim)

    # Settle the bridge a little lower on the bill. Move both lenses,
    # nose pads, temples and hardware as one solid assembly.
    pivot = (0.,-.180,1.687)
    pose = Matrix.Translation((0.,0.,-.0055))
    pose @= Matrix.Translation(pivot) @ Matrix.Rotation(-.027,4,'Y')
    pose @= Matrix.Translation(tuple(-c for c in pivot))
    bpy.context.view_layer.update()
    for obj in set(bpy.context.scene.objects)-before:
        obj.matrix_world = pose @ obj.matrix_world


def head():
    pivot=(0.,.003,1.488)
    part('Head',pivot)
    start=set(bpy.context.scene.objects)
    plumage(pivot)
    bill()
    eyes=[eye(s) for s in (-1,1)]
    shades()
    pose=turn(start,pivot,-9.,-.9)
    eyelids(eyes,pose,pivot)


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
            thread=along.normalized()*(.00038+.000068*sin(17*i+3*k))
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
        return Vector((x+u*.001115,y+v*.001,h*.001105))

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
        box('Heel tread',world(0,v,1.15),(length*.001115,.0069,.00255),sole)
    for j in range(11):
        v=-184+j*8.42
        width,_,medial=sample(last,v)
        for s in (-1,1):
            # Short chevron bars with a clear flex channel at the centre.
            pts=[]
            for w,t in [(4,-5),(width-6,0),(width-6,5.5),(4,.5)]:
                pts.append(world(s*w-sign*medial,v+t,ground(v+t)))
            surface('Forepart tread',[pts,[p+Vector((0,0,.00286)) for p in pts]],sole,smooth=False)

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
    rng=Random(239+sign)
    for i in range(31):
        a=rng.uniform(.54,1.41)*rng.choice((1,-1))
        v=rng.uniform(-210.,-181.)
        length=rng.uniform(1.2,6.7)
        angle=rng.uniform(-.29,.29)
        seamline('Toe scuff',[point(v+length*t,a+angle*t,.14) for t in (0,.44,1)],
                 rng.uniform(.00011,.00030),hide)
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
        x,y=s*.134,s*.046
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
            wrinkle=(breakage*.0041+knee*.0038)*sin(4*t+z*87+s*.46)+.0018*cos(3*t+z*12)
            dz=breakage*(.010*sin(t*2+s)+.012*cos(t-.9)) + knee*.009*sin(t*2.5)
            hem=math.exp(-((z-.095)/.079)**2)
            dz+=.036*max(0.,-sin(t))**3*hem
            b-=(.013*max(0.,-sin(t))-.006*max(0.,sin(t)))*hem
            a-=.008*hem
            volume=.18+.07*math.exp(-((z-.36)/.13)**2)
            return (cx+(a*(1.+volume)+wrinkle)*signed(cos(t),.91),
                    cy+(b*(1.+volume)+crease+wrinkle)*sin(t),z+dz)
        rings=sections(leg,56,sample_leg)
        cloth('Pressed trouser',rings,22)
        seamline('Trouser break',rings[1],.0012,seam,True)
        seamline('Side seam',[row[0 if s==1 else 28] for row in rings],.0011,seam)
    loft('Trouser rise',[(.782,0,.015,.148,.094),(.831,0,.010,.194,.117),
                         (.90,0,.012,.194,.124),(.96,0,.01,.191,.118)],suit)


COAT=[
    (.757,0,.009,.228,.153),(.762,0,.009,.230,.155),
    (.783,0,.009,.232,.155),(.824,0,.009,.230,.155),
    (.897,0,.001,.221,.154),(.964,0,-.010,.217,.160),
    (1.02,0,-.014,.214,.163),(1.064,0,-.016,.211,.165),
    (1.114,0,-.013,.215,.166),(1.175,0,-.009,.226,.169),
    (1.241,0,-.004,.241,.177),(1.304,0,-.001,.255,.179),
    (1.355,0,.003,.261,.167),(1.388,0,.004,.260,.150),
    (1.413,0,.004,.256,.136),(1.432,0,.004,.222,.124),
    (1.452,0,.004,.162,.111),(1.465,0,.004,.109,.094)
]
POWER = .852


def coat_surface(t,z,x,y,rx,ry):
    u,v=cos(t),sin(t)
    split=.068*max(0,1-(z-.757)/.16)**2*abs(v)**32
    # Compression at the waist button and under loaded arms, uninterrupted
    # across the cloth and mirrored in the cut of the lapels.
    waist=math.exp(-((z-1.049)/.087)**2)
    tension=waist*(.0034*sin(z*76+5*t)+.0027*cos(z*55-5*t))
    tension-=.006*math.exp(-((z-1.037)/.019)**2-(u/.17)**2)*max(0.,-v)
    tucks=math.exp(-((z-1.218-.041*u)/.099)**2)*(u*u)
    tension+=tucks*(.0054*sin(61*z-6*v)+.0023*sin(115*z+7*v))
    fullness=.0035*cos(t*12+.18*sin(17*z))*max(0.,1-(z-.757)/.37)
    hem=.007*cos(t*5+1.69)*max(0.,1.-(z-.757)/.209)
    roll=max(0.,(z-1.307)/.158)*u*u
    return (x+(rx+tension)*signed(u,POWER),
            y+(ry+tension+fullness)*signed(v,POWER)-.018*roll,z+split+hem)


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
            fold=.0017*sin(4.7*pi*f+z*21)*sin(pi*f) if name=='Shirt' else 0.
            row.append((x,front(x,z)-gap-roll*sin(pi*f)+fold,z))
        rings.append(row+[(x,y+thickness,z) for x,y,z in row[::-1]])
    surface(name,rings,mat)
    if edge:
        for j in (0,10):
            seamline('Pick stitching',[r[j] for r in rings],.00093,suit)
        # Rubbed seam, including a few slightly lifted lengths of thread.
        crease=[r[10] for r in rings]
        stitches(crease,.00057,step=.0057,thread=chalk)
        if name=='Rolled notch lapel':
            a,b=map(Vector,crease[-4:-2])
            m=(a+b)*.5
            for i in (0,1,2,4):
                p=m+(a-b)*(i-.5)*.16
                seamline('Lapel darn',[p+Vector((.0015,-.00035,-.001)),
                          p+Vector((0,-.0019,0.)),p+Vector((-.0017,-.0003,.002))],
                         .00055,chalk)


def bow():
    for s in (-1,1):
        # An old hand-tied bow, drooping towards the case.
        def tie(x,depth,z,w,h):
            return (s*x,-.184-depth,1.390+z-.099*x*s,w,h)
        sweep('Bow wing',[tie(.003,.001,0,.009,.012),tie(.018,.005,0,.011,.016),
              tie(.048,.003,.001,.013,.024),tie(.063,.000,.002,.010,.029),
              tie(.068,-.001,.004,.008,.03),tie(.070,-.002,.004,.005,.028)],silk,segments=16)
        for u in (-1,1):
            sweep('Tucked silk fold',[tie(.013,.012,0,.003,.002),
                  tie(.041,.016,.004*u,.003,.0027),
                  tie(.066,.006,.002+.013*u,.0005,.0005)],oxblood,segments=8)
    box('Knotted bow',(0,-.19,1.389),(.030,.031,.033),silk,.009,rot=(.005,.16,-.063),steps=4)


def rubbed_edge(ring, axis, seed):
    """Broken yarn ends and abraded patches along the actual folded edge."""
    rng=Random(seed)
    n=len(ring)
    center=sum(map(Vector,ring),Vector())/n
    batches={m:([],[]) for m in (facing,chalk,seam)}
    for _ in range(14):
        j=rng.randrange(n)
        a,b=Vector(ring[j]),Vector(ring[(j+1)%n])
        u=(b-a).normalized()
        v=(a-center).normalized()
        t=rng.uniform(.03,.85)
        for _ in range(rng.randrange(6,19)):
            p=a.lerp(b,t)+u*rng.uniform(-.0065,.0065)
            length=rng.uniform(.0015,.0054)
            lift=rng.uniform(.001,.0024)
            width=rng.uniform(.00022,.00091)
            start=p-axis*.001
            mid=p+lift*v+axis*.0007
            end=p+v*lift*.62+axis*length+rng.uniform(-.0018,.0018)*u
            verts,faces=batches[rng.choice((chalk,chalk,seam,facing,facing))]
            i=len(verts)
            verts.extend((start,mid-u*width,mid+u*width,end))
            faces.extend(((i,i+1,i+2),(i+1,i+3,i+2)))
    for m,(verts,faces) in batches.items():
        mesh('Rubbed fabric edges',verts,faces,m)


def chain():
    # A tailored Albert chain, with the dollar motif as a small pendant.
    def curve(t):
        x=.003-.158*t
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
    cloth('Two-button jacket',rings,56)
    seamline('Centre back seam',[r[28] for r in rings],.0012,seam)
    seamline('Bound hem',rings[1],.0014,seam,True)
    rubbed_edge(rings[0],Vector((0.,0.,-1.)),13)
    panel('Shirt',[(z,-w,w) for z,w in [
          (1.063,.005),(1.142,.040),(1.227,.076),(1.325,.109),
          (1.39,.120),(1.421,.106),(1.452,.083)]],shirt,.006,.002)
    panel('Pleated placket',[(z,-w,w) for z,w in [
          (1.071,.0005),(1.091,.005),(1.125,.013),(1.215,.013),(1.265,.013),
          (1.335,.013),(1.395,.013)]],shirt,.008,.0008)
    for z in (1.167,1.24,1.313):
        pill('Horn stud',(0,front(0,z)-.011,z),(.0054,.003,.0054),rim,n=12)
    loft('Starched collar',[(1.40,0,.003,.110,.115),(1.450,0,.003,.114,.116),
        (1.469,0,.004,.107,.111),(1.471,0,.005,.103,.106),
        (1.471,0,.005,.087,.091)],shirt,44,1)
    for s in (-1,1):
        def pair(name,pts,color,*args):
            panel(name,[(z,s*a*1.23,s*b*1.23) for z,a,b in pts],color,*args)
        pair('Spread collar',[(1.335,.057,.06),(1.379,.024,.075),(1.416,.012,.077),
            (1.445,.025,.068),(1.465,.046,.056)],shirt,.022,.003,.021)
        pair('Rolled notch lapel',[(1.054,-.004,.004),(1.094,.008,.035),
            (1.165,.028,.079),(1.245,.049,.119),(1.311,.068,.146),
            (1.333,.074,.154),(1.351,.077,.108),(1.372,.079,.082)],
            facing,.014,.005,.014,True)
        pair('Gorge',[(1.344,.076,.084),(1.355,.076,.104),(1.368,.074,.146),
              (1.392,.073,.133),(1.413,.072,.113),(1.438,.067,.088),
              (1.451,.061,.072)],facing,.0145,.0045,.014,True)
        for z,mid,wide in ((.908,.143,.132),(1.236,.165,.092)):
            if z>1. and s<0:
                continue
            half=wide*.5
            h=.012 if z>1. else .044
            flap=[(z+d,s*(mid-half),s*(mid+half)) for d in (-h,-h*.96,-.008,0)]
            panel('Pocket flap',flap,suit,.009,.003,.009,True)
            seamline('Pocket welt',[(x,front(x,z)-.01,z) for x in
                                    [s*(mid+k*half/6) for k in range(-6,7)]],.0024,facing)
    for i,x in enumerate((.142,.164,.185)):
        panel('Handkerchief',[(1.235,x-.015,x+.015),(1.25,x-.010,x+.013),
              (1.266+.007*(i==1),x+.004,x+.006)],silk,.007,.002)
    seamline('Overlap',[(.003,front(.003,z)-.0014,z) for z in
              (.824,.875,.914,.991,1.035,1.076)],.0017,seam)
    for z in (.953,1.037):
        y=front(.001,z)-.006
        rod('Horn button',(.001,y,z),(.001,y-.005,z),.010,rim,bevel=.0015,segments=18)
        for s in (-1,1):
            pill('Buttonhole',(.001+s*.002,y-.0053,z),.0011,seam,n=8)
    # Raised thread lips follow the roll on either side of the buttonhole.
    for dy,h,color in ((0.,0.,seam),(.0008,.002,chalk),(.0008,-.002,chalk)):
        line=[]
        for j in range(11):
            t=j/10
            x=.13+.028*t
            z=1.309+.013*t+h
            y=front(x,z)-.0158-.005*sin(pi*(x-.083)/.101)-dy
            line.append((x,y,z))
        seamline('Lapel welt',line,.00085 if h else .00134,color)
    bow()
    chain()


def elbow_patch(rows,sign,at):
    """Suede reinforcement follows the seam around a loaded sleeve."""
    def point(i,t):
        r=rows[i]
        f=t*len(r)/tau
        a=math.floor(f)
        return r[a%len(r)].lerp(r[(a+1)%len(r)],f-a)
    rings=[]
    for offset in range(-7,8):
        i=at+offset
        u=offset/7
        theta=(0. if sign>0 else pi)+.16*sign
        wide=.67*math.sqrt(1.-.991*u*u)
        center=sum(rows[i],Vector())/len(rows[i])
        ring=[]
        for j in range(19):
            p=point(i,theta+wide*(j/9-1.))
            ring.append(p+(p-center).normalized()*.0020)
        rings.append(ring)
    faces=[(i,i+1,i+20,i+19) for i in range((len(rings)-1)*19) if i%19!=18]
    mesh('Buffed elbow patch',[p for ring in rings for p in ring],faces,suede)
    path=[r[0] for r in rings]+rings[-1][1:-1]+[r[-1] for r in rings[::-1]]+rings[0][-2:0:-1]
    seamline('Suede patch binding',path,.00132,calf,True)
    stitches(path+[path[0]],.00049,step=.0042,thread=piping)
    inside=[r[1] for r in rings]+[r[-2] for r in rings[::-1]]
    stitches(inside+[inside[0]],.00058,step=.0042,thread=piping)


def sleeve(sign, shoulder, elbow, wrist):
    top,mid,end=map(Vector,(shoulder,elbow,wrist))
    upper=(mid-top).normalized()
    lower=(end-mid).normalized()
    bend=upper.angle(lower)
    # The elbow is one continuous tube. Several diagonal tucks follow the
    # inside of the bend rather than letting the stripes intersect there.
    rows=[]
    def section(p,d,r,fold=0.,shoulder=0.):
        u=Vector((1,0,0))
        u=(u-d*d.dot(u)).normalized()
        v=d.cross(u)
        row=[]
        p+=shoulder*Vector((-.012*sign,-.017,-.009))
        for i in range(60):
            t=tau*i/60
            slack=.0014*sin(4*t+len(rows)*.55)
            tuck=fold*(.009*cos(t*2+len(rows)*1.14)+.003*sin(t*5))
            drape=shoulder*sign*r*.19*cos(t)
            row.append(p+u*(r+slack+tuck)*cos(t)+v*(r*1.12+slack+tuck)*sin(t)
                       +d*(fold*.012*sin(t*2.0+len(rows)*.23)+drape))
        rows.append(row)
    # Fit an arc between the two tangents. A tightly bent elbow needs
    # enough radius to avoid turning the inner seam back through itself.
    radius=max(.097,.082/math.tan(.5*bend))
    reach=radius*math.tan(.5*bend)
    axis=upper.cross(lower).normalized()
    lead=mid-upper*reach
    center=lead+axis.cross(upper)*radius
    run=(mid-top).length-reach
    for dist,r in ((-.088,.013),(-.086,.035),(-.078,.058),(-.053,.081),(-.019,.093),
                   (.014,.097),(.045,.099),(.078,.098),(.108,.095),(.145,.092),
                   (.177,.087),(.202,.084)):
        if dist<run-.009:
            section(top+upper*dist,upper,r,shoulder=min(1.,max(0.,(.117-dist)/.175)))
    joint=len(rows)+6
    for i in range(13):
        t=i/12.
        turn=Quaternion(axis,bend*t)
        p=center+turn @ (lead-center)
        section(p,turn @ upper,.083+.002*sin(pi*t)-.004*t,.28+.38*sin(t*pi))
    cuff=(end-mid).length
    for dist,r in ((.102,.078),(.13,.077),(.154,.075),(.175,.073),(.193,.070)):
        if reach+.007<dist<cuff-.077:
            section(mid+lower*dist,lower,r,.35)
    for back,r in ((.074,.068),(.056,.064),(.041,.061),(.028,.059),(.022,.058)):
        section(end-lower*back,lower,r,.15 if back>.041 else 0.)
    cloth('Tailored sleeve',rows,20)
    seamline('Sleeve seam',[row[14] for row in rows],.0015,seam)
    seamline('Sleeve hem',rows[-2],.0013,seam,True)
    rubbed_edge(rows[-1],lower,124+sign)
    elbow_patch(rows,sign,joint)
    rod('French cuff',end-lower*.044,end,.0535,shirt,bevel=.0024,segments=28)
    normal=Vector((sign,0,0))
    normal=(normal-lower*normal.dot(lower)).normalized()
    pill('Cufflink',end-lower*.012+normal*.053,.0055,brass,n=12)
    edge=[row[0 if sign>0 else 30] for row in rows[-8:]]
    for j in range(3):
        p=edge[-3-j]
        rod('Kissing sleeve button',p-normal*.002,p+normal*.003,.0066,
            rim,bevel=.001,segments=12)


def bolt(cx,cy,cz,scale,material):
    pts=[(-.04,.94),(-.55,-.08),(-.12,-.08),(-.34,-.94),
         (.53,.12),(.09,.12),(.46,.94)]
    plaque('Charge insignia',[(cx+x*scale,cz+z*scale) for x,z in pts],
           lambda x,z:cy,material,.0018,.0003)


def coffee():
    x,y,z=-.303,-.389,1.274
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
    x,y,z=.338,-.069,.755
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
    r=(-.242,.007,1.355)
    part('ArmR',r)
    sleeve(-1,r,(-.319,-.039,1.049),(-.337,-.287,1.223))
    part('WristR',(-.337,-.287,1.223))
    coffee()
    l=(.242,.004,1.354)
    part('ArmL',l)
    sleeve(1,l,(.311,.018,1.087),(.338,-.069,.837))
    part('WristL',(.338,-.069,.837))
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
