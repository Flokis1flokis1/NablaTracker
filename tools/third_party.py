"""Writes THIRD_PARTY.txt with the licenses of every library that is part of the programs. usage: third_party.py"""
import json
import os
import re
import subprocess

root = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')
used = {}
for target in ('x86_64-pc-windows-gnu', 'x86_64-unknown-linux-gnu'):
    meta = json.loads(subprocess.run(['cargo', 'metadata', '--format-version', '1', '--locked', '--filter-platform', target],
                                     cwd=root, capture_output=True, check=True).stdout)
    packages = {p['id']: p for p in meta['packages']}
    nodes = {n['id']: n for n in meta['resolve']['nodes']}
    todo = [meta['resolve']['root']]
    while todo:
        i = todo.pop()
        if i in used:
            if target in used[i][1]:
                continue
            used[i][1].add(target)
        else:
            used[i] = (packages[i], {target})
        # Only what ends up in the program: not build tools nor tests.
        todo += [d['pkg'] for d in nodes[i]['deps'] if any(k['kind'] is None for k in d['dep_kinds'])]

texts, missing = {}, []
for p, _ in sorted(used.values(), key=lambda u: (u[0]['name'], u[0]['version'])):
    if p['source'] is None:
        continue
    folder = os.path.dirname(p['manifest_path'])
    label = f"{p['name']} {p['version']} ({p['license'] or 'see text'})"
    files = [f for f in sorted(os.listdir(folder)) if re.match(r'(?i)(licen[cs]e|copying|notice|unlicense)', f) and os.path.isfile(os.path.join(folder, f))]
    # With a choice of licenses, the MIT text is enough.
    mit = [f for f in files if 'mit' in f.lower()]
    files = mit if mit and ' OR ' in (p['license'] or '').replace('/', ' OR ') else files
    for f in files:
        text = open(os.path.join(folder, f), encoding='utf-8', errors='replace').read().replace('\r\n', '\n').strip()
        texts.setdefault(text, []).append(label)
    if not files:
        missing.append(f"{label}  {p['repository'] or ''}")

with open(os.path.join(root, 'THIRD_PARTY.txt'), 'w', encoding='utf-8', newline='\n') as out:
    out.write('Libraries included in Nabla Tracker and their licenses.\n'
              'The fonts Michroma and M PLUS 1p use the SIL Open Font License (assets/fonts).\n')
    for text, names in texts.items():
        out.write('\n' + '=' * 100 + '\n' + '\n'.join(dict.fromkeys(names)) + '\n' + '-' * 100 + '\n' + text + '\n')
    if missing:
        out.write('\n' + '=' * 100 + '\nPublished without a license file; license stated in the package:\n' + '\n'.join(missing) + '\n')
print(len(used) - 1, 'libraries,', len(texts), 'texts,', len(missing), 'without a file')
