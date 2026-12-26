"""Writes assets/jackets.txt: where Discord can fetch the jacket of the songs that fairyjoke.net lacks.

The first line is the highest song id that fairyjoke.net knows. Each other line is a song it does not
have (or whose charts changed) and the picture id on the official site, or "-" if neither has it.

    python tools/jackets.py "path to the game folder"
"""
import html, json, re, sys, unicodedata, urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

LIST = "https://p.eagate.573.jp/game/sdvx/vii/music/index.html?page={}"
API = "https://fairyjoke.net/api/games/sdvx/musics"
SLOTS = ["novice", "advanced", "exhaust", "infinite", "maximum", "ultimate"]
INF = {2: "INFINITE", 3: "GRAVITY", 4: "HEAVENLY", 5: "VIVID", 6: "EXCEED", 7: "NABLA"}


def get(url):
    r = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
    return urllib.request.urlopen(r, timeout=40).read()


def page(n):
    text = get(LIST.format(n)).decode("utf-8", "replace")
    out = []
    for part in text.split('<div class="jk">')[1:]:
        img = re.search(r"jacket\.html\?img=([\w-]+)", part)[1]
        title, artist = [html.unescape(x) for x in re.findall(r"<p>(.*?)</p>", part, re.S)[:2]]
        levels = re.findall(r'<p class="[^"]*">([\d.]*)</p>', part)[:6]
        out.append((img, title, artist, levels))
    last = max([int(x) for x in re.findall(r'<option value="(\d+)"[^>]*>\1</option>', text.split('id="search_page"')[-1])] or [1])
    return out, last


def plain(s):
    # Rare kanji the game uses in place of symbols.
    s = s.replace("鷸", "").replace("齶", "").replace("麌", "ó")
    return "".join(c for c in unicodedata.normalize("NFKC", s).lower() if c.isalnum())


def level(s):
    return round(float(s) * 10) if s else 0


def main():
    db = (Path(sys.argv[1]) / "data/others/music_db.xml").read_bytes().decode("cp932", "replace")
    known = json.loads(get(API))
    top = max(map(int, known))
    first, last = page(1)
    with ThreadPoolExecutor(4) as pool:
        rows = first + [r for p in pool.map(page, range(2, last + 1)) for r in p[0]]
    print(len(rows), "songs on the official site,", len(known), "on fairyjoke")
    lines = [str(top)]
    for m in re.finditer(r'<music id="(\d+)">(.*?)</music>', db, re.S):
        id_, body = m[1], m[2]
        tag = lambda t, s=body: html.unescape((re.search(rf"<{t}[^>]*>(.*?)</{t}>", s, re.S) or ["", ""])[1])
        lv = [int(tag("difnum", tag(s)) or 0) for s in SLOTS]
        names = ["NOVICE", "ADVANCED", "EXHAUST", INF.get(int(tag("inf_ver") or 0), "INFINITE"), "MAXIMUM", "ULTIMATE"]
        have = {d["diff"] for d in known.get(id_, {}).get("difficulties", [])}
        if {n for n, l in zip(names, lv) if l} <= have:
            continue
        name, artist = plain(tag("title_name")), plain(tag("artist_name"))
        best = max(rows, key=lambda r: (plain(r[1]) == name) * 2 + (plain(r[2]) == artist) + ([level(x) for x in r[3]] == lv) * 2)
        ok = (plain(best[1]) == name) * 2 + (plain(best[2]) == artist) + ([level(x) for x in best[3]] == lv) * 2
        lines.append(f"{id_} {best[0] if ok >= 3 else '-'}")
        if ok < 5:
            print(id_, tag("title_name"), lv, "->", best[1:] if ok >= 3 else "nothing", ok)
    out = Path(__file__).parent.parent / "assets/jackets.txt"
    out.write_text("\n".join(lines) + "\n", newline="\n")
    print(len(lines) - 1, "lines,", sum(l.endswith("-") for l in lines), "without a picture")


main()
