//! Preview pixels, PNG at 300 DPI and vector PDF, all from the same SVG.

use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref};
use std::collections::HashMap;

use crate::document::Document;
use crate::fonts::parse_options;
use crate::render::{RenderOptions, page_count, render_page};

pub const PNG_DPI: f32 = 300.0;
const POINTS_PER_MM: f32 = 72.0 / 25.4;

fn parse_tree(svg: &str) -> Result<usvg::Tree, String> {
    usvg::Tree::from_str(svg, &parse_options()).map_err(|error| error.to_string())
}

fn export_options(document: &Document) -> RenderOptions {
    RenderOptions { print_marks: document.print_marks }
}

fn rasterise(svg: &str, pixels_per_mm: f32) -> Result<resvg::tiny_skia::Pixmap, String> {
    let tree = parse_tree(svg)?;
    let size = tree.size();
    let scale = pixels_per_mm * 25.4 / 96.0;
    let width = (size.width() * scale).ceil().max(1.0) as u32;
    let height = (size.height() * scale).ceil().max(1.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height).ok_or("the page is too large to draw")?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Ok(pixmap)
}

/// RGBA pixels of a sheet for the canvas, `width_px` wide.
pub fn preview_rgba(document: &Document, page_index: usize, width_px: u32) -> Result<(u32, u32, Vec<u8>), String> {
    let rendered = render_page(document, page_index, RenderOptions::default());
    let pixels_per_mm = width_px as f32 / rendered.width_mm;
    let pixmap = rasterise(&rendered.svg, pixels_per_mm)?;
    Ok((pixmap.width(), pixmap.height(), pixmap.take()))
}

pub fn export_png(document: &Document, page_index: usize) -> Result<Vec<u8>, String> {
    let rendered = render_page(document, page_index, export_options(document));
    let pixmap = rasterise(&rendered.svg, PNG_DPI / 25.4)?;
    pixmap.encode_png().map_err(|error| error.to_string())
}

/// All sheets in one vector PDF.
pub fn export_pdf(document: &Document) -> Result<Vec<u8>, String> {
    let pages = page_count(document);
    let mut allocator = Ref::new(1);
    let catalog_id = allocator.bump();
    let page_tree_id = allocator.bump();
    let mut pdf = Pdf::new();
    let mut page_ids = Vec::new();
    for index in 0..pages {
        let rendered = render_page(document, index, export_options(document));
        let tree = parse_tree(&rendered.svg)?;
        let (chunk, svg_ref) = svg2pdf::to_chunk(&tree, svg2pdf::ConversionOptions::default()).map_err(|error| error.to_string())?;
        let mut renumbered = HashMap::new();
        let chunk = chunk.renumber(|old| *renumbered.entry(old).or_insert_with(|| allocator.bump()));
        let svg_id = *renumbered.get(&svg_ref).ok_or("PDF object missing")?;
        let (page_id, content_id) = (allocator.bump(), allocator.bump());
        let (width, height) = (rendered.width_mm * POINTS_PER_MM, rendered.height_mm * POINTS_PER_MM);
        let mut page = pdf.page(page_id);
        page.media_box(Rect::new(0.0, 0.0, width, height));
        page.parent(page_tree_id);
        page.contents(content_id);
        page.resources().x_objects().pair(Name(b"S1"), svg_id);
        page.finish();
        let mut content = Content::new();
        content.transform([width, 0.0, 0.0, height, 0.0, 0.0]).x_object(Name(b"S1"));
        pdf.stream(content_id, &content.finish());
        pdf.extend(&chunk);
        page_ids.push(page_id);
    }
    pdf.catalog(catalog_id).pages(page_tree_id);
    pdf.pages(page_tree_id).kids(page_ids.iter().copied()).count(page_ids.len() as i32);
    Ok(pdf.finish())
}
