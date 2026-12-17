"""Physical material finishes for the articulated operators.

Generate seamless maps at a common scale in metres. The exported GLB carries
standard glTF colour, tangent-space normal and roughness maps plus a short
range ambient occlusion bake, with no custom shader needed in a viewer.
"""
from math import tau
import bpy
import numpy as np

# Width in metres per repeat, then RMS slope of the surface relief.
FINISHES = {
    'wool': (.210, .16),
    'twill': (.175, .11),
    'canvas': (.228, .18),
    'leather': (.167, .16),
    'suede': (.079, .128),
    'chitin': (.084, .068),
    'metal': (.224, .044),
    'paint': (.240, .032),
    'plastic': (.188, .059),
    'rubber': (.218, .097),
    'paper': (.182, .047),
    'fur': (.130, .19),
    'feathers': (.064, .272),
    'keratin': (.280, .104),
    'worsted': (.175, .148),
    'saddle': (.151, .134),
}
SIZE = 256
DETAIL = {'worsted','saddle'}
PORTRAIT = {'feathers','keratin'}
AO = 'Contact'


def _unit(values):
    return (values - values.mean()) / max(1e-8, values.std())


def _maps(kind):
    """Return linear reflectance, roughness and OpenGL tangent normals."""
    # Generate every tile on a torus. Normals use the adjacent repeat at the
    # edges too, avoiding specular seams on a bent arm or polished casing.
    rng = np.random.default_rng(551 + sum(ord(c)*(i+1) for i,c in enumerate(kind)))
    size = 1024 if kind in PORTRAIT else (512 if kind in DETAIL else SIZE)
    y,x = np.mgrid[:size,:size] / size
    if kind in PORTRAIT:
        y,x = y.astype(np.float32), x.astype(np.float32)

    def noise(width, height=None):
        height = height or width
        f = rng.standard_normal((height,width))
        u,v = x*width, y*height
        i,j = u.astype(int), v.astype(int)
        a,b = u-i, v-j
        a,b = a*a*(3-2*a), b*b*(3-2*b)
        return _unit(((1-a)*f[j,i] + a*f[j,(i+1)%width])*(1-b) +
                     ((1-a)*f[(j+1)%height,i] + a*f[(j+1)%height,(i+1)%width])*b)

    grain = noise(size)
    dye = noise(5)*.62 + noise(14)*.25 + noise(37)*.13
    relief = .65*noise(112) + .25*noise(44) + .3*grain
    reflectance = .967 + .013*dye + .008*grain
    roughness = .828 + .041*relief + .056*dye

    def edge_wear(count, length, width):
        # Short, slightly wavy marks with a tapered end. Work on wrapped
        # coordinates so a scuff can cross a tile boundary.
        wear = np.zeros_like(x)
        for _ in range(count):
            a = rng.uniform(0,tau)
            u,v = (x-rng.random()+.5)%1-.5, (y-rng.random()+.5)%1-.5
            along = (u*np.cos(a)+v*np.sin(a)) / (length*rng.uniform(.36,1.4))
            across = (u*np.sin(a)-v*np.cos(a)) / width
            across += .72*np.sin(along*2.1) + grain*.35
            wear += rng.uniform(.4,1)*np.exp(-across**2-along**2)
        return np.minimum(1.,wear)

    if kind == 'worsted':
        # Eight ends per centimetre, with two-over-two wool yarns and a
        # few nubs of lighter nap left proud of the brushed finish.
        warp = 140*x + .102*noise(27,8)
        weft = 140*y + .093*noise(8,27)
        nap = np.maximum(0.,noise(262,97)-1.28)
        over = .5+.5*np.sin(tau*(warp+weft+.42)/4)
        yarn = np.cos(tau*warp)*over+np.cos(tau*weft)*(1-over)
        strand = noise(291,19)*over+noise(31,289)*(1-over)
        fold = noise(13,6)*.56+noise(42,11)*.29
        fuzz = edge_wear(26,.021,.0026)
        relief = .83*yarn + .285*strand + .12*grain + .26*nap + .25*fold
        reflectance = .836+.061*yarn+.051*strand+.052*dye+.052*nap+.15*fuzz+.032*fold
        roughness = .82-.053*yarn+.052*strand+.055*nap+.054*dye+.085*fuzz
    elif kind in PORTRAIT:
        import drake
        if kind == 'feathers':
            reflectance, roughness, relief = drake.plumage(x,y,grain,dye,noise,rng)
        else:
            reflectance, roughness, relief = drake.bill(x,y,grain,dye,noise)
    elif kind in ('wool','twill','canvas'):
        # Two sets of yarns. A diagonal two-over-two twill on wool and
        # shirting, a simpler over-under basket weave for work canvas.
        n = {'wool': 64, 'twill': 80, 'canvas': 52}[kind]
        warp = n*x + .048*noise(22,6)
        weft = n*y + .048*noise(7,22)
        weave = 2 if kind == 'canvas' else 4
        over = .5 + .5*np.sin(tau*(warp+weft+.36)/weave)
        threads = np.cos(tau*warp)*over + np.cos(tau*weft)*(1-over)
        fibres = noise(157,20)*over + noise(18,157)*(1-over)
        relief = 1.1*threads + .27*fibres + .19*grain
        reflectance = .908 + .068*threads + .041*fibres + .033*dye + .030*grain
        roughness = .836 - .06*threads + .041*fibres + .029*dye
    elif kind == 'suede':
        # Brushed nap on the glove pads. Fibres comb along the finger.
        nap = .46*noise(127,32) + .23*noise(78,19) + .31*grain
        rub = np.clip(.53 + .31*noise(6,5) + .21*dye,0.,1.)
        relief = nap*(1.-.54*rub) + .21*noise(91)
        reflectance = .83 + .072*nap + .033*dye + .078*rub
        roughness = .93 - .11*rub + .037*nap
    elif kind == 'chitin':
        # Fine, shallow pits and short grooves along the segmented feelers.
        # Keep the surface much finer than the leather on the gloves.
        flow = noise(34, 8)
        dimple = np.maximum(0., noise(67) + .29*grain - .42)
        relief = .22*grain - .76*dimple + .22*flow
        reflectance = .89 - .072*dimple + .028*grain + .039*dye + .021*flow
        roughness = .82 + .061*dimple + .035*grain + .041*dye
    elif kind == 'fur':
        # Comb the grain down the body, varying strand direction, colour
        # and length. Larger tufts and guard hairs are real geometry.
        waves = np.sin(tau*(y*2+x*3)) + .43*np.sin(tau*(y*5-x*2))
        slant = (np.round(3.7*waves) + .9*noise(9)).astype(int)
        cols = (np.arange(SIZE)[None,:]+slant) % SIZE
        strands = (.72*noise(175,14) + .38*noise(74,6))[np.arange(SIZE)[:,None], cols]
        relief = strands + .17*grain
        reflectance = .894 + .081*strands + .047*dye + .022*grain
        roughness = .82 - .066*strands + .03*dye
    elif kind in ('leather','saddle'):
        # The fine branching channels between irregular grains of hide.
        n = 72 if kind == 'saddle' else 43
        i,j = (x*n).astype(int), (y*n).astype(int)
        cells = rng.uniform(.04,.96,(n,n,2))
        distances = []
        for dy in (-1,0,1):
            for dx in (-1,0,1):
                centers = cells[(j+dy)%n, (i+dx)%n]
                distances.append(np.hypot(x*n-(i+dx+centers[:,:,0]),
                                          y*n-(j+dy+centers[:,:,1])))
        nearest, second = np.partition(distances,1,axis=0)[:2]
        channel = np.exp(-8*(second-nearest))
        relief = -channel - .32*nearest + .086*grain + .147*dye
        reflectance = .953 - .14*channel + .022*dye + .017*grain
        roughness = .795 + .14*channel + .057*dye + .024*grain
        if kind == 'saddle':
            # Old wax has rubbed pale on the grain and caught in fine
            # creases. Keep irregular broad burnishing separate from cuts.
            polish = np.clip(.58+.29*noise(4,7)-.24*channel,0,1)
            scuff = edge_wear(61,.035,.0026)
            crease = np.exp(-np.square(8*noise(5,19))) * (.68+.29*polish)
            relief += .096*noise(183,122) - .72*scuff - .35*crease
            light = reflectance-.10+.091*polish+.22*scuff-.059*crease
            reflectance = np.stack([light+.028*polish, light, light-.049*polish],axis=2)
            roughness += .084-.24*polish+.17*scuff+.04*crease
    elif kind in ('metal','paint'):
        milling = noise(9,223)
        # Fine scuffs, with worn edges and broken centres.
        scratches = np.zeros_like(x)
        for _ in range(50 if kind == 'metal' else 24):
            a = rng.uniform(0,tau)
            u,v = (x-rng.random()+.5)%1-.5, (y-rng.random()+.5)%1-.5
            along = u*np.cos(a) + v*np.sin(a)
            across = u*np.sin(a) - v*np.cos(a)
            scratches += np.exp(-((across*SIZE*1.55)**2 + (along*rng.uniform(15,80))**2))
        if kind == 'metal':
            relief = .84*milling + .23*grain - 1.9*scratches
            roughness += .069*milling
            reflectance += .022*milling
        else:
            relief = .3*grain + .79*noise(72) - 2.3*scratches
        roughness += .16*scratches
        reflectance -= .114*scratches
    elif kind == 'paper':
        relief += noise(74,12)*.65
        reflectance += .024*relief
    elif kind == 'rubber':
        relief += .38*noise(81)
        reflectance += .022*relief + .018*dye

    du = np.roll(relief,1,axis=1) - np.roll(relief,-1,axis=1)
    dv = np.roll(relief,1,axis=0) - np.roll(relief,-1,axis=0)
    scale = FINISHES[kind][1] / np.sqrt(np.mean(du**2 + dv**2))
    normal = np.stack((du*scale,dv*scale,np.ones_like(x)),axis=-1)
    normal /= np.linalg.norm(normal,axis=-1,keepdims=True)
    black = .003 if kind == 'keratin' else (.19 if kind == 'feathers' else .42)
    return np.clip(reflectance,black,1.), np.clip(roughness,.4,1.), .5+.5*normal


def _texture(name, values, colour=False):
    height,width = values.shape[:2]
    image = bpy.data.images.new(name,width=width,height=height,alpha=False)
    image.colorspace_settings.name = 'sRGB' if colour else 'Non-Color'
    rgba = np.ones((height,width,4),np.float32)
    rgba[:,:,:3] = values
    image.pixels.foreach_set(rgba.ravel())
    image.update()
    image.pack()
    return image


def wrapped_noise(rng,u,v):
    def field(w,h):
        # Smooth wrapped noise at the scale of a particular shell feature.
        tile = rng.standard_normal((h,w),dtype=np.float32)
        i,j = (u*w).astype(np.int32),(v*h).astype(np.int32)
        x,y = u*w-i, v*h-j
        x,y = x*x*(3.-2.*x), y*y*(3.-2.*y)
        a,b = (i+1)%w, (j+1)%h
        val = (tile[j,i]*(1-x)+tile[j,a]*x)*(1-y)+(tile[b,i]*(1-x)+tile[b,a]*x)*y
        return (val/val.std()).astype(np.float32)
    return field


def mapped(name, prefix, rgb, rough, du, dv):
    """Put paint and relief in the same UV space as the modelled surface."""
    import studio as st
    mat = st.mat(name,'FFFFFF')
    mat['authored_uv'] = True
    graph = mat.node_tree
    shader = graph.nodes['Principled BSDF']

    def texture(channel, data, colour=False):
        sampler = graph.nodes.new('ShaderNodeTexImage')
        sampler.image = _texture(prefix+'-'+channel, data, colour)
        return sampler.outputs['Color']

    graph.links.new(texture('albedo',np.clip(rgb,0.,1.),True), shader.inputs['Base Color'])
    orm = np.ones_like(rgb)
    orm[:,:,1] = rough
    split = graph.nodes.new('ShaderNodeSeparateColor')
    graph.links.new(texture('roughness',orm),split.inputs[0])
    graph.links.new(split.outputs[1],shader.inputs['Roughness'])
    normal = np.stack((du,dv,np.ones_like(du)),axis=-1)
    normal /= np.linalg.norm(normal,axis=-1,keepdims=True)
    bump = graph.nodes.new('ShaderNodeNormalMap')
    graph.links.new(texture('normal',.5+.5*normal),bump.inputs['Color'])
    graph.links.new(bump.outputs[0],shader.inputs['Normal'])
    return mat


def uv_map(obj, coords, name='Complexion'):
    data = obj.data
    indices = np.empty(len(data.loops),np.int32)
    data.loops.foreach_get('vertex_index',indices)
    layer = data.uv_layers.new(name=name)
    layer.uv.foreach_set('vector',np.asarray(coords,np.float32)[indices].ravel())


def _textures(kind):
    tint, rough, normals = _maps(kind)
    orm = np.ones_like(normals)
    orm[:,:,1] = rough
    return (
        _texture(kind+'-albedo',tint[:,:,None] if tint.ndim == 2 else tint,True),
        _texture(kind+'-roughness',orm),
        _texture(kind+'-normal',normals),
        tint.mean(), rough.mean(),
    )


def _shade(material, palette):
    graph = material.node_tree
    make, link = graph.nodes.new, graph.links.new
    shader = graph.nodes.get('Principled BSDF')
    base = shader.inputs['Base Color']
    colour = tuple(base.default_value)
    kind = material.get('finish','plain')

    def sample(image):
        tex = make('ShaderNodeTexImage')
        tex.image = image
        return tex.outputs['Color']

    def multiply(colour, source, texture=None):
        op = make('ShaderNodeMix')
        op.data_type = 'RGBA'
        op.blend_type = 'MULTIPLY'
        op.inputs[0].default_value = 1.
        if texture is not None:
            link(texture,op.inputs[6])
        else:
            op.inputs[6].default_value = colour
        link(source,op.inputs[7])
        return op.outputs[2]

    contact = make('ShaderNodeVertexColor')
    contact.layer_name = AO
    diffuse = contact.outputs['Color']
    if material.get('authored_uv'):
        # Native portrait textures already carry roughness and pore detail.
        diffuse = multiply(None,diffuse,base.links[0].from_socket)
    elif kind != 'plain':
        if kind not in palette:
            palette[kind] = _textures(kind)
        albedo, rough, bump, mean_colour, mean_rough = palette[kind]
        if material.name == 'Ivory neck ring':
            # Preserve vane brightness without carrying the green and
            # blue structural colour of the crown onto the white collar.
            if 'collar' not in palette:
                pixels = np.empty((albedo.size[1],albedo.size[0],4),np.float32)
                albedo.pixels.foreach_get(pixels.ravel())
                mono = pixels[:,:,:3].mean(axis=2,keepdims=True)
                palette['collar'] = _texture('feathers-collar',mono,True)
            albedo = palette['collar']
        diffuse = multiply(None,diffuse,sample(albedo))
        colour = (*[min(1.,v/mean_colour) for v in colour[:3]],colour[3])
        sep = make('ShaderNodeSeparateColor')
        link(sample(rough),sep.inputs[0])
        adjust = make('ShaderNodeMath')
        adjust.operation = 'MULTIPLY'
        adjust.inputs[1].default_value = min(1.,shader.inputs['Roughness'].default_value/mean_rough)
        link(sep.outputs[1],adjust.inputs[0])
        link(adjust.outputs[0],shader.inputs['Roughness'])
        normal = make('ShaderNodeNormalMap')
        link(sample(bump),normal.inputs['Color'])
        link(normal.outputs[0],shader.inputs['Normal'])
    link(multiply(colour,diffuse),base)


def _project(joint):
    """Box-project by dominant polygon normal in the rest-pose frame."""
    mesh = joint.data
    # Blender's tangent calculation accepts triangles and quads only.
    if any(p.loop_total > 4 for p in mesh.polygons):
        bpy.context.view_layer.objects.active = joint
        triangulate = joint.modifiers.new('Caps','TRIANGULATE')
        triangulate.min_vertices = 5
        triangulate.keep_custom_normals = True
        bpy.ops.object.modifier_apply(modifier=triangulate.name)
    mesh = joint.data
    def read(items, field, width=1, dtype=np.float32):
        data = np.empty((len(items),width),dtype=dtype)
        items.foreach_get(field,data.ravel())
        return data if width>1 else data.ravel()
    positions = read(mesh.vertices,'co',3)
    positions += np.asarray(joint.matrix_world.translation)
    xyz = positions[read(mesh.loops,'vertex_index',dtype=np.int32)]
    normal = read(mesh.polygons,'normal',3)
    count = read(mesh.polygons,'loop_total',dtype=np.int32)
    # In particular keep the warp vertical on front and side panels.
    axes = np.array([[1,2],[0,2],[0,1]])[np.argmax(abs(normal),axis=1)]
    uv = np.take_along_axis(xyz,np.repeat(axes,count,axis=0),axis=1)
    scales = np.array([FINISHES.get(m.get('finish'),(1.,0.))[0] if m else 1. for m in mesh.materials])
    width = np.repeat(scales[read(mesh.polygons,'material_index',dtype=np.int32)],count)[:,None]
    if lay := mesh.uv_layers.get('Lay'):
        # Distances along the surface, in metres. Each feather gets its
        # own shaft and vane direction. Keep the two halves of the bill
        # registered through the bend around the tip.
        local = read(lay.uv,'vector',2)
        mask = np.any(local != 0.,axis=1)
        uv[mask] = local[mask]
    uv /= width
    if original := mesh.uv_layers.get('Complexion'):
        authored = np.array([m is not None and m.get('authored_uv',False) for m in mesh.materials])
        mask = np.repeat(authored[read(mesh.polygons,'material_index',dtype=np.int32)],count)
        uv[mask] = read(original.uv,'vector',2)[mask]
    # Only one UV channel is needed. Blender may also have generated default
    # UV layers for primitive shapes and text during sculpting.
    while mesh.uv_layers:
        mesh.uv_layers.remove(mesh.uv_layers[0])
    layer = mesh.uv_layers.new(name='Surface')
    layer.uv.foreach_set('vector',uv.ravel())
    mesh.uv_layers.active = layer
    layer.active_render = True
    mesh.color_attributes.active_color = mesh.color_attributes.new(
        name=AO,type='FLOAT_COLOR',domain='POINT')


def finish(joints):
    """Bake small occluders only, leaving broad shadows to the moving sun."""
    scene = bpy.context.scene
    scene.render.engine = 'CYCLES'
    scene.cycles.samples = 32
    scene.render.threads_mode = 'FIXED'
    scene.render.threads = 4
    scene.world = bpy.data.worlds.new('Contact bake')
    scene.world.light_settings.distance = .068
    for joint in joints.values():
        _project(joint)
    bpy.ops.object.select_all(action='SELECT')
    bpy.context.view_layer.objects.active = joints['Base']
    bpy.ops.object.bake(type='AO',target='VERTEX_COLORS',use_clear=True)
    materials = {}
    for joint in joints.values():
        mesh = joint.data
        colours = mesh.color_attributes[AO].data
        rgba = np.empty((len(colours),4),dtype=np.float32)
        colours.foreach_get('color',rgba.ravel())
        tint = np.clip(rgba[:,0],0.,1.)**.78
        rgba[:,:3] = (.56+.44*tint)[:,None]
        rgba[:,3] = 1.
        colours.foreach_set('color',rgba.ravel())
        materials.update((m.name, m) for m in mesh.materials if m)
    palette = {}
    for m in materials.values():
        _shade(m,palette)
    print('Physical surfaces:', ', '.join(sorted(palette)))


def finalize(path):
    """Keep a single glTF texture handle per distinct image and sampler.

    Blender reuses the PNG bytes but can create a separate texture for
    each material. Bevy allocates GPU images per glTF texture.
    """
    import json
    import struct
    raw = bytearray(path.read_bytes())
    header = struct.Struct('<4sIII4s')
    magic, version, size, length, tag = header.unpack_from(raw)
    assert (magic,version,size,tag) == (b'glTF',2,len(raw),b'JSON')
    gltf = json.loads(raw[header.size:header.size+length])
    unique, remap = [], []
    for tex in gltf['textures']:
        if tex not in unique:
            unique.append(tex)
        remap.append(unique.index(tex))

    def remap_textures(node):
        if isinstance(node, dict):
            for key, value in node.items():
                if key.endswith('Texture') and isinstance(value, dict) and 'index' in value:
                    value['index'] = remap[value['index']]
                else:
                    remap_textures(value)
        elif isinstance(node, list):
            for item in node:
                remap_textures(item)

    remap_textures(gltf['materials'])
    gltf['textures'] = unique
    # Very narrow bevels can meet at a collapsed UV triangle. MikkTSpace
    # returns zero at these poles, making the tangent frame singular. Give
    # them a stable orthogonal axis before the vertex data reaches Bevy.
    def vectors(index, width):
        a = gltf['accessors'][index]
        v = gltf['bufferViews'][a['bufferView']]
        assert a['componentType']==5126
        offset = header.size+length+8 + v.get('byteOffset',0) + a.get('byteOffset',0)
        return np.ndarray((a['count'],width),dtype='<f4',buffer=raw,offset=offset,
                          strides=(v.get('byteStride',width*4),4))
    for mesh in gltf['meshes']:
        for primitive in mesh['primitives']:
            attrs = primitive['attributes']
            t = vectors(attrs['TANGENT'],4)
            invalid = np.linalg.norm(t[:,:3],axis=1)<.5
            if invalid.any():
                n = vectors(attrs['NORMAL'],3)[invalid]
                axes = np.eye(3,dtype=np.float32)[np.argmin(abs(n),axis=1)]
                tangent = np.cross(n,axes)
                t[invalid,:3] = tangent/np.linalg.norm(tangent,axis=1,keepdims=True)
                t[invalid,3] = 1.
    data = json.dumps(gltf,separators=(',',':')).encode()
    data += b' '*(-len(data)%4)
    head = header.pack(magic,version,size-length+len(data),len(data),tag)
    path.write_bytes(head + data + raw[header.size+length:])
