//! Base SVG library discovery and safe path resolution (`library:<id>` / `use_base("<id>")`).
//!
//! Pure-Rust `std`-only module shared across `inkless-dsl`, `inkless-mcp`, and `inkless-cli`.

use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Metadata describing an entry in the `inkless` Base SVG Library.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryEntry {
    pub id: String,
    pub title: String,
    pub category: String,
    pub rel_path: String,
    pub path: PathBuf,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub regions: Option<usize>,
    pub source: Option<String>,
    pub attribution: Option<String>,
    pub id_schema: Option<String>,
    pub tags: Vec<String>,
    pub layers: Vec<String>,
}

/// Returns the inner library ID if `spec` starts with `library:`.
pub fn strip_library_prefix(spec: &str) -> Option<&str> {
    spec.trim().strip_prefix("library:")
}

/// Locates the `library/` root directory using:
/// 1. `$INKLESS_LIBRARY_DIR`
/// 2. `./library`
/// 3. Ancestors of the current executable (`<exe>/../..[/..]/library`)
/// 4. Workspace root relative to compile-time `CARGO_MANIFEST_DIR` (for tests/dev runs)
pub fn find_library_dir() -> Option<PathBuf> {
    if let Ok(env_dir) = std::env::var("INKLESS_LIBRARY_DIR") {
        let p = PathBuf::from(env_dir.trim());
        if p.is_dir() {
            return Some(p);
        }
    }

    let cwd_lib = PathBuf::from("library");
    if cwd_lib.is_dir() {
        return Some(cwd_lib);
    }

    if let Ok(exe) = std::env::current_exe() {
        let mut cur = exe.parent();
        for _ in 0..5 {
            let Some(dir) = cur else { break };
            let candidate = dir.join("library");
            if candidate.is_dir() {
                return Some(candidate);
            }
            cur = dir.parent();
        }
    }

    let manifest_workspace_lib = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("library");
    if manifest_workspace_lib.is_dir() {
        return Some(manifest_workspace_lib);
    }

    None
}

/// Validates and normalizes a library ID (e.g. `"maps/india_political"`,
/// `"library:maps/india_political"`, or `"maps/india_political.svg"` -> `"maps/india_political"`).
pub fn normalize_library_id(id_or_ref: &str) -> Result<String, String> {
    let raw = id_or_ref.trim();
    let stripped = raw.strip_prefix("library:").unwrap_or(raw).trim();
    let no_ext = stripped.strip_suffix(".svg").unwrap_or(stripped);
    if no_ext.is_empty() {
        return Err("library item id cannot be empty".to_string());
    }
    if no_ext.contains('\\') || no_ext.starts_with('/') {
        return Err(format!("invalid library id '{id_or_ref}'"));
    }

    let mut clean_parts = Vec::new();
    for seg in no_ext.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(format!("invalid path segment in library id '{id_or_ref}'"));
        }
        if !seg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err(format!(
                "invalid character in library id '{id_or_ref}' (allowed: a-z, A-Z, 0-9, '_', '-', '/')"
            ));
        }
        clean_parts.push(seg);
    }

    Ok(clean_parts.join("/"))
}

/// Resolves a library ID (with or without `library:` prefix) to a verified `.svg` file inside
/// the library root directory.
pub fn resolve_library_svg(id_or_ref: &str) -> Result<PathBuf, String> {
    let id = normalize_library_id(id_or_ref)?;
    let lib_dir = find_library_dir().ok_or_else(|| {
        "could not locate inkless base SVG library directory (set INKLESS_LIBRARY_DIR or run from the inkless repo)".to_string()
    })?;
    let canon_root = fs::canonicalize(&lib_dir).map_err(|e| {
        format!(
            "failed to access library directory '{}': {e}",
            lib_dir.display()
        )
    })?;

    let mut rel = PathBuf::new();
    for seg in id.split('/') {
        rel.push(seg);
    }
    rel.set_extension("svg");

    for comp in rel.components() {
        if !matches!(comp, Component::Normal(_)) {
            return Err(format!("invalid library id '{id_or_ref}'"));
        }
    }

    let candidate = canon_root.join(&rel);
    if !candidate.is_file() {
        return Err(format!(
            "library item '{id}' not found in '{}' (run `inkless library list` to see available base SVGs)",
            canon_root.display()
        ));
    }

    let canon_file = fs::canonicalize(&candidate)
        .map_err(|e| format!("failed to resolve library item '{id}': {e}"))?;
    if !canon_file.starts_with(&canon_root) {
        return Err(format!(
            "library item '{id}' resolves outside library root '{}'",
            canon_root.display()
        ));
    }

    Ok(canon_file)
}

/// Loads the raw SVG string for a library item by ID (with or without `library:` prefix).
pub fn load_library_svg(id_or_ref: &str) -> Result<(PathBuf, String), String> {
    let path = resolve_library_svg(id_or_ref)?;
    let raw = fs::read_to_string(&path)
        .map_err(|e| format!("failed to read library SVG '{}': {e}", path.display()))?;
    Ok((path, raw))
}

/// Resolves an input specification that may be either a `library:<id>` reference or a regular
/// filesystem path, returning the resolved [`PathBuf`].
pub fn resolve_input_path(spec: &str) -> Result<PathBuf, String> {
    if let Some(lib_id) = strip_library_prefix(spec) {
        resolve_library_svg(lib_id)
    } else {
        Ok(PathBuf::from(spec))
    }
}

/// Lists all base SVGs in the library, enriched with metadata from `library/catalog.json` when
/// present.
pub fn list_library_entries() -> Result<Vec<LibraryEntry>, String> {
    let lib_dir = find_library_dir().ok_or_else(|| {
        "could not locate inkless base SVG library directory (set INKLESS_LIBRARY_DIR)".to_string()
    })?;
    let canon_root = fs::canonicalize(&lib_dir).map_err(|e| {
        format!(
            "failed to access library directory '{}': {e}",
            lib_dir.display()
        )
    })?;

    let mut catalog_meta: HashMap<String, CatalogMeta> = HashMap::new();
    let catalog_path = canon_root.join("catalog.json");
    if catalog_path.is_file() {
        if let Ok(raw) = fs::read_to_string(&catalog_path) {
            for item in parse_catalog_items(&raw) {
                catalog_meta.insert(item.id.clone(), item);
            }
        }
    }

    let mut svg_files = Vec::new();
    collect_svg_files(&canon_root, &canon_root, &mut svg_files);
    svg_files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut entries = Vec::with_capacity(svg_files.len());
    for (id, rel_path, full_path) in svg_files {
        let category = id
            .split('/')
            .next()
            .filter(|_| id.contains('/'))
            .unwrap_or("general")
            .to_string();

        if let Some(meta) = catalog_meta.remove(&id) {
            entries.push(LibraryEntry {
                id,
                title: meta.title,
                category: if meta.category.is_empty() {
                    category
                } else {
                    meta.category
                },
                rel_path,
                path: full_path,
                width: meta.width,
                height: meta.height,
                regions: meta.regions,
                source: meta.source,
                attribution: meta.attribution,
                id_schema: meta.id_schema,
                tags: meta.tags,
                layers: meta.layers,
            });
        } else {
            // Fallback metadata extracted directly from the SVG header.
            let (title, width, height) = sniff_svg_header(&full_path, &id);
            entries.push(LibraryEntry {
                id,
                title,
                category,
                rel_path,
                path: full_path,
                width,
                height,
                regions: None,
                source: None,
                attribution: None,
                id_schema: None,
                tags: Vec::new(),
                layers: Vec::new(),
            });
        }
    }

    Ok(entries)
}

/// Looks up a single library entry by ID (accepting with or without `library:` prefix).
pub fn find_library_entry(id_or_ref: &str) -> Result<LibraryEntry, String> {
    let id = normalize_library_id(id_or_ref)?;
    let entries = list_library_entries()?;
    entries
        .into_iter()
        .find(|e| e.id == id)
        .ok_or_else(|| format!("library item '{id}' not found"))
}

fn collect_svg_files(root: &Path, dir: &Path, out: &mut Vec<(String, String, PathBuf)>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_svg_files(root, &path, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
        {
            let Ok(rel) = path.strip_prefix(root) else {
                continue;
            };
            let rel_str = rel
                .components()
                .filter_map(|c| match c {
                    Component::Normal(s) => s.to_str(),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("/");
            let id = rel_str
                .strip_suffix(".svg")
                .or_else(|| rel_str.strip_suffix(".SVG"))
                .unwrap_or(&rel_str)
                .to_string();
            out.push((id, rel_str, path));
        }
    }
}

fn sniff_svg_header(path: &Path, fallback_id: &str) -> (String, Option<f64>, Option<f64>) {
    let Ok(raw) = fs::read_to_string(path) else {
        return (fallback_id.to_string(), None, None);
    };
    let head = &raw[..raw.len().min(4096)];
    let title = extract_xml_tag(head, "title").unwrap_or_else(|| fallback_id.to_string());
    let width = extract_attr(head, "width").and_then(|s| parse_leading_f64(&s));
    let height = extract_attr(head, "height").and_then(|s| parse_leading_f64(&s));
    (title, width, height)
}

fn extract_xml_tag(s: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = s.find(&open)? + open.len();
    let end = s[start..].find(&close)? + start;
    Some(s[start..end].trim().to_string())
}

fn extract_attr(s: &str, attr: &str) -> Option<String> {
    let needle = format!("{attr}=\"");
    let start = s.find(&needle)? + needle.len();
    let end = s[start..].find('"')? + start;
    Some(s[start..end].to_string())
}

fn parse_leading_f64(s: &str) -> Option<f64> {
    let end = s
        .bytes()
        .take_while(|b| b.is_ascii_digit() || *b == b'.' || *b == b'-')
        .count();
    s[..end].parse::<f64>().ok()
}

// ---------------------------------------------------------------------------
// Minimal zero-dependency parser for library/catalog.json items
// ---------------------------------------------------------------------------

struct CatalogMeta {
    id: String,
    title: String,
    category: String,
    width: Option<f64>,
    height: Option<f64>,
    regions: Option<usize>,
    source: Option<String>,
    attribution: Option<String>,
    id_schema: Option<String>,
    tags: Vec<String>,
    layers: Vec<String>,
}

fn parse_catalog_items(raw: &str) -> Vec<CatalogMeta> {
    let mut items = Vec::new();
    let Some(items_pos) = raw.find("\"items\"") else {
        return items;
    };
    let rest = &raw[items_pos..];
    let Some(arr_start) = rest.find('[') else {
        return items;
    };
    let bytes = rest.as_bytes();
    let mut i = arr_start + 1;
    let mut depth = 0i32;
    let mut obj_start: Option<usize> = None;
    let mut in_str = false;
    let mut escaped = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => {
                if depth == 0 {
                    obj_start = Some(i);
                }
                depth += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    if let Some(s) = obj_start.take() {
                        if let Some(meta) = parse_catalog_object(&rest[s..=i]) {
                            items.push(meta);
                        }
                    }
                }
            }
            b']' if depth == 0 => break,
            _ => {}
        }
        i += 1;
    }

    items
}

fn parse_catalog_object(obj: &str) -> Option<CatalogMeta> {
    let id = json_get_string(obj, "id")?;
    let title = json_get_string(obj, "title").unwrap_or_else(|| id.clone());
    let category = json_get_string(obj, "category").unwrap_or_default();
    let width = json_get_number(obj, "width");
    let height = json_get_number(obj, "height");
    let regions = json_get_number(obj, "regions").map(|v| v.round() as usize);
    let source = json_get_string(obj, "source");
    let attribution = json_get_string(obj, "attribution");
    let id_schema = json_get_string(obj, "id_schema");
    let tags = json_get_string_array(obj, "tags");
    let layers = json_get_string_array(obj, "layers");
    Some(CatalogMeta {
        id,
        title,
        category,
        width,
        height,
        regions,
        source,
        attribution,
        id_schema,
        tags,
        layers,
    })
}

fn find_json_field_value<'a>(obj: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let mut search = obj;
    while let Some(pos) = search.find(&needle) {
        let after = search[pos + needle.len()..].trim_start();
        if let Some(val) = after.strip_prefix(':') {
            return Some(val.trim_start());
        }
        search = &search[pos + needle.len()..];
    }
    None
}

fn parse_json_str_at(s: &str) -> Option<(String, &str)> {
    let rest = s.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.char_indices();
    while let Some((idx, ch)) = chars.next() {
        match ch {
            '"' => return Some((out, &rest[idx + 1..])),
            '\\' => {
                let (_, esc) = chars.next()?;
                match esc {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    other => out.push(other),
                }
            }
            other => out.push(other),
        }
    }
    None
}

fn json_get_string(obj: &str, key: &str) -> Option<String> {
    let val = find_json_field_value(obj, key)?;
    parse_json_str_at(val).map(|(s, _)| s)
}

fn json_get_number(obj: &str, key: &str) -> Option<f64> {
    let val = find_json_field_value(obj, key)?;
    let end = val
        .bytes()
        .take_while(|b| {
            b.is_ascii_digit() || *b == b'.' || *b == b'-' || *b == b'+' || *b == b'e' || *b == b'E'
        })
        .count();
    val[..end].parse::<f64>().ok()
}

fn json_get_string_array(obj: &str, key: &str) -> Vec<String> {
    let Some(val) = find_json_field_value(obj, key) else {
        return Vec::new();
    };
    let Some(mut cur) = val.strip_prefix('[') else {
        return Vec::new();
    };
    let mut out = Vec::new();
    loop {
        cur = cur.trim_start();
        if cur.starts_with(']') || cur.is_empty() {
            break;
        }
        if let Some((s, next)) = parse_json_str_at(cur) {
            out.push(s);
            cur = next.trim_start();
            if let Some(after_comma) = cur.strip_prefix(',') {
                cur = after_comma;
            }
        } else {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_rejects_traversal_and_accepts_prefixes() {
        assert_eq!(
            normalize_library_id("maps/india_political").unwrap(),
            "maps/india_political"
        );
        assert_eq!(
            normalize_library_id("library:maps/india_political").unwrap(),
            "maps/india_political"
        );
        assert_eq!(
            normalize_library_id("maps/india_political.svg").unwrap(),
            "maps/india_political"
        );
        assert!(normalize_library_id("../secret").is_err());
        assert!(normalize_library_id("/etc/passwd").is_err());
        assert!(normalize_library_id("").is_err());
    }

    #[test]
    fn resolves_and_lists_india_political_base_svg() {
        let path = resolve_library_svg("maps/india_political").unwrap();
        assert!(path.is_file());
        let entries = list_library_entries().unwrap();
        let india = entries
            .iter()
            .find(|e| e.id == "maps/india_political")
            .expect("india_political entry present");
        assert_eq!(india.category, "maps");
        assert_eq!(india.regions, Some(36));
        assert_eq!(india.width, Some(800.0));
        assert_eq!(india.height, Some(900.0));
    }
}
