//! Transactional SVG editing session with selection, undo/redo stacks, named checkpoints,
//! and export configuration.

use std::collections::BTreeMap;

use inkless_geom::Rect;
use inkless_svg::{Color, Document};

/// Target export format for [`ExportConfig`] and [`ExportRequest`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum ExportFormat {
    #[default]
    Svg,
    PlainSvg,
    OptimizedSvg,
    Png,
    Pdf,
}

/// Export region selection matching Inkscape's `--export-area-*` flags.
#[derive(Copy, Clone, Debug, PartialEq, Default)]
pub enum ActionExportArea {
    #[default]
    Page,
    Drawing,
    Custom(Rect),
}

/// Decoupled export request emitted by `export-do` so CLI/MCP hosts can execute rendering.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportRequest {
    pub filename: Option<String>,
    pub format: ExportFormat,
    pub area: ActionExportArea,
    pub dpi: f64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub export_id: Option<String>,
    pub export_id_only: bool,
    pub background: Option<Color>,
    pub text_to_path: bool,
}

/// Mutable export configuration accumulated by `export-*` Inkscape actions inside a [`Session`].
#[derive(Clone, Debug, PartialEq)]
pub struct ExportConfig {
    pub filename: Option<String>,
    pub export_type: ExportFormat,
    pub plain_svg: bool,
    pub optimized_svg: bool,
    pub area_drawing: bool,
    pub area_page: bool,
    pub custom_area: Option<Rect>,
    pub dpi: f64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub export_id: Option<String>,
    pub export_id_only: bool,
    pub background: Option<Color>,
    pub text_to_path: bool,
    pub(crate) explicit_format: bool,
}

impl Default for ExportConfig {
    fn default() -> Self {
        Self {
            filename: None,
            export_type: ExportFormat::Svg,
            plain_svg: false,
            optimized_svg: false,
            area_drawing: false,
            area_page: true,
            custom_area: None,
            dpi: 96.0,
            width: None,
            height: None,
            export_id: None,
            export_id_only: false,
            background: None,
            text_to_path: false,
            explicit_format: false,
        }
    }
}

impl ExportConfig {
    /// Materializes the current configuration into a concrete [`ExportRequest`].
    pub fn to_export_request(&self) -> ExportRequest {
        let format = if self.optimized_svg {
            ExportFormat::OptimizedSvg
        } else if self.plain_svg {
            ExportFormat::PlainSvg
        } else if self.explicit_format {
            self.export_type
        } else if let Some(ref fname) = self.filename {
            infer_format_from_filename(fname).unwrap_or(self.export_type)
        } else {
            self.export_type
        };

        let area = if let Some(rect) = self.custom_area {
            ActionExportArea::Custom(rect)
        } else if self.area_drawing {
            ActionExportArea::Drawing
        } else {
            ActionExportArea::Page
        };

        ExportRequest {
            filename: self.filename.clone(),
            format,
            area,
            dpi: self.dpi,
            width: self.width,
            height: self.height,
            export_id: self.export_id.clone(),
            export_id_only: self.export_id_only,
            background: self.background,
            text_to_path: self.text_to_path,
        }
    }
}

fn infer_format_from_filename(path: &str) -> Option<ExportFormat> {
    let lower = path.trim().to_ascii_lowercase();
    if lower.ends_with(".png") {
        Some(ExportFormat::Png)
    } else if lower.ends_with(".pdf") {
        Some(ExportFormat::Pdf)
    } else if lower.ends_with(".svg") {
        Some(ExportFormat::Svg)
    } else {
        None
    }
}

/// Transactional SVG editing session supporting undo/redo, named checkpoints, selection state,
/// and Inkscape export configuration.
#[derive(Clone, Debug)]
pub struct Session {
    doc: Document,
    selection: Vec<String>,
    undo_stack: Vec<Document>,
    redo_stack: Vec<Document>,
    checkpoints: BTreeMap<String, Document>,
    pub export_config: ExportConfig,
}

impl Session {
    /// Creates a new session wrapping `doc`.
    pub fn new(doc: Document) -> Self {
        Self {
            doc,
            selection: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            checkpoints: BTreeMap::new(),
            export_config: ExportConfig::default(),
        }
    }

    /// Parses an SVG string and creates a new session.
    pub fn from_svg(svg_str: &str) -> Result<Self, String> {
        let doc = Document::parse(svg_str)?;
        Ok(Self::new(doc))
    }

    /// Returns an immutable reference to the active [`Document`].
    pub fn document(&self) -> &Document {
        &self.doc
    }

    /// Returns a mutable reference to the active [`Document`].
    pub fn document_mut(&mut self) -> &mut Document {
        &mut self.doc
    }

    /// Pushes a snapshot of the current document onto the undo stack and clears the redo stack.
    pub fn snapshot_for_undo(&mut self) {
        self.undo_stack.push(self.doc.clone());
        self.redo_stack.clear();
    }

    /// Pushes an explicit prior [`Document`] onto the undo stack and clears the redo stack.
    pub fn push_undo_snapshot(&mut self, prior: Document) {
        self.undo_stack.push(prior);
        self.redo_stack.clear();
    }

    /// Reverts to the most recent undo snapshot. Returns `false` if the undo stack is empty.
    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        let current = std::mem::replace(&mut self.doc, prev);
        self.redo_stack.push(current);
        self.prune_selection();
        true
    }

    /// Re-applies the most recently undone snapshot. Returns `false` if the redo stack is empty.
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        let current = std::mem::replace(&mut self.doc, next);
        self.undo_stack.push(current);
        self.prune_selection();
        true
    }

    /// Saves a named checkpoint of the current document.
    pub fn checkpoint(&mut self, name: &str) {
        self.checkpoints.insert(name.to_string(), self.doc.clone());
    }

    /// Restores the document from a previously saved named checkpoint.
    pub fn rollback(&mut self, name: &str) -> Result<(), String> {
        let Some(saved) = self.checkpoints.get(name).cloned() else {
            return Err(format!("checkpoint '{name}' not found"));
        };
        self.snapshot_for_undo();
        self.doc = saved;
        self.prune_selection();
        Ok(())
    }

    /// Resets the session to a fresh blank `w x h` canvas, clearing selection and history.
    pub fn reset(&mut self, w: f64, h: f64) {
        self.doc = Document::new(w, h);
        self.selection.clear();
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.checkpoints.clear();
        self.export_config = ExportConfig::default();
    }

    /// Returns the ordered list of currently selected element IDs.
    pub fn selection(&self) -> &[String] {
        &self.selection
    }

    /// Replaces the current selection with `ids`.
    pub fn set_selection(&mut self, ids: Vec<String>) {
        self.selection = ids;
    }

    /// Returns a reference to the active [`ExportConfig`].
    pub fn export_config(&self) -> &ExportConfig {
        &self.export_config
    }

    /// Returns a mutable reference to the active [`ExportConfig`].
    pub fn export_config_mut(&mut self) -> &mut ExportConfig {
        &mut self.export_config
    }

    /// Returns the number of available undo snapshots.
    pub fn undo_depth(&self) -> usize {
        self.undo_stack.len()
    }

    /// Returns the number of available redo snapshots.
    pub fn redo_depth(&self) -> usize {
        self.redo_stack.len()
    }

    /// Returns the map of saved named checkpoints.
    pub fn checkpoints(&self) -> &BTreeMap<String, Document> {
        &self.checkpoints
    }

    /// Restores document and selection directly without pushing an undo entry (used for strict rollback).
    pub fn restore_raw(&mut self, doc: Document, selection: Vec<String>) {
        self.doc = doc;
        self.selection = selection;
    }

    /// Removes any selected IDs that no longer exist in the current document.
    pub(crate) fn prune_selection(&mut self) {
        self.selection
            .retain(|id| self.doc.find_by_id(id).is_some());
    }
}
