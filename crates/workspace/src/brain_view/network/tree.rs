//! A quadtree of node positions with each cell's centre of mass, for Barnes-Hut pushes.

use super::{CHARGE, FAR2, Node, THETA2, jitter};

pub(super) struct QuadTree {
    cells: Vec<Cell>,
}

struct Cell {
    size: f32,
    x: f32,
    y: f32,
    mass: f32,
    children: [usize; 4],
    /// Nodes held by a leaf.
    members: Vec<usize>,
}

const NONE: usize = usize::MAX;
const LEAF_SIZE: usize = 4;
const MAX_DEPTH: usize = 18;

impl QuadTree {
    pub(super) fn build(nodes: &[Node]) -> Self {
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for node in nodes {
            x0 = x0.min(node.x);
            y0 = y0.min(node.y);
            x1 = x1.max(node.x);
            y1 = y1.max(node.y);
        }
        let size = (x1 - x0).max(y1 - y0).max(1.) + 1.;
        let mut tree = QuadTree { cells: Vec::with_capacity(nodes.len() * 2) };
        let all: Vec<usize> = (0..nodes.len()).collect();
        tree.split(nodes, all, x0, y0, size, 0);
        tree
    }

    fn split(&mut self, nodes: &[Node], members: Vec<usize>, x0: f32, y0: f32, size: f32, depth: usize) -> usize {
        let mass = members.len() as f32;
        let (sx, sy) = members.iter().fold((0., 0.), |(sx, sy), &at| (sx + nodes[at].x, sy + nodes[at].y));
        let index = self.cells.len();
        self.cells.push(Cell { size, x: sx / mass.max(1.), y: sy / mass.max(1.), mass, children: [NONE; 4], members: Vec::new() });
        if members.len() <= LEAF_SIZE || depth >= MAX_DEPTH {
            self.cells[index].members = members;
            return index;
        }
        let half = size / 2.;
        let mut parts: [Vec<usize>; 4] = Default::default();
        for at in members {
            let right = usize::from(nodes[at].x >= x0 + half);
            let below = usize::from(nodes[at].y >= y0 + half);
            parts[below * 2 + right].push(at);
        }
        for (quarter, part) in parts.into_iter().enumerate() {
            if part.is_empty() {
                continue;
            }
            let (qx, qy) = (x0 + half * (quarter % 2) as f32, y0 + half * (quarter / 2) as f32);
            let child = self.split(nodes, part, qx, qy, half, depth + 1);
            self.cells[index].children[quarter] = child;
        }
        index
    }

    pub(super) fn push_on(&self, at: usize, nodes: &[Node], alpha: f32) -> (f32, f32) {
        let (x, y) = (nodes[at].x, nodes[at].y);
        let (mut px, mut py) = (0f32, 0f32);
        let mut stack = vec![0usize];
        while let Some(index) = stack.pop() {
            let cell = &self.cells[index];
            if cell.mass == 0. {
                continue;
            }
            let (dx, dy) = (cell.x - x, cell.y - y);
            let distance2 = dx * dx + dy * dy;
            let leaf = cell.children.iter().all(|child| *child == NONE);
            if !leaf && cell.size * cell.size / distance2.max(0.0001) < THETA2 {
                if distance2 < FAR2 {
                    let weight = CHARGE * cell.mass * alpha / distance2.max(1.);
                    px += dx * weight;
                    py += dy * weight;
                }
                continue;
            }
            if leaf {
                for &other in &cell.members {
                    if other == at {
                        continue;
                    }
                    let (mut dx, mut dy) = (nodes[other].x - x, nodes[other].y - y);
                    let mut distance2 = dx * dx + dy * dy;
                    if distance2 < 0.0001 {
                        let (jx, jy) = jitter(&nodes[other].seed.key);
                        dx = jx * 0.5;
                        dy = jy * 0.5;
                        distance2 = dx * dx + dy * dy;
                    }
                    if distance2 < FAR2 {
                        let weight = CHARGE * alpha / distance2.max(1.);
                        px += dx * weight;
                        py += dy * weight;
                    }
                }
                continue;
            }
            stack.extend(cell.children.iter().copied().filter(|child| *child != NONE));
        }
        (px, py)
    }
}
