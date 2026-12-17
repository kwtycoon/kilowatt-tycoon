"""Shared Blender sculpt tools. Public interface used by ant, doc and mallard.

Write 'from studio import *' and 'def build():' in your module.
Run 'python v2/tools/operators/studio.py ant --preview' from the repo root
with bpy installed. Omit --preview for just GLB. See v2/art/operators/README.md.

Coordinates in Blender metres, all ABSOLUTE, Z up, facing -Y. Front camera.
Target 1.8 m from soles through hair/antennae, waist ~0.80m, eyes ~1.48m.
Call part before constructing objects to set active articulation group.
Use exactly these joint names (pivots absolute, L=character left = screen right):
Base at (0,0,0) for legs; Chest at waist; Head at neck; ArmL, ArmR at
shoulders; optional Tail at tail base. Use WristR and WristL for hands
with individually balanced props, otherwise include them in the arm mesh.
Reuse part('Head') etc to switch back. All meshes/curves created in scene,
including custom bpy meshes, will be joined per part and modifiers applied
automatically. Use Blender materials returned by mat(name, 'RRGGBB', ...).
Helpers return Blender Object, rotations in RADIANS. Loft uses horizontal
elliptical rings in order bottom to top. tube accepts variable radii list.
"""
import bpy
import math
from math import pi, tau, radians, sin, cos, sqrt
from mathutils import Vector, Euler, Matrix, Quaternion

import bmesh
import importlib
import sys
from pathlib import Path

_DEST = Path(__file__).resolve().parents[2] / 'art' / 'operators'
_PARENTS = {'Base': None, 'Chest': 'Base', 'Head': 'Chest', 'Lids': 'Head', 'Plumes': 'Head',
            'Jaw': 'Head', 'AntennaL': 'Head', 'AntennaR': 'Head', 'SecondHand': 'Chest', 'ArmL': 'Chest',
            'ArmR': 'Chest', 'Tail': 'Base', 'WristL': 'ArmL', 'WristR': 'ArmR'}
_pivots = {'Base': Vector((0, 0, 0))}
_groups = {}
_current = 'Base'


def _collect():
    """Include custom mesh and curve objects authored directly through bpy."""
    for obj in bpy.context.scene.objects:
        if obj.type in {'MESH', 'CURVE', 'FONT', 'SURFACE'}:
            _groups.setdefault(obj, _current)


def part(name, pivot=None):
    global _current
    if name not in _PARENTS:
        raise ValueError(f'Unknown joint {name}')
    _collect()
    if pivot is not None:
        _pivots[name] = Vector(pivot)
    if name not in _pivots:
        raise ValueError(f'Missing pivot for {name}')
    _current = name


def _linear(c):
    v = c / 255
    return v / 12.92 if v < 0.04045 else ((v + 0.055) / 1.055) ** 2.4


def mat(name, color, rough=0.42, metal=0., glow=0.):
    if isinstance(color, int):
        color = f'{color:06x}'
    rgb = tuple(map(_linear, bytes.fromhex(color.removeprefix('#')))) + (1.,)
    material = bpy.data.materials.new(name)
    if not material.node_tree:
        material.use_nodes = True
    shader = material.node_tree.nodes.get('Principled BSDF')
    material.diffuse_color = rgb
    shader.inputs['Base Color'].default_value = rgb
    shader.inputs['Metallic'].default_value = metal
    shader.inputs['Roughness'].default_value = rough
    if glow:
        shader.inputs['Emission Color'].default_value = rgb
        shader.inputs['Emission Strength'].default_value = glow
    return material


def _edge(obj, width, steps):
    if width:
        bevel = obj.modifiers.new('Round edges', 'BEVEL')
        bevel.width = width
        bevel.segments = steps
        bevel.limit_method = 'ANGLE'
        bevel.angle_limit = radians(28)
        bevel.harden_normals = True
        normal = obj.modifiers.new('Polished normals', 'WEIGHTED_NORMAL')
        normal.keep_sharp = True
    return obj


def mesh(name, verts, faces, material, smooth=True, bevel=0., sub=0):
    data = bpy.data.meshes.new(name)
    data.from_pydata(list(verts), [], list(faces))
    data.update()
    # The artists may mirror a sculpt or draw profiles in either direction.
    bm = bmesh.new()
    bm.from_mesh(data)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
    bm.to_mesh(data)
    bm.free()
    data.materials.append(material)
    if smooth:
        data.polygons.foreach_set('use_smooth', [True] * len(data.polygons))
    obj = bpy.data.objects.new(name, data)
    bpy.context.collection.objects.link(obj)
    _edge(obj, bevel, 3)
    if sub:
        modifier = obj.modifiers.new('Sculpt', 'SUBSURF')
        modifier.levels = modifier.render_levels = int(sub)
    return obj


def _place(obj, center, rot):
    obj.location = center
    if isinstance(rot, Quaternion):
        obj.rotation_mode = 'QUATERNION'
        obj.rotation_quaternion = rot
    else:
        obj.rotation_euler = rot
    return obj


def _strips(n, count, cyclic=False, caps=True):
    faces = []
    for i in range(count if cyclic else count - 1):
        a = i * n
        b = (i + 1) % count * n
        for j in range(n):
            k = (j + 1) % n
            faces.append((a+j, a+k, b+k, b+j))
    if caps and not cyclic:
        faces.append(tuple(reversed(range(n))))
        faces.append(tuple(range(n*(count-1), n*count)))
    return faces


def loft(name, rings, material, segments=32, sub=1, power=1.):
    """rings = [(z, center_x, center_y, radius_x, radius_y)], power < 1 squarer."""
    def signed(f):
        return math.copysign(abs(f)**power, f)
    angles = [tau * i / segments for i in range(segments)]
    verts = [(x+rx*signed(cos(t)), y+ry*signed(sin(t)), z)
             for z,x,y,rx,ry in rings for t in angles]
    return mesh(name, verts, _strips(segments, len(rings)), material, sub=sub)


def ball(name, center, radii, material, rot=(0,0,0), segments=24, rings=14):
    x,y,z = (radii,)*3 if isinstance(radii, (int,float)) else radii
    n = segments
    verts = [(x*sin(u)*cos(v), y*sin(u)*sin(v), -z*cos(u))
             for u in (pi*i/rings for i in range(1,rings))
             for v in (tau*j/n for j in range(n))]
    faces = _strips(n, rings-1, caps=False)
    l = len(verts)
    for i in range(n):
        k = (i+1)%n
        faces.extend(((l,k,i),(l+1,l-n+i,l-n+k)))
    verts.extend(((0,0,-z),(0,0,z)))
    return _place(mesh(name, verts, faces, material), center, rot)


def box(name, center, size, material, bevel=0., rot=(0,0,0), steps=3):
    x,y,z = Vector(size)*0.5
    verts = [(a*x,b*y,c*z) for c in (-1,1) for a,b in ((-1,-1),(1,-1),(1,1),(-1,1))]
    obj = mesh(name, verts, _strips(4,2), material, smooth=bool(bevel))
    return _place(_edge(obj,bevel,steps),center,rot)


def rod(name, a, b, radius, material, end=None, bevel=0., segments=24):
    a,b = Vector(a), Vector(b)
    end = radius if end is None else end
    h = (b-a).length / 2
    obj = loft(name,[(-h,0,0,radius,radius),(h,0,0,end,end)], material, segments,0)
    if not bevel:
        for face in obj.data.polygons:
            face.use_smooth = len(face.vertices) == 4
        for edge in obj.data.edges:
            edge.use_edge_sharp = edge.vertices[0]//segments == edge.vertices[1]//segments
    return _place(_edge(obj,bevel,3),(a+b)*0.5,(b-a).to_track_quat('Z','Y'))


def tube(name, points, radius, material, smooth=True, cyclic=False, sides=10, steps=4):
    """A variable-width Catmull-Rom sweep using rotation-minimizing frames."""
    path = [Vector(p) for p in points]
    radii = [radius]*len(path) if isinstance(radius,(int,float)) else list(radius)
    if len(path) != len(radii) or len(path)<2:
        raise ValueError(f'{name} requires one radius per point')
    if cyclic and (path[0]-path[-1]).length < 1.0e-7:
        path.pop()
        radii.pop()
    n = len(path)
    interp = int(steps) if smooth else 1
    def get(p,i):
        return p[i%n] if cyclic else p[min(n-1,max(0,i))]
    def sample(values,i,t):
        a,b,c,d = [get(values,i+k) for k in (-1,0,1,2)]
        return b + (c-a+(a*2-b*5+c*4-d+(b*3-c*3+d-a)*t)*t)*(0.5*t)
    pts, sizes = [], []
    for i in range(n if cyclic else n-1):
        for k in range(interp):
            t = k/interp
            pos = sample(path,i,t)
            if not pts or (pos-pts[-1]).length > 1e-6:
                pts.append(pos)
                sizes.append(max(0.00004, sample(radii,i,t)))
    if not cyclic:
        pts.append(path[-1])
        sizes.append(max(0.00004,radii[-1]))
    n = len(pts)
    tangents = [(get(pts,i+1)-get(pts,i-1)).normalized() for i in range(n)]
    basis = [tangents[0].orthogonal().normalized()]
    for i in range(1,n):
        basis.append(tangents[i-1].rotation_difference(tangents[i]) @ basis[-1])
    twist = 0
    if cyclic:
        u = tangents[-1].rotation_difference(tangents[0]) @ basis[-1]
        twist = math.atan2(tangents[0].dot(u.cross(basis[0])), u.dot(basis[0]))
    verts = []
    for i,(pos,r,d,u) in enumerate(zip(pts,sizes,tangents,basis)):
        v = d.cross(u)
        for j in range(sides):
            t = tau*j/sides + twist*i/n
            verts.append(pos+(u*cos(t)+v*sin(t))*r)
    return mesh(name, verts, _strips(sides,n,cyclic), material)


def assemble(*, required=('Head', 'Chest', 'Base', 'ArmL', 'ArmR')):
    """Collapse overlapping sculpt parts to a handful of movable nodes.

    Each material is one glTF primitive per joint. Joining in Blender also
    preserves split normals from the weighted bevel and subdivision modifiers.
    """
    _collect()
    bpy.context.view_layer.update()
    nodes = {}
    original = list(bpy.context.scene.objects)
    bpy.ops.object.select_all(action='DESELECT')
    graph = bpy.context.evaluated_depsgraph_get()
    for name, parent in _PARENTS.items():
        if name not in _pivots:
            continue
        pivot = _pivots[name]
        # Empty mesh is the active object, defining this joint's rotation origin.
        joint = bpy.data.objects.new(name, bpy.data.meshes.new(name))
        bpy.context.collection.objects.link(joint)
        joint.location = pivot
        nodes[name] = joint
        if parent:
            joint.parent = nodes[parent]
            joint.location -= _pivots[parent]
    bpy.context.view_layer.update()
    tot = 0
    for name, joint in nodes.items():
        bpy.ops.object.select_all(action='DESELECT')
        joint.select_set(True)
        bpy.context.view_layer.objects.active = joint
        for source in original:
            if _groups.get(source) != name:
                continue
            evaluated = source.evaluated_get(graph)
            data = bpy.data.meshes.new_from_object(evaluated, depsgraph=graph)
            obj = bpy.data.objects.new('segment',data)
            bpy.context.collection.objects.link(obj)
            obj.matrix_world = evaluated.matrix_world
            obj.select_set(True)
        bpy.context.view_layer.update()
        if len(bpy.context.selected_objects)>1:
            bpy.ops.object.join()
        if source_uv := joint.data.uv_layers.get('Complexion'):
            joint.data.uv_layers.active = source_uv
            source_uv.active_render = True
        tris = sum(len(p.vertices)-2 for p in joint.data.polygons)
        print(f'{name}: {tris:,} triangles, {len(joint.data.materials)} materials')
        tot += tris
    for source in original:
        bpy.data.objects.remove(source,do_unlink=True)
    bpy.context.view_layer.update()
    print(f'Total: {tot:,} triangles')
    if missing := set(required) - nodes.keys():
        raise ValueError(f"Missing joints: {', '.join(sorted(missing))}")
    return nodes


def morph_targets(joint):
    """Restore authored displacements after evaluated meshes have been joined."""
    mesh = joint.data
    poses = [attr.name for attr in mesh.attributes if attr.name.startswith('Pose.')]
    if not poses:
        return
    joint.shape_key_add(name='Basis', from_mix=False)
    for name in sorted(poses):
        attr = mesh.attributes[name]
        key = joint.shape_key_add(name=name.split('.', 2)[2], from_mix=False)
        key.value = 0.
        for point, offset in zip(key.data, attr.data, strict=True):
            point.co += offset.vector
        mesh.attributes.remove(attr)


def preview(name, yaw=18., pitch=5., close=False, output=None):
    scene = bpy.context.scene
    scene.render.engine = 'CYCLES'
    scene.cycles.samples = 10
    scene.cycles.max_bounces = 4
    scene.cycles.use_denoising = True
    scene.render.threads_mode = 'FIXED'
    scene.render.threads = 4
    scene.render.resolution_x = scene.render.resolution_y = 900
    scene.render.resolution_percentage = 100
    scene.view_settings.view_transform = 'AgX'
    scene.view_settings.look = 'AgX - Medium High Contrast'
    scene.world = bpy.data.worlds.new('Studio')
    scene.world.color = (0.14, 0.19, 0.27)
    def light(position, color, watts, size):
        bpy.ops.object.light_add(type='AREA',location=position)
        lamp = bpy.context.object
        lamp.data.color = color
        lamp.data.energy = watts
        lamp.data.shape = 'DISK'
        lamp.data.size = size
        lamp.rotation_euler = (Vector((0,0,1))-lamp.location).to_track_quat('-Z','Y').to_euler()
    light((-2.1,-3,3.8), (1,.89,.81), 330, 2.6)
    light((3,-2,2), (.66,.82,1), 205, 2.2)
    light((2.2,1.8,3.8), (.68,.95,1), 525, 1.5)
    light((-2,2,2.6), (1,.73,.57), 265, 1.8)
    bpy.ops.mesh.primitive_plane_add(size=25,location=(0,0,-0.001))
    bpy.context.object.data.materials.append(mat('Ground','334A62'))
    center = Vector((0,0,1.27 if close else .92))
    a,b = radians(yaw), radians(pitch)
    eye = Vector((sin(a)*cos(b),-cos(a)*cos(b),sin(b)))
    bpy.ops.object.camera_add(location=center+eye*(3.45 if close else 5.8))
    scene.camera = bpy.context.object
    scene.camera.data.lens = 98
    scene.camera.rotation_euler = (-eye).to_track_quat('-Z','Y').to_euler()
    scene.render.filepath = str(output or f'/tmp/kw-{name}.png')
    bpy.ops.render.render(write_still=True)


def main():
    import argparse
    arg = argparse.ArgumentParser()
    arg.add_argument('character', choices=['ant','mallard','doc'])
    arg.add_argument('--preview',action='store_true')
    arg.add_argument('--yaw', type=float,default=18.)
    arg.add_argument('--pitch',type=float,default=5.)
    arg.add_argument('--close', action='store_true')
    arg.add_argument('--out', type=Path, help='Override the destination GLB path')
    arg.add_argument('--preview-out', type=Path, help='Override the Cycles preview path')
    arg.add_argument('--draft', action='store_true', help='Skip contact baking and surface maps')
    args = arg.parse_args()
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sys.modules['studio'] = sys.modules[__name__]
    importlib.import_module(args.character).build()
    nodes = assemble()
    if not args.draft:
        from surfaces import finish, finalize
        finish(nodes)
    for joint in nodes.values():
        morph_targets(joint)
    has_shapes = any(joint.data.shape_keys for joint in nodes.values())
    dest = Path('/tmp') if args.draft else _DEST
    path = (args.out or dest / (args.character+'.glb')).resolve()
    path.parent.mkdir(parents=True,exist_ok=True)
    # Keep the last usable model intact until the new GLB is complete.
    from tempfile import TemporaryDirectory
    with TemporaryDirectory(dir=path.parent) as work:
        target = Path(work) / path.name
        # Applying modifiers a second time would discard the lid shape keys.
        bpy.ops.export_scene.gltf(filepath=str(target),export_format='GLB', export_apply=not has_shapes,
                                  export_morph=has_shapes,export_morph_normal=has_shapes,
                                  export_normals=True,export_texcoords=True,export_tangents=not args.draft,
                                  export_vertex_color='MATERIAL' if args.draft else 'ACTIVE',
                                  export_yup=True,export_animations=False,
                                  export_cameras=False,export_lights=False,export_extras=False)
        if not args.draft:
            finalize(target)
        target.replace(path)
    print(f'{path.name} {path.stat().st_size/1e6:.2f} MB')
    if args.preview:
        preview(args.character,args.yaw,args.pitch,args.close,args.preview_out)


if __name__=='__main__':
    main()
