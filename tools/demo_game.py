"""Creates a small fake game folder, with made-up songs and plays, to try or test the tracker without the game.

usage: demo_game.py <new folder>      creates the folder
       demo_game.py <folder> play     adds one more play to its save, like Asphyxia does
"""
import json
import os
import random
import struct
import sys
import time
import zlib

root = sys.argv[1]
save = os.path.join(root, 'savedata', 'sdvx@asphyxia.db')
now = int(time.time() * 1000)
DAY = 86_400_000


def play(mid, ty, score, at, first):
    return {'collection': 'music', 'version': 7, 'mid': mid, 'type': ty, 'score': score, 'exscore': score // 5000,
            'volforce': score // 34_000, 'clear': 2 if score > 8_700_000 else 1,
            'grade': 1 + sum(score >= g for g in (7e6, 8e6, 8.7e6, 9e6, 9.3e6, 9.5e6, 9.7e6, 9.8e6, 9.9e6)),
            'buttonRate': 8, 'longRate': 7, 'volRate': 6, '__s': 'plugins_profile', '__refid': 'DEMO',
            '_id': f'm{mid}x{ty}', 'createdAt': {'$$date': first}, 'updatedAt': {'$$date': at}}


if sys.argv[2:] == ['play']:
    with open(save, 'a', encoding='utf-8') as f:
        f.write(json.dumps(play(1, 2, 9_912_345, now, now - 40 * DAY)) + '\n')
    sys.exit()


def png(path, size, rgb):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    rows = b''.join(b'\0' + b''.join(bytes((rgb[0], (rgb[1] + 160 * y // size) % 256, (rgb[2] + 160 * x // size) % 256))
                                     for x in range(size)) for y in range(size))
    part = lambda k, d: struct.pack('>I', len(d)) + k + d + struct.pack('>I', zlib.crc32(k + d))
    with open(path, 'wb') as f:
        f.write(b'\x89PNG\r\n\x1a\n' + part(b'IHDR', struct.pack('>IIBBBBB', size, size, 8, 2, 0, 0, 0))
                + part(b'IDAT', zlib.compress(rows)) + part(b'IEND', b''))


rnd = random.Random(7)
songs = []
SLOTS = ['novice', 'advanced', 'exhaust', 'maximum']
for i in range(1, 61):
    title = {1: 'Demo Song 齲 (heart)', 2: 'デモ曲・その二', 3: 'Demo Song 煢 Three'}.get(i, f'Demo Song {i}')
    charts = ''.join(
        f'<{s}><difnum>{lv * 10}</difnum><illustrator>Nobody</illustrator><effected_by>Author {i % 6}</effected_by>'
        f'<max_exscore>4000</max_exscore><radar>'
        + ''.join(f'<{t}>{rnd.randint(20, 160)}</{t}>' for t in ['notes', 'peak', 'tsumami', 'tricky', 'hand-trip', 'one-hand'])
        + f'</radar></{s}>'
        for s, lv in zip(SLOTS, (4, 9, 13 + i % 4, 17)))
    songs.append(f'<music id="{i}"><info><title_name>{title}</title_name><artist_name>Artist {i % 9}</artist_name>'
                 f'<ascii>demo_{i}</ascii><bpm_max>18000</bpm_max><bpm_min>18000</bpm_min>'
                 f'<distribution_date>20260101</distribution_date><version>7</version><inf_ver>0</inf_ver></info>'
                 f'<difficulty>{charts}</difficulty></music>')
    for suffix, size in (('_s', 108), ('', 200), ('_b', 300)):
        png(os.path.join(root, 'data', 'music', f'{i:04}_demo', f'jk_{i:04}_1{suffix}.png'), size,
            (rnd.randrange(256), rnd.randrange(256), rnd.randrange(256)))

os.makedirs(os.path.join(root, 'data', 'others'))
os.makedirs(os.path.join(root, 'savedata'))
with open(os.path.join(root, 'data', 'others', 'music_db.xml'), 'wb') as f:
    f.write(('<?xml version="1.0" encoding="shift_jis"?><mdb>' + ''.join(songs) + '</mdb>').encode('cp932'))
with open(save, 'w', encoding='utf-8') as f:
    f.write(json.dumps({'collection': 'profile', 'version': 7, 'name': 'DEMO', 'appeal': 1, 'playCount': 42,
                        '__s': 'plugins_profile', '__refid': 'DEMO', '_id': 'p1'}) + '\n')
    for at in sorted(now - int(rnd.random() * 40 * DAY) for _ in range(120)):
        i, ty = rnd.randint(1, 60), rnd.randint(1, 3)
        f.write(json.dumps(play(i, ty, rnd.randint(8_300_000, 9_950_000), at, at)) + '\n')
print('created', root)
