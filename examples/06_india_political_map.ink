# 06 — Political Map of India (Built on Base SVG Library: maps/india_political)
# Demonstrates `use_base("maps/india_political")` loading official Survey of India
# 1:16M vector boundaries (28 States + 8 Union Territories, ISO 3166-2:IN IDs),
# 5-color non-adjacent cartographic palette, ocean gradient, compass rose,
# leader-line callouts, legend, and strict spatial/contrast assertions.

use_base("maps/india_political")

# --- Editorial Atlas Palette (5-color non-adjacent states + warm UT highlight) ---
swatch("rose",   "#f6d5d3")
swatch("amber",  "#fde7b2")
swatch("sage",   "#cde7d0")
swatch("sky",    "#c9e2f5")
swatch("lilac",  "#ded7f6")
swatch("ut1",    "#f7c58e")
swatch("ut2",    "#f2b073")
swatch("ink",    "#0f172a")
swatch("subink", "#334155")
swatch("sea_tx", "#2e5880")
swatch("border", "#475569")
swatch("nat_bd", "#0f172a")
swatch("accent", "#9a3412")

linear_grad("ocean_grad", x1=0, y1=0, x2=0.35, y2=1, stops=[
    (0.0, "#eef6fc"),
    (0.55, "#ddecf7"),
    (1.0, "#cde3f4")
])

linear_grad("card_grad", x1=0, y1=0, x2=0, y2=1, stops=[
    (0.0, "#ffffff"),
    (1.0, "#f8fafc")
])

# --- 1. Ocean Backdrop & Subtle Cartographic Graticule ---
layer("Backdrop")
select("#ocean_bg") | fill("url(#ocean_grad)")

# Subtle latitude / longitude grid lines on ocean backdrop
line(24, 160, 776, 160) | stroke("#b6d2e8", width=0.5, dash=[4, 4]) | opacity(0.65)
line(24, 320, 776, 320) | stroke("#b6d2e8", width=0.5, dash=[4, 4]) | opacity(0.65)
line(24, 480, 776, 480) | stroke("#b6d2e8", width=0.5, dash=[4, 4]) | opacity(0.65)
line(24, 640, 776, 640) | stroke("#b6d2e8", width=0.5, dash=[4, 4]) | opacity(0.65)
line(24, 800, 776, 800) | stroke("#b6d2e8", width=0.5, dash=[4, 4]) | opacity(0.65)

line(160, 24, 160, 876) | stroke("#b6d2e8", width=0.5, dash=[4, 4]) | opacity(0.65)
line(320, 24, 320, 876) | stroke("#b6d2e8", width=0.5, dash=[4, 4]) | opacity(0.65)
line(480, 24, 480, 876) | stroke("#b6d2e8", width=0.5, dash=[4, 4]) | opacity(0.65)
line(640, 24, 640, 876) | stroke("#b6d2e8", width=0.5, dash=[4, 4]) | opacity(0.65)

# Water-body typography
sea_arabian = text("ARABIAN SEA", 98, 678, size=12, anchor="middle", bold=true) | fill("$sea_tx")
sea_bengal  = text("BAY OF BENGAL", 522, 650, size=12, anchor="middle", bold=true) | fill("$sea_tx")
sea_indian  = text("INDIAN OCEAN", 412, 854, size=12, anchor="middle", bold=true) | fill("$sea_tx")

# --- 2. Style All 28 States & 8 Union Territories (Zero Adjacent Same Color) ---
select(".state") | stroke("$border", width=0.85, join="round")
select(".ut")    | stroke("#9a4a12", width=0.95, join="round")

# Union Territories (8)
select("#IN-LA") | fill("$ut1")
select("#IN-JK") | fill("$ut2")
select("#IN-CH, #IN-DL, #IN-DH, #IN-PY, #IN-LD, #IN-AN") | fill("$ut2")

# States (28) — verified 5-coloring
select("#IN-HP, #IN-RJ, #IN-JH, #IN-AS, #IN-AP") | fill("$sage")
select("#IN-PB, #IN-GJ, #IN-CT, #IN-BR, #IN-SK, #IN-AR, #IN-TR, #IN-GA, #IN-KL") | fill("$amber")
select("#IN-HR, #IN-MP, #IN-WB, #IN-NL, #IN-KA") | fill("$rose")
select("#IN-UP, #IN-OR, #IN-MN, #IN-TG") | fill("$sky")
select("#IN-UT, #IN-MH, #IN-ML, #IN-MZ, #IN-TN") | fill("$lilac")

# Crisp national boundary stroke
select("#india_border") | stroke("$nat_bd", width=1.65, join="round")

# --- 3. State & UT Labels (Placed via Live Bounding-Box Queries) ---
layer("Labels", id="layer_labels")

la = bbox("IN-LA")
jk = bbox("IN-JK")
hp = bbox("IN-HP")
pb = bbox("IN-PB")
ut = bbox("IN-UT")
hr = bbox("IN-HR")
rj = bbox("IN-RJ")
up = bbox("IN-UP")
br = bbox("IN-BR")
gj = bbox("IN-GJ")
mp = bbox("IN-MP")
jh = bbox("IN-JH")
wb = bbox("IN-WB")
ct = bbox("IN-CT")
or_b = bbox("IN-OR")
mh = bbox("IN-MH")
tg = bbox("IN-TG")
ap = bbox("IN-AP")
ka = bbox("IN-KA")
kl = bbox("IN-KL")
tn = bbox("IN-TN")
ar = bbox("IN-AR")
as_b = bbox("IN-AS")
ml = bbox("IN-ML")
nl = bbox("IN-NL")
mn = bbox("IN-MN")
mz = bbox("IN-MZ")
tr = bbox("IN-TR")
sk = bbox("IN-SK")
ch = bbox("IN-CH")
dl = bbox("IN-DL")
dh = bbox("IN-DH")
ga = bbox("IN-GA")
py = bbox("IN-PY")
ld = bbox("IN-LD")
an = bbox("IN-AN")

# Large States & UTs — optically centered labels
lbl_la = text("LADAKH", la.cx + 4, la.cy + 6, size=10, anchor="middle", bold=true) | fill("$ink")
lbl_jk = text("J & K", jk.cx - 2, jk.cy + 10, size=9, anchor="middle", bold=true) | fill("$ink")
lbl_hp = text("HIMACHAL", hp.cx + 2, hp.cy + 2, size=7.2, anchor="middle", bold=true) | fill("$ink")
lbl_pb = text("PUNJAB", pb.cx - 4, pb.cy + 13, size=7.5, anchor="middle", bold=true) | fill("$ink")
lbl_ut = text("UTTARAKHAND", ut.cx - 2, ut.cy + 6, size=6.2, anchor="middle", bold=true) | fill("$ink")
lbl_hr = text("HARYANA", hr.cx - 9, hr.cy + 16, size=6.6, anchor="middle", bold=true) | fill("$ink")
lbl_rj = text("RAJASTHAN", rj.cx - 8, rj.cy + 8, size=11, anchor="middle", bold=true) | fill("$ink")
lbl_up = text("UTTAR PRADESH", up.cx - 6, up.cy + 16, size=10, anchor="middle", bold=true) | fill("$ink")
lbl_br = text("BIHAR", br.cx + 4, br.cy + 8, size=9.5, anchor="middle", bold=true) | fill("$ink")
lbl_gj = text("GUJARAT", gj.cx - 4, gj.cy + 6, size=10, anchor="middle", bold=true) | fill("$ink")
lbl_mp = text("MADHYA PRADESH", mp.cx - 10, mp.cy + 18, size=10.5, anchor="middle", bold=true) | fill("$ink")
lbl_jh = text("JHARKHAND", jh.cx - 16, jh.cy + 8, size=7.0, anchor="middle", bold=true) | fill("$ink")
lbl_wb = text("WEST", wb.cx + 4, wb.cy + 22, size=7.5, anchor="middle", bold=true) | fill("$ink")
text("BENGAL", wb.cx + 4, wb.cy + 31, size=7.5, anchor="middle", bold=true) | fill("$ink")
lbl_ct = text("CHHATTISGARH", ct.cx - 14, ct.cy + 10, size=6.6, anchor="middle", bold=true) | fill("$ink")
lbl_or = text("ODISHA", or_b.cx + 2, or_b.cy + 4, size=9.5, anchor="middle", bold=true) | fill("$ink")
lbl_mh = text("MAHARASHTRA", mh.cx - 20, mh.cy - 2, size=10.2, anchor="middle", bold=true) | fill("$ink")
lbl_tg = text("TELANGANA", tg.cx - 3, tg.cy + 6, size=8.5, anchor="middle", bold=true) | fill("$ink")
lbl_ap = text("ANDHRA", ap.cx - 38, ap.cy + 20, size=8.2, anchor="middle", bold=true) | fill("$ink")
text("PRADESH", ap.cx - 38, ap.cy + 30, size=8.2, anchor="middle", bold=true) | fill("$ink")
lbl_ka = text("KARNATAKA", ka.cx - 18, ka.cy + 12, size=8.5, anchor="middle", bold=true) | fill("$ink")
lbl_kl = text("KERALA", kl.cx - 28, kl.cy + 22, size=8, anchor="end", bold=true) | fill("$ink")
line(kl.cx - 25, kl.cy + 19, kl.cx + 2, kl.cy + 14) | stroke("$subink", width=0.8)
lbl_tn = text("TAMIL NADU", tn.cx + 2, tn.cy + 6, size=9, anchor="middle", bold=true) | fill("$ink")

# Northeast States — clean labels + crisp callouts
lbl_ar = text("ARUNACHAL", ar.cx + 15, ar.cy - 8, size=6.4, anchor="middle", bold=true) | fill("$ink")
text("PRADESH", ar.cx + 15, ar.cy - 1, size=6.4, anchor="middle", bold=true) | fill("$ink")
lbl_as = text("ASSAM", as_b.cx - 6, as_b.cy - 4, size=8, anchor="middle", bold=true) | fill("$ink")
lbl_ml = text("MEGHALAYA", ml.cx - 14, ml.cy + 25, size=6.8, anchor="middle", bold=true) | fill("$ink")
line(ml.cx - 8, ml.cy + 17, ml.cx, ml.cy + 2) | stroke("$subink", width=0.75)

# Callouts for compact Eastern states (SK, NL, MN, MZ, TR)
circle(sk.cx, sk.cy, 2.2) | fill("$ink")
line(sk.cx, sk.cy, 518, 266) | stroke("$subink", width=0.8)
lbl_sk = text("SIKKIM", 515, 263, size=7.5, anchor="end", bold=true) | fill("$ink")

circle(nl.cx, nl.cy, 2.2) | fill("$ink")
line(nl.cx, nl.cy, 720, 336) | stroke("$subink", width=0.8)
lbl_nl = text("NAGALAND", 724, 339, size=7.5, anchor="start", bold=true) | fill("$ink")

circle(mn.cx, mn.cy, 2.2) | fill("$ink")
line(mn.cx, mn.cy, 718, 374) | stroke("$subink", width=0.8)
lbl_mn = text("MANIPUR", 722, 377, size=7.5, anchor="start", bold=true) | fill("$ink")

circle(mz.cx, mz.cy, 2.2) | fill("$ink")
line(mz.cx, mz.cy, 694, 424) | stroke("$subink", width=0.8)
lbl_mz = text("MIZORAM", 698, 427, size=7.5, anchor="start", bold=true) | fill("$ink")

circle(tr.cx, tr.cy, 2.2) | fill("$ink")
line(tr.cx, tr.cy, 600, 444) | stroke("$subink", width=0.8)
lbl_tr = text("TRIPURA", 597, 448, size=7.5, anchor="end", bold=true) | fill("$ink")

# Callouts for Small States & Union Territories (CH, DL, DH, GA, PY, LD, AN)
circle(ch.cx, ch.cy, 2.4) | fill("$accent")
line(ch.cx, ch.cy, 168, 196) | stroke("$accent", width=0.85)
lbl_ch = text("CHANDIGARH (UT)", 164, 198, size=7.5, anchor="end", bold=true) | fill("$accent")

circle(dl.cx, dl.cy, 3.0) | fill("$accent") | stroke("#ffffff", width=0.8)
polyline([(dl.cx, dl.cy), (242, 250), (148, 250)]) | fill("none") | stroke("$accent", width=0.85)
lbl_dl = text("NEW DELHI (NCT)", 144, 253, size=8, anchor="end", bold=true) | fill("$accent")

circle(dh.cx + 18, dh.cy + 2, 2.4) | fill("$accent")
line(dh.cx + 18, dh.cy + 2, 134, 524) | stroke("$accent", width=0.85)
lbl_dh = text("DADRA & NAGAR HAVELI", 130, 525, size=7, anchor="end", bold=true) | fill("$accent")
text("& DAMAN & DIU (UT)", 130, 534, size=7, anchor="end", bold=true) | fill("$accent")

circle(ga.cx, ga.cy, 2.4) | fill("$ink")
line(ga.cx, ga.cy, 152, 628) | stroke("$subink", width=0.85)
lbl_ga = text("GOA", 148, 631, size=8.5, anchor="end", bold=true) | fill("$ink")

# Puducherry main enclave on Tamil Nadu east coast
circle(334, 725, 2.4) | fill("$accent")
line(334, 725, 380, 725) | stroke("$accent", width=0.85)
lbl_py = text("PUDUCHERRY (UT)", 384, 728, size=7.5, anchor="start", bold=true) | fill("$accent")

# Lakshadweep & Andaman & Nicobar labels
lbl_ld = text("LAKSHADWEEP", ld.cx - 8, ld.y - 10, size=7.5, anchor="middle", bold=true) | fill("$accent")
text("(UT)", ld.cx - 8, ld.y - 1, size=7, anchor="middle", bold=true) | fill("$accent")

lbl_an = text("ANDAMAN &", an.cx - 34, an.cy - 44, size=8, anchor="end", bold=true) | fill("$accent")
text("NICOBAR", an.cx - 34, an.cy - 34, size=8, anchor="end", bold=true) | fill("$accent")
text("ISLANDS (UT)", an.cx - 34, an.cy - 24, size=7.5, anchor="end", bold=true) | fill("$accent")
line(an.cx - 30, an.cy - 34, an.cx - 12, an.cy - 34) | stroke("$accent", width=0.85)

# --- 4. Cartographic Frame, Title Cartouche, Compass Rose & Legend ---
layer("Chrome", id="layer_chrome")

# Atlas neatline frame
outer_frame = rect(14, 14, 772, 872, rx=4) | fill("none") | stroke("#1e293b", width=2.0)
inner_frame = rect(20, 20, 760, 860, rx=2) | fill("none") | stroke("#64748b", width=0.75)

# Title Cartouche (top-right open space above Northeast India)
title_card = rect(468, 36, 296, 114, rx=8) | fill("url(#card_grad)") | stroke("#94a3b8", width=1.1) | shadow(dx=0, dy=3, blur=6, color="#0f172a1c")
rect(468, 36, 296, 6, rx=3) | fill("#0f172a")
title_main = text("POLITICAL MAP OF INDIA", 616, 69, size=16, anchor="middle", bold=true) | fill("$ink")
title_sub  = text("28 STATES  |  8 UNION TERRITORIES", 616, 91, size=9.5, anchor="middle", bold=true) | fill("$accent")
line(494, 103, 738, 103) | stroke("#cbd5e1", width=0.9)
title_src  = text("Base: Survey of India 1:16M (ISO 3166-2:IN)", 616, 121, size=8.5, anchor="middle") | fill("$subink")
title_eng  = text("Rendered with inkless  |  library:maps/india_political", 616, 136, size=7.5, anchor="middle") | fill("#475569")

# Legend Card (bottom-right Bay of Bengal / left of Andaman & Nicobar)
legend_card = rect(466, 756, 174, 106, rx=6) | fill("url(#card_grad)") | stroke("#94a3b8", width=1.0) | shadow(dx=0, dy=2, blur=5, color="#0f172a18")
legend_hdr  = text("MAP LEGEND", 480, 775, size=8.5, anchor="start", bold=true) | fill("$ink")
line(480, 781, 626, 781) | stroke("#e2e8f0", width=0.8)

rect(480, 790, 16, 11, rx=2) | fill("$sage") | stroke("$border", width=0.8)
text("State (28)", 504, 799, size=8.5, anchor="start") | fill("$ink")

rect(480, 808, 16, 11, rx=2) | fill("$ut2") | stroke("#9a4a12", width=0.9)
text("Union Territory (8)", 504, 817, size=8.5, anchor="start") | fill("$ink")

line(480, 832, 496, 832) | stroke("$nat_bd", width=1.8)
text("International Border", 504, 835, size=8.5, anchor="start") | fill("$ink")

line(480, 849, 496, 849) | stroke("$border", width=0.9)
text("State / UT Boundary", 504, 852, size=8.5, anchor="start") | fill("$ink")

# Classic 8-Point Compass Rose (Arabian Sea — lower-left open ocean)
cx = 92
cy = 772
compass_ring = circle(cx, cy, 26) | fill("#ffffff") | opacity(0.82) | stroke("#64748b", width=1.0)
circle(cx, cy, 21) | fill("none") | stroke("#94a3b8", width=0.6, dash=[2, 2])
star(cx, cy, 18, 5, points=4) | rotate(45) | fill("#cbd5e1") | stroke("#475569", width=0.7)
star(cx, cy, 24, 6, points=4) | fill("#1e293b") | stroke("#0f172a", width=0.8)
circle(cx, cy, 3.2) | fill("$accent") | stroke("#ffffff", width=0.8)
text("N", cx, cy - 30, size=9.5, anchor="middle", bold=true) | fill("$ink")
text("S", cx, cy + 38, size=8.5, anchor="middle", bold=true) | fill("$subink")
text("W", cx - 34, cy + 3, size=8.5, anchor="middle", bold=true) | fill("$subink")
text("E", cx + 34, cy + 3, size=8.5, anchor="middle", bold=true) | fill("$subink")

# --- 5. Strict Layout, Contrast & Integrity Assertions ---
assert inside("title_card", canvas), "title card must sit inside canvas"
assert inside("legend_card", canvas), "legend card must sit inside canvas"
assert inside("title_main", "title_card"), "title text must fit inside cartouche"
assert no_overlap("title_card", "IN-AR"), "title cartouche must not cover Arunachal Pradesh"
assert no_overlap("legend_card", "IN-AN"), "legend must not overlap Andaman & Nicobar"
assert no_overlap("legend_card", "IN-TN"), "legend must not overlap Tamil Nadu"
assert no_overlap("compass_ring", "IN-LD"), "compass rose must not overlap Lakshadweep"
assert contrast("#0f172a", "#f6d5d3") >= 10.0, "label contrast on rose state"
assert contrast("#0f172a", "#cde7d0") >= 10.0, "label contrast on sage state"
assert contrast("#0f172a", "#f2b073") >= 8.0, "label contrast on UT fill"
assert lint_clean(), "generated SVG must pass inkless lint cleanly"
