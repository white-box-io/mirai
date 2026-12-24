//! A project's open threads split by thread group, for the Projects tab: each group that has threads (in the
//! project's group order), then the threads in no group.

use hub::ThreadGroup;

use super::projects::ThreadRowData;

pub struct GroupRows {
    pub group: ThreadGroup,
    pub threads: Vec<ThreadRowData>,
}

pub fn split_by_group(threads: &[ThreadRowData]) -> (Vec<GroupRows>, Vec<ThreadRowData>) {
    let order: Vec<ThreadGroup> = threads.iter().find(|row| !row.project_groups.is_empty()).map(|row| row.project_groups.clone()).unwrap_or_default();
    let mut groups: Vec<GroupRows> = order.into_iter().map(|group| GroupRows { group, threads: Vec::new() }).collect();
    let mut rest = Vec::new();
    for row in threads {
        match row.group_id.as_deref().and_then(|group_id| groups.iter_mut().find(|rows| rows.group.id == group_id)) {
            Some(rows) => rows.threads.push(row.clone()),
            None => rest.push(row.clone()),
        }
    }
    groups.retain(|rows| !rows.threads.is_empty());
    (groups, rest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hub::GroupColor;

    fn group(id: &str) -> ThreadGroup {
        ThreadGroup { id: id.into(), project: "p".into(), name: id.into(), color: GroupColor::Green }
    }

    #[::core::prelude::v1::test]
    fn rows_land_in_their_group_and_empty_groups_hide() {
        let groups = vec![group("g1"), group("g2")];
        let row = |id: &str, group_id: Option<&str>| ThreadRowData { id: id.into(), group_id: group_id.map(String::from), project_groups: groups.clone(), ..Default::default() };
        let (grouped, rest) = split_by_group(&[row("a", Some("g2")), row("b", None), row("c", Some("gone"))]);
        assert_eq!(grouped.len(), 1);
        assert_eq!(grouped[0].group.id, "g2");
        assert_eq!(rest.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(), vec!["b", "c"]);
    }
}
