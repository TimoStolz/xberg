"""Generates the synthetic LaTeX corpus with exact ground truth.

    python gen.py OUT_DIR [--docs N] [--seed S]

Each document: two-column article, German running text, headings, inline and
display formulas, TikZ/pgfplots figures with captions, one table, a running
head. Ground truth per document (OUT_DIR/<name>.json):
  blocks:   reading-order list of {kind, text}  (headings, paragraphs, captions)
  formulas: [{id, kind: inline|display, latex, page, x, y}]  (x, y in PDF pt, origin bottom-left)
  figures:  [{id, page, bbox: [x0, y0, x1, y1], caption, whole_page}]
Positions come from zref-savepos (two pdflatex runs).
"""
from __future__ import annotations

import argparse
import json
import random
import re
import shutil
import subprocess
import sys
from pathlib import Path

SENTENCES = [
    "Die Stichprobe umfasst alle Studierenden, die im Wintersemester an der Vorlesung teilgenommen haben.",
    "Ein Schätzer heißt erwartungstreu, wenn sein Erwartungswert dem wahren Parameter entspricht.",
    "Die Varianz misst die mittlere quadratische Abweichung der Werte von ihrem Mittelwert.",
    "In der Frühen Neuzeit veränderte der Buchdruck die Verbreitung von Wissen grundlegend.",
    "Der Westfälische Frieden von 1648 beendete den Dreißigjährigen Krieg und ordnete Europa neu.",
    "Quellenkritik fragt nach Entstehung, Überlieferung und Absicht eines Dokuments.",
    "Ein Algorithmus terminiert, wenn er für jede zulässige Eingabe nach endlich vielen Schritten anhält.",
    "Die Laufzeit des Verfahrens wächst quadratisch mit der Anzahl der Eingabeelemente.",
    "Rekursive Definitionen benötigen einen Basisfall, sonst läuft die Berechnung endlos.",
    "Das Bürgerliche Gesetzbuch trat am 1. Januar 1900 in Kraft und gilt in weiten Teilen bis heute.",
    "Ein Vertrag kommt durch zwei übereinstimmende Willenserklärungen zustande, Angebot und Annahme.",
    "Die Anfechtung wegen Irrtums muss unverzüglich nach Kenntnis des Irrtums erklärt werden.",
    "Die Nachfrage sinkt in der Regel, wenn der Preis eines Gutes steigt, sofern alles andere gleich bleibt.",
    "Fixkosten fallen unabhängig von der produzierten Menge an, variable Kosten wachsen mit ihr.",
    "Die Bilanz stellt Vermögen und Kapital eines Unternehmens zu einem Stichtag gegenüber.",
    "Ein Konfidenzintervall überdeckt den wahren Wert mit der vorgegebenen Wahrscheinlichkeit.",
    "Die Normalverteilung ist symmetrisch, und Mittelwert, Median und Modus fallen zusammen.",
    "Bei kleinen Stichproben ersetzt die t-Verteilung die Normalverteilung im Test.",
    "Die Industrialisierung begann in England und erreichte den deutschen Raum mit Verzögerung.",
    "Nationale Bewegungen beriefen sich auf Sprache, Geschichte und gemeinsame Erinnerung.",
    "Die Weimarer Verfassung führte das allgemeine Wahlrecht für Männer und Frauen ein.",
    "Ein Suchbaum erlaubt das Einfügen und Suchen in logarithmischer Zeit, wenn er balanciert ist.",
    "Die Hashfunktion verteilt die Schlüssel möglichst gleichmäßig auf die verfügbaren Fächer.",
    "Nebenläufige Programme müssen gemeinsame Daten durch Sperren oder Nachrichten schützen.",
    "Der Eigentümer kann vom Besitzer die Herausgabe der Sache verlangen, wenn kein Recht zum Besitz besteht.",
    "Schadensersatz setzt eine Pflichtverletzung, ein Verschulden und einen Schaden voraus.",
    "Kaufleute im Sinne des Handelsgesetzbuchs unterliegen besonderen Pflichten zur Buchführung.",
    "Die Grenzkosten geben an, wie sich die Gesamtkosten bei einer zusätzlichen Einheit ändern.",
    "Marktgleichgewicht herrscht, wenn angebotene und nachgefragte Menge übereinstimmen.",
    "Ein Monopolist setzt den Preis dort, wo Grenzerlös und Grenzkosten gleich sind.",
    "Die Korrelation beschreibt den linearen Zusammenhang zweier Merkmale, nicht ihre Ursache.",
    "Ausreißer verzerren den Mittelwert stärker als den Median.",
    "Ein Histogramm fasst die Werte in Klassen zusammen und zeigt deren Häufigkeit als Fläche.",
    "Die Reformation spaltete die lateinische Christenheit in konkurrierende Konfessionen.",
    "Absolutistische Herrscher stützten sich auf stehende Heere und eine zentrale Verwaltung.",
    "Die Französische Revolution erklärte die Menschen- und Bürgerrechte zur Grundlage des Staates.",
    "Ein Compiler übersetzt den Quelltext in mehreren Phasen in ausführbaren Code.",
    "Die Grammatik einer Sprache legt fest, welche Zeichenfolgen gültige Programme sind.",
    "Ein Typsystem fängt viele Fehler bereits vor der Ausführung ab.",
    "Verjährung hemmt die Durchsetzbarkeit eines Anspruchs, lässt ihn aber bestehen.",
    "Die Stellvertretung wirkt nur, wenn der Vertreter im Namen des Vertretenen handelt.",
    "Allgemeine Geschäftsbedingungen werden nur Vertragsbestandteil, wenn auf sie hingewiesen wurde.",
    "Die Abschreibung verteilt die Anschaffungskosten über die Nutzungsdauer eines Gegenstands.",
    "Liquidität bezeichnet die Fähigkeit, fällige Zahlungen jederzeit leisten zu können.",
    "Eine Investition lohnt sich, wenn der Kapitalwert der Zahlungsreihe positiv ist.",
    "Die Nullhypothese wird verworfen, wenn der p-Wert unter dem Signifikanzniveau liegt.",
    "Zwei Ereignisse sind unabhängig, wenn das Eintreten des einen die Wahrscheinlichkeit des anderen nicht ändert.",
    "Der zentrale Grenzwertsatz erklärt, warum Summen vieler Einflüsse annähernd normalverteilt sind.",
    "Archive bewahren Verwaltungsschriftgut, das nach Ablauf der Sperrfrist zugänglich wird.",
    "Oral History ergänzt schriftliche Quellen um die Erinnerung von Zeitzeugen.",
    "Die Zeitgeschichte beginnt mit der Epoche der Mitlebenden und verschiebt sich mit ihnen.",
    "Ein Graph besteht aus Knoten und Kanten; gerichtete Kanten haben eine Richtung.",
    "Die Breitensuche findet in ungewichteten Graphen den kürzesten Weg.",
    "Dynamische Programmierung speichert Teilergebnisse, um doppelte Arbeit zu vermeiden.",
    "Eine Sache ist mangelhaft, wenn sie nicht die vereinbarte Beschaffenheit hat.",
    "Der Käufer kann Nacherfüllung verlangen, bevor er vom Vertrag zurücktritt.",
    "Die Firma ist der Name, unter dem der Kaufmann seine Geschäfte betreibt.",
    "Die Elastizität misst, wie stark die Nachfrage auf eine Preisänderung reagiert.",
    "Skaleneffekte senken die Stückkosten, wenn die Ausbringungsmenge wächst.",
    "Eine Kostenrechnung ordnet die Kosten den Produkten zu, die sie verursacht haben.",
]

HEADINGS = [
    "Einleitung", "Grundbegriffe", "Methodisches Vorgehen", "Quellen und Daten", "Ergebnisse",
    "Diskussion", "Historischer Hintergrund", "Formale Grundlagen", "Anwendungsbeispiel",
    "Zusammenfassung und Ausblick", "Rechtliche Einordnung", "Ökonomische Bewertung",
]

INLINE = [
    r"\bar{x} = \frac{1}{n}\sum_{i=1}^{n} x_i", r"\sigma^2", r"P(A \mid B)", r"e^{i\pi} + 1 = 0",
    r"\int_0^1 x^2 \, dx = \tfrac{1}{3}", r"\mathcal{O}(n \log n)", r"\hat{\beta} = (X^\top X)^{-1} X^\top y",
    r"\sqrt{a^2 + b^2}", r"\lim_{n \to \infty} \frac{1}{n} = 0", r"\alpha + \beta = \gamma",
    r"f(x) = ax^2 + bx + c", r"\mathbb{E}[X] = \mu", r"\mathrm{Var}(X) = \mathbb{E}[X^2] - \mu^2",
    r"\binom{n}{k}", r"\frac{\partial f}{\partial x}", r"x \in \mathbb{R}^n", r"\sum_{k=0}^{\infty} q^k = \frac{1}{1-q}",
    r"\log_2 n", r"T(n) = 2T(n/2) + n", r"\pi \approx 3{,}1416", r"H_0\colon \mu = \mu_0", r"z = \frac{\bar{x} - \mu}{\sigma/\sqrt{n}}",
    r"\rho_{xy} = \frac{s_{xy}}{s_x s_y}", r"a \equiv b \pmod{m}", r"\nabla \cdot \mathbf{F}", r"\langle u, v \rangle",
    r"\chi^2", r"\theta \in [0, 2\pi)", r"\vec{v} = (v_1, v_2, v_3)^\top", r"\Delta t \to 0",
]

DISPLAY = [
    r"\bar{x} = \frac{1}{n} \sum_{i=1}^{n} x_i, \qquad s^2 = \frac{1}{n-1} \sum_{i=1}^{n} (x_i - \bar{x})^2",
    r"f(x) = \frac{1}{\sigma \sqrt{2\pi}} \exp\left( -\frac{(x-\mu)^2}{2\sigma^2} \right)",
    r"P(A \mid B) = \frac{P(B \mid A) \, P(A)}{P(B)}",
    r"\int_{-\infty}^{\infty} e^{-x^2} \, dx = \sqrt{\pi}",
    r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}^{-1} = \frac{1}{ad - bc} \begin{pmatrix} d & -b \\ -c & a \end{pmatrix}",
    r"T(n) = \begin{cases} 1 & n = 1 \\ 2\,T(n/2) + n & n > 1 \end{cases}",
    r"\hat{\beta} = \arg\min_{\beta} \sum_{i=1}^{n} \left( y_i - x_i^\top \beta \right)^2",
    r"\sum_{k=1}^{n} k = \frac{n(n+1)}{2}",
    r"\lim_{n \to \infty} \left( 1 + \frac{1}{n} \right)^n = e",
    r"\frac{d}{dx} \left[ \frac{u(x)}{v(x)} \right] = \frac{u'(x) v(x) - u(x) v'(x)}{v(x)^2}",
    r"K_0 = \sum_{t=0}^{T} \frac{Z_t}{(1 + i)^t}",
    r"\varepsilon = \frac{\Delta Q / Q}{\Delta p / p}",
    r"\chi^2 = \sum_{i=1}^{k} \frac{(O_i - E_i)^2}{E_i}",
    r"\mathbb{E}[X] = \sum_{x} x \, P(X = x), \qquad \mathrm{Var}(X) = \mathbb{E}\left[(X - \mathbb{E}[X])^2\right]",
    r"a_{n} = a_{n-1} + a_{n-2}, \qquad a_0 = 0, \; a_1 = 1",
    r"\nabla^2 \phi = \frac{\partial^2 \phi}{\partial x^2} + \frac{\partial^2 \phi}{\partial y^2}",
    r"\left| \sum_{i=1}^{n} a_i b_i \right| \le \sqrt{\sum_{i=1}^{n} a_i^2} \sqrt{\sum_{i=1}^{n} b_i^2}",
    r"\log_b x = \frac{\ln x}{\ln b}",
    r"z_{1,2} = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}",
    r"\binom{n}{k} = \frac{n!}{k! \, (n-k)!}",
]

FIGURES = {
    "plot": (r"""\begin{tikzpicture}
\begin{axis}[width=\linewidth, height=0.62\linewidth, xlabel={$x$}, ylabel={$f(x)$}, grid=major, legend pos=north west, tick label style={font=\scriptsize}, label style={font=\small}]
\addplot[blue, thick, domain=-3:3, samples=60] {exp(-x^2/2)/sqrt(2*pi)};
\addplot[red, dashed, thick, domain=-3:3, samples=60] {exp(-(x-1)^2/0.5)/sqrt(0.5*pi)};
\legend{$\mu=0$, $\mu=1$}
\end{axis}
\end{tikzpicture}""", "Dichten zweier Normalverteilungen."),
    "bars": (r"""\begin{tikzpicture}
\begin{axis}[ybar, width=\linewidth, height=0.6\linewidth, symbolic x coords={1850,1875,1900,1925,1950}, xtick=data, ylabel={Anteil in \%}, ymin=0, nodes near coords, tick label style={font=\scriptsize}, label style={font=\small}]
\addplot coordinates {(1850,12) (1875,21) (1900,34) (1925,46) (1950,58)};
\end{axis}
\end{tikzpicture}""", "Anteil der städtischen Bevölkerung."),
    "flow": (r"""\begin{tikzpicture}[node distance=9mm, every node/.style={font=\small}, box/.style={draw, rounded corners, minimum width=22mm, minimum height=7mm, align=center}]
\node[box] (a) {Eingabe};
\node[box, below of=a] (b) {Zerlegen};
\node[box, below of=b] (c) {Lösen};
\node[box, below of=c] (d) {Zusammensetzen};
\node[box, right=14mm of c] (e) {Basisfall};
\draw[->] (a) -- (b); \draw[->] (b) -- (c); \draw[->] (c) -- (d); \draw[->] (c) -- (e); \draw[->] (e) |- (d);
\end{tikzpicture}""", "Ablauf eines Teile-und-herrsche-Verfahrens."),
    "tree": (r"""\begin{tikzpicture}[level distance=9mm, level 1/.style={sibling distance=28mm}, level 2/.style={sibling distance=14mm}, every node/.style={circle, draw, font=\small, minimum size=6mm, inner sep=1pt}]
\node {8} child {node {3} child {node {1}} child {node {6}}} child {node {10} child {node {9}} child {node {14}}};
\end{tikzpicture}""", "Ein binärer Suchbaum mit sieben Knoten."),
    "supply": (r"""\begin{tikzpicture}
\begin{axis}[width=\linewidth, height=0.6\linewidth, xlabel={Menge}, ylabel={Preis}, xmin=0, xmax=10, ymin=0, ymax=10, xtick=\empty, ytick=\empty, label style={font=\small}]
\addplot[thick, blue, domain=0:10] {9 - 0.8*x} node[pos=0.9, above right, font=\scriptsize] {Nachfrage};
\addplot[thick, red, domain=0:10] {1 + 0.8*x} node[pos=0.9, below right, font=\scriptsize] {Angebot};
\draw[dashed] (axis cs:5,0) -- (axis cs:5,5) -- (axis cs:0,5);
\end{axis}
\end{tikzpicture}""", "Marktgleichgewicht aus Angebot und Nachfrage."),
}

TABLE = r"""\begin{table}[t]
\centering
\small
\begin{tabular}{lrrr}
\toprule
Merkmal & Mittelwert & Standardabweichung & $n$ \\
\midrule
Alter & 23{,}4 & 3{,}1 & 212 \\
Semester & 4{,}2 & 2{,}0 & 212 \\
Punkte & 61{,}7 & 14{,}8 & 198 \\
\bottomrule
\end{tabular}
\caption{%s}
\label{tab:%s}
\end{table}
"""

PREAMBLE = r"""\documentclass[twocolumn,a4paper,10pt]{article}
\usepackage[T1]{fontenc}
\usepackage[utf8]{inputenc}
\usepackage{lmodern}
%% babel ngerman is not installed here: English hyphenation patterns apply
\usepackage{amsmath,amssymb}
\usepackage{booktabs}
\usepackage{tikz}
\usepackage{pgfplots}
\pgfplotsset{compat=1.18}
\usetikzlibrary{positioning,arrows.meta,trees}
\usepackage{zref-savepos,zref-abspage}
\makeatletter\zref@addprop{savepos}{abspage}\makeatother
\usepackage{fancyhdr}
\usepackage[margin=2cm,columnsep=7mm]{geometry}
\pagestyle{fancy}
\fancyhf{}
\fancyhead[L]{\small %(head)s}
\fancyhead[R]{\small Seite \thepage}
\fancyfoot[C]{\small Synthetischer Testkorpus, Dokument %(name)s}
\newsavebox{\figbox}
\newwrite\gtfile
\immediate\openout\gtfile=\jobname.gt
\newcommand{\gtbox}[1]{\immediate\write\gtfile{#1 \the\wd\figbox\space\the\ht\figbox\space\the\dp\figbox}}
\setlength{\parskip}{3pt}
\begin{document}
"""


def latex_text(s: str) -> str:
    return s.replace("%", r"\%").replace("&", r"\&")


def plain_text(s: str) -> str:
    return s


class Doc:
    def __init__(self, name: str, rng: random.Random, whole_page: bool):
        self.name, self.rng, self.whole_page = name, rng, whole_page
        self.blocks: list[dict] = []
        self.formulas: list[dict] = []
        self.figures: list[dict] = []
        self.tex: list[str] = []
        self.n_formula = self.n_fig = 0

    def paragraph(self, n_sent: int, inline: int) -> None:
        sents = self.rng.sample(SENTENCES, n_sent)
        plain, tex = [], []
        slots = set(self.rng.sample(range(n_sent), min(inline, n_sent)))
        for i, s in enumerate(sents):
            if i in slots:
                self.n_formula += 1
                fid = f"f{self.n_formula}"
                latex = self.rng.choice(INLINE)
                self.formulas.append({"id": fid, "kind": "inline", "latex": latex})
                lead = self.rng.choice(["Dabei gilt", "Es folgt", "Man schreibt", "Formal ist", "Hier bezeichnet"])
                tex.append(f"{latex_text(s)} {lead} \\zsavepos{{{fid}}}${latex}$ für alle betrachteten Fälle.")
                plain.append(f"{s} {lead} FORMEL{fid} für alle betrachteten Fälle.")
            else:
                tex.append(latex_text(s)); plain.append(s)
        self.blocks.append({"kind": "paragraph", "text": " ".join(plain)})
        self.tex.append(" ".join(tex) + "\n")

    def heading(self, text: str, level: int = 1) -> None:
        cmd = "section" if level == 1 else "subsection"
        self.blocks.append({"kind": "heading", "text": text})
        self.tex.append(f"\\{cmd}{{{text}}}\n")

    def display(self) -> None:
        self.n_formula += 1
        fid = f"f{self.n_formula}"
        latex = self.rng.choice(DISPLAY)
        self.formulas.append({"id": fid, "kind": "display", "latex": latex})
        self.blocks.append({"kind": "display", "text": f"FORMEL{fid}"})
        self.tex.append(f"\\begin{{equation}}\\zsavepos{{{fid}}}\n{latex}\n\\end{{equation}}\n")

    def figure(self, kind: str, star: bool = False) -> None:
        self.n_fig += 1
        gid = f"g{self.n_fig}"
        body, caption = FIGURES[kind]
        if star:
            body = re.sub(r"height=0\.\d+\\linewidth", r"height=0.75\\textwidth", body).replace(r"\linewidth", r"0.9\textwidth")
        env = "figure*" if star else "figure"
        placement = "p" if star else "t"
        self.figures.append({"id": gid, "kind": kind, "caption": caption, "whole_page": star})
        self.blocks.append({"kind": "caption", "text": f"Abbildung: {caption}"})
        self.tex.append(
            f"\\begin{{{env}}}[{placement}]\\centering\n"
            f"\\sbox{{\\figbox}}{{{body}}}\\gtbox{{{gid}}}\n"
            f"\\zsavepos{{{gid}a}}\\usebox{{\\figbox}}\\zsavepos{{{gid}b}}\n"
            f"\\caption{{{caption}}}\\label{{fig:{gid}}}\n\\end{{{env}}}\n")

    def table(self) -> None:
        cap = "Kennzahlen der Stichprobe."
        self.blocks.append({"kind": "caption", "text": f"Tabelle: {cap}"})
        self.tex.append(TABLE % (cap, self.name))

    def build(self) -> str:
        head = "Synthetischer Testkorpus"
        title = self.rng.choice(["Zur Messung von Lesereihenfolge und Formeln", "Ein Beitrag zur Dokumentanalyse",
                                 "Methoden der quantitativen Auswertung", "Grundlagen und Anwendungen"])
        self.blocks.insert(0, {"kind": "heading", "text": title})
        self.blocks.insert(1, {"kind": "paragraph", "text": "Eine Verfasserin, Freie Universität Berlin"})
        pre = PREAMBLE % {"head": head, "name": self.name}
        body = f"\\twocolumn[\\begin{{@twocolumnfalse}}\\maketitle\\end{{@twocolumnfalse}}]\n" if False else ""
        body += f"\\title{{{title}}}\\author{{Eine Verfasserin, Freie Universität Berlin}}\\date{{}}\\maketitle\n"
        return pre + body + "".join(self.tex) + "\\immediate\\closeout\\gtfile\n\\end{document}\n"


def make_doc(name: str, seed: int, whole_page: bool) -> Doc:
    rng = random.Random(seed)
    d = Doc(name, rng, whole_page)
    fig_kinds = list(FIGURES)
    rng.shuffle(fig_kinds)
    n_sections = rng.randint(4, 6)
    heads = rng.sample(HEADINGS, n_sections)
    fig_i = 0
    for si, h in enumerate(heads):
        d.heading(h)
        n_par = rng.randint(2, 4)
        for pi in range(n_par):
            d.paragraph(rng.randint(3, 6), inline=rng.choice([0, 1, 1, 2]))
            r = rng.random()
            if r < 0.35:
                d.display()
            elif r < 0.55 and fig_i < 3:
                d.figure(fig_kinds[fig_i % len(fig_kinds)]); fig_i += 1
            elif r < 0.62 and si == 1 and pi == 0:
                d.table()
        if whole_page and si == 1:
            d.figure(fig_kinds[fig_i % len(fig_kinds)], star=True); fig_i += 1
        if rng.random() < 0.5:
            d.heading(rng.choice(["Ein Beispiel", "Bemerkungen", "Herleitung", "Einordnung"]), level=2)
            d.paragraph(rng.randint(3, 5), inline=rng.choice([0, 1]))
    return d


SP = 65536.0


def read_positions(aux: Path) -> dict[str, dict]:
    pos: dict[str, dict] = {}
    for m in re.finditer(r"\\zref@newlabel\{([^}]+)\}\{(.*?)\}\n", aux.read_text(encoding="latin-1")):
        label, body = m.group(1), m.group(2)
        kv = dict(re.findall(r"\\(posx|posy|abspage|page)\{([^}]*)\}", body))
        if "posx" in kv:
            pos[label] = {"x": int(kv["posx"]) / SP, "y": int(kv["posy"]) / SP, "page": int(kv.get("abspage") or kv.get("page") or 0)}
    return pos


def read_boxes(gt: Path) -> dict[str, tuple[float, float, float]]:
    boxes = {}
    for line in gt.read_text().splitlines():
        parts = line.split()
        if len(parts) == 4:
            boxes[parts[0]] = tuple(float(p.rstrip("pt")) for p in parts[1:])
    return boxes


def compile_doc(d: Doc, out: Path) -> dict:
    work = out / "build" / d.name
    work.mkdir(parents=True, exist_ok=True)
    (work / f"{d.name}.tex").write_text(d.build(), encoding="utf-8")
    for _ in range(2):
        r = subprocess.run(["pdflatex", "-interaction=nonstopmode", "-halt-on-error", f"{d.name}.tex"],
                           cwd=work, capture_output=True, text=True, errors="replace")
        if r.returncode != 0:
            tail = "\n".join(r.stdout.splitlines()[-30:])
            raise SystemExit(f"pdflatex failed for {d.name}:\n{tail}")
    pos = read_positions(work / f"{d.name}.aux")
    boxes = read_boxes(work / f"{d.name}.gt")
    for f in d.formulas:
        p = pos.get(f["id"])
        if p:
            f.update(page=p["page"], x=round(p["x"], 1), y=round(p["y"], 1))
    for g in d.figures:
        a, b = pos.get(g["id"] + "a"), pos.get(g["id"] + "b")
        wd, ht, dp = boxes[g["id"]]
        if b:
            # The point after the box is on its baseline; a line break may precede the box.
            x0, x1 = b["x"] - wd, b["x"]
            y0, y1 = b["y"] - dp, b["y"] + ht
            g.update(page=b["page"], bbox=[round(x0, 1), round(y0, 1), round(x1, 1), round(y1, 1)])
    shutil.copy(work / f"{d.name}.pdf", out / f"{d.name}.pdf")
    info = subprocess.run(["pdfinfo", str(out / f"{d.name}.pdf")], capture_output=True, text=True).stdout
    pages = int(re.search(r"Pages:\s+(\d+)", info).group(1))
    gt = {"name": d.name, "pages": pages, "blocks": d.blocks, "formulas": d.formulas, "figures": d.figures}
    (out / f"{d.name}.json").write_text(json.dumps(gt, ensure_ascii=False, indent=1), encoding="utf-8")
    return gt


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("out", type=Path)
    ap.add_argument("--docs", type=int, default=10)
    ap.add_argument("--seed", type=int, default=7)
    a = ap.parse_args()
    a.out.mkdir(parents=True, exist_ok=True)
    total = {"pages": 0, "inline": 0, "display": 0, "figures": 0}
    for i in range(a.docs):
        d = make_doc(f"synth{i + 1:02d}", a.seed * 100 + i, whole_page=(i % 3 == 0))
        gt = compile_doc(d, a.out)
        total["pages"] += gt["pages"]
        total["inline"] += sum(f["kind"] == "inline" for f in gt["formulas"])
        total["display"] += sum(f["kind"] == "display" for f in gt["formulas"])
        total["figures"] += len(gt["figures"])
        print(d.name, gt["pages"], "pages,", len(gt["formulas"]), "formulas,", len(gt["figures"]), "figures", file=sys.stderr)
    print(json.dumps(total))


if __name__ == "__main__":
    main()
