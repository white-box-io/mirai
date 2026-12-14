//! Pixel difference of two screenshots (`browser_compare`): percentage, largest differing regions, diff picture.

use image::{ImageFormat, Rgba, RgbaImage};
use serde_json::{Value, json};

const CHANNEL_TOLERANCE: u32 = 24;
const CELL_SIZE: u32 = 32;
const MAX_REGIONS: usize = 5;
const CHANGED_RED: Rgba<u8> = Rgba([255, 0, 0, 255]);

pub struct Region {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub changed_pixels: u64,
}

pub struct DiffReport {
    pub width: u32,
    pub height: u32,
    pub changed_pixels: u64,
    pub percent: f64,
    pub regions: Vec<Region>,
    pub diff_image: RgbaImage,
}

fn channels_differ(first: &Rgba<u8>, second: &Rgba<u8>) -> bool {
    let total: u32 = (0..4).map(|channel| u32::from(first[channel].abs_diff(second[channel]))).sum();
    total > CHANNEL_TOLERANCE
}

fn faded(pixel: &Rgba<u8>) -> Rgba<u8> {
    let lighten = |channel: u8| (u16::from(channel) / 4 + 192) as u8;
    Rgba([lighten(pixel[0]), lighten(pixel[1]), lighten(pixel[2]), 255])
}

fn is_changed(first: Option<&Rgba<u8>>, second: Option<&Rgba<u8>>) -> bool {
    match (first, second) {
        (Some(first), Some(second)) => channels_differ(first, second),
        _ => true,
    }
}

struct CellGrid {
    columns: u32,
    rows: u32,
    changed_pixels: Vec<u64>,
}

impl CellGrid {
    fn new(width: u32, height: u32) -> Self {
        let columns = width.div_ceil(CELL_SIZE);
        let rows = height.div_ceil(CELL_SIZE);
        CellGrid { columns, rows, changed_pixels: vec![0; (columns * rows) as usize] }
    }

    fn index(&self, column: u32, row: u32) -> usize {
        (row * self.columns + column) as usize
    }

    fn count_pixel(&mut self, x: u32, y: u32) {
        let index = self.index(x / CELL_SIZE, y / CELL_SIZE);
        self.changed_pixels[index] += 1;
    }

    fn regions(&self, width: u32, height: u32) -> Vec<Region> {
        let mut visited = vec![false; self.changed_pixels.len()];
        let mut regions = Vec::new();
        for row in 0..self.rows {
            for column in 0..self.columns {
                let start = self.index(column, row);
                if visited[start] || self.changed_pixels[start] == 0 {
                    continue;
                }
                regions.push(self.flood(column, row, &mut visited, width, height));
            }
        }
        regions.sort_by_key(|region| std::cmp::Reverse(region.changed_pixels));
        regions.truncate(MAX_REGIONS);
        regions
    }

    fn flood(&self, column: u32, row: u32, visited: &mut [bool], width: u32, height: u32) -> Region {
        let mut stack = vec![(column, row)];
        visited[self.index(column, row)] = true;
        let (mut min_column, mut max_column, mut min_row, mut max_row) = (column, column, row, row);
        let mut changed_pixels = 0;
        while let Some((current_column, current_row)) = stack.pop() {
            changed_pixels += self.changed_pixels[self.index(current_column, current_row)];
            min_column = min_column.min(current_column);
            max_column = max_column.max(current_column);
            min_row = min_row.min(current_row);
            max_row = max_row.max(current_row);
            for (next_column, next_row) in self.neighbours(current_column, current_row) {
                let next = self.index(next_column, next_row);
                if !visited[next] && self.changed_pixels[next] > 0 {
                    visited[next] = true;
                    stack.push((next_column, next_row));
                }
            }
        }
        let x = min_column * CELL_SIZE;
        let y = min_row * CELL_SIZE;
        Region { x, y, width: ((max_column + 1) * CELL_SIZE).min(width) - x, height: ((max_row + 1) * CELL_SIZE).min(height) - y, changed_pixels }
    }

    fn neighbours(&self, column: u32, row: u32) -> Vec<(u32, u32)> {
        let mut found = Vec::with_capacity(4);
        if column > 0 {
            found.push((column - 1, row));
        }
        if row > 0 {
            found.push((column, row - 1));
        }
        if column + 1 < self.columns {
            found.push((column + 1, row));
        }
        if row + 1 < self.rows {
            found.push((column, row + 1));
        }
        found
    }
}

/// Compares two images on the larger canvas; pixels missing from the smaller image count as changed.
pub fn diff_images(first: &RgbaImage, second: &RgbaImage) -> DiffReport {
    let width = first.width().max(second.width());
    let height = first.height().max(second.height());
    let mut diff_image = RgbaImage::from_pixel(width, height, Rgba([255, 255, 255, 255]));
    let mut grid = CellGrid::new(width, height);
    let mut changed_pixels = 0u64;
    for y in 0..height {
        for x in 0..width {
            let first_pixel = (x < first.width() && y < first.height()).then(|| first.get_pixel(x, y));
            let second_pixel = (x < second.width() && y < second.height()).then(|| second.get_pixel(x, y));
            if is_changed(first_pixel, second_pixel) {
                changed_pixels += 1;
                grid.count_pixel(x, y);
                diff_image.put_pixel(x, y, CHANGED_RED);
            } else if let Some(pixel) = first_pixel {
                diff_image.put_pixel(x, y, faded(pixel));
            }
        }
    }
    let total = u64::from(width) * u64::from(height);
    let percent = if total == 0 { 0.0 } else { changed_pixels as f64 * 100.0 / total as f64 };
    DiffReport { width, height, changed_pixels, percent, regions: grid.regions(width, height), diff_image }
}

fn decode(png: &[u8]) -> Result<RgbaImage, String> {
    image::load_from_memory(png).map(|loaded| loaded.to_rgba8()).map_err(|error| format!("cannot read the screenshot: {error}"))
}

pub fn encode_png(picture: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    picture.write_to(&mut std::io::Cursor::new(&mut bytes), ImageFormat::Png).map_err(|error| format!("cannot encode the diff picture: {error}"))?;
    Ok(bytes)
}

pub fn diff_pngs(first: &[u8], second: &[u8]) -> Result<DiffReport, String> {
    Ok(diff_images(&decode(first)?, &decode(second)?))
}

pub fn regions_json(report: &DiffReport) -> Vec<Value> {
    report.regions.iter().map(|region| json!({ "x": region.x, "y": region.y, "width": region.width, "height": region.height, "changed_pixels": region.changed_pixels })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn white(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_pixel(width, height, Rgba([255, 255, 255, 255]))
    }

    #[::core::prelude::v1::test]
    fn identical_images_have_no_difference() {
        let report = diff_images(&white(100, 80), &white(100, 80));
        assert_eq!(report.changed_pixels, 0);
        assert!(report.regions.is_empty());
    }

    #[::core::prelude::v1::test]
    fn finds_a_changed_block_and_its_box() {
        let first = white(200, 200);
        let mut second = white(200, 200);
        for y in 70..90 {
            for x in 40..80 {
                second.put_pixel(x, y, Rgba([0, 0, 0, 255]));
            }
        }
        let report = diff_images(&first, &second);
        assert_eq!(report.changed_pixels, 800);
        assert!((report.percent - 2.0).abs() < 1e-9);
        assert_eq!(report.regions.len(), 1);
        let region = &report.regions[0];
        assert!(region.x <= 40 && region.x + region.width >= 80);
        assert!(region.y <= 70 && region.y + region.height >= 90);
        assert_eq!(report.diff_image.get_pixel(50, 80), &CHANGED_RED);
    }

    #[::core::prelude::v1::test]
    fn size_difference_counts_as_changed() {
        let report = diff_images(&white(10, 10), &white(10, 20));
        assert_eq!(report.changed_pixels, 100);
        assert_eq!(report.height, 20);
    }

    #[::core::prelude::v1::test]
    fn small_colour_noise_is_ignored() {
        let mut second = white(10, 10);
        second.put_pixel(3, 3, Rgba([250, 250, 250, 255]));
        assert_eq!(diff_images(&white(10, 10), &second).changed_pixels, 0);
    }

    #[::core::prelude::v1::test]
    fn diff_picture_round_trips_as_png() {
        let report = diff_images(&white(8, 8), &white(8, 8));
        let png = encode_png(&report.diff_image).unwrap_or_default();
        assert_eq!(decode(&png).map(|picture| picture.width()), Ok(8));
    }
}
