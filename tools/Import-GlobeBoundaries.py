"""Convert a locally supplied Natural Earth world-atlas countries-110m TopoJSON.

Use a locally supplied CLDR codeMappings.json for localized region identifiers.
No network or extra packages needed. Produce src/globeCountries.json for Vite.
"""
import argparse
import json
import math
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('countries', type=Path, help='Official world-atlas countries-110m.json')
parser.add_argument('--codes', required=True, type=Path, help='CLDR supplemental/codeMappings.json')
parser.add_argument('--output', type=Path, default=Path(__file__).resolve().parents[1] / 'src/globeCountries.json')
args = parser.parse_args()
with args.countries.open(encoding='utf-8') as source:
    topology = json.load(source)
assert topology['type'] == 'Topology' and 'countries' in topology['objects'], 'Expected world-atlas country topology'
transform = topology.get('transform')
lines = []
for arc in topology['arcs']:
    x = y = 0
    line = []
    for a, b in arc:
        if transform:
            x, y = x + a, y + b
            a = x * transform['scale'][0] + transform['translate'][0]
            b = y * transform['scale'][1] + transform['translate'][1]
        assert -180.1 <= a <= 180.1 and -90.1 <= b <= 90.1, 'Invalid geographic coordinate'
        line.extend((round(a, 4), round(b, 4)))
    assert len(line) >= 4, 'Each arc must keep its original TopoJSON index'
    lines.append(line)
assert len(lines) > 100, 'Country boundary data is missing or unexpectedly small'

def ring(indices):
    joined = []
    for index in indices:
        arc = lines[index if index >= 0 else ~index]
        points = list(zip(arc[::2], arc[1::2]))
        joined.extend((points if index >= 0 else points[::-1])[:-1])
    return joined

def inside(points, x, y):
    match = False
    for (a, b), (c, d) in zip(points, points[1:] + points[:1]):
        if (b > y) != (d > y) and x < a + (y - b) * (c - a) / (d - b):
            match = not match
    return match

def anchor(polygon):
    points, *holes = map(ring, polygon)
    minx, maxx = min(x for x, _ in points), max(x for x, _ in points)
    miny, maxy = min(y for _, y in points), max(y for _, y in points)
    weighted = [(a*d-c*b, a+c, b+d) for (a,b),(c,d) in zip(points, points[1:] + points[:1])]
    area = sum(w for w, _, _ in weighted)
    if area == 0:
        return None
    cx = sum(w*x for w,x,_ in weighted)/(3*area)
    cy = sum(w*y for w,_,y in weighted)/(3*area)
    candidates = [(cx, cy)] + [(minx+(maxx-minx)*i/13, miny+(maxy-miny)*j/13) for i in range(1,13) for j in range(1,13)]
    aspect = max(.1, math.cos(math.radians(max(-89, min(89, cy)))))
    candidates.sort(key=lambda p: ((p[0]-cx)*aspect)**2+(p[1]-cy)**2)
    for x, y in candidates:
        if inside(points, x, y) and not any(inside(hole, x, y) for hole in holes):
            return abs(area)*aspect, [round(x, 4), round(y, 4)]
    return None

with args.codes.open(encoding='utf-8') as source:
    mappings = json.load(source)['supplemental']['codeMappings']
alpha = {str(v['_numeric']).zfill(3): k for k, v in mappings.items() if len(k) == 2 and '_numeric' in v}
countries = []
for g in topology['objects']['countries']['geometries']:
    name = g['properties']['name']
    code = alpha.get(str(g.get('id', '')).zfill(3), 'XK' if name == 'Kosovo' else '')
    polygons = g['arcs'] if g['type'] == 'MultiPolygon' else [g['arcs']]
    candidates = sorted(filter(None, map(anchor, polygons)), reverse=True)
    anchors = [point for area, point in candidates[:12] if area >= candidates[0][0] * .006]
    countries.append({'code':code, 'name':name, 'polygons':polygons, 'anchors':anchors})
assert len(countries) > 170 and sum(bool(country['code']) for country in countries) > 170
args.output.write_text(json.dumps({'lines':lines, 'countries':countries}, ensure_ascii=False, separators=(',', ':'))+'\n', encoding='utf-8')
print(f'{len(lines)} boundary polylines, {len(countries)} named map areas: {args.output}')
