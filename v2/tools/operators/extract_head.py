"""Extract the CC0 head at its original detail level for the operator sculpt.

Use the same cached source as tools/people.py. The crowd asset is simplified
before export. Close inspection needs the geometry that surrounds the eyes
and lips. The source material and embedded JPEGs are copied byte for byte.
"""
import hashlib
import json
from pathlib import Path
import struct
import sys

import numpy as np


def extract(source, destination):
    raw = source.read_bytes()
    if hashlib.sha256(raw).hexdigest() != '56b7f7e3917760cb7b86aa8ef4011940431fd8d379264472955f47b45d2cff0a':
        raise ValueError('Expected the Grab3D Business Woman source used by tools/people.py')
    size = struct.unpack_from('<I', raw, 12)[0]
    doc = json.loads(raw[20:20+size])
    data = raw[28+size:]
    prim = doc['meshes'][0]['primitives'][0]

    def read(index):
        a = doc['accessors'][index]
        v = doc['bufferViews'][a['bufferView']]
        width = {'VEC3': 3,'VEC2': 2,'SCALAR': 1,'MAT4': 16}[a['type']]
        dtype = {5126:'<f4',5125:'<u4'}[a['componentType']]
        offset = a.get('byteOffset',0) + v.get('byteOffset',0)
        stride = v.get('byteStride',4*width)
        return np.ndarray((a['count'],width),dtype,data,offset,(stride,4))

    vertices = read(prim['attributes']['POSITION']).copy()
    matrices = read(doc['skins'][0]['inverseBindMatrices']).reshape(-1,4,4)
    origin = np.linalg.inv(matrices[0])[3,:3]
    vertices -= origin * [1,0,1]
    height, depth = vertices[:,1], vertices[:,2]
    keep = (height >= 1.449) | ((depth > .016) & (height > 1.408))
    triangles = read(prim['indices']).reshape(-1,3)
    triangles = triangles[np.all(keep[triangles],axis=1)]
    _, first = np.unique(np.sort(triangles,axis=1),axis=0,return_index=True)
    chosen, dense = np.unique(triangles[np.sort(first)].ravel(),return_inverse=True)

    views, accessors, binary = [], [], bytearray()
    def append(blob):
        binary.extend(bytes(-len(binary)%4))
        views.append(dict(buffer=0,byteOffset=len(binary),byteLength=len(blob)))
        binary.extend(blob)
        return len(views)-1

    def attribute(a,kind):
        info = dict(bufferView=append(a.tobytes()),componentType=5126,count=len(a),type=kind)
        if kind == 'SCALAR':
            info['componentType'] = 5125
        elif not accessors:
            info.update(min=a.min(axis=0).tolist(),max=a.max(axis=0).tolist())
        accessors.append(info)
        return len(accessors)-1

    attrs = {'POSITION': attribute(vertices[chosen], 'VEC3')}
    for key in ['NORMAL', 'TEXCOORD_0']:
        a = read(prim['attributes'][key])[chosen]
        attrs[key] = attribute(a, 'VEC3' if key == 'NORMAL' else 'VEC2')
    part = dict(attributes=attrs,indices=attribute(dense.astype('<u4'),'SCALAR'), material=0)
    for image in doc['images']:
        view = doc['bufferViews'][image['bufferView']]
        start = view.get('byteOffset',0)
        image['bufferView'] = append(data[start:start+view['byteLength']])
    model = dict(
        asset=dict(version='2.0', generator='Kilowatt Tycoon',
                   copyright='Grab3D, Business Woman. CC0 1.0',
                   extras={'source':'https://grab3d.com/models/characters/business-woman/'}),
        images=doc['images'],textures=doc['textures'],samplers=doc['samplers'],
        materials=doc['materials'], scene=0, scenes=[dict(nodes=[0])],
        nodes=[dict(name='Dispatcher source',mesh=0)], meshes=[dict(primitives=[part])],
        bufferViews=views,accessors=accessors,buffers=[dict(byteLength=len(binary))])
    header = json.dumps(model,separators=(',',':')).encode()
    header += b' '*(-len(header)%4)
    binary.extend(bytes(-len(binary)%4))
    destination.parent.mkdir(parents=True,exist_ok=True)
    with destination.open('wb') as out:
        out.write(struct.pack('<4sIII4s',b'glTF',2,28+len(header)+len(binary),len(header),b'JSON'))
        out.write(header)
        out.write(struct.pack('<I4s',len(binary),b'BIN\0'))
        out.write(binary)
    print(destination, len(chosen), 'vertices', len(dense)//3, 'triangles')


if __name__ == '__main__':
    extract(Path(sys.argv[1]), Path(__file__).resolve().parents[3] / 'artwork/v2/ant-pilot.glb')
