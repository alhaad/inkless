# inkless showcase 04: Surgical DOM Editing on an Existing Inkscape SVG
# Run with: inkless eval examples/04_svg_surgery.ink --in examples/03_existing_inkscape_doc.svg --out out.svg,out.png

# Fuse shape_a and shape_b via boolean union and restyle
select("#shape_a")
  | union("#shape_b")
  | fill("#2563eb")
  | stroke("#1e3a8a", width=3)

# Remove the consumed second shape
delete("#shape_b")

# Fillet the yellow star and move it slightly up
select("#accent_star")
  | fillet(6)
  | translate(0, -10)

# Update headline color and verify bounds + contrast
select("#headline")
  | fill("#0f172a")

assert inside("panel", canvas)
assert inside("headline", "panel")
assert no_overlap("shape_a", "accent_star")
assert contrast("#0f172a", "#ffffff") >= 7.0
