#!/usr/bin/env python3
# Génère les fixtures de crates/texlog/tests/fixtures : <cas>.log|.blg|.ilg|.txt et <cas>.expected.json
import json, os, sys

OUT = sys.argv[1]
os.makedirs(OUT, exist_ok=True)

TL = "/usr/local/texlive/2026/texmf-dist/tex/latex"
HDR_PDF = """This is pdfTeX, Version 3.141592653-2.6-1.40.28 (TeX Live 2026) (preloaded format=pdflatex 2026.4.2)  8 NOV 2026 14:02
entering extended mode
 restricted \\write18 enabled.
 file:line:error style messages enabled.
 %&-line parsing enabled.
**main.tex
(./main.tex
LaTeX2e <2025-11-01>
L3 programming layer <2025-10-20>
(""" + TL + """/base/article.cls
Document Class: article 2025/01/22 v1.4n Standard LaTeX document class
(""" + TL + """/base/size10.clo
File: size10.clo 2025/01/22 v1.4n Standard LaTeX file (size option)
)
\\c@part=\\count275
\\c@section=\\count276
)
(""" + TL + """/l3backend/l3backend-pdftex.def
File: l3backend-pdftex.def 2025-10-09 L3 backend support: PDF output (pdfTeX)
\\l__color_backend_stack_int=\\count277
)
"""

FOOT_OK = """ [1

{/usr/local/texlive/2026/texmf-var/fonts/map/pdftex/updmap/pdftex.map}] (./main.aux) )
Here is how much of TeX's memory you used:
 2104 strings out of 469839
 34581 string characters out of 5470215
 Output written on main.pdf (1 page, 28437 bytes).
SyncTeX written on main.synctex.gz.
"""
FOOT_OK_FIXED = """ [1

{/usr/local/texlive/2026/texmf-var/fonts/map/pdftex/updmap/pdftex.map}] (./main.aux) )
Here is how much of TeX's memory you used:
 2104 strings out of 469839
 34581 string characters out of 5470215
 1 words of extra memory for PDF output out of 10000

Output written on main.pdf (1 page, 28437 bytes).
SyncTeX written on main.synctex.gz.
PDF statistics:
 14 PDF objects out of 1000 (max. 8388607)
"""

cases = {}

def case(name, text, expected, ext="log", kind="tex", crlf=False, max_print_line=1000):
    cases[name] = (text, expected, ext, kind, crlf, max_print_line)

def E(sev, code, file=None, line=None, **kw):
    d = {"severity": sev, "code": code, "file": file, "line": line}
    d.update(kw)
    return d

# 1. succès propre
case("01_clean_success", HDR_PDF + """(./main.aux)
\\openout1 = `main.aux'.

LaTeX Font Info:    Checking defaults for OML/cmm/m/it on input line 4.
LaTeX Font Info:    ... okay on input line 4.
""" + FOOT_OK_FIXED, {"entries": [], "outputFile": "main.pdf", "pages": 1, "rerunNeeded": False, "fatal": False})

# 2. Undefined control sequence, -file-line-error
case("02_undefined_cs_fle", HDR_PDF + """(./main.aux)
\\openout1 = `main.aux'.

./main.tex:10: Undefined control sequence.
l.10 Voici une commande \\undefinedcommand
                                         {} inconnue.
The control sequence at the end of the top line
of your error message was never \\def'ed. If you have
misspelled it (e.g., `\\hobx'), type `I' and the correct
spelling (e.g., `I\\hbox'). Otherwise just continue,
and I'll forget about whatever was undefined.

""" + FOOT_OK, {"entries": [E("error", "undefinedControlSequence", "main.tex", 10, command="\\undefinedcommand", messageContains="Undefined control sequence", detailContains="l.10 Voici")]})

# 3. Undefined control sequence sans -file-line-error
case("03_undefined_cs_classic", HDR_PDF.replace(" file:line:error style messages enabled.\n", "") + """(./main.aux)
(./intro.tex
! Undefined control sequence.
<recently read> \\foo

l.3 Texte \\foo
              bar
?
) [1

] (./main.aux) )
Output written on main.pdf (1 page, 12000 bytes).
""", {"entries": [E("error", "undefinedControlSequence", "intro.tex", 3, command="\\foo")]})

# 4. Fichier \input manquant (fle)
case("04_missing_input", HDR_PDF + """(./main.aux)
./main.tex:7: LaTeX Error: File `chap2.tex' not found.

Type X to quit or <RETURN> to proceed,
or enter new name. (Default extension: tex)

Enter file name:
./main.tex:7: Emergency stop.
<read *>

l.7 \\input{chap2}

*** (cannot \\read from terminal in nonstop modes)
""", {"entries": [E("error", "missingFile", "main.tex", 7, messageContains="chap2.tex"), E("error", "emergencyStop", "main.tex", 7)], "fatal": True, "missingFiles": ["chap2.tex"]})

# 5. Image manquante
case("05_missing_graphics", HDR_PDF + """(""" + TL + """/graphics/graphicx.sty
Package: graphicx 2024/12/31 v1.2e Enhanced LaTeX Graphics (DPC,SPQR)
)
(./main.aux)
./main.tex:12: Package pdftex.def Error: File `fig/plot.pdf' not found: using draf
t setting.

See the pdftex.def package documentation for explanation.
Type  H <return>  for immediate help.
 ...

l.12 \\includegraphics{fig/plot.pdf}

""" + FOOT_OK, {"entries": [E("error", "missingFile", "main.tex", 12, package="pdftex.def", messageContains="fig/plot.pdf")], "missingFiles": ["fig/plot.pdf"]}, max_print_line=79)

# 6. Missing $
case("06_missing_dollar", HDR_PDF + """(./main.aux)
./main.tex:9: Missing $ inserted.
<inserted text>
                $
l.9 La formule x^
                 2 est fausse.
I've inserted a begin-math/end-math symbol since I think
you left one out. Proceed, with fingers crossed.

./main.tex:10: Missing $ inserted.
<inserted text>
                $
l.10

""" + FOOT_OK, {"entries": [E("error", "missingDollar", "main.tex", 9), E("error", "missingDollar", "main.tex", 10)]})

# 7. Runaway argument
case("07_runaway", HDR_PDF + """(./main.aux)
Runaway argument?
{Un titre sans accolade fermante \\par Le paragraphe suivant. \\ETC.
./main.tex:15: Paragraph ended before \\section  was complete.
<to be read again>
                   \\par
l.15

I suspect you've forgotten a `}', causing me to apply this
control sequence to too much text.

""" + FOOT_OK, {"entries": [E("error", "runawayArgument", "main.tex", 15, messageContains="Paragraph ended before", detailContains="Un titre sans")]})

# 8. begin/end mal appariés
case("08_begin_end_mismatch", HDR_PDF + """(./main.aux)
./main.tex:20: LaTeX Error: \\begin{itemize} on input line 16 ended by \\end{enumerate}.

See the LaTeX manual or LaTeX Companion for explanation.
Type  H <return>  for immediate help.
 ...

l.20 \\end{enumerate}

""" + FOOT_OK, {"entries": [E("error", "beginEndMismatch", "main.tex", 20)]})

# 9. Environnement inconnu
case("09_unknown_env", HDR_PDF + """(./main.aux)
./main.tex:11: LaTeX Error: Environment theorem undefined.

See the LaTeX manual or LaTeX Companion for explanation.
Type  H <return>  for immediate help.
 ...

l.11 \\begin{theorem}

./main.tex:13: LaTeX Error: \\begin{document} ended by \\end{theorem}.

See the LaTeX manual or LaTeX Companion for explanation.
Type  H <return>  for immediate help.
 ...

l.13 \\end{theorem}

""" + FOOT_OK, {"entries": [E("error", "unknownEnvironment", "main.tex", 11), E("error", "beginEndMismatch", "main.tex", 13)]})

# 10. Références et citations indéfinies
case("10_undefined_refs", HDR_PDF + """(./main.aux)
LaTeX Warning: Reference `fig:plan' on page 1 undefined on input line 14.


LaTeX Warning: Citation `knuth1984' on page 1 undefined on input line 18.

[1

] (./main.aux)

LaTeX Warning: There were undefined references.

)
Output written on main.pdf (1 page, 30000 bytes).
""", {"entries": [E("warning", "undefinedReference", "main.tex", 14, messageContains="fig:plan"), E("warning", "undefinedCitation", "main.tex", 18)]})

# 11. Label dupliqué
case("11_multiply_defined", HDR_PDF + """(./main.aux)
LaTeX Warning: Label `sec:intro' multiply defined.

[1

] (./main.aux)

LaTeX Warning: There were multiply-defined labels.

)
Output written on main.pdf (1 page, 30000 bytes).
""", {"entries": [E("warning", "multiplyDefinedLabel", "main.tex", None, messageContains="sec:intro")]})

# 12. Rerun
case("12_rerun", HDR_PDF + """(./main.aux)
(./main.toc) [1

] (./main.aux)

LaTeX Warning: Label(s) may have changed. Rerun to get cross-references right.

)
Output written on main.pdf (2 pages, 41000 bytes).
""", {"entries": [E("warning", "rerunNeeded", "main.tex", None)], "rerunNeeded": True, "pages": 2})

# 13. Bad boxes
case("13_badboxes", HDR_PDF + """(./main.aux)
Overfull \\hbox (15.82pt too wide) in paragraph at lines 22--24
[]\\OT1/cmr/m/n/10 Une ligne beaucoup trop longue avec une URL http://example.c
om/tres/long[]
 []


Underfull \\hbox (badness 10000) in paragraph at lines 30--30

 []

[1

]
Overfull \\vbox (3.5pt too high) has occurred while \\output is active []


Underfull \\vbox (badness 1803) has occurred while \\output is active []

Overfull \\hbox (2.1pt too wide) detected at line 41
[]
 []

[2] (./main.aux) )
Output written on main.pdf (2 pages, 41000 bytes).
""", {"entries": [
    E("badbox", "overfullHbox", "main.tex", 22, endLine=24),
    E("badbox", "underfullHbox", "main.tex", 30, endLine=None),
    E("badbox", "overfullVbox", "main.tex", None),
    E("badbox", "underfullVbox", "main.tex", None),
    E("badbox", "overfullHbox", "main.tex", 41),
]})

# 14. hyperref bavard
case("14_hyperref_verbose", HDR_PDF + """(""" + TL + """/hyperref/hyperref.sty
Package: hyperref 2025-07-12 v7.01o Hypertext links for LaTeX
(""" + TL + """/kvsetkeys/kvsetkeys.sty
Package: kvsetkeys 2022-10-05 v1.19 Key value parser (HO)
)
(""" + TL + """/hyperref/pd1enc.def
File: pd1enc.def 2025-07-12 v7.01o Hyperref: PDFDocEncoding definition (HO)
Now handling font encoding PD1 ...
... no UTF-8 mapping file for font encoding PD1
)
Package hyperref Info: Option `colorlinks' set `true' on input line 4329.
)
Package hyperref Info: Link coloring ON on input line 5.
(./main.aux)
(./main.out) (./main.out)
\\@outlinefile=\\write3
\\openout3 = `main.out'.


Package hyperref Warning: Token not allowed in a PDF string (Unicode):
(hyperref)                removing `math shift' on input line 12.


Package hyperref Warning: Token not allowed in a PDF string (Unicode):
(hyperref)                removing `\\alpha' on input line 12.

[1

{/usr/local/texlive/2026/texmf-var/fonts/map/pdftex/updmap/pdftex.map}] (./main.aux)
Package rerunfilecheck Info: File `main.out' has not changed.
(rerunfilecheck)             Checksum: D41D8CD98F00B204E9800998ECF8427E;0.
 )
Output written on main.pdf (1 page, 45000 bytes).
""", {"entries": [
    E("warning", "packageWarning", "main.tex", 12, package="hyperref", messageContains="removing `math shift'"),
    E("warning", "packageWarning", "main.tex", 12, package="hyperref", messageContains="removing `\\alpha'"),
]})

# 15. XeLaTeX + fontspec
case("15_xelatex_fontspec", """This is XeTeX, Version 3.141592653-2.6-0.999997 (TeX Live 2026) (preloaded format=xelatex 2026.4.2)  8 NOV 2026 14:10
entering extended mode
 restricted \\write18 enabled.
 file:line:error style messages enabled.
**main.tex
(./main.tex
LaTeX2e <2025-11-01>
(""" + TL + """/base/article.cls
Document Class: article 2025/01/22 v1.4n Standard LaTeX document class
)
(""" + TL + """/fontspec/fontspec.sty
Package: fontspec 2025/09/29 v2.9g Font selection for XeLaTeX and LuaLaTeX
(""" + TL + """/fontspec/fontspec-xetex.sty
Package: fontspec-xetex 2025/09/29 v2.9g Font selection for XeLaTeX and LuaLaTeX
))
./main.tex:4: Package fontspec Error: The font "Garamond Premier Pro" cannot be
(fontspec)                found.

For immediate help type H <return>.
 ...

l.4 \\setmainfont{Garamond Premier Pro}


Package fontspec Warning: Font "Garamond Premier Pro" does not contain
(fontspec)                requested Script "Latin".

(./main.aux)
LaTeX Font Warning: Font shape `TU/GaramondPremierPro(0)/m/n' undefined
(Font)              using `TU/lmr/m/n' instead on input line 6.

Missing character: There is no ☃ (U+2603) in font [lmroman10-regular]:mapping=tex-text;!
[1] (./main.aux) )
Output written on main.pdf (1 page).
""", {"entries": [
    E("error", "packageError", "main.tex", 4, package="fontspec", messageContains="cannot be found"),
    E("warning", "packageWarning", "main.tex", None, package="fontspec"),
    E("warning", "fontWarning", "main.tex", 6),
    E("warning", "fontWarning", "main.tex", None, messageContains="U+2603"),
]})

# 16. babel français
case("16_babel_french", HDR_PDF + """(""" + TL + """/babel/babel.sty
Package: babel 2025/10/22 v25.15 The multilingual framework for pdfLaTeX, LuaLaTeX and XeLaTeX
(""" + TL + """/babel-french/french.ldf
Language: french 2025/06/02 v4.0e French support from the babel system
Package babel Info: Hyphen rules for 'acadian' set to \\l@french
(babel)             (\\language4). Reported on input line 91.
))

Package babel Warning: No hyphenation patterns were preloaded for
(babel)                the language 'Breton' into the format.
(babel)                Please, configure your TeX system to add them and
(babel)                rebuild the format. Now I will use the patterns
(babel)                preloaded for \\language=0 instead on input line 52.

(./main.aux)
Package french.ldf Warning: OT1 encoding should not be used for French.
(french.ldf)                Add \\usepackage[T1]{fontenc} to the
(french.ldf)                preamble of your document; reported on input line 8.
""" + FOOT_OK, {"entries": [
    E("warning", "packageWarning", "main.tex", 52, package="babel", messageContains="Breton"),
    E("warning", "packageWarning", "main.tex", 8, package="french.ldf", messageContains="T1"),
]})

# 17. siunitx, erreur de paquet multi-lignes
case("17_siunitx_error", HDR_PDF + """(""" + TL + """/siunitx/siunitx.sty
Package: siunitx 2025-06-11 v3.4.12 A comprehensive (SI) units package
)
(./main.aux)
./main.tex:14: Package siunitx Error: Invalid number '1,2,3'.
(siunitx)                The input contains more than one decimal
(siunitx)                marker.

For immediate help type H <return>.
 ...

l.14 La valeur \\num{1,2,3}
                          .
""" + FOOT_OK, {"entries": [E("error", "packageError", "main.tex", 14, package="siunitx", messageContains="more than one decimal marker")]})

# 18. tikz + tcolorbox, succès bavard
case("18_tikz_tcolorbox_success", HDR_PDF + """(""" + TL + """/pgf/frontendlayer/tikz.sty
(""" + TL + """/pgf/basiclayer/pgf.sty
(""" + TL + """/pgf/utilities/pgfrcs.sty
(/usr/local/texlive/2026/texmf-dist/tex/generic/pgf/utilities/pgfutil-common.tex
\\pgfutil@everybye=\\toks17
\\pgfutil@tempdima=\\dimen142
)
Package: pgfrcs 2025-08-29 v3.1.11 (3.1.11)
))
(/usr/local/texlive/2026/texmf-dist/tex/generic/pgf/frontendlayer/tikz/libraries/tikzlibrarytopaths.code.tex
File: tikzlibrarytopaths.code.tex 2025-08-29 v3.1.11 (3.1.11)
))
(""" + TL + """/tcolorbox/tcolorbox.sty
Package: tcolorbox 2025/10/27 version 6.8.0 text color boxes
(""" + TL + """/environ/environ.sty
Package: environ 2014/05/04 v0.3 A new way to define environments
)
\\tcb@titlebox=\\box56
)
(./main.aux)
Package tcolorbox Info: Option `skins' loaded (library "skins").
[1

{/usr/local/texlive/2026/texmf-var/fonts/map/pdftex/updmap/pdftex.map}] (./main.aux) )
Output written on main.pdf (1 page, 61234 bytes).
""", {"entries": [], "pages": 1})

# 19. Erreur de classe et avertissement de classe
case("19_class_error_warning", HDR_PDF + """(./main.aux)
Class article Warning: Unused global option(s):
(article)              [a4]. on input line 3.

./main.tex:9: Class beamer Error: Missing \\begin{frame} for \\frametitle.

See the beamer class documentation for explanation.
Type  H <return>  for immediate help.
 ...

l.9 \\frametitle{Plan}

""" + FOOT_OK, {"entries": [E("warning", "classWarning", "main.tex", 3, package="article"), E("error", "classError", "main.tex", 9, package="beamer")]})

# 20. Chemins avec espaces et accents (Windows, guillemets)
case("20_paths_spaces_accents", """This is pdfTeX, Version 3.141592653-2.6-1.40.28 (TeX Live 2026) (preloaded format=pdflatex 2026.4.2)  8 NOV 2026 14:20
 file:line:error style messages enabled.
**"C:/Users/iker/Documents/Mémoire 2026/main.tex"
("C:/Users/iker/Documents/Mémoire 2026/main.tex"
LaTeX2e <2025-11-01>
(c:/texlive/2026/texmf-dist/tex/latex/base/report.cls
Document Class: report 2025/01/22 v1.4n Standard LaTeX document class
)
("C:/Users/iker/Documents/Mémoire 2026/main.aux") ("./chapitres/chapitre 1.tex"
Chapter 1.
"./chapitres/chapitre 1.tex":12: Undefined control sequence.
l.12 \\dimensionnement

LaTeX Warning: Reference `tab:résultats' on page 3 undefined on input line 20.

) [3] ("C:/Users/iker/Documents/Mémoire 2026/main.aux") )
Output written on "C:/Users/iker/Documents/Mémoire 2026/main.pdf" (3 pages, 90000 bytes).
""", {"entries": [
    E("error", "undefinedControlSequence", "chapitres/chapitre 1.tex", 12, command="\\dimensionnement"),
    E("warning", "undefinedReference", "chapitres/chapitre 1.tex", 20, messageContains="tab:résultats"),
], "outputFile": "C:/Users/iker/Documents/Mémoire 2026/main.pdf", "pages": 3})

# 21. Log coupé à 79 colonnes (sans max_print_line)
long_path = "/usr/local/texlive/2026/texmf-dist/tex/latex/l3packages/xparse/xparse.sty"
wrapped_open = "(" + TL + "/koma-script/scrartcl.cls"
# Le chemin dépasse 79 : on le coupe à 79 caractères
def wrap79(s):
    out = []
    while len(s.encode()) > 79:
        out.append(s[:79]); s = s[79:]
    out.append(s); return "\n".join(out)
case("21_wrapped_79", "This is pdfTeX, Version 3.141592653-2.6-1.40.28 (TeX Live 2026) (preloaded format=pdflatex 2026.4.2)  8 NOV 2026 14:30\n**main.tex\n(./main.tex\nLaTeX2e <2025-11-01>\n"
     + wrap79("(/usr/local/texlive/2026/texmf-dist/tex/latex/koma-script/scrartcl.cls") + "\n"
     + "Document Class: scrartcl 2025/09/01 v3.45 KOMA-Script document class (article)\n"
     + wrap79("(/usr/local/texlive/2026/texmf-dist/tex/latex/koma-script/scrkbase.sty") + "\n"
     + "Package: scrkbase 2025/09/01 v3.45 KOMA-Script package (KOMA-Script-dependent basics and keyval usage)\n))\n"
     + "(./main.aux) (./sections/introduction-generale-et-contexte-du-projet-de-fin.tex\n"
     + wrap79("LaTeX Warning: Reference `fig:architecture-generale-du-systeme-embarque' on page 1 undefined on input line 33.") + "\n\n"
     + wrap79("Package natbib Warning: Citation `martinez2026dimensionnement' on page 1 undefined on input line 41.") + "\n\n"
     + ") [1\n\n] (./main.aux) )\nOutput written on main.pdf (1 page, 22000 bytes).\n",
     {"entries": [
        E("warning", "undefinedReference", "sections/introduction-generale-et-contexte-du-projet-de-fin.tex", 33, messageContains="fig:architecture-generale-du-systeme-embarque"),
        E("warning", "undefinedCitation", "sections/introduction-generale-et-contexte-du-projet-de-fin.tex", 41, package="natbib"),
     ]}, max_print_line=None)

# 22. Multi-fichiers : erreurs dans des fichiers inclus (sans file-line-error)
case("22_multifile_included", HDR_PDF.replace(" file:line:error style messages enabled.\n", "") + """(./main.aux) (./sections/intro.tex
LaTeX Warning: Citation `dupont2020' on page 1 undefined on input line 4.

) (./sections/methode.tex (./figures/schema.tex)
! Missing $ inserted.
<inserted text>
                $
l.17 avec \\alpha
                 = 0,5
) (./sections/conclusion.tex
Overfull \\hbox (4.0pt too wide) in paragraph at lines 3--5
[]\\OT1/cmr/m/n/10 Fin
 []

) [1

] (./main.aux) )
Output written on main.pdf (1 page, 22000 bytes).
""", {"entries": [
    E("warning", "undefinedCitation", "sections/intro.tex", 4),
    E("error", "missingDollar", "sections/methode.tex", 17),
    E("badbox", "overfullHbox", "sections/conclusion.tex", 3, endLine=5),
]})

# 23. LuaLaTeX
case("23_lualatex", """This is LuaHBTeX, Version 1.22.0 (TeX Live 2026)  (format=lualatex 2026.4.2)  8 NOV 2026 14:40
 restricted system commands enabled.
 file:line:error style messages enabled.
**main.tex
(./main.tex
LaTeX2e <2025-11-01>
Lua module: luaotfload 2025-10-01 3.29 Lua based OpenType font support
(""" + TL + """/base/article.cls
Document Class: article 2025/01/22 v1.4n Standard LaTeX document class
)
(./main.aux)
./main.tex:8: Undefined control sequence.
l.8 \\directlua{tex.print("ok")} \\luaprint
                                       {x}
Package luatexbase Warning: Ignoring callback for 'pre_linebreak_filter'
(luatexbase)                on input line 9.

 [1

]
(./main.aux))
 406 words of node memory still in use:
   3 hlist, 1 vlist, 1 rule, 2 glue, 3 kern, 1 glyph, 4 attribute, 48 glue_spec, 4 attribute_list, 1 write nodes
Output written on main.pdf (1 page, 4321 bytes).
""", {"entries": [E("error", "undefinedControlSequence", "main.tex", 8, command="\\luaprint"), E("warning", "packageWarning", "main.tex", 9, package="luatexbase")]})

# 24. Sortie latexmk
case("24_latexmk_output", """Rc files read:
  NONE
Latexmk: This is Latexmk, John Collins, 7 Apr. 2025. Version 4.87.
Latexmk: applying rule 'pdflatex'...
Rule 'pdflatex':  Reasons for rerun
Category 'other':
  Rerun of 'pdflatex' forced or previously required
------------
Run number 1 of rule 'pdflatex'
------------
Running 'pdflatex  -synctex=1 -interaction=nonstopmode -file-line-error -recorder -output-directory=".build"  "main.tex"'
This is pdfTeX, Version 3.141592653-2.6-1.40.28 (TeX Live 2026) (preloaded format=pdflatex)
./main.tex:7: LaTeX Error: File `chap2.tex' not found.
Latexmk: Missing input file 'chap2.tex' (or dependence on it) from following:
  'No file chap2.tex.'
Latexmk: Getting log file '.build/main.log'
Latexmk: Examining '.build/main.fls'
Latexmk: Examining '.build/main.log'
Latexmk: Summary of warnings from last run of *latex:
  Latex failed to resolve 1 reference(s)
Latexmk: Errors, so I did not complete making targets
Collected error summary (may duplicate other messages):
  pdflatex: Command for 'pdflatex' gave return code 1
      Refer to '.build/main.log' and/or above output for details

""", {"entries": [
    E("error", "missingFile", None, None, messageContains="chap2.tex", source="latexmk"),
    E("error", "other", None, None, messageContains="Errors, so I did not complete", source="latexmk"),
], "missingFiles": ["chap2.tex"]}, ext="txt", kind="latexmkOutput")

# 25. BibTeX .blg
case("25_bibtex_blg", """This is BibTeX, Version 0.99e (TeX Live 2026)
Capacity: max_strings=200000, hash_size=200000, hash_prime=170003
The top-level auxiliary file: main.aux
The style file: plain.bst
I couldn't open database file refs-old.bib
---line 4 of file main.aux
 : \\bibdata{refs-old
 :                  }
I'm skipping whatever remains of this command
Database file #1: refs.bib
Warning--I didn't find a database entry for "knuth1984"
Warning--empty journal in dupont2020
--line 42 of file refs.bib
Warning--can't use both author and editor fields in martin2019
I was expecting a `,' or a `}'---line 57 of file refs.bib
 :   title = "Un titre"
 :                      year = 2020
I'm skipping whatever remains of this entry
You've used 2 entries,
(There was 1 error message)
""", {"entries": [
    E("error", "missingFile", "main.aux", 4, source="bibtex"),
    E("warning", "undefinedCitation", None, None, messageContains="knuth1984", source="bibtex"),
    E("warning", "bibWarning", "refs.bib", 42, messageContains="empty journal", source="bibtex"),
    E("warning", "bibWarning", None, None, messageContains="author and editor", source="bibtex"),
    E("error", "bibError", "refs.bib", 57, source="bibtex", detailContains="Un titre"),
], "missingFiles": ["refs-old.bib"]}, ext="blg", kind="bibtexBlg")

# 26. Biber .blg
case("26_biber_blg", """[0] Config.pm:308> INFO - This is Biber 2.21
[0] Config.pm:311> INFO - Logfile is 'main.blg'
[41] biber:340> INFO - === Sat Nov  8, 2026, 14:50:01
[50] Biber.pm:420> INFO - Reading 'main.bcf'
[92] Biber.pm:1000> INFO - Found 3 citekeys in bib section 0
[105] Biber.pm:4500> INFO - Processing section 0
[120] Utils.pm:415> WARN - Datamodel: article entry 'dupont2020' (refs.bib): Missing mandatory field 'journaltitle'
[125] Biber.pm:1300> WARN - I didn't find a database entry for 'knuth1984' (section 0)
[130] Utils.pm:430> ERROR - BibTeX subsystem: /tmp/biber_tmp_xT4f/refs.bib_12345.utf8, line 57, syntax error: at end of input, expected end of entry ("}" or ")") (skipping to next "@")
[131] Utils.pm:430> ERROR - Cannot find 'biblio/autres.bib'!
[140] Biber.pm:130> INFO - ERRORS: 2
""", {"entries": [
    E("warning", "bibWarning", None, None, messageContains="journaltitle", source="biber"),
    E("warning", "undefinedCitation", None, None, messageContains="knuth1984", source="biber"),
    E("error", "bibError", "refs.bib", 57, messageContains="syntax error", source="biber"),
    E("error", "missingFile", None, None, messageContains="autres.bib", source="biber"),
], "missingFiles": ["biblio/autres.bib"]}, ext="blg", kind="biberBlg")

# 27. Tectonic
case("27_tectonic_output", """note: Running TeX ...
note: downloading index https://relay.fullyjustified.net/default_bundle_v33.tar
warning: main.tex:14: Overfull \\hbox (8.2pt too wide) in paragraph at lines 14--15
warning: main.tex:20: LaTeX Warning: Reference `eq:ohm' on page 1 undefined on input line 20.
error: main.tex:31: Undefined control sequence.
error: halted on potentially-recoverable error as specified
note: Rerunning TeX because "main.aux" changed ...
""", {"entries": [
    E("badbox", "overfullHbox", "main.tex", 14, source="tectonic"),
    E("warning", "undefinedReference", "main.tex", 20, source="tectonic"),
    E("error", "undefinedControlSequence", "main.tex", 31, source="tectonic"),
], "rerunNeeded": True}, ext="txt", kind="tectonicOutput")

# 28. MiKTeX (CRLF, chemins Windows)
MK = "C:\\Users\\iker\\AppData\\Local\\Programs\\MiKTeX\\tex/latex"
case("28_miktex_crlf", """This is pdfTeX, Version 3.141592653-2.6-1.40.28 (MiKTeX 25.4) (preloaded format=pdflatex 2026.10.1)  8 NOV 2026 15:00
entering extended mode
 restricted \\write18 enabled.
 file:line:error style messages enabled.
 %&-line parsing enabled.
**./main.tex
(main.tex
LaTeX2e <2025-11-01>
L3 programming layer <2025-10-20>
(""" + MK + """/base\\article.cls
Document Class: article 2025/01/22 v1.4n Standard LaTeX document class
(""" + MK + """/base\\size10.clo
File: size10.clo 2025/01/22 v1.4n Standard LaTeX file (size option)
))
(""" + MK + """/siunitx\\siunitx.sty
Package: siunitx 2025-06-11 v3.4.12 A comprehensive (SI) units package
)
main.tex:5: LaTeX Error: File `tcolorbox.sty' not found.

Type X to quit or <RETURN> to proceed,
or enter new name. (Default extension: sty)

Enter file name:
main.tex:5: Emergency stop.
<read *>

l.5 \\usepackage
               {booktabs}^^M
*** (cannot \\read from terminal in nonstop modes)
""", {"entries": [E("error", "missingFile", "main.tex", 5, messageContains="tcolorbox.sty"), E("error", "emergencyStop", "main.tex", 5)], "fatal": True, "missingFiles": ["tcolorbox.sty"]}, crlf=True)

# 29. Log tronqué (compilation annulée)
case("29_truncated_cancelled", HDR_PDF + """(./main.aux)
(./sections/intro.tex
LaTeX Warning: Citation `dupont2020' on page 1 undefined on input line 4.

[1

{/usr/local/texlive/2026/texmf-var/fonts/map/pdftex/updmap/pdftex.map}] [2] (./sections/method""", {"entries": [E("warning", "undefinedCitation", "sections/intro.tex", 4)]})

# 30. Fatal error
case("30_fatal_error", HDR_PDF + """(./main.aux)
./main.tex:22: TeX capacity exceeded, sorry [input stack size=10000].
\\foo ->\\foo

l.22 \\foo

If you really absolutely need more capacity,
you can ask a wizard to enlarge me.


Here is how much of TeX's memory you used:
 2104 strings out of 469839
!  ==> Fatal error occurred, no output PDF file produced!
""", {"entries": [E("error", "other", "main.tex", 22, messageContains="capacity exceeded"), E("error", "fatal", None, None)], "fatal": True})

# 31. makeindex .ilg
case("31_makeindex_ilg", """This is makeindex, version 2.17 [TeX Live 2026] (kpathsea + Thai support).
Scanning input file main.idx...
!! Input index error (file = main.idx, line = 7):
   -- Extra `@' at position 12 of first argument.
done (12 entries accepted, 1 rejected).
Sorting entries....done (45 comparisons).
Generating output file main.ind....
## Warning (input = main.idx, line = 9; output = main.ind, line = 20):
   -- Conflicting entries: multiple encaps for the same page under same key.
done (24 lines written, 1 warning).
""", {"entries": [
    E("error", "other", "main.idx", 7, messageContains="Extra", source="makeindex"),
    E("warning", "other", "main.idx", 9, messageContains="Conflicting", source="makeindex"),
]}, ext="ilg", kind="makeindexIlg")

# 32. Erreur LaTeX générique + avertissement LaTeX générique
case("32_latex_generic", HDR_PDF + """(./main.aux)
./main.tex:6: LaTeX Error: Can be used only in preamble.

See the LaTeX manual or LaTeX Companion for explanation.
Type  H <return>  for immediate help.
 ...

l.6 \\usepackage
               {amsmath}
LaTeX Warning: `!h' float specifier changed to `!ht'.

LaTeX Warning: Float too large for page by 12.0pt on input line 30.

""" + FOOT_OK, {"entries": [
    E("error", "latexError", "main.tex", 6, messageContains="only in preamble"),
    E("warning", "latexWarning", "main.tex", None, messageContains="float specifier"),
    E("warning", "latexWarning", "main.tex", 30, messageContains="Float too large"),
]})

# 33. \include d'un fichier absent (No file)
case("33_no_file_include", HDR_PDF + """(./main.aux (./chap1.aux))
\\openout1 = `main.aux'.

(./chap1.tex) [1

]
No file chap2.tex.
[2] (./main.aux (./chap1.aux)) )
Output written on main.pdf (2 pages, 20000 bytes).
""", {"entries": [E("warning", "missingFile", "main.tex", None, messageContains="chap2.tex")], "missingFiles": ["chap2.tex"]})

# 34. MiKTeX installation de paquet à la volée (sortie console)
case("34_miktex_install_output", """This is pdfTeX, Version 3.141592653-2.6-1.40.28 (MiKTeX 25.4) (preloaded format=pdflatex.fmt)
 restricted \\write18 enabled.
entering extended mode
(main.tex
LaTeX2e <2025-11-01>
Installing package siunitx...
siunitx installed.
(C:\\Users\\iker\\AppData\\Local\\Programs\\MiKTeX\\tex/latex/siunitx\\siunitx.sty)
(main.aux) [1] (main.aux) )
Output written on main.pdf (1 page, 12000 bytes).
Transcript written on main.log.
""", {"entries": [], "pages": 1, "miktexInstalls": ["siunitx"]})

for name, (text, expected, ext, kind, crlf, mpl) in cases.items():
    data = text.replace("\n", "\r\n") if crlf else text
    with open(os.path.join(OUT, f"{name}.{ext}"), "wb") as f:
        f.write(data.encode("utf-8"))
    exp = {"kind": kind, "maxPrintLine": mpl}
    exp.update(expected)
    with open(os.path.join(OUT, f"{name}.expected.json"), "w", encoding="utf-8") as f:
        json.dump(exp, f, ensure_ascii=False, indent=2)
        f.write("\n")
print(len(cases), "fixtures")
