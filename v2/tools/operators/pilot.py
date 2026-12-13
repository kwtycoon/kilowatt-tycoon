"""Optimus Ant's open-face industrial headset and the woman wearing it.

The head uses the full-detail CC0 source of the crowd’s businesswoman
rig before simplification. It is reshaped in model space to fit Ant's collar, with
separate antennae, communication gear and a hinged, lifted eye shield.
"""
import json
import struct
from pathlib import Path
from tempfile import TemporaryDirectory

import bpy
import numpy as np
import studio as st
from studio import Vector, sin, cos, pi


def operator():
    # Preserve the source UV seams, smooth normals and all three PBR maps.
    src = Path(__file__).resolve().parents[3] / 'artwork/v2/ant-pilot.glb'
    raw = src.read_bytes()
    n = struct.unpack_from('<I',raw,12)[0]
    doc = json.loads(raw[20:20+n])
    data = raw[28+n:]
    prim = doc['meshes'][0]['primitives'][0]

    def view(index):
        v = doc['bufferViews'][index]
        start = v.get('byteOffset',0)
        return data[start:start+v['byteLength']]

    def read(name):
        index = prim['indices'] if name == 'indices' else prim['attributes'][name]
        acc = doc['accessors'][index]
        shape = (acc['count'],-1)
        dtype = {5126:'<f4',5123:'<u2',5125:'<u4'}[acc['componentType']]
        return np.frombuffer(view(acc['bufferView']),dtype,offset=acc.get('byteOffset',0)).reshape(shape)

    dense = read('indices').ravel()
    x,h,depth = read('POSITION').T
    # Limit the swept bob under the ear defenders and draw the long nape
    # in where the collar pivots. Pin the cheekbones to the headset centre.
    u = (x-.004)*.921
    side = np.clip((np.abs(u)-.072)/.057,0.,1.)
    u *= 1.-.228*side
    u += .0025*np.sign(u)*np.exp(-((h-1.496)/.038)**2)*np.clip(depth*13.,0.,1.)
    z = 1.456 + (h-1.44)*.92
    y = -depth*.91 - .003
    xyz = np.stack((u,y,z),axis=-1)
    normals = read('NORMAL')[:,[0,2,1]].copy()
    normals[:,1] *= -1
    uv = read('TEXCOORD_0').copy()
    uv[:,1] = 1.-uv[:,1]
    mesh = bpy.data.meshes.new('Dispatcher')
    mesh.from_pydata(xyz.tolist(),[],dense.reshape(-1,3).tolist())
    mesh.update()
    mesh.polygons.foreach_set('use_smooth',np.ones(len(mesh.polygons),bool))
    mesh.normals_split_custom_set_from_vertices(normals.tolist())
    layer = mesh.uv_layers.new(name='Complexion')
    layer.uv.foreach_set('vector',uv[dense].ravel())
    obj = bpy.data.objects.new('Dispatcher',mesh)
    bpy.context.collection.objects.link(obj)

    mat = st.mat('Dispatch lead · face and hair','E8D5C6',.57)
    mesh.materials.append(mat)
    mat['authored_uv'] = True
    graph = mat.node_tree
    bsdf = graph.nodes['Principled BSDF']
    sr = doc['materials'][prim['material']]
    pbr = sr['pbrMetallicRoughness']
    def tex(key,slot,srgb=False):
        img = doc['images'][doc['textures'][slot['index']]['source']]
        with TemporaryDirectory() as root:
            path = Path(root) / ('Dispatcher-'+key+'.jpg')
            path.write_bytes(view(img['bufferView']))
            source = bpy.data.images.load(str(path))
            source.colorspace_settings.name='sRGB' if srgb else 'Non-Color'
            source.pack()
        node = graph.nodes.new('ShaderNodeTexImage')
        node.image=source
        return node.outputs['Color']
    graph.links.new(tex('face',pbr['baseColorTexture'],True),bsdf.inputs['Base Color'])
    normal = graph.nodes.new('ShaderNodeNormalMap')
    normal.inputs['Strength'].default_value=.78
    graph.links.new(tex('detail',sr['normalTexture']),normal.inputs['Color'])
    graph.links.new(normal.outputs[0],bsdf.inputs['Normal'])
    channels=graph.nodes.new('ShaderNodeSeparateColor')
    graph.links.new(tex('roughness',pbr['metallicRoughnessTexture']),channels.inputs[0])
    graph.links.new(channels.outputs[1],bsdf.inputs['Roughness'])
    _eyes(obj)
    seal = st.mat('Head liner','242B33',.62)
    seal['finish'] = 'twill'
    # Higher at the nape, scooped clear of the chin in side views.
    rings = []
    for z,rx,ry,drop in [(1.388,.051,.056,0),(1.418,.054,.055,0),
                           (1.453,.054,.056,.010),(1.481,.054,.059,.033),
                           (1.482,.053,.058,.033),(1.479,.043,.045,.03),
                           (1.456,.034,.037,.02)]:
        for a in (2*pi*j/48 for j in range(48)):
            rings.append((rx*cos(a), ry*sin(a), z - drop*max(-sin(a),0)**2))
    st.mesh('Hinged collar insert',rings,st._strips(48,7),seal,sub=1)


def _opening(t):
    """Inner corner to temple. Heights above ground in millimetres."""
    arch = np.maximum(0., np.sin(np.pi*t)) ** .84
    line = 1566.18 + 1.33*t
    return line - 2.82*arch, line + (6.31 - 1.35*t)*arch


def _cornea():
    # A dedicated material lets the eyes pick up the actual studio lamps.
    # Parameterize in the space of the eyelid opening so the iris is circular
    # in front view and visibly tucked under the upper lid.
    from surfaces import SIZE, _texture
    row, col = np.mgrid[0:SIZE,0:SIZE].astype(np.float32)
    s, v = (col+.5)/SIZE, (row+.5)/SIZE
    u = np.clip((s-.05)/.90,0,1)
    low, high = _opening(u)
    x = 29.1*(u-.487)
    z = low + (high-low)*(v-.05)/.90 - 1569.04
    a = np.arctan2(z,x)
    r = np.hypot(x,z)
    def smooth(lo,hi,val):
        t = np.clip((val-lo)/(hi-lo),0.,1.)
        return t*t*(3.-2.*t)
    def blend(a,b,f):
        return a + f[:,:,None]*(b-a)
    light = np.array([.715,.692,.672])
    blush = np.array([.608,.376,.331])
    white = blend(light,blush,smooth(8.,14.8,np.abs(x)))
    white *= (.76 + .098*np.cos(x*.21))[:,:,None]
    white = blend(white,np.array([.61,.33,.29]),1.-smooth(.042,.125,u))
    # Radial fibre bundles, outer ring, amber inner band and a dark pupil.
    fibres = .07*np.sin(41*a+2.2*r)+.082*np.sin(87*a-.63*r)+.068*np.sin(111*a+1.3*np.cos(5*a))
    warm = np.array([.331,.244,.178])
    brown = np.array([.269,.215,.169])
    hazel = blend(warm,brown,smooth(2.5,4.7,r))
    hazel *= (1.+fibres+.083*np.sin(a*13.)-.12*np.sin(2.*r))[:,:,None]
    hazel = blend(hazel,np.array([.18,.145,.134]),smooth(4.65,5.52,r))
    hazel = blend(np.array([.095,.072,.065]),hazel,smooth(2.12,2.64,r))
    colour = blend(hazel,white,smooth(5.34,6.07,r))
    shade = (1.-.43*smooth(.45,.97,v)) * (.77+.23*smooth(.04,.34,v))
    colour *= shade[:,:,None]
    orm = np.ones_like(colour)
    orm[:,:,1] = .23+.155*smooth(5.,12.,r)+.04*smooth(.78,.98,v)
    # A shallow meniscus and the clear cornea, independent of iris fibres.
    normal = np.zeros_like(colour)
    normal[:,:,0] = .027*x*np.exp(-.024*r*r)
    normal[:,:,1] = .036*z*np.exp(-.024*r*r) + .083*np.cos(v*32.)*np.exp(-v*13.)
    normal[:,:,2] = np.sqrt(1.-normal[:,:,0]**2-normal[:,:,1]**2)
    mat = st.mat('Hazel iris and tear film','FFFFFF',.21)
    mat['authored_uv'] = True
    graph = mat.node_tree
    shader = graph.nodes.get('Principled BSDF')
    def sample(name,rgb,srgb=False):
        tex = graph.nodes.new('ShaderNodeTexImage')
        tex.image = _texture(name,rgb,srgb)
        return tex.outputs['Color']
    graph.links.new(sample('Iris',colour,True),shader.inputs['Base Color'])
    sep = graph.nodes.new('ShaderNodeSeparateColor')
    graph.links.new(sample('Tear film',orm),sep.inputs[0])
    graph.links.new(sep.outputs[1],shader.inputs['Roughness'])
    bump = graph.nodes.new('ShaderNodeNormalMap')
    graph.links.new(sample('Cornea',.5+.5*normal),bump.inputs['Color'])
    graph.links.new(bump.outputs[0],shader.inputs['Normal'])
    return mat


def _upper_lid(socket, faces, skin, lash, depth, rng):
    """Sculpt open, half-closed and closed lids on the actual corneal arc.

    Only the upper lid margin and lashes travel the full distance. The skin
    unfolds from a stationary crease, blending into the existing face.
    """
    columns, rows = (n - 1 for n in socket.shape[:2])
    hairs = []
    for i in range(6,columns):
        t = i/columns
        lift = rng.uniform(.63,1.2)*sin(pi*t*.85)*.00235
        drift = np.sign(socket[i,0,0])*(t-.27)*.00275
        hairs.append((i, lift, drift))

    def at(blink):
        edge, surface = [], []
        for i, column in enumerate(socket):
            x, y, z = column[-1]
            span = sin(pi*i/columns)
            crease = z + .00058 + .0016*span
            back = -.001*depth(x*1000,crease*1000) + .00026
            for j in range(rows+1):
                t = j/rows
                # Walk from the travelling margin to the fixed upper rim.
                v = rows*(1.-blink*(1.-t))
                k = min(rows-1,int(v))
                _, front, h = column[k] + (column[k+1]-column[k])*(v-k)
                h += (crease-z)*t
                front += (back-y)*t*t
                front = min(front, -.001*depth(x*1000,h*1000)+.00025*t**4)
                point = (x,front-.00027*(1.-t**3),h)
                if j == 0:
                    edge.append(point)
                surface.append(point)
        parts = [st.mesh('Upper lid',surface,faces,skin)]
        parts.append(st.tube('Lid margin',[(x,y+.00007,z+.00043) for x,y,z in edge],
                         [.00022+.00058*sin(pi*i/columns) for i in range(columns+1)],
                         skin,sides=7,steps=1))
        parts.append(st.tube('Eyelash roots',edge,
                         [.000168+.000512*sin(pi*i/columns)**.63 for i in range(columns+1)],
                         lash,sides=7,steps=1))
        for i,lift,drift in hairs:
            x,y,z = edge[i]
            # A closed lash points down along the cheek.
            a = blink*1.24
            reach = .00236*cos(a)+lift*sin(a)
            rise = lift*cos(a)-.00236*sin(a)
            parts.append(st.tube('Lash',[(x,y,z),
                              (x+drift*.45,y-.65*reach,z+.5*rise-.32*lift),
                              (x+drift,y-reach,z+rise)],[.00012,.000085,.000025],
                              lash,sides=4,steps=2))
        return parts

    def coords(mesh):
        data = np.empty(len(mesh.vertices)*3, dtype=np.float32)
        mesh.vertices.foreach_get('co',data)
        return data

    st.part('Lids',(0,-.08,1.568))
    rest = at(0.)
    for name, progress in [('Pose.1.HalfBlink',.5),('Pose.2.Blink',1.)]:
        for part, target in zip(rest,at(progress),strict=True):
            delta = coords(target.data) - coords(part.data)
            part.data.attributes.new(name,'FLOAT_VECTOR','POINT').data.foreach_set('vector',delta)
            bpy.data.objects.remove(target,do_unlink=True)
    st.part('Head')


def _eyes(head):
    bpy.context.view_layer.update()
    eye = _cornea()
    lash = st.mat('Lashes','392622',.53)
    line = st.mat('Lower lid','B37666',.72)
    skin = st.mat('Lid margin','C48970',.63)
    def depth(x,z):
        hit,p,_,_ = head.ray_cast((x*.001,-.17,z*.001),(0,1,0))
        if not hit:
            raise ValueError('Missing orbital surface')
        return -1000*p.y
    rng = np.random.default_rng(140)
    for side in (-1,1):
        positions, uv, faces, bottom = [],[],[],[]
        columns, rows = 48, 12
        for i in range(columns+1):
            u = .005 + .99*i/columns
            x = side*(15.75+29.1*u) - .48
            lo, hi = _opening(u)
            base = depth(x,lo)
            peak = depth(x,hi)
            for j in range(rows+1):
                v = j/rows
                z = lo + (hi-lo)*v
                rd = (29.1*(u-.487))**2 + (z-1569.04)**2
                # Follow the individual socket along the rim, with just
                # enough convexity to show a curved reflection in profile.
                d = base*(1.-v)+peak*v+.21
                d += (1.26+.49*np.exp(-.031*rd)) * sin(pi*u)*sin(pi*v)
                d = max(d, depth(x,z)+.19)
                positions.append((x*.001,-d*.001,z*.001))
                uv.append((.05+.9*u,.05+.9*v))
                if j==0: bottom.append(positions[-1])
                if j and i:
                    k = i*(rows+1)+j
                    face = (k-rows-2,k-1,k,k-rows-1)
                    faces.append(face if side>0 else face[::-1])
        mesh = bpy.data.meshes.new('Cornea')
        mesh.from_pydata(positions,[],faces)
        mesh.update()
        mesh.polygons.foreach_set('use_smooth',np.ones(len(mesh.polygons),bool))
        layer = mesh.uv_layers.new(name='Complexion')
        layer.uv.foreach_set('vector',np.asarray(uv,dtype=np.float32)[np.ravel(faces)].ravel())
        mesh.materials.append(eye)
        bpy.context.collection.objects.link(bpy.data.objects.new('Cornea',mesh))
        st.tube('Lower eyelid',bottom,[.00020+.000134*sin(pi*i/columns) for i in range(columns+1)],line,sides=6,steps=1)
        socket = np.asarray(positions).reshape(columns+1,rows+1,3)
        _upper_lid(socket,faces,skin,lash,depth,rng)

        # Short, individually tapered brow hairs, following the bony arch.
        # The outside edge is much finer than the inner third.
        for i in range(90):
            t = rng.uniform(.02,.987)
            u = 12.7+35.5*t
            arch = 1582.27+4.4*t+1.12*np.exp(-((t-.72)/.21)**2)
            arch -= 3.9*max(0.,(t-.72)/.28)**1.45
            z = arch + rng.uniform(-2.3,1.33)*(1.-.51*t)
            z -= .35 if side<0 else 0.
            length = rng.uniform(1.9,4.3)
            trace=[]
            for j in range(4):
                f = j/3
                x = side*(u+length*(.42+.62*t)*f)-.54
                h = z+length*((.804-1.13*t)*f+f*(1.-f)*.34)
                d = depth(x,h)
                # Stop where the swept fringe crosses the left brow.
                if x < -37.5 or x > 47.2:
                    break
                trace.append((.001*x,-.001*(d+.059),.001*h))
            if len(trace)==4:
                st.tube('Brow',trace,[.000061,.000086,.000055,.000013],lash,sides=4,steps=1)


def headset(h,c):
    """Head frame in millimetres, with its origin between the ear defenders."""
    operator()
    # Padded band beneath the spring-steel crown. The front locks are
    # uncovered, including the silver streak at the right temple.
    def band(name,r,t,w,y,m):
        rows=[]
        for j in range(-20,21):
            a=j*pi/42
            rows.append([((111+r+dr)*sin(a), y+dy, (143+r+dr)*cos(a))
                         for dr,dy in [(-t,-w),(0,-w),(0,w),(-t,w)]])
        h.rings(name,rows,m,min(t*.28,2.2),True)
    band('Ear defender cushion',0,13,18,7,c.boot)
    band('Flex band',4,5,20,7,c.frame)
    band('Safety band',9,7,16,6,c.red)
    band('Contrast piping',9.4,1.8,2,15,c.cream)

    # The visor hinges above her eyes. Its front rail is curved in both
    # directions to conform to the swept hair underneath it.
    def brow(name, y, start, end, thick, width, material):
        rows=[]
        for j in range(-24,25):
            a=j/24*width
            row=[]
            for dr,height in [(0,start),(thick,start),(thick,end),(0,end)]:
                row.append(((119+dr)*sin(a), -15-(y+dr)*cos(a)+.225*(height-75),
                            height - 51*(1-cos(a))))
            rows.append(row)
        h.rings(name,rows,material,1.25,True)
    brow('Folding shield perimeter',118,70,111,7,1.51,c.edge)
    brow('Enamel flip shield',122,69,109,6,1.49,c.red)
    brow('Smoke insert',127,74,103,3,1.12,c.glass)
    brow('Laminated rim',126,70,74,3,1.16,c.navy)
    brow('Bead of light',129,78,80,2,.77,c.filter)
    for side in [-1,1]:
        # Independent pads and pivots with a small rotary volume dial.
        cup=h.side(side,(side*119,-17,-2))
        for a,b,r1,r2,m in [(42,19,37,45,c.boot),(20,10,46,46,c.frame),
                               (13,1,44,43,c.red),(2,-3,39,38,c.edge),
                               (-2,-6,35,34,c.red),(-6,-9,25,25,c.navy),
                               (-9,-10,21,20,c.frame)]:
            cup.cyl('Ear defender',(0,a,0),(0,b,0),r1,m,r2,n=44,bevel=1.)
        cup.box('Insulator strip',(0,-10,0),(30,2.8,24),c.boot,4)
        for i in range(-2,3):
            cup.box('Microphone grille',(0,-11.8,i*4),(21-abs(i)*2,1.3,1.6),
                    c.light if i==0 else c.frame,.5)
        for j in range(4):
            angle=pi*(.25+j*.5)
            cup.screw((30*cos(angle),-6,30*sin(angle)),c,2.2)
        cup.plate('Swivel',[(side*x,z) for x,z in [
            (-38,20),(-10,20),(13,31),(7,46),(-11,45),(-37,33)]],-6,5,c.red,2)
        cup.cyl('Visor hinge',(0,5,30),(0,-8,30),10,c.navy,n=20)
        cup.screw((0,-8,30),c,5.5)
        for u in (-83,83):
            if u*side>0:
                a=u/120.
                tangent=h.local((119*sin(a),-15-129*cos(a)+3,87-51*(1-cos(a))),(0,0,a))
                tangent.box('Locator',(0,-3,0),(19,4,4),c.light,1)
        # Twin aerials rise from the headband. Keep the flexible tips
        # outboard so they still read clearly at portrait scale.
        points=[Vector((side*x,y,z)) for x,y,z in [
            (79,3,108),(97,2,143),(134,6,215),(156,2,234),(165,-9,231),(171,-29,220)
        ]]
        h.wire('Spring antenna core',points,3.2,c.dark)
        for j,(a,b) in enumerate(zip(points,points[1:])):
            r=[6.2,4.6,4.1,4.1,5.9][j]
            h.cyl('Antenna',a,b,r,c.boot,n=16)
            h.cyl('Adjustment ring',a.lerp(b,.84),b,r+1.2,c.alloy,n=16)
            if j==0:
                h.cyl('Antenna foot',a,a.lerp(b,.55),13,c.edge,11)
                h.cyl('Grommet',a.lerp(b,.52),a.lerp(b,.73),10,c.frame)
            if j==4:
                h.cyl('Tip marker',a.lerp(b,.54),a.lerp(b,.69),6.8,c.ochre)
                h.cyl('End cap',b,b+(b-a).normalized()*4,5.9,c.red,4)
    # Push-to-talk boom and fabric windshield.
    h.wire('Dispatch microphone',[(124,-29,-29),(106,-59,-46),(86,-84,-52),
                                  (60,-114,-56),(42,-119,-56)],2.75,c.frame,12,5)
    st.ball('Windshield', h.world((40,-119,-56)),(.011,.0065,.0076),c.boot,
            rot=(0,0,.31),segments=20)
    h.cyl('Microphone band',(48,-118,-56),(51,-117,-56),5.5,c.alloy)
    h.box('Transmit marker',(37,-126,-55),(4,1,1.8),c.light,.4)


def collar(frame,c):
    jacket = st.mat('Padded crew collar','252C35',.68)
    jacket['finish'] = 'canvas'
    st.loft('Neck seal',[(1.374,0,-.003,.101,.084),(1.391,0,-.009,.089,.08),
             (1.404,0,-.011,.072,.066),(1.417,0,-.009,.071,.069),
             (1.432,0,-.009,.064,.062),(1.439,0,-.010,.069,.063),
             (1.452,0,-.011,.064,.061),(1.451,0,-.011,.049,.050),
             (1.427,0,-.011,.043,.045)], jacket,segments=48)
    for z,r,m in [(1387,86,c.navy),(1394,82,c.frame),(1399,77,c.edge)]:
        frame.cyl('Neck clamp',(0,-6,z),(0,-6,z+5),r,m,r-1,n=48,bevel=.7)
    frame.box('Collar zip',(0,-81,1416),(13,8,28),c.boot,2)
    frame.box('Zip pull',(0,-86,1417),(6,3,16),c.alloy,1)
