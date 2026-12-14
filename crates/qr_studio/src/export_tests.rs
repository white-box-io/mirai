use crate::batch::apply_batch;
use crate::document::{Document, Frame, default_text_kind};
use crate::export::{export_pdf, export_png};
use crate::templates::builtin;

#[test]
fn pdf_starts_with_the_pdf_header() {
    let mut document = Document::starter();
    document.add_layer(default_text_kind("Hello"), Frame::new(10.0, 10.0, 100.0, 20.0));
    let bytes = export_pdf(&document).unwrap();
    assert!(bytes.starts_with(b"%PDF"));
    assert!(bytes.len() > 1000);
}

#[test]
fn batch_pdf_has_one_page_object_per_sheet() {
    let mut document = Document::starter();
    let links: Vec<String> = (1..=11).map(|index| format!("https://x.io/{index}")).collect();
    apply_batch(&mut document, &links.join("\n"));
    let bytes = export_pdf(&document).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/Count 2"));
}

#[test]
fn png_is_a_300_dpi_a4_page() {
    let bytes = export_png(&Document::starter(), 0).unwrap();
    assert_eq!(&bytes[1..4], b"PNG");
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    assert_eq!((width, height), (2481, 3508));
}

/// Writes every built-in template to the folder in QR_STUDIO_SAMPLE_DIR, to look at by hand.
#[test]
fn sample_export_to_a_folder() {
    let Ok(folder) = std::env::var("QR_STUDIO_SAMPLE_DIR") else { return };
    std::fs::create_dir_all(&folder).unwrap();
    for template in builtin() {
        let pdf = export_pdf(&template.document).unwrap();
        let png = export_png(&template.document, 0).unwrap();
        std::fs::write(format!("{folder}/{}.pdf", template.id), pdf).unwrap();
        std::fs::write(format!("{folder}/{}.png", template.id), png).unwrap();
    }
}
