#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Vérifie les exemples Rust (target/ipc-examples, produits par
# `cargo test -p cartouche --test ipc_contract`) contre src/ipc/types.ts avec tsc.
# Usage : python3 scripts/check-ipc-examples.py [dossier_de_travail]
import json, os, subprocess, sys, tempfile

repo = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
d = os.path.join(repo, 'target', 'ipc-examples')
work = sys.argv[1] if len(sys.argv) > 1 else tempfile.mkdtemp(prefix='ipc-check-')
os.makedirs(work, exist_ok=True)
idx = json.load(open(os.path.join(d, 'index.json')))
anon = {'JobIdRes': '{ jobId: string }', 'PullIdRes': '{ pullId: string }', 'RequestIdRes': '{ requestId: string }'}
types_ts = os.path.join(repo, 'src', 'ipc', 'types').replace('\\', '/')
lines = [f"import type * as T from '{types_ts}';", '']
for name, f in idx['examples'].items():
    ty = name.split('#')[0]
    v = open(os.path.join(d, f), encoding='utf-8').read()
    t = anon.get(ty, f'T.{ty}')
    lines.append(f"export const {name.replace('#', '_')} = {v} satisfies {t};")
open(os.path.join(work, 'check.ts'), 'w', encoding='utf-8').write('\n'.join(lines) + '\n')
json.dump({'compilerOptions': {'strict': True, 'noEmit': True, 'target': 'ES2022', 'module': 'ESNext', 'moduleResolution': 'Bundler', 'skipLibCheck': True}, 'files': ['check.ts']}, open(os.path.join(work, 'tsconfig.json'), 'w'))
tsc = os.path.join(repo, 'node_modules', '.bin', 'tsc')
r = subprocess.run([tsc, '-p', os.path.join(work, 'tsconfig.json')], capture_output=True, text=True)
print(r.stdout or 'OK : %d exemples conformes à src/ipc/types.ts' % len(idx['examples']))
sys.exit(r.returncode)
