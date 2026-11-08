#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Génère des fixtures SyncTeX synthétiques au format réel (version 1).

Sans distribution TeX dans l'environnement de développement, ce script simule
la mise en page (marges de 1 pouce, lignes de texte = boîtes horizontales avec
glue, kern et maths) et écrit `main.synctex(.gz)` + `queries.json` avec les
réponses attendues calculées depuis la mise en page simulée.

Les fixtures de référence produites par pdfLaTeX et le binaire `synctex` de
TeX Live (scripts/gen-synctex-refs.ps1) s'ajoutent dans le même format.
"""
import gzip, json, os, sys

OUT = sys.argv[1] if len(sys.argv) > 1 else "fixtures"
SP_PER_PT = 65536
SP_PER_BP = 65536 * 72.27 / 72

def bp(sp, unit=1, mag=1000):
    return sp * unit * (mag / 1000) / SP_PER_BP

class Doc:
    def __init__(self, unit=1, mag=1000, base="/home/u/proj", cols=1):
        self.unit, self.mag, self.base, self.cols = unit, mag, base, cols
        self.inputs = []   # (tag, path)
        self.pages = []    # liste de listes de lignes de sortie
        self.truth_lines = []  # (tag, line, page, x, y, w, h) en bp, y = haut
        self.cur = None
        self.y = 0
        self.col = 0
        self.page_no = 0
        self.text_h = 550 * SP_PER_PT
        self.top = 72 * SP_PER_PT + 20 * SP_PER_PT
        self.left = 72 * SP_PER_PT + 18 * SP_PER_PT
        self.width = (345 * SP_PER_PT) if cols == 1 else (165 * SP_PER_PT)
        self.gap = 15 * SP_PER_PT
        self.line_h = 12 * SP_PER_PT

    def u(self, v):  # sp -> unités du fichier
        return int(round(v / self.unit / (self.mag / 1000)))

    def add_input(self, tag, path):
        self.inputs.append((tag, path))

    def new_page(self):
        if self.cur is not None:
            self.cur.append("]")
            self.cur.append("}%d" % self.page_no)
        self.page_no += 1
        self.cur = ["{%d" % self.page_no]
        u = self.u
        self.cur.append("[%d,%d:%d,%d:%d,%d,0" % (1, 1, u(self.left), u(self.top + self.text_h), u(self.width if self.cols == 1 else 2 * self.width + self.gap), u(self.text_h)))
        self.pages.append(self.cur)
        self.y = self.top
        self.col = 0

    def col_left(self):
        return self.left + self.col * (self.width + self.gap)

    def ensure_space(self, need):
        if self.cur is None or self.y + need > self.top + self.text_h:
            if self.cur is not None and self.cols == 2 and self.col == 0:
                self.col = 1
                self.y = self.top
            else:
                self.new_page()

    def text_line(self, tag, line, frac=1.0, math=False, record=True):
        self.ensure_space(self.line_h)
        u = self.u
        x0 = self.col_left()
        base = self.y + int(self.line_h * 0.75)
        w = int(self.width * frac)
        h = int(6.94 * SP_PER_PT)
        d = int(1.94 * SP_PER_PT)
        c = self.cur
        c.append("(%d,%d:%d,%d:%d,%d,%d" % (tag, line, u(x0), u(base), u(w), u(h), u(d)))
        c.append("x%d,%d:%d,%d" % (tag, line, u(x0), u(base)))
        step = w // 6
        for k in range(1, 6):
            if math and k == 3:
                c.append("$%d,%d:%d,%d" % (tag, line, u(x0 + k * step), u(base)))
                c.append("k%d,%d:%d,%d:%d" % (tag, line, u(x0 + k * step + 1000), u(base), u(int(1.6 * SP_PER_PT))))
                c.append("$%d,%d:%d,%d" % (tag, line, u(x0 + k * step + 30000), u(base)))
            else:
                c.append("g%d,%d:%d,%d" % (tag, line, u(x0 + k * step), u(base)))
        c.append(")")
        if record:
            self.truth_lines.append((tag, line, self.page_no, bp(x0), bp(base - h), bp(w), bp(h + d)))
        self.y += self.line_h

    def wrapped_paragraph(self, tag, line, nlines):
        # Paragraphe source d'une seule ligne qui s'étale sur plusieurs lignes du PDF.
        for i in range(nlines):
            self.text_line(tag, line, 1.0 if i < nlines - 1 else 0.6)

    def display_math(self, tag, line):
        self.ensure_space(3 * self.line_h)
        self.y += self.line_h // 2
        u = self.u
        x0 = self.col_left() + self.width // 4
        base = self.y + self.line_h
        w = self.width // 2
        h = int(10 * SP_PER_PT)
        d = int(4 * SP_PER_PT)
        c = self.cur
        c.append("(%d,%d:%d,%d:%d,%d,%d" % (tag, line, u(x0), u(base), u(w), u(h), u(d)))
        c.append("$%d,%d:%d,%d" % (tag, line, u(x0), u(base)))
        c.append("k%d,%d:%d,%d:%d" % (tag, line, u(x0 + 20000), u(base), u(int(2 * SP_PER_PT))))
        c.append("$%d,%d:%d,%d" % (tag, line, u(x0 + w), u(base)))
        c.append(")")
        self.truth_lines.append((tag, line, self.page_no, bp(x0), bp(base - h), bp(w), bp(h + d)))
        self.y += 2 * self.line_h

    def figure(self, tag, line, cap_line):
        # Flottant : vbox avec une image (hbox vide) et une légende.
        self.ensure_space(8 * self.line_h)
        u = self.u
        x0 = self.col_left()
        top = self.y
        vb_h = 7 * self.line_h
        c = self.cur
        c.append("[%d,%d:%d,%d:%d,%d,0" % (tag, line, u(x0), u(top + vb_h), u(self.width), u(vb_h)))
        img_base = top + 5 * self.line_h
        iw = self.width // 2
        ih = 5 * self.line_h - 2 * SP_PER_PT
        c.append("h%d,%d:%d,%d:%d,%d,0" % (tag, line + 1, u(x0 + self.width // 4), u(img_base), u(iw), u(ih)))
        self.truth_lines.append((tag, line + 1, self.page_no, bp(x0 + self.width // 4), bp(img_base - ih), bp(iw), bp(ih)))
        self.y = img_base + self.line_h // 2
        self.text_line(tag, cap_line, 0.8)
        c.append("]")
        self.y = top + vb_h + self.line_h // 2

    def write(self, dirpath, gz=True, rel_inputs=True):
        if self.cur is not None:
            self.cur.append("]")
            self.cur.append("}%d" % self.page_no)
        out = ["SyncTeX Version:1"]
        for tag, p in self.inputs:
            out.append("Input:%d:%s" % (tag, p))
        out += ["Output:pdf", "Magnification:%d" % self.mag, "Unit:%d" % self.unit, "X Offset:0", "Y Offset:0", "Content:"]
        count = 0
        for pg in self.pages:
            out.append("!%d" % (len(pg) * 10))
            out += pg
            count += len(pg)
        out += ["Postamble:", "Count:%d" % count, "!%d" % 99, "Post scriptum:", ""]
        data = "\n".join(out).encode("utf-8")
        os.makedirs(dirpath, exist_ok=True)
        if gz:
            with open(os.path.join(dirpath, "main.synctex.gz"), "wb") as raw:
                with gzip.GzipFile(fileobj=raw, mode="wb", mtime=0) as f:
                    f.write(data)
        else:
            with open(os.path.join(dirpath, "main.synctex"), "wb") as f:
                f.write(data)

def queries(doc, files, extra_inverse=()):
    fwd = []
    by = {}
    for (tag, line, page, x, y, w, h) in doc.truth_lines:
        by.setdefault((tag, line), []).append({"page": page, "x": round(x, 3), "y": round(y, 3), "width": round(w, 3), "height": round(h, 3)})
    for (tag, line), rects in sorted(by.items()):
        fwd.append({"file": files[tag], "line": line, "expectedPage": rects[0]["page"], "expectedRects": rects})
    inv = []
    for (tag, line, page, x, y, w, h) in doc.truth_lines:
        inv.append({"page": page, "x": round(x + w * 0.37, 3), "y": round(y + h * 0.5, 3), "expectedFile": files[tag], "expectedLine": line})
    inv += list(extra_inverse)
    return {"forward": fwd, "inverse": inv}

def save(name, doc, files, gz=True, extra_inverse=(), meta=None):
    d = os.path.join(OUT, name)
    doc.write(d, gz=gz)
    q = queries(doc, files, extra_inverse)
    if meta:
        q.update(meta)
    with open(os.path.join(d, "queries.json"), "w", encoding="utf-8") as f:
        json.dump(q, f, ensure_ascii=False, indent=1)
        f.write("\n")
    with open(os.path.join(d, "main.tex"), "w", encoding="utf-8") as f:
        f.write("%% Source fictif : la fixture %s est générée par gen_fixtures.py\n" % name)

def simple():
    d = Doc()
    d.add_input(1, "/home/u/proj/./main.tex")
    d.add_input(2, "/usr/local/texlive/2026/texmf-dist/tex/latex/base/article.cls")
    d.new_page()
    line = 10
    for i in range(110):
        if i % 9 == 4:
            d.wrapped_paragraph(1, line, 3)
        else:
            d.text_line(1, line, 1.0 if i % 5 else 0.7)
        line += 1
        if i % 11 == 0:
            line += 1  # ligne vide du source
    save("simple", d, {1: "main.tex"}, meta={"basePath": "/home/u/proj", "pages": d.page_no,
         "emptyLines": [11], "nearLine": {"line": 2, "expectRects": False}})

def multifile():
    d = Doc(base="C:/Users/iker/Mémoire 2026")
    d.add_input(1, "C:/Users/iker/Mémoire 2026/main.tex")
    d.add_input(3, "C:/Users/iker/Mémoire 2026/./chapitres/chapitre 1.tex")
    d.add_input(4, "C:\\Users\\iker\\Mémoire 2026\\chapitres\\annexe.tex")
    d.new_page()
    for l in range(20, 30):
        d.text_line(1, l)
    for l in range(1, 60):
        d.text_line(3, l, 0.9)
    for l in range(5, 40):
        d.text_line(4, l)
    save("multifile", d, {1: "main.tex", 3: "chapitres/chapitre 1.tex", 4: "chapitres/annexe.tex"},
         meta={"basePath": "C:/Users/iker/Mémoire 2026", "caseInsensitive": True})

def maths():
    d = Doc()
    d.add_input(1, "/home/u/proj/main.tex")
    d.new_page()
    line = 5
    for i in range(40):
        if i % 4 == 2:
            d.display_math(1, line)
        else:
            d.text_line(1, line, math=(i % 3 == 0))
        line += 1
    save("maths", d, {1: "main.tex"}, meta={"basePath": "/home/u/proj"})

def floats():
    d = Doc()
    d.add_input(1, "/home/u/proj/main.tex")
    d.new_page()
    for l in range(10, 30):
        d.text_line(1, l)
    d.figure(1, 30, 33)
    for l in range(35, 70):
        d.text_line(1, l)
    save("figure", d, {1: "main.tex"}, meta={"basePath": "/home/u/proj"})

def twocol():
    d = Doc(cols=2)
    d.add_input(1, "/home/u/proj/main.tex")
    d.new_page()
    for l in range(10, 130):
        d.text_line(1, l)
    save("twocolumn", d, {1: "main.tex"}, meta={"basePath": "/home/u/proj"})

def magnification():
    d = Doc(unit=8192, mag=1200)
    d.add_input(1, "./main.tex")
    d.new_page()
    for l in range(3, 70):
        d.text_line(1, l)
    save("magnification", d, {1: "main.tex"}, meta={"basePath": "/home/u/proj"})

def uncompressed():
    d = Doc()
    d.add_input(1, "./main.tex")
    d.new_page()
    for l in range(1, 30):
        d.text_line(1, l)
    save("uncompressed", d, {1: "main.tex"}, gz=False, meta={"basePath": "/home/u/proj"})

def big200():
    d = Doc()
    d.add_input(1, "/home/u/big/main.tex")
    d.new_page()
    line = 1
    while d.page_no < 200:
        d.text_line(1, line)
        line += 1
    # Pas de queries.json complet : fixture de performance.
    dd = os.path.join(OUT, "big200")
    d.write(dd, gz=True)
    with open(os.path.join(dd, "queries.json"), "w") as f:
        json.dump({"basePath": "/home/u/big", "perfOnly": True, "pages": d.page_no, "lines": line - 1}, f)
        f.write("\n")

simple(); multifile(); maths(); floats(); twocol(); magnification(); uncompressed(); big200()
print("ok")
