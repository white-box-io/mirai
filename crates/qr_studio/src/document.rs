//! The design: a page and a stack of layers, all in millimetres. Last layer is on top.

use serde::{Deserialize, Serialize};

use crate::content::QrContent;
use crate::page::Page;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Frame {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Frame {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self { x, y, width, height }
    }

    pub fn center_x(&self) -> f32 {
        self.x + self.width / 2.0
    }

    pub fn center_y(&self) -> f32 {
        self.y + self.height / 2.0
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.width && y >= self.y && y <= self.y + self.height
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Layout {
    #[default]
    Single,
    Sticker { rows: u32, columns: u32 },
    TableTent,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum FontWeight {
    #[default]
    Regular,
    Medium,
    Bold,
}

impl FontWeight {
    pub fn css(self) -> u32 {
        match self {
            FontWeight::Regular => 400,
            FontWeight::Medium => 500,
            FontWeight::Bold => 700,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct TextLayer {
    pub text: String,
    pub family: String,
    pub size_pt: f32,
    pub weight: FontWeight,
    pub align: TextAlign,
    pub colour: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum ImageFit {
    #[default]
    Cover,
    Contain,
    Stretch,
}

impl ImageFit {
    pub fn label(self) -> &'static str {
        match self {
            ImageFit::Cover => "Cover",
            ImageFit::Contain => "Contain",
            ImageFit::Stretch => "Stretch",
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ImageLayer {
    pub path: String,
    pub fit: ImageFit,
    pub opacity: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ShapeKind {
    Rectangle,
    Line,
    Circle,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ShapeLayer {
    pub kind: ShapeKind,
    /// Empty means no fill.
    pub fill: String,
    pub stroke: String,
    pub stroke_width_mm: f32,
    pub corner_radius_mm: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum QrStyle {
    #[default]
    Square,
    Rounded,
    Dots,
}

impl QrStyle {
    pub const ALL: [QrStyle; 3] = [QrStyle::Square, QrStyle::Rounded, QrStyle::Dots];

    pub fn label(self) -> &'static str {
        match self {
            QrStyle::Square => "Square",
            QrStyle::Rounded => "Rounded",
            QrStyle::Dots => "Dots",
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct QrLogo {
    pub path: String,
    /// Side of the logo as a share of the QR side, 0.1 to 0.4.
    pub scale: f32,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct QrLayer {
    pub content: QrContent,
    pub colour: String,
    /// A second colour makes a gradient from `colour` to this one.
    pub gradient_to: Option<String>,
    /// None = transparent.
    pub background: Option<String>,
    pub style: QrStyle,
    pub logo: Option<QrLogo>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum LayerKind {
    Text(TextLayer),
    Image(ImageLayer),
    Shape(ShapeLayer),
    Qr(QrLayer),
}

impl LayerKind {
    pub fn type_label(&self) -> &'static str {
        match self {
            LayerKind::Text(_) => "Text",
            LayerKind::Image(_) => "Image",
            LayerKind::Shape(_) => "Shape",
            LayerKind::Qr(_) => "QR",
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Layer {
    pub id: u64,
    pub name: String,
    pub hidden: bool,
    pub locked: bool,
    pub frame: Frame,
    pub kind: LayerKind,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Background {
    pub colour: String,
    pub gradient_to: Option<String>,
    pub image: Option<BackgroundImage>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct BackgroundImage {
    pub path: String,
    pub fit: ImageFit,
}

impl Default for Background {
    fn default() -> Self {
        Self { colour: "#FFFFFF".into(), gradient_to: None, image: None }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Document {
    pub page: Page,
    pub layout: Layout,
    pub background: Background,
    pub layers: Vec<Layer>,
    pub next_id: u64,
    /// One link per sticker when batch mode is on.
    pub batch: Vec<String>,
    pub print_marks: bool,
}

pub const STICKER_MARGIN_MM: f32 = 8.0;

impl Default for Document {
    fn default() -> Self {
        Self { page: Page::default(), layout: Layout::Single, background: Background::default(), layers: Vec::new(), next_id: 1, batch: Vec::new(), print_marks: false }
    }
}

impl Document {
    /// A starter page: one QR in the middle.
    pub fn starter() -> Self {
        let mut document = Self::default();
        let (width, height) = document.design_size();
        let side = width.min(height) * 0.5;
        document.add_layer(default_qr_kind(), Frame::new((width - side) / 2.0, (height - side) / 2.0, side, side));
        document
    }

    /// The area the layers live in: the whole page, one sticker, or one half of a table tent.
    pub fn design_size(&self) -> (f32, f32) {
        let (width, height) = self.page.dimensions_mm();
        match self.layout {
            Layout::Single => (width, height),
            Layout::Sticker { rows, columns } => ((width - 2.0 * STICKER_MARGIN_MM) / columns.max(1) as f32, (height - 2.0 * STICKER_MARGIN_MM) / rows.max(1) as f32),
            Layout::TableTent => (width, height / 2.0),
        }
    }

    /// Where the design area sits on the paper when the canvas shows it for editing.
    pub fn design_origin(&self) -> (f32, f32) {
        let (_, height) = self.page.dimensions_mm();
        match self.layout {
            Layout::Single => (0.0, 0.0),
            Layout::Sticker { .. } => (STICKER_MARGIN_MM, STICKER_MARGIN_MM),
            Layout::TableTent => (0.0, height / 2.0),
        }
    }

    pub fn add_layer(&mut self, kind: LayerKind, frame: Frame) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let name = format!("{} {}", kind.type_label(), id);
        self.layers.push(Layer { id, name, hidden: false, locked: false, frame, kind });
        id
    }

    pub fn layer(&self, id: u64) -> Option<&Layer> {
        self.layers.iter().find(|layer| layer.id == id)
    }

    pub fn layer_mut(&mut self, id: u64) -> Option<&mut Layer> {
        self.layers.iter_mut().find(|layer| layer.id == id)
    }

    pub fn remove_layer(&mut self, id: u64) {
        self.layers.retain(|layer| layer.id != id);
    }

    /// A copy 3 mm down and right, on top. Returns the new id.
    pub fn duplicate_layer(&mut self, id: u64) -> Option<u64> {
        let source = self.layer(id)?.clone();
        let new_id = self.next_id;
        self.next_id += 1;
        let mut copy = source;
        copy.id = new_id;
        copy.name = format!("{} copy", copy.name);
        copy.locked = false;
        copy.frame.x += 3.0;
        copy.frame.y += 3.0;
        self.layers.push(copy);
        Some(new_id)
    }

    /// Move a layer in the stack. Index 0 is the bottom.
    pub fn move_layer(&mut self, from: usize, to: usize) {
        if from >= self.layers.len() {
            return;
        }
        let layer = self.layers.remove(from);
        let target = to.min(self.layers.len());
        self.layers.insert(target, layer);
    }

    /// The topmost visible layer under a point, in design coordinates.
    pub fn layer_at(&self, x: f32, y: f32) -> Option<u64> {
        self.layers.iter().rev().find(|layer| !layer.hidden && crate::bounds::layer_frame(layer).contains(x, y)).map(|layer| layer.id)
    }

    pub fn first_qr_mut(&mut self) -> Option<&mut QrLayer> {
        self.layers.iter_mut().find_map(|layer| match &mut layer.kind {
            LayerKind::Qr(qr) => Some(qr),
            _ => None,
        })
    }
}

pub fn default_qr_kind() -> LayerKind {
    LayerKind::Qr(QrLayer { content: QrContent::Link { url: "https://example.com".into() }, colour: "#000000".into(), gradient_to: None, background: Some("#FFFFFF".into()), style: QrStyle::Square, logo: None })
}

pub fn default_text_kind(text: &str) -> LayerKind {
    LayerKind::Text(TextLayer { text: text.into(), family: "Segoe UI".into(), size_pt: 24.0, weight: FontWeight::Bold, align: TextAlign::Center, colour: "#111111".into() })
}

pub fn default_shape_kind(kind: ShapeKind) -> LayerKind {
    let fill = if kind == ShapeKind::Line { String::new() } else { "#E5E7EB".into() };
    LayerKind::Shape(ShapeLayer { kind, fill, stroke: "#111111".into(), stroke_width_mm: if kind == ShapeKind::Line { 0.6 } else { 0.0 }, corner_radius_mm: 0.0 })
}
