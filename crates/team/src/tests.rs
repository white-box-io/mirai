use super::*;

fn leader() -> Member {
    Member { name: "Leader".into(), role: "Leader".into(), thread_id: "t-lead".into(), agent_id: "codex-02".into(), model: None, hue: 45.0, leader: false, removed: false, notes_version: 0 }
}

fn team() -> Team {
    Team::new("team-1", leader(), "Ship the login page", Growth::AskFirst, 3)
}

#[test]
fn new_team_marks_the_leader_and_its_thread() {
    let team = team();
    assert!(team.leader().unwrap().leader);
    assert_eq!(team.leader_thread_id, "t-lead");
    assert!(team.has_thread("t-lead"));
}

#[test]
fn names_stay_unique_and_size_is_capped() {
    let mut team = team();
    assert_eq!(team.add_member("API", "api", "t1".into(), "kiro-01".into(), None).unwrap(), "API");
    assert_eq!(team.add_member("api", "api", "t2".into(), "kiro-02".into(), None).unwrap(), "api 2");
    assert!(team.add_member("UI", "ui", "t3".into(), "kiro-03".into(), None).unwrap_err().contains("full"));
    assert_eq!(team.free_name("You"), "Helper");
}

#[test]
fn removed_members_free_a_place_but_stay_in_history() {
    let mut team = team();
    team.add_member("API", "api", "t1".into(), "kiro-01".into(), None).unwrap();
    assert!(team.remove_member("@api").is_some());
    assert!(team.remove_member("Leader").is_none());
    assert!(!team.has_thread("t1"));
    assert!(team.member_by_thread("t1").is_some());
    assert!(team.has_room_for_one_more());
}

#[test]
fn mentions_find_known_names_longest_first() {
    let known = vec!["API".to_string(), "API 2".to_string(), "You".to_string()];
    assert_eq!(mentioned_names("@api 2 and @API, ping @you", &known), ["API 2", "API", "You"]);
    assert!(mentioned_names("mail me at a@api.dev or @APIX", &known).is_empty());
    assert_eq!(mentioned_names("@API @API", &known), ["API"]);
    assert_eq!(mentioned_names("ping @\"API 2\" please", &known), ["API 2"]);
    let accented = vec!["Jürgen".to_string()];
    assert_eq!(mentioned_names("ask @JÜRGEN now", &accented), ["Jürgen"]);
}

#[test]
fn posts_get_ids_mentions_and_seen_counts() {
    let mut team = team();
    let first = team.post("Leader", " @You can you check? ", 10);
    let second = team.post(YOU, "yes", 11);
    assert_eq!((first, second), (1, 2));
    assert_eq!(team.room[0].text, "@You can you check?");
    assert!(team.room[0].mentions_name("you"));
    assert_eq!(team.unseen_posts(), 1);
    team.mark_seen();
    assert_eq!(team.unseen_posts(), 0);
    assert_eq!(team.posts_after(1).count(), 1);
}

#[test]
fn the_room_keeps_only_the_newest_posts() {
    let mut team = team();
    for index in 0..(MAX_ROOM_POSTS + 5) {
        team.note(&format!("line {index}"), 0);
    }
    assert_eq!(team.room.len(), MAX_ROOM_POSTS);
    assert_eq!(team.room[0].text, "line 5");
}

#[test]
fn loop_guard_pauses_until_you_post() {
    let mut team = team();
    for _ in 0..AGENT_WAKES_BEFORE_PAUSE {
        assert!(team.allow_agent_wake());
    }
    assert!(!team.allow_agent_wake());
    assert!(team.paused && !team.allow_agent_wake());
    team.you_posted();
    assert!(!team.paused && team.allow_agent_wake());
}

#[test]
fn waiting_requests_are_counted() {
    let mut team = team();
    let kind = PostKind::AddRequest { name: "QA".into(), role: "Tester".into(), agent_id: None, model: None, task: "test it".into(), status: RequestStatus::Waiting };
    let id = team.push(RoomPost::new("Leader", "Add QA?", kind, 1));
    assert_eq!(team.waiting_requests(), 1);
    team.post("Leader", "@You which db?", 2);
    team.post("Leader", "@You and the port?", 3);
    assert_eq!(team.waits_for_you(), 2);
    team.post(YOU, "postgres", 4);
    assert_eq!(team.waits_for_you(), 1);
    if let Some(PostKind::AddRequest { status, .. }) = team.post_mut(id).map(|post| &mut post.kind) {
        *status = RequestStatus::Approved;
    }
    assert_eq!(team.waiting_requests(), 0);
}

fn request(team: &mut Team, name: &str) -> u64 {
    let kind = PostKind::AddRequest { name: name.into(), role: "Tester".into(), agent_id: None, model: None, task: "test".into(), status: RequestStatus::Waiting };
    team.push(RoomPost::new("Leader", format!("Add {name}?"), kind, 1))
}

fn team_of_four() -> Team {
    let mut team = Team::new("team-4", leader(), "x", Growth::Free, 8);
    team.add_member("API", "Backend", "t-api".into(), "a".into(), None).unwrap();
    team.add_member("UI", "Frontend", "t-ui".into(), "a".into(), None).unwrap();
    team.add_member("Tester", "Backend", "t-test".into(), "a".into(), None).unwrap();
    team
}

#[test]
fn at_all_wakes_everyone_but_the_writer_and_pings_you() {
    let team = team_of_four();
    assert_eq!(team.expand_mentions("@all stop", "API"), ["Leader", "UI", "Tester", YOU]);
}

#[test]
fn role_mentions_wake_the_members_with_that_role() {
    let team = team_of_four();
    assert_eq!(team.expand_mentions("@backend please", "UI"), ["API", "Tester"]);
    assert!(team.role_groups().iter().any(|(tag, names)| tag == "frontend" && names == &["UI".to_string()]));
    assert!(!team.role_groups().iter().any(|(tag, _)| tag == "leader"));
}

#[test]
fn replies_hang_under_the_top_post() {
    let mut team = team_of_four();
    let top = team.post("API", "done", 1);
    let reply = team.post_reply("UI", "which code?", Some(top), 2);
    let nested = team.post_reply("API", "401", Some(reply), 3);
    assert_eq!(team.room.iter().find(|post| post.id == nested).unwrap().reply_to, Some(top));
    assert_eq!(team.replies_to(top).count(), 2);
    let stray = team.post_reply("UI", "?", Some(999), 4);
    assert_eq!(team.room.iter().find(|post| post.id == stray).unwrap().reply_to, None);
}

#[test]
fn review_rounds_and_fixed_counts_follow_the_file() {
    let mut team = team_of_four();
    let findings = vec![Finding { severity: Severity::MustFix, text: "a".into(), at: String::new() }, Finding { severity: Severity::LooksGood, text: "b".into(), at: String::new() }];
    team.push(RoomPost::new("Reviewer", "x", PostKind::Review { file: "refresh.ts".into(), findings, round: 1 }, 1));
    assert_eq!(team.review_rounds("refresh.ts"), 1);
    assert_eq!(team.open_findings("refresh.ts"), 1);
    team.push(RoomPost::new("Reviewer", "ok", PostKind::Approved { file: "refresh.ts".into(), fixed: 1, round: 2 }, 2));
    assert_eq!(team.open_findings("refresh.ts"), 0);
}

#[test]
fn approving_a_request_on_a_full_team_declines_it() {
    let mut team = team();
    let first = request(&mut team, "QA");
    let second = request(&mut team, "Docs");
    assert_eq!(team.answer_request(first, true).unwrap().unwrap().name, "QA");
    team.add_member("QA", "Tester", "t1".into(), "a".into(), None).unwrap();
    team.add_member("UI", "UI", "t2".into(), "a".into(), None).unwrap();
    assert!(team.answer_request(second, true).unwrap().is_none());
    assert!(matches!(team.room.iter().find(|post| post.id == second).unwrap().kind, PostKind::AddRequest { status: RequestStatus::Declined, .. }));
    assert!(team.room.last().unwrap().text.contains("team is full"));
    assert!(team.answer_request(second, true).is_err());
}

#[test]
fn hues_differ_and_keep_away_from_yours() {
    let hues: Vec<f32> = (0..8).map(hue_for_member).collect();
    assert_eq!(hues[0], 45.0);
    for (index, hue) in hues.iter().enumerate() {
        assert!((hue - YOU_HUE).abs() >= 25.0, "member {index} hue {hue}");
        assert!(hues[index + 1..].iter().all(|other| (other - hue).abs() > 5.0));
    }
}

#[test]
fn oklch_gives_soft_light_colours() {
    let (background, ring, name) = avatar_colors(45.0);
    assert!(background.iter().all(|channel| (0.0..=1.0).contains(channel)));
    assert!(background[0] > background[2], "warm hue is more red than blue");
    assert!(ring.iter().sum::<f32>() < background.iter().sum::<f32>());
    assert!(name.iter().sum::<f32>() > ring.iter().sum::<f32>());
    let white = oklch_to_rgb(1.0, 0.0, 0.0);
    assert!(white.iter().all(|channel| (channel - 1.0).abs() < 0.01));
}

#[test]
fn short_posts_cut_at_a_sentence_end() {
    assert_eq!(short_post(" Done. ", 300), ("Done.".to_string(), false));
    let first = format!("{}done.", "word ".repeat(30));
    let long = format!("{first} {}", "more ".repeat(80));
    let (head, cut) = short_post(&long, 300);
    assert!(cut);
    assert_eq!(head, first);
    let no_stop = "word ".repeat(100);
    let (head, cut) = short_post(&no_stop, 30);
    assert!(cut && head.len() <= 30 && head.ends_with("word"));
    let light = avatar_colors_light(45.0).2;
    assert!(light.iter().sum::<f32>() < avatar_colors(45.0).2.iter().sum::<f32>());
}

#[test]
fn growth_reads_labels_and_teams_save() {
    assert_eq!(Growth::from_label("free"), Growth::Free);
    assert_eq!(Growth::from_label("Leader adds freely"), Growth::Free);
    assert_eq!(Growth::from_label("ask"), Growth::AskFirst);
    let mut team = team();
    team.post("Leader", "hi @You", 3);
    let json = serde_json::to_string(&team).unwrap();
    let back: Team = serde_json::from_str(&json).unwrap();
    assert_eq!(back, team);
}
