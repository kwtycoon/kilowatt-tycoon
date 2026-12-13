"""Build the small solid glyph set used by the 3D storefront batches.

Use the Blender Python environment described in art/operators/README.md.
Typeface is the game's bundled Lato Bold. Vietnamese text is precomposed.
"""
from pathlib import Path
from struct import pack

import bpy

art = Path(__file__).resolve().parents[1] / 'art'
bpy.ops.wm.read_factory_settings(use_empty=True)
font = bpy.data.fonts.load(str(art/'Lato-Bold.ttf'))
text = bpy.data.curves.new('Shopfront', 'FONT')
text.font = font
text.resolution_u = 4
text.fill_mode = 'FRONT'
obj = bpy.data.objects.new('Letters', text)
bpy.context.collection.objects.link(obj)
graph = bpy.context.evaluated_depsgraph_get()


def glyph(char):
    text.body = char
    graph.update()
    source = obj.evaluated_get(graph)
    mesh = source.to_mesh()
    xy = [tuple(round(n*4096) for n in vertex.co[:2]) for vertex in mesh.vertices]
    order = []
    for t in mesh.loop_triangles:
        a,b,c = t.vertices
        ax,ay = xy[a]
        bx,by = xy[b]
        cx,cy = xy[c]
        area = (bx-ax)*(cy-ay) - (cx-ax)*(by-ay)
        if area != 0:
            order.extend([a,b,c] if area > 0 else [a,c,b])
    source.to_mesh_clear()
    assert order, f'No geometry for {char}'
    return pack('<HH',len(xy),len(order)) + b''.join(pack('<hh',*p) for p in xy) + pack(f'<{len(order)}H',*order)


# All ASCII signs plus Vietnamese vowels, marks and barred D.
alphabet = set(map(chr,range(33,127))) | set(map(chr,range(0x1ea0,0x1efa)))
extra = 'áàãăâđéèêíìĩóòõôơúùũưýỳâêôồăđơư'
alphabet.update(extra + extra.upper())
# Include the remaining Vietnamese vowel/dot forms outside the U+1E00 block.
alphabet.update('ẢẺỈỎỦỲỸÝÃÕÈÊÌÒÙƠƯĐĨŨĂÔÂÁÉÍÓÚ')
glyphs = {c:glyph(c) for c in sorted(alphabet)}
assert len({glyphs[c] for c in 'ẬÂĂẮỐỆỂỬƠƯĐ'}) == 11, 'Missing Vietnamese forms'
path = art/'neighborhood'/'letters.bin'
path.write_bytes(b''.join(pack('<I',ord(c))+data for c,data in glyphs.items()))
print(path, len(glyphs), path.stat().st_size)
