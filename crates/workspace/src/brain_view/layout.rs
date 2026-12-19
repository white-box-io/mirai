//! The Brain tab's pure parts: grouping the brain's file list into the boxes of one folder, the
//! squarified treemap that places them, the links between those boxes and the force layout of the
//! graph. Kept free of gpui so they can be tested on their own.

use std::collections::HashMap;

use project_brain::map::{MapFile, MapLink};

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
    /// The file's language, or the one with the most lines in a folder.
    pub lang: String,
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
    let mut folder_langs: Vec<Vec<(String, u64)>> = Vec::new();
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
                        folders.push(Child { name: name.to_string(), path, folder: true, files: 0, lines: 0, reads: 0, rereads: 0, edits: 0, last_time: 0, lang: String::new(), rest: false });
                        folder_langs.push(Vec::new());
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
                let langs = &mut folder_langs[index];
                match langs.iter_mut().find(|(lang, _)| *lang == file.lang) {
                    Some((_, lines)) => *lines += file.lines as u64,
                    None => langs.push((file.lang.clone(), file.lines as u64)),
                }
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
                lang: file.lang.clone(),
                rest: false,
            }),
        }
    }
    for (folder, langs) in folders.iter_mut().zip(folder_langs) {
        folder.lang = main_lang(&langs);
    }
    list.extend(folders);
    list.sort_by(|a, b| b.lines.cmp(&a.lines).then_with(|| a.name.cmp(&b.name)));
    cap(list, MAX_BOXES)
}

/// Keeps the first `max - 1` boxes and folds the others into one "N smaller items" box.
pub fn cap(mut list: Vec<Child>, max: usize) -> Vec<Child> {
    if max > 1 && list.len() > max {
        let small = list.split_off(max - 1);
        let mut rest = Child { name: format!("{} smaller items", small.len()), path: String::new(), folder: false, files: 0, lines: 0, reads: 0, rereads: 0, edits: 0, last_time: 0, lang: String::new(), rest: true };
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

/// The language with the most lines; "other" only wins when nothing else is there.
fn main_lang(langs: &[(String, u64)]) -> String {
    let known = langs.iter().filter(|(lang, _)| lang != "other").max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)));
    known.or_else(|| langs.first()).map_or_else(|| "other".to_string(), |(lang, _)| lang.clone())
}

/// The languages under `prefix` with their lines, most first, for the legend.
pub fn kinds(files: &[MapFile], prefix: &str) -> Vec<(String, u64)> {
    let mut kinds: Vec<(String, u64)> = Vec::new();
    for file in files.iter().filter(|file| file.path.starts_with(prefix)) {
        match kinds.iter_mut().find(|(lang, _)| *lang == file.lang) {
            Some((_, lines)) => *lines += file.lines as u64,
            None => kinds.push((file.lang.clone(), file.lines as u64)),
        }
    }
    kinds.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    kinds
}

/// One line of the graph between two boxes of the shown folder, summing the file links under them.
#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    pub a: usize,
    pub b: usize,
    /// File imports, or package dependencies, from one box into the other, either way.
    pub uses: u32,
    /// Weight of "changed in the same commits" between them.
    pub together: f64,
}

impl Edge {
    /// How strongly the two boxes pull together in the layout.
    pub fn strength(&self) -> f32 {
        (1. + (self.uses as f32 + self.together as f32 * 0.5).ln_1p()).min(4.)
    }
}

/// The links between `children` (boxes of the folder `prefix`): each file link counts for the two boxes
/// that hold its ends. Links inside one box, or to files outside the folder, are left out.
pub fn edges(children: &[Child], links: &[MapLink], prefix: &str) -> Vec<Edge> {
    let index: HashMap<&str, usize> = children.iter().enumerate().filter(|(_, child)| !child.rest).map(|(at, child)| (child.path.as_str(), at)).collect();
    let owner = |path: &str| -> Option<usize> {
        let rest = path.strip_prefix(prefix)?;
        if rest.is_empty() {
            return None;
        }
        match rest.split_once('/') {
            Some((name, _)) => index.get(format!("{prefix}{name}/").as_str()).copied(),
            None => index.get(path).copied(),
        }
    };
    let mut sums: HashMap<(usize, usize), (u32, f64)> = HashMap::new();
    for link in links {
        let (Some(a), Some(b)) = (owner(&link.src), owner(&link.dst)) else { continue };
        if a == b {
            continue;
        }
        let entry = sums.entry((a.min(b), a.max(b))).or_insert((0, 0.));
        if link.kind == "changes_with" {
            entry.1 += link.weight;
        } else {
            entry.0 += 1;
        }
    }
    let mut list: Vec<Edge> = sums.into_iter().map(|((a, b), (uses, together))| Edge { a, b, uses, together }).collect();
    list.sort_by(|x, y| (x.a, x.b).cmp(&(y.a, y.b)));
    list
}

/// Force-directed layout (Fruchterman-Reingold) of `radii.len()` round nodes inside `area`: linked nodes
/// pull together, all push apart and keep clear of each other. Same input, same picture.
pub fn force_layout(radii: &[f32], edges: &[Edge], area: Rect, iterations: usize) -> Vec<(f32, f32)> {
    let count = radii.len();
    let (center_x, center_y) = (area.x + area.w / 2., area.y + area.h / 2.);
    if count == 0 {
        return Vec::new();
    }
    if count == 1 || area.w <= 0. || area.h <= 0. {
        return vec![(center_x, center_y); count];
    }
    let ideal = (area.w * area.h / count as f32).sqrt() * 0.7;
    let mut position: Vec<(f32, f32)> = (0..count)
        .map(|at| {
            let radius = ideal * 0.5 * (at as f32 + 0.5).sqrt();
            let angle = at as f32 * 2.399_963;
            (center_x + radius * angle.cos(), center_y + radius * angle.sin())
        })
        .collect();
    let mut heat = area.w.min(area.h) / 6.;
    let cooling = heat / (iterations as f32 + 1.);
    for _ in 0..iterations {
        let mut push = vec![(0f32, 0f32); count];
        for first in 0..count {
            for second in first + 1..count {
                let (dx, dy) = (position[first].0 - position[second].0, position[first].1 - position[second].1);
                let distance = (dx * dx + dy * dy).sqrt().max(0.01);
                let clear = radii[first] + radii[second] + 14.;
                let mut force = ideal * ideal / distance;
                if distance < clear {
                    force += (clear - distance) * 3.;
                }
                let (ux, uy) = (dx / distance, dy / distance);
                push[first].0 += ux * force;
                push[first].1 += uy * force;
                push[second].0 -= ux * force;
                push[second].1 -= uy * force;
            }
        }
        for edge in edges {
            if edge.a >= count || edge.b >= count || edge.a == edge.b {
                continue;
            }
            let (dx, dy) = (position[edge.a].0 - position[edge.b].0, position[edge.a].1 - position[edge.b].1);
            let distance = (dx * dx + dy * dy).sqrt().max(0.01);
            let force = distance * distance / ideal * edge.strength() * 0.5;
            let (ux, uy) = (dx / distance, dy / distance);
            push[edge.a].0 -= ux * force;
            push[edge.a].1 -= uy * force;
            push[edge.b].0 += ux * force;
            push[edge.b].1 += uy * force;
        }
        for at in 0..count {
            push[at].0 += (center_x - position[at].0) * 0.06 * ideal / 40.;
            push[at].1 += (center_y - position[at].1) * 0.06 * ideal / 40.;
            let length = (push[at].0 * push[at].0 + push[at].1 * push[at].1).sqrt().max(0.01);
            let step = length.min(heat);
            let margin = radii[at] + 4.;
            position[at].0 = (position[at].0 + push[at].0 / length * step).clamp(area.x + margin, (area.x + area.w - margin).max(area.x + margin));
            position[at].1 = (position[at].1 + push[at].1 / length * step).clamp(area.y + margin, (area.y + area.h - margin).max(area.y + margin));
        }
        heat = (heat - cooling).max(0.5);
    }
    position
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
        MapFile { path: path.into(), lang: if path.ends_with(".md") { "markdown".into() } else { "rust".into() }, lines, purpose: String::new(), has_notes: false, reads, rereads: 0, edits, last_time: if reads + edits > 0 { 5 } else { 0 }, last_agent: String::new() }
    }

    fn link(src: &str, dst: &str, kind: &str) -> MapLink {
        MapLink { src: src.into(), dst: dst.into(), kind: kind.into(), weight: 1. }
    }

    #[test]
    fn folders_take_their_main_language_and_the_legend_counts_lines() {
        let files = vec![file("docs/a.md", 500, 0, 0), file("docs/b.rs", 100, 0, 0), file("src/lib.rs", 300, 0, 0)];
        let top = children(&files, "");
        assert_eq!(top.iter().map(|child| (child.name.as_str(), child.lang.as_str())).collect::<Vec<_>>(), [("docs", "markdown"), ("src", "rust")]);
        assert_eq!(kinds(&files, ""), [("markdown".to_string(), 500), ("rust".to_string(), 400)]);
        assert_eq!(kinds(&files, "src/"), [("rust".to_string(), 300)]);
    }

    #[test]
    fn edges_join_the_boxes_that_hold_each_end() {
        let files = vec![file("crates/a/lib.rs", 300, 0, 0), file("crates/a/x.rs", 100, 0, 0), file("crates/b/lib.rs", 200, 0, 0), file("main.rs", 50, 0, 0)];
        let top = children(&files, "");
        let links = vec![link("crates/a/x.rs", "crates/a/lib.rs", "imports"), link("main.rs", "crates/a/lib.rs", "imports")];
        let list = edges(&top, &links, "");
        assert_eq!(list.len(), 1, "a link inside crates/ is not drawn at the top");
        let inner = children(&files, "crates/");
        let links = vec![link("crates/a/x.rs", "crates/b/lib.rs", "imports"), link("crates/b/lib.rs", "crates/a/lib.rs", "imports"), link("crates/a/lib.rs", "crates/b/lib.rs", "changes_with")];
        let list = edges(&inner, &links, "crates/");
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].uses, list[0].together), (2, 1.));
        assert!(list[0].strength() > 1.);
        let packages = vec![link("crates/a/", "crates/b/", "depends_on"), link("crates/b/", "crates/", "depends_on")];
        let list = edges(&inner, &packages, "crates/");
        assert_eq!(list.len(), 1, "a package's folder counts as its box; the parent folder is no box");
        assert_eq!(list[0].uses, 1);
    }

    #[test]
    fn the_force_layout_stays_inside_and_pulls_linked_nodes_closer() {
        let area = Rect { x: 0., y: 0., w: 800., h: 600. };
        let radii = [20., 10., 10., 10., 10., 10.];
        let edge = |a, b| Edge { a, b, uses: 5, together: 0. };
        let links = [edge(0, 1), edge(0, 2)];
        let spots = force_layout(&radii, &links, area, 250);
        assert_eq!(spots, force_layout(&radii, &links, area, 250), "same input gives the same picture");
        for (at, (x, y)) in spots.iter().enumerate() {
            assert!(*x >= radii[at] && *x <= 800. - radii[at] && *y >= radii[at] && *y <= 600. - radii[at], "{at}: {x},{y}");
        }
        let distance = |a: usize, b: usize| ((spots[a].0 - spots[b].0).powi(2) + (spots[a].1 - spots[b].1).powi(2)).sqrt();
        let linked = (distance(0, 1) + distance(0, 2)) / 2.;
        let loose = (distance(0, 3) + distance(0, 4) + distance(0, 5)) / 3.;
        assert!(linked < loose, "linked {linked} vs loose {loose}");
        for first in 0..radii.len() {
            for second in first + 1..radii.len() {
                assert!(distance(first, second) > radii[first] + radii[second], "{first} and {second} overlap");
            }
        }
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
