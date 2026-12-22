//! The connections graph: a force-directed layout that stays quick with thousands of people, plus
//! "How are these two connected?" and "People they both know". Pure logic, so it's tested here
//! and runs inside the window.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use crate::models::GraphLink;

type P = (f32, f32);

/// How far apart unconnected people push each other.
const REPULSION: f32 = 900.0;
const LINK_LENGTH: f32 = 70.0;
/// Barnes-Hut accuracy: a group this small for its distance counts as one body.
const THETA2: f32 = 0.9 * 0.9;
const GRAVITY: f32 = 0.018;
const FRICTION: f32 = 0.62;
const COOLING: f32 = 0.985;
const AT_REST: f32 = 0.02;
const MAX_DEPTH: u32 = 24;

struct Spring {
    a: usize,
    b: usize,
    pull: f32,
    /// How much of the correction `a` takes; busy people move less.
    share: f32,
    length: f32,
}

pub struct Layout {
    pub pos: Vec<P>,
    vel: Vec<P>,
    springs: Vec<Spring>,
    degree: Vec<u32>,
    held: Option<usize>,
    heat: f32,
    tree: Tree,
}

impl Layout {
    /// `links` are (index, index, strength 1-5).
    pub fn new(count: usize, links: &[(usize, usize, i64)]) -> Self {
        let mut degree = vec![0u32; count];
        let valid = || links.iter().filter(|(a, b, _)| a != b && *a < count && *b < count);
        for (a, b, _) in valid() {
            degree[*a] += 1;
            degree[*b] += 1;
        }
        let springs = valid()
            .map(|&(a, b, strength)| {
                let (da, db) = (degree[a] as f32, degree[b] as f32);
                let s = strength.clamp(1, 5) as f32;
                Spring { a, b, pull: 1.0 / da.min(db), share: db / (da + db), length: LINK_LENGTH * (1.5 - s * 0.15) }
            })
            .collect();
        // A sunflower spiral: evenly spread, no two people on the same spot, and the same every time.
        let pos = (0..count)
            .map(|i| {
                let (r, angle) = (18.0 * (i as f32 + 0.5).sqrt(), i as f32 * 2.399_963);
                (r * angle.cos(), r * angle.sin())
            })
            .collect();
        Self { pos, vel: vec![(0.0, 0.0); count], springs, degree, held: None, heat: 1.0, tree: Tree::default() }
    }

    pub fn degree(&self, i: usize) -> u32 {
        self.degree.get(i).copied().unwrap_or(0)
    }

    pub fn resting(&self) -> bool {
        self.heat <= AT_REST && self.held.is_none()
    }

    /// Starts moving again, e.g. after someone is dragged.
    pub fn wake(&mut self, heat: f32) {
        self.heat = self.heat.max(heat);
    }

    /// Keeps one person where the pointer is. `None` lets go.
    pub fn hold(&mut self, who: Option<(usize, P)>) {
        self.held = who.map(|(i, p)| {
            self.pos[i] = p;
            self.vel[i] = (0.0, 0.0);
            i
        });
        if who.is_some() {
            self.wake(0.3);
        }
    }

    pub fn step(&mut self) {
        if self.resting() || self.pos.is_empty() {
            return;
        }
        for s in &self.springs {
            let (a, b) = (self.pos[s.a], self.pos[s.b]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let d = (dx * dx + dy * dy).sqrt().max(0.01);
            let f = (d - s.length) / d * self.heat * s.pull * 0.5;
            self.vel[s.a].0 += dx * f * s.share;
            self.vel[s.a].1 += dy * f * s.share;
            self.vel[s.b].0 -= dx * f * (1.0 - s.share);
            self.vel[s.b].1 -= dy * f * (1.0 - s.share);
        }
        self.tree.build(&self.pos);
        for i in 0..self.pos.len() {
            if Some(i) == self.held {
                self.vel[i] = (0.0, 0.0);
                continue;
            }
            let p = self.pos[i];
            let push = self.tree.push(p);
            let v = &mut self.vel[i];
            v.0 = (v.0 + (push.0 * REPULSION - p.0 * GRAVITY) * self.heat) * FRICTION;
            v.1 = (v.1 + (push.1 * REPULSION - p.1 * GRAVITY) * self.heat) * FRICTION;
            let speed = (v.0 * v.0 + v.1 * v.1).sqrt();
            let limit = if speed > 60.0 { 60.0 / speed } else { 1.0 };
            self.pos[i] = (p.0 + v.0 * limit, p.1 + v.1 * limit);
        }
        self.heat *= COOLING;
    }

    /// The nearest person within `reach` of a point.
    pub fn nearest(&self, at: P, reach: impl Fn(usize) -> f32) -> Option<usize> {
        self.pos
            .iter()
            .enumerate()
            .map(|(i, p)| (i, (p.0 - at.0).powi(2) + (p.1 - at.1).powi(2)))
            .filter(|(i, d)| *d <= reach(*i).powi(2))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// Smallest box around everyone: (left, top, right, bottom).
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        bounds(&self.pos)
    }
}

fn bounds(points: &[P]) -> (f32, f32, f32, f32) {
    points.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, p| {
        (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))
    })
}

#[derive(Clone, Copy)]
struct Cell {
    center: P,
    half: f32,
    mass: f32,
    /// Sum of positions until `build` finishes, then the middle of the group.
    middle: P,
    /// Index of the first of four children, 0 for none.
    children: u32,
}

/// Quadtree rebuilt every step into the same memory.
#[derive(Default)]
struct Tree {
    cells: Vec<Cell>,
    stack: Vec<u32>,
}

impl Tree {
    fn build(&mut self, points: &[P]) {
        self.cells.clear();
        let (l, t, r, b) = bounds(points);
        let half = ((r - l).max(b - t) / 2.0).max(1.0) + 1.0;
        self.cells.push(Cell { center: ((l + r) / 2.0, (t + b) / 2.0), half, mass: 0.0, middle: (0.0, 0.0), children: 0 });
        for &p in points {
            self.insert(p);
        }
        for c in &mut self.cells {
            if c.mass > 0.0 {
                c.middle = (c.middle.0 / c.mass, c.middle.1 / c.mass);
            }
        }
    }

    fn insert(&mut self, p: P) {
        let (mut at, mut depth) = (0usize, 0);
        loop {
            let c = self.cells[at];
            if c.children == 0 && c.mass > 0.0 && depth < MAX_DEPTH {
                // Someone is already here: split, and move them down one level.
                let first = self.cells.len() as u32;
                let h = c.half / 2.0;
                for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    self.cells.push(Cell {
                        center: (c.center.0 + sx * h, c.center.1 + sy * h),
                        half: h,
                        mass: 0.0,
                        middle: (0.0, 0.0),
                        children: 0,
                    });
                }
                self.cells[at].children = first;
                let old = (c.middle.0 / c.mass, c.middle.1 / c.mass);
                let child = &mut self.cells[first as usize + quadrant(c.center, old)];
                child.mass = c.mass;
                child.middle = c.middle;
            }
            let c = &mut self.cells[at];
            c.mass += 1.0;
            c.middle.0 += p.0;
            c.middle.1 += p.1;
            if c.children == 0 {
                return;
            }
            at = c.children as usize + quadrant(c.center, p);
            depth += 1;
        }
    }

    /// Combined push on someone at `p`, before scaling.
    fn push(&mut self, p: P) -> P {
        let (mut fx, mut fy) = (0.0, 0.0);
        self.stack.clear();
        self.stack.push(0);
        while let Some(i) = self.stack.pop() {
            let c = &self.cells[i as usize];
            if c.mass == 0.0 {
                continue;
            }
            let (dx, dy) = (p.0 - c.middle.0, p.1 - c.middle.1);
            let d2 = dx * dx + dy * dy;
            let width = c.half * 2.0;
            if c.children == 0 || width * width < THETA2 * d2 {
                // The person themselves is at distance 0 and adds nothing.
                let f = c.mass / (d2 + 30.0);
                fx += dx * f;
                fy += dy * f;
            } else {
                self.stack.extend(c.children..c.children + 4);
            }
        }
        // 1/d falloff, eased so big crowds don't fly apart.
        (fx * 0.02, fy * 0.02)
    }
}

fn quadrant(center: P, p: P) -> usize {
    usize::from(p.0 >= center.0) + 2 * usize::from(p.1 >= center.1)
}

fn neighbours(links: &[GraphLink]) -> HashMap<i64, Vec<(i64, i64, i64)>> {
    let mut map: HashMap<i64, Vec<(i64, i64, i64)>> = HashMap::new();
    for l in links {
        map.entry(l.from).or_default().push((l.to, l.id, l.strength));
        map.entry(l.to).or_default().push((l.from, l.id, l.strength));
    }
    map
}

/// The shortest chain from one person to another: the people in order, and the connections between them.
/// Between equally short chains, the one with stronger connections wins.
pub fn path(links: &[GraphLink], from: i64, to: i64) -> Option<(Vec<i64>, Vec<i64>)> {
    if from == to {
        return None;
    }
    let near = neighbours(links);
    let mut best: HashMap<i64, i64> = HashMap::from([(from, 0)]);
    let mut came: HashMap<i64, (i64, i64)> = HashMap::new();
    let mut queue = BinaryHeap::from([(Reverse(0i64), from)]);
    while let Some((Reverse(cost), at)) = queue.pop() {
        if at == to {
            let (mut people, mut used, mut p) = (vec![to], Vec::new(), to);
            while let Some(&(prev, link)) = came.get(&p) {
                people.push(prev);
                used.push(link);
                p = prev;
            }
            people.reverse();
            used.reverse();
            return Some((people, used));
        }
        if cost > best[&at] {
            continue;
        }
        for &(next, link, strength) in near.get(&at).into_iter().flatten() {
            // One hop always outweighs any difference in strength.
            let cost = cost + 1_000_000 + (5 - strength.clamp(1, 5));
            if best.get(&next).is_none_or(|b| cost < *b) {
                best.insert(next, cost);
                came.insert(next, (at, link));
                queue.push((Reverse(cost), next));
            }
        }
    }
    None
}

/// People connected to both.
pub fn both_know(links: &[GraphLink], a: i64, b: i64) -> Vec<i64> {
    let near = neighbours(links);
    let ids = |x: i64| near.get(&x).into_iter().flatten().map(|n| n.0).collect::<std::collections::BTreeSet<_>>();
    ids(a).intersection(&ids(b)).copied().filter(|p| *p != a && *p != b).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Confidence;

    fn link(id: i64, from: i64, to: i64, strength: i64) -> GraphLink {
        GraphLink { id, from, to, relation: String::new(), strength, two_way: true, confidence: Confidence::Likely }
    }

    fn dist(a: P, b: P) -> f32 {
        ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
    }

    #[test]
    fn connected_people_end_up_closer() {
        let mut l = Layout::new(6, &[(0, 1, 5), (1, 2, 5), (3, 4, 5), (4, 5, 5)]);
        while !l.resting() {
            l.step();
        }
        assert!(l.pos.iter().all(|p| p.0.is_finite() && p.1.is_finite()));
        assert!(dist(l.pos[0], l.pos[1]) < dist(l.pos[0], l.pos[4]));
        assert!(dist(l.pos[0], l.pos[1]) > 15.0, "but not on top of each other");
        assert_eq!(l.degree(1), 2);
    }

    #[test]
    fn everyone_on_one_spot_is_fine() {
        let mut l = Layout::new(50, &[]);
        l.pos.iter_mut().for_each(|p| *p = (3.0, 3.0));
        for _ in 0..5 {
            l.step();
        }
        assert!(l.pos.iter().all(|p| p.0.is_finite() && p.1.is_finite()));
        Layout::new(0, &[]).step();
        assert_eq!(Layout::new(2, &[(0, 0, 3), (0, 9, 3)]).degree(0), 0, "bad links are ignored");
    }

    #[test]
    fn holding_and_finding_someone() {
        let mut l = Layout::new(3, &[(0, 1, 3)]);
        l.hold(Some((2, (500.0, 500.0))));
        l.step();
        assert_eq!(l.pos[2], (500.0, 500.0));
        assert_eq!(l.nearest((505.0, 500.0), |_| 10.0), Some(2));
        assert_eq!(l.nearest((900.0, 900.0), |_| 10.0), None);
        l.hold(None);
        assert!(!l.resting());
    }

    #[test]
    fn shortest_chain_prefers_strong_links() {
        // 1-2-4 and 1-3-4 are equally short; 3 is the stronger way.
        let links = [link(1, 1, 2, 1), link(2, 2, 4, 1), link(3, 1, 3, 5), link(4, 4, 3, 5), link(5, 8, 9, 5)];
        assert_eq!(path(&links, 1, 4), Some((vec![1, 3, 4], vec![3, 4])));
        assert_eq!(path(&links, 1, 9), None);
        assert_eq!(path(&links, 1, 1), None);
        assert_eq!(both_know(&links, 1, 4), [2, 3]);
        assert!(both_know(&links, 1, 2).is_empty());
    }
}
