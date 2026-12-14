//! Document to SVG. The preview and both exports all use this, so what you see is what prints.

mod background;
mod image;
mod marks;
mod qr;
mod shape;
mod text;
pub mod xml;

use crate::bounds::layer_frame;
use crate::content::QrContent;
use crate::document::{Document, Layer, LayerKind, Layout, STICKER_MARGIN_MM};
use xml::number;

pub use marks::{BLEED_MM, MARK_MARGIN_MM};

pub struct Rendered {
    pub svg: String,
    pub width_mm: f32,
    pub height_mm: f32,
}

#[derive(Clone, Copy, Default)]
pub struct RenderOptions {
    pub print_marks: bool,
}

/// Number of sheets: more than one when batch links do not fit on a sheet.
pub fn page_count(document: &Document) -> usize {
    match document.layout {
        Layout::Sticker { rows, columns } if !document.batch.is_empty() => document.batch.len().div_ceil((rows * columns).max(1) as usize),
        _ => 1,
    }
}

pub fn render_page(document: &Document, page_index: usize, options: RenderOptions) -> Rendered {
    let (width, height) = document.page.dimensions_mm();
    let margin = if options.print_marks { MARK_MARGIN_MM } else { 0.0 };
    let (full_width, full_height) = (width + 2.0 * margin, height + 2.0 * margin);
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}mm\" height=\"{}mm\" viewBox=\"{} {} {} {}\">",
        number(full_width),
        number(full_height),
        number(-margin),
        number(-margin),
        number(full_width),
        number(full_height)
    );
    svg.push_str(&format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#FFFFFF\"/>", number(-margin), number(-margin), number(full_width), number(full_height)));
    if options.print_marks && document.layout == Layout::Single {
        svg.push_str(&format!("<g transform=\"translate({0} {0})\">{1}</g>", number(-BLEED_MM), background::background_element(&document.background, width + 2.0 * BLEED_MM, height + 2.0 * BLEED_MM, "bleed")));
    }
    svg.push_str(&paper_body(document, page_index, width, height));
    if options.print_marks {
        svg.push_str(&marks::crop_marks(width, height));
    }
    svg.push_str("</svg>");
    Rendered { svg, width_mm: full_width, height_mm: full_height }
}

fn paper_body(document: &Document, page_index: usize, width: f32, height: f32) -> String {
    match document.layout {
        Layout::Single => design_group(document, "p", None),
        Layout::TableTent => tent_body(document, width, height),
        Layout::Sticker { rows, columns } => sticker_body(document, page_index, rows.max(1), columns.max(1)),
    }
}

fn tent_body(document: &Document, width: f32, height: f32) -> String {
    let bottom = format!("<g transform=\"translate(0 {})\">{}</g>", number(height / 2.0), design_group(document, "tb", None));
    let top = format!("<g transform=\"rotate(180 {} {})\">{}</g>", number(width / 2.0), number(height / 4.0), design_group(document, "tt", None));
    let fold = format!("<line x1=\"0\" y1=\"{0}\" x2=\"{1}\" y2=\"{0}\" stroke=\"#9CA3AF\" stroke-width=\"0.2\" stroke-dasharray=\"2 1.5\"/>", number(height / 2.0), number(width));
    format!("{top}{bottom}{fold}")
}

fn sticker_body(document: &Document, page_index: usize, rows: u32, columns: u32) -> String {
    let (cell_width, cell_height) = document.design_size();
    let per_page = (rows * columns) as usize;
    let mut svg = String::new();
    for row in 0..rows {
        for column in 0..columns {
            let cell_index = page_index * per_page + (row * columns + column) as usize;
            let link = document.batch.get(cell_index);
            if !document.batch.is_empty() && link.is_none() {
                continue;
            }
            let data = link.map(|url| QrContent::Link { url: url.clone() }.build());
            let (x, y) = (STICKER_MARGIN_MM + column as f32 * cell_width, STICKER_MARGIN_MM + row as f32 * cell_height);
            svg.push_str(&format!("<g transform=\"translate({} {})\">{}</g>", number(x), number(y), design_group(document, &format!("s{row}x{column}"), data.as_deref())));
            svg.push_str(&format!(
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"#D1D5DB\" stroke-width=\"0.15\" stroke-dasharray=\"1 1\"/>",
                number(x),
                number(y),
                number(cell_width),
                number(cell_height)
            ));
        }
    }
    svg
}

/// Background and layers in design coordinates, cut off at the design area.
fn design_group(document: &Document, key: &str, qr_data: Option<&str>) -> String {
    let (width, height) = document.design_size();
    let mut svg = format!("<clipPath id=\"clip{key}\"><rect width=\"{}\" height=\"{}\"/></clipPath><g clip-path=\"url(#clip{key})\">", number(width), number(height));
    svg.push_str(&background::background_element(&document.background, width, height, key));
    for layer in document.layers.iter().filter(|layer| !layer.hidden) {
        svg.push_str(&layer_element(layer, key, qr_data));
    }
    svg.push_str("</g>");
    svg
}

fn layer_element(layer: &Layer, key: &str, qr_data: Option<&str>) -> String {
    let frame = layer_frame(layer);
    match &layer.kind {
        LayerKind::Text(text) => text::text_element(text, frame),
        LayerKind::Image(picture) => image::image_element(&picture.path, frame, picture.fit, picture.opacity),
        LayerKind::Shape(shape) => shape::shape_element(shape, frame),
        LayerKind::Qr(code) => {
            let data = qr_data.map(str::to_string).unwrap_or_else(|| code.content.build());
            qr::qr_element(code, &data, frame, &format!("{key}l{}", layer.id))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Layout, default_shape_kind, default_text_kind, Frame, ShapeKind};

    #[test]
    fn single_page_has_expected_elements() {
        let mut document = Document::starter();
        document.add_layer(default_text_kind("Scan me <&>"), Frame::new(10.0, 10.0, 100.0, 20.0));
        document.add_layer(default_shape_kind(ShapeKind::Circle), Frame::new(10.0, 200.0, 30.0, 30.0));
        let svg = render_page(&document, 0, RenderOptions::default()).svg;
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains("width=\"210mm\""));
        assert!(svg.contains("<path"));
        assert!(svg.contains("Scan me &lt;&amp;&gt;"));
        assert!(svg.contains("<ellipse"));
    }

    #[test]
    fn hidden_layers_are_not_drawn() {
        let mut document = Document::default();
        let id = document.add_layer(default_text_kind("secret"), Frame::new(0.0, 0.0, 50.0, 10.0));
        document.layer_mut(id).unwrap().hidden = true;
        assert!(!render_page(&document, 0, RenderOptions::default()).svg.contains("secret"));
    }

    #[test]
    fn print_marks_add_margin_and_lines() {
        let document = Document::starter();
        let plain = render_page(&document, 0, RenderOptions::default());
        let marked = render_page(&document, 0, RenderOptions { print_marks: true });
        assert!((marked.width_mm - plain.width_mm - 2.0 * MARK_MARGIN_MM).abs() < 0.01);
        assert!(marked.svg.matches("<line").count() >= 8);
    }

    #[test]
    fn tent_rotates_the_top_half() {
        let mut document = Document::starter();
        document.layout = Layout::TableTent;
        assert!(render_page(&document, 0, RenderOptions::default()).svg.contains("rotate(180"));
    }

    #[test]
    fn batch_fills_cells_and_pages() {
        let mut document = Document::starter();
        document.layout = Layout::Sticker { rows: 4, columns: 2 };
        document.batch = (1..=11).map(|index| format!("https://x.io/{index}")).collect();
        assert_eq!(page_count(&document), 2);
        let first = render_page(&document, 0, RenderOptions::default()).svg;
        let second = render_page(&document, 1, RenderOptions::default()).svg;
        assert_eq!(first.matches("<clipPath").count(), 8);
        assert_eq!(second.matches("<clipPath").count(), 3);
    }
}
