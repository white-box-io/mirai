//! The Brain tab's pure parts: grouping the brain's file list into the boxes of one folder, and the
//! squarified treemap that places them. Kept free of gpui so they can be tested on their own.

use project_brain::map::MapFile;

/// Folders with more children than this show the biggest ones and one box for the rest.
pub const MAX_BOXES: usize = 400;

#[derive(Debug, Clone, PartialEq)]
pub struct Child {
    pub name: String,
    /// The folder's prefix with a trailing slash, or the file's path.
    pub path: String,
    pub folder: bool,
    pub files: usize,
    pub lines: u64,
    pub reads: u32,
    pub rereads: u32,
    pub edits: u32,
    pub last_time: i64,
    /// The box that stands for the smallest children of a crowded folder.
    pub rest: bool,
}

impl Child {
    /// Edits count double: a change matters more than a look.
    pub fn activity(&self) -> u32 {
        self.reads + self.rereads + self.edits * 2
    }

    pub fn weight(&self) -> f64 {
        self.lines.max(1) as f64
    }
}

/// The children of the folder `prefix` ("" for the project, else ending in '/'), biggest first.
pub fn children(files: &[MapFile], prefix: &str) -> Vec<Child> {
    let mut folders: Vec<Child> = Vec::new();
    let mut list: Vec<Child> = Vec::new();
    for file in files {
        let Some(rest) = file.path.strip_prefix(prefix) else { continue };
        if rest.is_empty() {
            continue;
        }
        match rest.split_once('/') {
            Some((name, _)) => {
                let path = format!("{prefix}{name}/");
                let index = match folders.iter().position(|folder| folder.path == path) {
                    Some(index) => index,
                    None => {
                        folders.push(Child { name: name.to_string(), path, folder: true, files: 0, lines: 0, reads: 0, rereads: 0, edits: 0, last_time: 0, rest: false });
                        folders.len() - 1
                    }
                };
                let folder = &mut folders[index];
                folder.files += 1;
                folder.lines += file.lines as u64;
                folder.reads += file.reads;
                folder.rereads += file.rereads;
                folder.edits += file.edits;
                folder.last_time = folder.last_time.max(file.last_time);
            }
            None => list.push(Child {
                name: rest.to_string(),
                path: file.path.clone(),
                folder: false,
                files: 1,
                lines: file.lines as u64,
                reads: file.reads,
                rereads: file.rereads,
                edits: file.edits,
                last_time: file.last_time,
                rest: false,
            }),
        }
    }
    list.extend(folders);
    list.sort_by(|a, b| b.lines.cmp(&a.lines).then_with(|| a.name.cmp(&b.name)));
    if list.len() > MAX_BOXES {
        let small = list.split_off(MAX_BOXES - 1);
        let mut rest = Child { name: format!("{} smaller items", small.len()), path: String::new(), folder: false, files: 0, lines: 0, reads: 0, rereads: 0, edits: 0, last_time: 0, rest: true };
        for child in small {
            rest.files += child.files;
            rest.lines += child.lines;
            rest.reads += child.reads;
            rest.rereads += child.rereads;
            rest.edits += child.edits;
            rest.last_time = rest.last_time.max(child.last_time);
        }
        list.push(rest);
    }
    list
}

/// The folder a file lives in, as a prefix ("" at the top).
pub fn folder_of(path: &str) -> String {
    match path.rfind('/') {
        Some(end) => path[..=end].to_string(),
        None => String::new(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Squarified treemap (Bruls, Huizing, van Wijk): weights largest first give boxes close to square.
/// Returns one rectangle per weight, in the same order, filling `area`.
pub fn squarify(weights: &[f64], area: Rect) -> Vec<Rect> {
    let mut out = vec![Rect { x: area.x, y: area.y, w: 0., h: 0. }; weights.len()];
    let total: f64 = weights.iter().map(|weight| weight.max(0.)).sum();
    if weights.is_empty() || total <= 0. || area.w <= 0. || area.h <= 0. {
        return out;
    }
    let scale = area.w as f64 * area.h as f64 / total;
    let sizes: Vec<f64> = weights.iter().map(|weight| weight.max(0.) * scale).collect();
    let mut rect = area;
    let mut start = 0;
    while start < sizes.len() {
        let side = rect.w.min(rect.h) as f64;
        let mut end = start + 1;
        let mut best = worst(&sizes[start..end], side);
        while end < sizes.len() {
            let next = worst(&sizes[start..=end], side);
            if next > best {
                break;
            }
            best = next;
            end += 1;
        }
        let row: f64 = sizes[start..end].iter().sum();
        if rect.w >= rect.h {
            let width = if rect.h > 0. { (row / rect.h as f64) as f32 } else { 0. };
            let mut y = rect.y;
            for index in start..end {
                let height = if width > 0. { (sizes[index] / width as f64) as f32 } else { 0. };
                out[index] = Rect { x: rect.x, y, w: width, h: height };
                y += height;
            }
            rect.x += width;
            rect.w = (rect.w - width).max(0.);
        } else {
            let height = if rect.w > 0. { (row / rect.w as f64) as f32 } else { 0. };
            let mut x = rect.x;
            for index in start..end {
                let width = if height > 0. { (sizes[index] / height as f64) as f32 } else { 0. };
                out[index] = Rect { x, y: rect.y, w: width, h: height };
                x += width;
            }
            rect.y += height;
            rect.h = (rect.h - height).max(0.);
        }
        start = end;
    }
    out
}

/// The worst aspect ratio in a row laid along a side of length `side`.
fn worst(row: &[f64], side: f64) -> f64 {
    let sum: f64 = row.iter().sum();
    if sum <= 0. || side <= 0. {
        return f64::INFINITY;
    }
    let max = row.iter().copied().fold(0., f64::max);
    let min = row.iter().copied().fold(f64::INFINITY, f64::min).max(f64::MIN_POSITIVE);
    let (side2, sum2) = (side * side, sum * sum);
    (side2 * max / sum2).max(sum2 / (side2 * min))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, lines: u32, reads: u32, edits: u32) -> MapFile {
        MapFile { path: path.into(), lang: "rust".into(), lines, purpose: String::new(), has_notes: false, reads, rereads: 0, edits, last_time: if reads + edits > 0 { 5 } else { 0 }, last_agent: String::new() }
    }

    #[test]
    fn a_folder_groups_its_files_and_sums_them() {
        let files = vec![file("Cargo.toml", 40, 0, 0), file("crates/a/src/lib.rs", 300, 2, 1), file("crates/b/lib.rs", 100, 0, 0), file("README.md", 60, 1, 0)];
        let top = children(&files, "");
        assert_eq!(top.iter().map(|child| child.name.as_str()).collect::<Vec<_>>(), ["crates", "README.md", "Cargo.toml"]);
        assert_eq!((top[0].folder, top[0].files, top[0].lines, top[0].reads, top[0].edits, top[0].path.as_str()), (true, 2, 400, 2, 1, "crates/"));
        assert_eq!(top[0].activity(), 4);
        let inner = children(&files, "crates/");
        assert_eq!(inner.iter().map(|child| child.path.as_str()).collect::<Vec<_>>(), ["crates/a/", "crates/b/"]);
        assert_eq!(folder_of("crates/a/src/lib.rs"), "crates/a/src/");
        assert_eq!(folder_of("README.md"), "");
    }

    #[test]
    fn a_crowded_folder_keeps_the_biggest_and_one_box_for_the_rest() {
        let files: Vec<MapFile> = (0..MAX_BOXES + 10).map(|index| file(&format!("f{index:04}.rs"), index as u32 + 1, 0, 0)).collect();
        let list = children(&files, "");
        assert_eq!(list.len(), MAX_BOXES);
        let rest = list.last().unwrap();
        assert!(rest.rest);
        assert_eq!(rest.files, 11);
    }

    #[test]
    fn the_treemap_fills_the_area_in_order_and_stays_inside() {
        let area = Rect { x: 0., y: 0., w: 600., h: 400. };
        let weights = [500., 300., 200., 100., 50., 25., 10., 5.];
        let boxes = squarify(&weights, area);
        assert_eq!(boxes.len(), weights.len());
        let total: f32 = boxes.iter().map(|rect| rect.w * rect.h).sum();
        assert!((total - 240_000.).abs() < 1.);
        let sum: f64 = weights.iter().sum();
        for (rect, weight) in boxes.iter().zip(weights) {
            assert!(rect.x >= -0.01 && rect.y >= -0.01 && rect.x + rect.w <= 600.01 && rect.y + rect.h <= 400.01, "{rect:?}");
            let expected = (weight / sum * 240_000.) as f32;
            assert!((rect.w * rect.h - expected).abs() < 1., "{rect:?} {expected}");
        }
    }

    #[test]
    fn equal_weights_come_out_near_square() {
        let boxes = squarify(&[1.; 16], Rect { x: 0., y: 0., w: 400., h: 400. });
        for rect in boxes {
            let ratio = rect.w.max(rect.h) / rect.w.min(rect.h);
            assert!(ratio < 2., "{rect:?}");
        }
    }

    #[test]
    fn nothing_to_lay_out_gives_empty_boxes() {
        assert!(squarify(&[], Rect { x: 0., y: 0., w: 10., h: 10. }).is_empty());
        let zero = squarify(&[1., 2.], Rect { x: 0., y: 0., w: 0., h: 10. });
        assert!(zero.iter().all(|rect| rect.w == 0. && rect.h == 0.));
    }
}
