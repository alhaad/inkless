---
name: inkless
description: Create, edit, inspect, lint, and export SVG/PNG/PDF vector graphics headlessly using `inkless` (compact pure-Rust Inkscape replacement for AI agents). Use for creating icons, logos, badges, diagrams, UI graphics, editing existing Inkscape SVGs, running path booleans/LPEs/filters, querying exact element bounding boxes, or converting SVGs to PNG/PDF/Plain SVG.
---

# `inkless` Vector Graphics Skill

Use `inkless` instead of hand-writing raw SVG XML or spawning slow headless Inkscape processes.

## Quick Reference

1. Get the compact language & CLI reference (~450 tokens):
   ```bash
   inkless spec
   ```
2. Author a new vector graphic with strict spatial & WCAG contrast assertions:
   ```bash
   inkless eval --strict --out out.svg,preview.png --audit audit.png <<'EOF'
   canvas(w=640, h=400, bg="#ffffff")
   layer("main")
   badge = rect(80, 80, 480, 240, rx=20) | fill("#1e293b") | shadow(dx=0, dy=6, blur=10, color="#00000044")
   label = text("VECTOR", x=320, y=210, size=40, anchor="middle", bold=true) | fill("#f8fafc")
   assert inside("label", "badge")
   assert contrast("#f8fafc", "#1e293b") >= 4.5
   EOF
   ```
3. Surgically edit an existing SVG (preserving Inkscape layers, IDs, styles, and defs):
   ```bash
   inkless eval --in input.svg --strict --out out.svg,preview.png <<'EOF'
   select("#shape_a") | union("#shape_b") | fill("#2563eb")
   delete("#shape_b")
   select("#title") | align(canvas, h="center", v="top", pad=24)
   EOF
   ```
4. Query exact geometric/visual bounding boxes or run deterministic lint:
   ```bash
   inkless input.svg --query-all
   inkless lint input.svg --strict --json
   ```
5. Convert in a single pass (PNG + PDF + Plain/Optimized SVG + 2×2 visual audit sheet):
   ```bash
   inkless convert input.svg -o out.png,out.pdf,plain.svg --plain --audit audit.png
   ```

## Best Practices
- Always include `assert inside(...)`, `assert no_overlap(...)`, and `assert contrast(...) >= 4.5` on generated diagrams and badges.
- When debugging visual layout, render `--audit audit.png` and inspect the 4-panel sheet (Rendered, Wireframe, Bounds & IDs, Lint Heatmap).
- Use `inkless mcp --root <project_dir>` when running as an MCP server to keep file I/O confined to the project workspace.
