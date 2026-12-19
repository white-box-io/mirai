//! The physics of the Brain tab's living graph, the same model as Obsidian's graph and d3-force: every
//! node pushes the others away (Barnes-Hut quadtree, so a thousand files stay smooth), links pull like
//! springs toward a rest length, nodes never overlap, and a gentle pull keeps the whole net near the
//! middle. A temperature (`alpha`) cools each tick, so the net settles and then costs nothing; dragging
//! a node or new data warms it again. Positions survive a data refresh, so the picture never jumps.
//! Kept free of gpui so it can be tested on its own.

use std::collections::HashMap;

/// Below this temperature the net counts as still.
const ALPHA_MIN: f32 = 0.004;
/// How much of the temperature each tick takes away (about 300 ticks from hot to still).
const ALPHA_DECAY: f32 = 0.0228;
/// Share of its speed a node keeps from one tick to the next.
const VELOCITY_KEEP: f32 = 0.58;
/// How hard every node pushes the others away (negative pushes).
const CHARGE: f32 = -70.;
/// Barnes-Hut accuracy: a far cell counts as one body when (width / distance)² is below this.
const THETA2: f32 = 0.81;
/// Pushes from further than this are left out.
const FAR2: f32 = 1800. * 1800.;
/// Pull toward the middle.
const GRAVITY: f32 = 0.035;
/// Space kept between the edges of two nodes.
const PADDING: f32 = 3.;

/// What one node stands for: a folder or a file of the brain.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeSeed {
    pub key: String,
    pub name: String,
    pub lang: String,
    pub folder: bool,
    pub lines: u64,
    pub files: usize,
    pub reads: u32,
    pub rereads: u32,
    pub edits: u32,
    pub last_time: i64,
    pub has_notes: bool,
}

impl NodeSeed {
    pub fn activity(&self) -> u32 {
        self.reads + self.rereads + self.edits * 2
    }
}

#[derive(Clone, Debug)]
pub struct Node {
    pub seed: NodeSeed,
    pub x: f32,
    pub y: f32,
    vx: f32,
    vy: f32,
    pub radius: f32,
    pub degree: u32,
    /// Held by the pointer: physics leaves it where it is.
    pub fixed: bool,
}

/// One link between two nodes, with what it is made of.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub a: usize,
    pub b: usize,
    /// Imports or package dependencies, either way.
    pub uses: f32,
    /// Changed in the same git commits.
    pub together: f32,
    /// Used in the same agent tasks: what the brain learned.
    pub learned: f32,
}

impl Link {
    pub fn weight(&self) -> f32 {
        self.uses + self.together * 0.5 + self.learned
    }
}

pub struct Network {
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
    pub alpha: f32,
    signature: u64,
}

impl Default for Network {
    fn default() -> Self {
        Self { nodes: Vec::new(), links: Vec::new(), alpha: 0., signature: 0 }
    }
}

impl Network {
    /// Takes a new set of nodes and links. Nodes seen before keep their place; new ones start beside a
    /// linked neighbour, or on a spiral. Returns true when the shape changed (not just the activity).
    pub fn set(&mut self, seeds: Vec<NodeSeed>, links: Vec<Link>, signature: u64) -> bool {
        if signature == self.signature && seeds.len() == self.nodes.len() {
            for (node, seed) in self.nodes.iter_mut().zip(seeds) {
                node.seed = seed;
            }
            return false;
        }
        let old: HashMap<String, (f32, f32, f32, f32)> = self.nodes.iter().map(|node| (node.seed.key.clone(), (node.x, node.y, node.vx, node.vy))).collect();
        let first = self.nodes.is_empty();
        let mut degree = vec![0u32; seeds.len()];
        for link in &links {
            if link.a < seeds.len() && link.b < seeds.len() && link.a != link.b {
                degree[link.a] += 1;
                degree[link.b] += 1;
            }
        }
        let mut nodes: Vec<Node> = Vec::with_capacity(seeds.len());
        let mut placed = vec![false; seeds.len()];
        for (at, seed) in seeds.into_iter().enumerate() {
            let (x, y, vx, vy) = match old.get(&seed.key) {
                Some(spot) => {
                    placed[at] = true;
                    *spot
                }
                None => {
                    let (x, y) = spiral(at);
                    (x, y, 0., 0.)
                }
            };
            let radius = radius_for(&seed, degree[at]);
            nodes.push(Node { seed, x, y, vx, vy, radius, degree: degree[at], fixed: false });
        }
        // A new node next to a linked node that already has a place, so it grows out of the net.
        for link in &links {
            for (new, anchor) in [(link.b, link.a), (link.a, link.b)] {
                if new < nodes.len() && anchor < nodes.len() && !placed[new] && placed[anchor] {
                    let (jx, jy) = jitter(&nodes[new].seed.key);
                    nodes[new].x = nodes[anchor].x + jx * 40.;
                    nodes[new].y = nodes[anchor].y + jy * 40.;
                    placed[new] = true;
                }
            }
        }
        self.nodes = nodes;
        self.links = links.into_iter().filter(|link| link.a < self.nodes.len() && link.b < self.nodes.len() && link.a != link.b).collect();
        self.signature = signature;
        self.alpha = if first { 1. } else { self.alpha.max(0.5) };
        true
    }

    pub fn moving(&self) -> bool {
        self.alpha > ALPHA_MIN
    }

    /// Warms the net so it moves again, as when a node is dragged.
    pub fn heat(&mut self, alpha: f32) {
        self.alpha = self.alpha.max(alpha);
    }

    /// Moves a held node to a point and stops it there.
    pub fn hold(&mut self, at: usize, x: f32, y: f32) {
        if let Some(node) = self.nodes.get_mut(at) {
            node.x = x;
            node.y = y;
            node.vx = 0.;
            node.vy = 0.;
            node.fixed = true;
        }
    }

    pub fn release(&mut self, at: usize) {
        if let Some(node) = self.nodes.get_mut(at) {
            node.fixed = false;
        }
    }

    /// One step of the simulation.
    pub fn tick(&mut self) {
        if self.nodes.is_empty() {
            self.alpha = 0.;
            return;
        }
        self.alpha *= 1. - ALPHA_DECAY;
        let alpha = self.alpha;
        self.pull_links(alpha);
        self.push_apart(alpha);
        self.keep_clear();
        for node in &mut self.nodes {
            if node.fixed {
                node.vx = 0.;
                node.vy = 0.;
                continue;
            }
            node.vx -= node.x * GRAVITY * alpha;
            node.vy -= node.y * GRAVITY * alpha;
            node.vx *= VELOCITY_KEEP;
            node.vy *= VELOCITY_KEEP;
            node.x += node.vx;
            node.y += node.vy;
        }
    }

    /// Springs: each link pulls its ends toward a rest length; busy nodes give way less.
    fn pull_links(&mut self, alpha: f32) {
        for at in 0..self.links.len() {
            let (a, b, weight) = (self.links[at].a, self.links[at].b, self.links[at].weight());
            let (source, target) = (&self.nodes[a], &self.nodes[b]);
            let rest = 34. + source.radius + target.radius;
            let (dx, dy) = (target.x + target.vx - source.x - source.vx, target.y + target.vy - source.y - source.vy);
            let distance = (dx * dx + dy * dy).sqrt().max(0.01);
            let fewer = source.degree.min(target.degree).max(1) as f32;
            let strength = (1. + weight.ln_1p() * 0.35).min(2.) / fewer;
            let pull = (distance - rest) / distance * alpha * strength;
            let (mx, my) = (dx * pull, dy * pull);
            let (da, db) = (source.degree.max(1) as f32, target.degree.max(1) as f32);
            let bias = da / (da + db);
            self.nodes[b].vx -= mx * bias;
            self.nodes[b].vy -= my * bias;
            self.nodes[a].vx += mx * (1. - bias);
            self.nodes[a].vy += my * (1. - bias);
        }
    }

    /// Every node pushes every other away; far groups of nodes push as one body (Barnes-Hut).
    fn push_apart(&mut self, alpha: f32) {
        let tree = QuadTree::build(&self.nodes);
        let pushes: Vec<(f32, f32)> = (0..self.nodes.len()).map(|at| tree.push_on(at, &self.nodes, alpha)).collect();
        for (node, (px, py)) in self.nodes.iter_mut().zip(pushes) {
            node.vx += px;
            node.vy += py;
        }
    }

    /// Nodes that would overlap are moved apart, checked through a grid so only neighbours are compared.
    fn keep_clear(&mut self) {
        let biggest = self.nodes.iter().map(|node| node.radius).fold(1f32, f32::max);
        let cell = (biggest * 2. + PADDING * 2.).max(8.);
        let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (at, node) in self.nodes.iter().enumerate() {
            grid.entry(((node.x / cell).floor() as i32, (node.y / cell).floor() as i32)).or_default().push(at);
        }
        for first in 0..self.nodes.len() {
            let (cx, cy) = ((self.nodes[first].x / cell).floor() as i32, (self.nodes[first].y / cell).floor() as i32);
            for gx in cx - 1..=cx + 1 {
                for gy in cy - 1..=cy + 1 {
                    let Some(members) = grid.get(&(gx, gy)) else { continue };
                    for &second in members {
                        if second <= first {
                            continue;
                        }
                        let (a, b) = (&self.nodes[first], &self.nodes[second]);
                        let reach = a.radius + b.radius + PADDING;
                        let (mut dx, mut dy) = (b.x + b.vx - a.x - a.vx, b.y + b.vy - a.y - a.vy);
                        let mut distance2 = dx * dx + dy * dy;
                        if distance2 >= reach * reach {
                            continue;
                        }
                        if distance2 < 0.0001 {
                            let (jx, jy) = jitter(&b.seed.key);
                            dx = jx;
                            dy = jy;
                            distance2 = dx * dx + dy * dy;
                        }
                        let distance = distance2.sqrt();
                        let overlap = (reach - distance) / distance * 0.5;
                        let (mx, my) = (dx * overlap, dy * overlap);
                        let (ra, rb) = (a.radius * a.radius, b.radius * b.radius);
                        let share = rb / (ra + rb);
                        self.nodes[first].vx -= mx * share;
                        self.nodes[first].vy -= my * share;
                        self.nodes[second].vx += mx * (1. - share);
                        self.nodes[second].vy += my * (1. - share);
                    }
                }
            }
        }
    }

    /// The node under a point, the nearest when several are, with `slack` extra reach.
    pub fn hit(&self, x: f32, y: f32, slack: f32) -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for (at, node) in self.nodes.iter().enumerate() {
            let distance = ((node.x - x).powi(2) + (node.y - y).powi(2)).sqrt();
            if distance <= node.radius + slack && best.is_none_or(|(_, nearest)| distance < nearest) {
                best = Some((at, distance));
            }
        }
        best.map(|(at, _)| at)
    }

    /// The box around all nodes, their size included.
    pub fn bounds(&self) -> Option<(f32, f32, f32, f32)> {
        let mut nodes = self.nodes.iter();
        let first = nodes.next()?;
        let start = (first.x - first.radius, first.y - first.radius, first.x + first.radius, first.y + first.radius);
        Some(nodes.fold(start, |(x0, y0, x1, y1), node| (x0.min(node.x - node.radius), y0.min(node.y - node.radius), x1.max(node.x + node.radius), y1.max(node.y + node.radius))))
    }

    /// The nodes linked to `at`.
    pub fn neighbours(&self, at: usize) -> Vec<usize> {
        self.links.iter().filter_map(|link| if link.a == at { Some(link.b) } else if link.b == at { Some(link.a) } else { None }).collect()
    }

    /// The sum of learned link weights around `at`.
    pub fn learned_around(&self, at: usize) -> f32 {
        self.links.iter().filter(|link| link.a == at || link.b == at).map(|link| link.learned).sum()
    }
}

/// Size grows with links (how connected) and a little with lines (how big).
fn radius_for(seed: &NodeSeed, degree: u32) -> f32 {
    let base = if seed.folder { 7. } else { 3.5 };
    (base + 1.7 * (degree as f32).sqrt() + 1.6 * (seed.lines as f32 / 60.).ln_1p()).min(if seed.folder { 34. } else { 22. })
}

fn spiral(at: usize) -> (f32, f32) {
    let radius = 14. * ((at as f32) + 0.5).sqrt() * 1.6;
    let angle = at as f32 * 2.399_963;
    (radius * angle.cos(), radius * angle.sin())
}

/// A small steady offset from a key, so equal spots still come apart the same way each time.
fn jitter(key: &str) -> (f32, f32) {
    let hash = key.bytes().fold(0x811c9dc5u32, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x01000193));
    let angle = (hash % 6283) as f32 / 1000.;
    (angle.cos(), angle.sin())
}

/// A quadtree of node positions with each cell's centre of mass, for Barnes-Hut pushes.
struct QuadTree {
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
    fn build(nodes: &[Node]) -> Self {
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

    fn push_on(&self, at: usize, nodes: &[Node], alpha: f32) -> (f32, f32) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn seed(key: &str) -> NodeSeed {
        NodeSeed { key: key.into(), name: key.into(), lang: "rust".into(), folder: false, lines: 100, files: 1, reads: 0, rereads: 0, edits: 0, last_time: 0, has_notes: false }
    }

    fn link(a: usize, b: usize) -> Link {
        Link { a, b, uses: 1., together: 0., learned: 0. }
    }

    fn settle(network: &mut Network) -> usize {
        let mut ticks = 0;
        while network.moving() && ticks < 2000 {
            network.tick();
            ticks += 1;
        }
        ticks
    }

    #[test]
    fn the_net_settles_linked_nodes_sit_close_and_none_overlap() {
        let mut network = Network::default();
        let seeds: Vec<NodeSeed> = (0..40).map(|at| seed(&format!("f{at}"))).collect();
        let mut links: Vec<Link> = (1..10).map(|at| link(0, at)).collect();
        links.extend((21..30).map(|at| link(20, at)));
        assert!(network.set(seeds, links, 1));
        let ticks = settle(&mut network);
        assert!(ticks < 600, "settles in {ticks} ticks");
        let distance = |a: usize, b: usize| ((network.nodes[a].x - network.nodes[b].x).powi(2) + (network.nodes[a].y - network.nodes[b].y).powi(2)).sqrt();
        let linked = (1..10).map(|at| distance(0, at)).sum::<f32>() / 9.;
        let loose = (30..40).map(|at| distance(0, at)).sum::<f32>() / 10.;
        assert!(linked < loose, "linked {linked}, loose {loose}");
        for first in 0..40 {
            for second in first + 1..40 {
                let reach = network.nodes[first].radius + network.nodes[second].radius;
                assert!(distance(first, second) > reach * 0.9, "{first} and {second} overlap");
            }
        }
    }

    #[test]
    fn a_refresh_keeps_places_and_only_activity_changes_without_a_new_shape() {
        let mut network = Network::default();
        network.set(vec![seed("a"), seed("b")], vec![link(0, 1)], 7);
        settle(&mut network);
        let before = (network.nodes[0].x, network.nodes[0].y);
        let mut busy = seed("a");
        busy.reads = 3;
        assert!(!network.set(vec![busy, seed("b")], vec![link(0, 1)], 7), "same shape");
        assert_eq!((network.nodes[0].x, network.nodes[0].y), before);
        assert_eq!(network.nodes[0].seed.reads, 3);
        assert!(!network.moving());
        assert!(network.set(vec![seed("a"), seed("b"), seed("c")], vec![link(0, 1), link(1, 2)], 8));
        assert_eq!((network.nodes[0].x, network.nodes[0].y), before, "old nodes keep their place");
        assert!(network.moving(), "a new shape warms the net");
        let near = ((network.nodes[2].x - network.nodes[1].x).powi(2) + (network.nodes[2].y - network.nodes[1].y).powi(2)).sqrt();
        assert!(near < 60., "a new node starts beside its neighbour: {near}");
    }

    #[test]
    fn a_held_node_stays_put_and_hits_find_the_nearest_node() {
        let mut network = Network::default();
        network.set(vec![seed("a"), seed("b"), seed("c")], vec![link(0, 1), link(1, 2)], 3);
        network.hold(1, 200., 100.);
        network.heat(0.5);
        for _ in 0..50 {
            network.tick();
        }
        assert_eq!((network.nodes[1].x, network.nodes[1].y), (200., 100.));
        assert_eq!(network.hit(201., 101., 0.), Some(1));
        assert_eq!(network.hit(5000., 5000., 4.), None);
        network.release(1);
        assert!(!network.nodes[1].fixed);
        assert_eq!(network.neighbours(1).len(), 2);
        let (x0, _, x1, _) = network.bounds().unwrap();
        assert!(x1 > x0);
    }
}
