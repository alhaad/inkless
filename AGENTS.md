# AGENTS.md — Using `inkless` with AI Agents

`inkless` is a zero-dependency, pure-Rust headless Inkscape engine designed for fast, deterministic AI agent workflows.

## Recommended Agent Loop

1. **Discover syntax in 1 call (~450 tokens):**
   ```bash
   inkless spec
   ```
2. **Author or edit SVGs declaratively with inline spatial assertions:**
   ```bash
   inkless eval --strict --out out.svg,preview.png --audit audit.png <<'EOF'
   canvas(w=640, h=400, bg="#0f172a")
   card = rect(40, 40, 560, 320, rx=20) | fill("#1e293b")
   title = text("HELLO", x=320, y=210, size=36, anchor="middle", bold=true) | fill("#f8fafc")
   assert inside("title", "card")
   assert contrast("#f8fafc", "#1e293b") >= 4.5
   EOF
   ```
   - `--strict` rolls back automatically and exits with code `3` if any `assert` fails.
   - `--audit audit.png` generates a 2×2 diagnostic sheet (Rendered | Wireframe | Bounds & IDs | Lint Heatmap).
3. **Perform surgical edits on existing Inkscape SVGs:**
   ```bash
   inkless eval surgery.ink --in existing.svg --strict --out updated.svg,preview.png
   ```
4. **Use drop-in headless Inkscape flags for legacy scripts:**
   ```bash
   inkless input.svg --query-all
   inkless input.svg --export-plain-svg -o plain.svg
   inkless input.svg --export-text-to-path -o paths.svg
   inkless input.svg --batch-process --actions="select-by-id:a,b;path-union;export-area-drawing;export-filename:out.png;export-do"
   ```
5. **Run deterministic spatial & accessibility lint before shipping:**
   ```bash
   inkless lint out.svg --strict --json
   ```

## MCP Server Configuration (4 Tools, ~2.6 KB Schema)

Configure any MCP client (Claude Code, Cursor, Antigravity, Codex, etc.) with `--root` path confinement:

```json
{
  "mcpServers": {
    "inkless": {
      "command": "inkless",
      "args": ["mcp", "--root", "/path/to/project"]
    }
  }
}
```

### MCP Tools
- **`eval`**: Execute `inkless` DSL (`code`) or Inkscape `--actions` (`actions`) with optional `load`, `strict`, fused multi-path `out`, and inline base64 `preview` or `audit` PNGs.
- **`inspect`**: Query `summary`, `query` (exact `id,x,y,w,h` bboxes), `lint`, `layers`, or serialized `svg` (`inkscape`, `plain`, `optimized`).
- **`tx`**: Transactional `load`, `checkpoint`, `rollback`, `undo`, `redo`, and `reset`.
- **`export`**: Export SVG / plain SVG / optimized SVG / PNG / PDF / audit PNG to one or more paths in a single call.
