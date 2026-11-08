#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Génère queries.json d'une fixture SyncTeX avec le binaire `synctex` de TeX Live
# (équivalent Linux de scripts/gen-synctex-refs.ps1).
# Usage : python3 scripts/gen-synctex-refs.py <dossier contenant main.tex, main.pdf, main.synctex.gz>
import json, os, subprocess, sys

case = os.path.abspath(sys.argv[1])
pdf = os.path.join(case, 'main.pdf')
src_files = [f for f in os.listdir(case) if f.endswith('.tex')]

def view(rel, line):
    out = subprocess.run(['synctex', 'view', '-i', f'{line}:0:{rel}', '-o', pdf], cwd=case, capture_output=True, text=True).stdout
    rects, cur = [], {}
    for l in out.splitlines():
        k, _, v = l.partition(':')
        if k == 'Page':
            cur = {'page': int(v)}
        elif k in ('h', 'v', 'W') and cur:
            cur[k] = float(v)
        elif k == 'H' and cur and {'h', 'v', 'W'} <= cur.keys():
            hh = float(v)
            # Repère 3.4.1 : (x, y) = coin supérieur gauche.
            rects.append({'page': cur['page'], 'x': round(cur['h'], 3), 'y': round(cur['v'] - hh, 3), 'width': round(cur['W'], 3), 'height': round(hh, 3)})
    return rects

def edit(page, x, y):
    out = subprocess.run(['synctex', 'edit', '-o', f'{page}:{x:.3f}:{y:.3f}:{pdf}'], cwd=case, capture_output=True, text=True).stdout
    inp = line = None
    for l in out.splitlines():
        if l.startswith('Input:') and inp is None:
            inp = l[6:]
        elif l.startswith('Line:') and line is None:
            line = int(l[5:])
    if inp is None or not line or line < 1:
        return None
    rel = os.path.relpath(os.path.normpath(os.path.join(case, inp)), case).replace('\\', '/')
    return rel, line

forward, inverse = [], []
for rel in sorted(src_files):
    n = sum(1 for _ in open(os.path.join(case, rel), encoding='utf-8'))
    for line in range(1, n + 1):
        rects = view(rel, line)
        if not rects:
            continue
        forward.append({'file': rel, 'line': line, 'expectedPage': rects[0]['page'], 'expectedRects': rects, 'reference': 'synctex view'})
        r = rects[0]
        if r['width'] <= 0 or r['height'] <= 0:
            continue
        x, y = r['x'] + r['width'] * 0.37, r['y'] + r['height'] * 0.5
        hit = edit(r['page'], x, y)
        if hit:
            inverse.append({'page': r['page'], 'x': round(x, 3), 'y': round(y, 3), 'expectedFile': hit[0], 'expectedLine': hit[1]})
json.dump({'basePath': case.replace('\\', '/'), 'relativeBase': True, 'reference': 'synctex (TeX Live)', 'forward': forward, 'inverse': inverse}, open(os.path.join(case, 'queries.json'), 'w'), indent=1, ensure_ascii=False)
print(f'{len(forward)} requêtes avant, {len(inverse)} inverses')
