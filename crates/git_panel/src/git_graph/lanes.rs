//! Lays out the commit graph: the column each commit sits in and the lines that join it to its parents.
//! Commits come newest first (`git log --date-order`); every row is drawn on its own from its segments.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Segment {
    /// A line straight through the row in one lane.
    Through { lane: usize, color: usize },
    /// From the top of the row in lane `from` to the commit's dot.
    In { from: usize, color: usize },
    /// From the commit's dot to the bottom of the row in lane `to`.
    Out { to: usize, color: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphRow {
    pub lane: usize,
    pub color: usize,
    pub segments: Vec<Segment>,
}

/// One row per commit, and how many lanes the widest row needs.
pub fn layout<'a>(commits: impl IntoIterator<Item = (&'a str, &'a [String])>) -> (Vec<GraphRow>, usize) {
    // Each lane waits for one commit (the parent of a commit above) and keeps its colour while it runs.
    let mut lanes: Vec<Option<(&'a str, usize)>> = Vec::new();
    let mut next_color = 0;
    let mut width = 0;
    let mut rows = Vec::new();
    for (hash, parents) in commits {
        let lane = match lanes.iter().position(|slot| slot.is_some_and(|(wanted, _)| wanted == hash)) {
            Some(lane) => lane,
            None => free_slot(&mut lanes),
        };
        let color = match lanes[lane] {
            Some((_, color)) => color,
            None => take_color(&mut next_color),
        };
        let mut segments = Vec::new();
        for (index, slot) in lanes.iter_mut().enumerate() {
            let Some((wanted, slot_color)) = *slot else { continue };
            if wanted == hash {
                segments.push(Segment::In { from: index, color: slot_color });
                *slot = None;
            } else {
                segments.push(Segment::Through { lane: index, color: slot_color });
            }
        }
        for (position, parent) in parents.iter().enumerate() {
            let parent = parent.as_str();
            if let Some(existing) = lanes.iter().position(|slot| slot.is_some_and(|(wanted, _)| wanted == parent)) {
                let existing_color = lanes[existing].map_or(color, |(_, color)| color);
                segments.push(Segment::Out { to: existing, color: existing_color });
                continue;
            }
            let (target, target_color) = if position == 0 && lanes[lane].is_none() { (lane, color) } else { (free_slot(&mut lanes), take_color(&mut next_color)) };
            lanes[target] = Some((parent, target_color));
            segments.push(Segment::Out { to: target, color: target_color });
        }
        while lanes.last().is_some_and(Option::is_none) {
            lanes.pop();
        }
        width = width.max(lanes.len()).max(lane + 1);
        rows.push(GraphRow { lane, color, segments });
    }
    (rows, width)
}

fn free_slot(lanes: &mut Vec<Option<(&str, usize)>>) -> usize {
    match lanes.iter().position(Option::is_none) {
        Some(index) => index,
        None => {
            lanes.push(None);
            lanes.len() - 1
        }
    }
}

fn take_color(next: &mut usize) -> usize {
    let color = *next;
    *next += 1;
    color
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(commits: &[(&str, &[&str])]) -> (Vec<GraphRow>, usize) {
        let owned: Vec<(String, Vec<String>)> = commits.iter().map(|(hash, parents)| (hash.to_string(), parents.iter().map(|parent| parent.to_string()).collect())).collect();
        layout(owned.iter().map(|(hash, parents)| (hash.as_str(), parents.as_slice())))
    }

    #[::core::prelude::v1::test]
    fn a_straight_history_stays_in_one_lane() {
        let (rows, width) = run(&[("c", &["b"]), ("b", &["a"]), ("a", &[])]);
        assert_eq!(width, 1);
        assert!(rows.iter().all(|row| row.lane == 0 && row.color == 0));
        assert_eq!(rows[1].segments, vec![Segment::In { from: 0, color: 0 }, Segment::Out { to: 0, color: 0 }]);
        assert_eq!(rows[2].segments, vec![Segment::In { from: 0, color: 0 }]);
    }

    #[::core::prelude::v1::test]
    fn a_merge_opens_a_lane_that_joins_back() {
        let (rows, width) = run(&[("m", &["a", "b"]), ("b", &["a"]), ("a", &[])]);
        assert_eq!(width, 2);
        assert_eq!(rows[0].segments, vec![Segment::Out { to: 0, color: 0 }, Segment::Out { to: 1, color: 1 }]);
        assert_eq!(rows[1].lane, 1);
        assert_eq!(rows[1].segments, vec![Segment::Through { lane: 0, color: 0 }, Segment::In { from: 1, color: 1 }, Segment::Out { to: 0, color: 0 }]);
        assert_eq!(rows[2].lane, 0);
    }

    #[::core::prelude::v1::test]
    fn two_tips_on_one_parent_meet_at_it() {
        let (rows, width) = run(&[("x", &["a"]), ("y", &["a"]), ("a", &[])]);
        assert_eq!(width, 2);
        assert_eq!(rows[1].lane, 1);
        assert_eq!(rows[1].segments, vec![Segment::Through { lane: 0, color: 0 }, Segment::Out { to: 0, color: 0 }]);
        assert_eq!(rows[2].segments, vec![Segment::In { from: 0, color: 0 }]);
    }

    #[::core::prelude::v1::test]
    fn a_freed_lane_is_used_again() {
        let (rows, width) = run(&[("m", &["a", "b"]), ("b", &["a"]), ("a", &["z"]), ("y", &["z"]), ("z", &[])]);
        assert_eq!(width, 2);
        assert_eq!(rows[3].lane, 1);
    }
}
