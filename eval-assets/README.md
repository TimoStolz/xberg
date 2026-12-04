# Evaluation assets for issues against xberg 1.5.5

Minimal reproduction files, evidence images, before/after outputs and open-access examples
for a series of issues and pull requests filed against [xberg-io/xberg](https://github.com/xberg-io/xberg)
in December 2026. This branch exists only to give the issues stable links; nothing in this
folder is meant to be merged.

How the numbers quoted in the issues were measured: [METRICS.md](METRICS.md).

## Contents

| path | what | license |
|---|---|---|
| `repro/type1_glyphs.pdf`, `type1_glyphs_no_tounicode.pdf`, `type1_glyphs.tex` | one pdfLaTeX page, Computer Modern Type 1 fonts, three display equations, a reference glyph line; second file has the `/ToUnicode` maps removed | own work, CC0 |
| `repro/2col_*.pdf`, `gen_2col_interleaved.py` | two-column pages generated as raw PDF (Helvetica base-14): upright vs `/Rotate 90`, interleaved vs column-ordered content stream | own work, CC0 |
| `repro/german_scan_image_only.pdf`, `german_scan.tex` | one German paragraph rasterised at 200 dpi, no text layer | own work, CC0 |
| `repro/tikz_figure.pdf`, `tikz_figure.tex` | a figure drawn with TikZ paths only, no image XObject | own work, CC0 |
| `evidence/type1_glyphs_native_raster_crop.png`, `type1_glyphs_pdfium_raster_crop.png` | the same formula region rendered by `xberg-native-pdf` and by pdfium | own work |
| `evidence/type1_glyphs_formula_crops_native/`, `…_pdfium/` | every crop the formula stage handed to the model (`XBERG_FORMULA_DUMP_DIR`), both rasters | own work |
| `evidence/tikz_figure_render_crop.png` | the crop emitted for the TikZ figure by the layout-region-crop patch | own work |
| `outputs/*.md` | xberg output with and without the patch or option, copied from the evaluation run | own work |
| `synth/` | the 10 generated LaTeX documents with their ground-truth JSON and the generator | own work, CC0 |
| `oa/A/2608.09404.pdf` | arXiv 2608.09404 v1, unmodified; pdfTeX, Computer Modern Type 1, PGFPlots | CC BY 4.0, see `oa/A/SOURCE.md` |
| `oa/C/freud_1900_p26-28_image_only.pdf` | three pages of Freud, *Die Traumdeutung* (1900), image-only derivative of the Wikimedia Commons scan | public domain, see `oa/C/SOURCE.md` |
| `oa/D/excerpt_10m00-14m00.mp3` | 4-minute excerpt of a German community call | CC BY 4.0, see `oa/D/SOURCE.md` |
| `patches/` | the experiment patches referenced by the pull requests (`git format-patch` against 1.5.5) | same as xberg |

Nothing here was produced by executing code from the xberg repository; the PDFs were built
with TeX Live 2025 (`pdflatex`), qpdf, pdftoppm and img2pdf, and the generator scripts are
dependency-free Python.
