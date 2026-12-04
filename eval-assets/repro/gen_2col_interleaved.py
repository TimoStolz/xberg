"""Raw-PDF generator: two-column page whose content stream alternates left/right lines at equal y.

usage: python gen_2col_interleaved.py OUT.pdf [--column-order] [--rotated] [--reps N]
  default        : upright A4, content stream alternates left line / right line (Distiller-like order)
  --column-order : whole left column, then whole right column (pdfTeX-like control)
  --rotated      : landscape 842x595 sheet stored as portrait MediaBox + /Rotate 90 with 90-degree text
                   matrices (exactly how the Word -> Distiller "fu-2col" files are built)
  --reps N       : repeat the sample text N times per column (default 4 -> 40 lines per column)
No dependencies; Helvetica base-14, original text.
"""
import sys

LEFT = """The harbour town lay quiet under a low grey sky and the
fishing boats rocked gently against their ropes while the
gulls argued over scraps left on the stone quay. Merchants
opened their shutters one by one, calling greetings across
the narrow street, and the smell of fresh bread drifted from
the bakery at the corner. A clerk hurried past with a ledger
under his arm, muttering sums to himself. By noon the market
square would be crowded, but at this hour only the earliest
traders had arrived to arrange their crates of apples, pears
and dried fish along the wall. Nobody noticed the stranger
who stood at the end of the pier and studied the horizon.""".split("\n")
RIGHT = """Meanwhile in the hills above the valley the shepherds drove
their flocks toward the summer pastures, following a path
their grandfathers had walked before them. The air grew thin
and cold as they climbed, and the dogs ran ahead to turn
stragglers back toward the main herd. At the first pass they
rested, shared bread and cheese, and watched the clouds
gather over the distant ridge. Rain was coming, they agreed,
but not before nightfall. The oldest of them, a man with a
weathered face and a crooked staff, claimed he could feel it
in his knees and that his knees had never once been wrong.""".split("\n")


def esc(t):
    return t.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")


def build(column_order=False, rotated=False, reps=4):
    left, right = LEFT * reps, RIGHT * reps
    FS, LEAD = 8.4, 11.5
    if rotated:
        W, H = 842, 595            # visual sheet
        xl, xr, top = 50, 440, 90  # visual x of the columns, visual y (from top) of first line
    else:
        W, H = 595, 842
        xl, xr, top = 50, 315, 120

    def line(vx, k, t, fs=FS):
        """k-th line (0-based) of a column at visual x `vx`, y measured from the top edge."""
        vy = top + LEAD * k
        if rotated:
            # visual (vx, vy-from-top) -> user (x = vy, y = vx); text runs along +y (to the right on screen)
            return f"BT /F1 1 Tf 0 {fs} {-fs} 0 {vy:.2f} {vx} Tm ({esc(t)}) Tj ET"
        return f"BT /F1 {fs} Tf 1 0 0 1 {vx} {H - vy:.2f} Tm ({esc(t)}) Tj ET"

    ops = []
    title = "A Tale of Two Columns"
    if rotated:
        ops.append(f"BT /F2 1 Tf 0 16 -16 0 60 {xl} Tm ({title}) Tj ET")
    else:
        ops.append(f"BT /F2 16 Tf 1 0 0 1 {xl} {H - 70} Tm ({title}) Tj ET")
    if column_order:
        ops += [line(xl, i, t) for i, t in enumerate(left)]
        ops += [line(xr, i, t) for i, t in enumerate(right)]
    else:
        for i in range(max(len(left), len(right))):
            if i < len(left):
                ops.append(line(xl, i, left[i]))
            if i < len(right):
                ops.append(line(xr, i, right[i]))
    stream = "\n".join(ops).encode("latin-1")

    mb = [0, 0, H, W] if rotated else [0, 0, W, H]   # rotated: portrait box, shown landscape via /Rotate 90
    rot = " /Rotate 90" if rotated else ""
    objs = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        (f"<< /Type /Page /Parent 2 0 R /MediaBox [{mb[0]} {mb[1]} {mb[2]} {mb[3]}]{rot} /Contents 4 0 R "
         "/Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> >>").encode(),
        b"<< /Length %d >>\nstream\n" % len(stream) + stream + b"\nendstream",
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>",
    ]
    out = bytearray(b"%PDF-1.4\n")
    offs = []
    for i, o in enumerate(objs, 1):
        offs.append(len(out))
        out += b"%d 0 obj\n" % i + o + b"\nendobj\n"
    x = len(out)
    out += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1)
    for o in offs:
        out += b"%010d 00000 n \n" % o
    out += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, x)
    return bytes(out)


if __name__ == "__main__":
    a = sys.argv[1:]
    reps = int(a[a.index("--reps") + 1]) if "--reps" in a else 4
    pos = [x for i, x in enumerate(a) if not x.startswith("--") and (i == 0 or a[i - 1] != "--reps")]
    path = pos[0] if pos else "2col_interleaved.pdf"
    open(path, "wb").write(build("--column-order" in a, "--rotated" in a, reps))
    print("wrote", path)
