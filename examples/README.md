# `inkless` Visual Showcase Gallery

Every image below is rendered **100% deterministically** by the single **1.31 MB zero-dependency pure-Rust `inkless` binary** — no GTK, no Cairo, no Skia, no GPU, and no system fonts.

Each `.ink` (or `.svg`) source file is paired directly alongside its rendered `.png` output so you can inspect the script and visual result side by side or re-render any piece locally in milliseconds.

---

## 1. Celestial Astrolabe & Cosmic Compass Rose

**Source:** [`01_celestial_astrolabe.ink`](01_celestial_astrolabe.ink) · **Render:** [`01_celestial_astrolabe.png`](01_celestial_astrolabe.png) · **2×2 Audit Sheet:** [`01_celestial_astrolabe_audit.png`](01_celestial_astrolabe_audit.png)

- **Capabilities demonstrated:** 12-, 24-, and 72-fold `repeat_radial` graduation ticks & zodiac markers, concentric boolean `diff` brass bezel & clipped ecliptic ring (`clip`), boolean crescent moon (`diff`), focal `radial_grad` sapphire cabochon jewels, `blur` cosmic nebulae, drop shadows, and 8 strict spatial/WCAG/lint assertions (`lint=0`).

```bash
inkless eval examples/01_celestial_astrolabe.ink --strict \
  --out examples/01_celestial_astrolabe.png \
  --audit examples/01_celestial_astrolabe_audit.png
```

| Full 960×960 Render | 2×2 Diagnostic Visual Audit Sheet (`--audit`) |
|---|---|
| <img src="01_celestial_astrolabe.png" alt="Celestial Astrolabe" width="100%" /> | <img src="01_celestial_astrolabe_audit.png" alt="Celestial Astrolabe 2x2 Audit Sheet" width="100%" /> |

---

## 2. Alpenglow — Mid-Century Alpine Twilight Travel Poster

**Source:** [`02_alpine_twilight_poster.ink`](02_alpine_twilight_poster.ink) · **Render:** [`02_alpine_twilight_poster.png`](02_alpine_twilight_poster.png)

- **Capabilities demonstrated:** 5-stop atmospheric twilight sky `linear_grad`, glowing solar halo `radial_grad`, retro-modern boolean-sliced sun (`diff`), clipped rounded art viewport (`clip`), multi-plane faceted sunlit & shadowed alpine peaks, atmospheric valley mist (`blur`), mirror lake reflection, sweeping `powerstroke` calligraphic waves, editorial typography, and WCAG AAA contrast assertions (`lint=0`).

```bash
inkless eval examples/02_alpine_twilight_poster.ink --strict \
  --out examples/02_alpine_twilight_poster.png
```

<p align="center">
  <img src="02_alpine_twilight_poster.png" alt="Alpenglow Mid-Century Alpine Travel Poster" width="60%" />
</p>

---

## 3. Mechanical Chronometer Caliber (`CAL. INKLESS-01`)

**Source:** [`03_mechanical_chronometer.ink`](03_mechanical_chronometer.ink) · **Render:** [`03_mechanical_chronometer.png`](03_mechanical_chronometer.png)

- **Capabilities demonstrated:** Precision drafting grid (`repeat_linear`), chamfered blueprint frame (`chamfer`), brushed titanium bezel (`diff`), 60-tick minute track & 12 hour batons (`repeat_radial`), 3 meshing toothed gear trains (24T brass, 16T rose-gold, 18T balance wheel + blued hairspring), filleted skeletonized steel mainplate bridge (`fillet` + 3 boolean bearing cutouts), focal `radial_grad` synthetic ruby jewels, tapered `powerstroke` dauphine hands, and technical specification sidebar (`lint=0`).

```bash
inkless eval examples/03_mechanical_chronometer.ink --strict \
  --out examples/03_mechanical_chronometer.png
```

<p align="center">
  <img src="03_mechanical_chronometer.png" alt="Mechanical Chronometer Caliber" width="88%" />
</p>

---

## 4. Tiffany Lotus Rose — Backlit Stained-Glass Medallion

**Source:** [`04_tiffany_lotus_rose.ink`](04_tiffany_lotus_rose.ink) · **Render:** [`04_tiffany_lotus_rose.png`](04_tiffany_lotus_rose.png)

- **Capabilities demonstrated:** Cathedral rose-window symmetry (`repeat_radial` 12× & 24×), clipped cobalt & teal lancet panes (`clip`), dark lead-came strokes (`join="round"`), Art Nouveau emerald foliage with golden veins, layered ruby-amber & magenta-rose lotus petals, focal radial sunburst core with `blur` backlit aura, boolean-cut bronze frame, and 24 alternating amber & amethyst cabochon gems (`lint=0`).

```bash
inkless eval examples/04_tiffany_lotus_rose.ink --strict \
  --out examples/04_tiffany_lotus_rose.png
```

<p align="center">
  <img src="04_tiffany_lotus_rose.png" alt="Tiffany Lotus Rose Stained-Glass Medallion" width="72%" />
</p>

---

## 5. Existing Inkscape SVG DOM Surgery (Before → After)

**Input Inkscape SVG:** [`05_inkscape_source.svg`](05_inkscape_source.svg) · **Surgery Script:** [`05_inkscape_dom_surgery.ink`](05_inkscape_dom_surgery.ink)

- **Capabilities demonstrated:** Non-destructive surgical editing on a **pre-existing Inkscape SVG** (preserving `inkscape:groupmode="layer"`, `sodipodi:namedview`, `<style>` CSS classes, `<defs>`, and drop-shadow filters): deletes WIP draft banners, rounds the polygonal shield via Inkscape `fillet` LPE + gold gradient stroke, carves a golden crescent moon via boolean `diff`, fuses rocket fuselage + fins via boolean `union`, adds a dashed orbital ring, `powerstroke` thruster plume, and `repeat_radial` stars, upgrades typography & WCAG-verified CTA pills, and validates layout via 6 strict assertions.

```bash
# Render the original Inkscape draft SVG directly
inkless examples/05_inkscape_source.svg -o examples/05_inkscape_before.png

# Apply surgical DOM upgrade and export the flight-ready result
inkless eval examples/05_inkscape_dom_surgery.ink \
  --in examples/05_inkscape_source.svg --strict \
  --out examples/05_inkscape_after.png
```

| Before (`05_inkscape_source.svg`) | After (`05_inkscape_dom_surgery.ink`) |
|---|---|
| <img src="05_inkscape_before.png" alt="Before Inkscape DOM Surgery" width="100%" /> | <img src="05_inkscape_after.png" alt="After Inkscape DOM Surgery" width="100%" /> |

---

## 6. Political Map of India (Built on Base SVG Library: `maps/india_political`)

**Base SVG:** [`library/maps/india_political.svg`](../library/maps/india_political.svg) · **Source:** [`06_india_political_map.ink`](06_india_political_map.ink) · **Render:** [`06_india_political_map.png`](06_india_political_map.png)

- **Capabilities demonstrated:** One-line base library loading via `use_base("maps/india_political")` (authoritative **Survey of India 1:16M** vector boundaries with all 28 States and 8 Union Territories tagged with ISO 3166-2:IN IDs `IN-AN`..`IN-WB`), multi-selector styling (`select("#IN-HP, #IN-RJ, ...")`) with a verified 5-color non-adjacent atlas palette, ocean linear gradient & graticule, live `bbox("IN-...")` label placement with leader-line callouts for compact states & UTs, 8-point compass rose, legend, and 11 strict layout/WCAG/lint assertions (`lint=0`).

```bash
# Inspect available base SVGs
inkless library list
inkless library info maps/india_political

# Render the styled Political Map of India at 144 DPI
inkless eval examples/06_india_political_map.ink --strict \
  --out examples/06_india_political_map.png --dpi 144
```

<p align="center">
  <img src="06_india_political_map.png" alt="Political Map of India — Survey of India 1:16M Base SVG Styled with inkless" width="76%" />
</p>
