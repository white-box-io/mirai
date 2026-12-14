use super::*;

#[::core::prelude::v1::test]
fn the_start_up_queue_stops_at_its_limit() {
    let mut queue = Vec::new();
    assert!(push_bounded(&mut queue, json!(1), 2));
    assert!(push_bounded(&mut queue, json!(2), 2));
    assert!(!push_bounded(&mut queue, json!(3), 2));
    assert_eq!(queue.len(), 2);
}

fn range(start: (u32, u32), end: (u32, u32)) -> Range {
    Range::new(Position::new(start.0, start.1), Position::new(end.0, end.1))
}

#[test]
fn ranges_touch_when_they_overlap_or_meet() {
    assert!(ranges_touch(&range((1, 0), (1, 5)), &range((1, 3), (1, 3))));
    assert!(ranges_touch(&range((1, 0), (1, 5)), &range((1, 5), (1, 5))));
    assert!(!ranges_touch(&range((1, 0), (1, 5)), &range((2, 0), (2, 1))));
}
