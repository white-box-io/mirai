//! `browser_crawl`: breadth-first walk over a site's links, one page at a time in the Browser pane.
//! Answers with a site map; with `save_dir` it also saves every page (`browser_save_page`).

use std::collections::{HashSet, VecDeque};
use std::path::Path;

use serde_json::{Value, json};

use super::links::{origin_of, page_key, page_slug, should_visit};
use super::page_script::{eval_expression, open_page, run_script};
use super::save_page::save_current_page;
use crate::browser::{flag_of, text_of};

const CRAWL_PAGE_JS: &str = include_str!("scripts/crawl_page.js");
const DEFAULT_MAX_PAGES: u64 = 20;
const HARD_MAX_PAGES: u64 = 200;
const MAX_LINKS_LISTED: usize = 50;

struct CrawlPlan {
    start_url: String,
    needs_open: bool,
    origin: String,
    same_origin: bool,
    max_pages: usize,
    save_dir: Option<String>,
}

async fn plan(arguments: &Value) -> Result<CrawlPlan, String> {
    let given = text_of(arguments, "start_url").filter(|url| !url.trim().is_empty());
    let needs_open = given.is_some();
    let start_url = match given {
        Some(url) => url,
        None => eval_expression("location.href").await?.as_str().unwrap_or_default().to_string(),
    };
    let start_url = page_key(&start_url).ok_or("start_url must be an http(s) address (or open a page first)")?;
    let origin = origin_of(&start_url).ok_or("cannot read the start address")?;
    let max_pages = arguments.get("max_pages").and_then(Value::as_u64).unwrap_or(DEFAULT_MAX_PAGES).clamp(1, HARD_MAX_PAGES) as usize;
    let save_dir = text_of(arguments, "save_dir").filter(|dir| !dir.trim().is_empty());
    Ok(CrawlPlan { start_url, needs_open, origin, same_origin: flag_of(arguments, "same_origin", true), max_pages, save_dir })
}

fn page_entry(info: &Value) -> Value {
    let links: Vec<&Value> = info.get("links").and_then(Value::as_array).map(|links| links.iter().collect()).unwrap_or_default();
    json!({
        "url": info.get("url"),
        "title": info.get("title"),
        "h1": info.get("h1"),
        "status": info.get("status"),
        "links_out_count": links.len(),
        "links_out": links.into_iter().take(MAX_LINKS_LISTED).collect::<Vec<_>>(),
    })
}

fn links_to_follow(info: &Value, plan: &CrawlPlan) -> Vec<String> {
    let links = info.get("links").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    links.iter().filter_map(Value::as_str).filter_map(page_key).filter(|link| should_visit(link, &plan.origin, plan.same_origin)).collect()
}

async fn save_visited_page(save_dir: &str, index: usize, url: &str) -> Value {
    let folder = Path::new(save_dir).join(format!("{index:03}-{}", page_slug(url)));
    match save_current_page(&folder).await {
        Ok(summary) => json!({ "dir": folder.display().to_string(), "files": summary["files"], "bytes": summary["bytes"], "skipped_count": summary["skipped_count"] }),
        Err(error) => json!({ "error": error }),
    }
}

async fn visit(url: &str, open_first: bool) -> Result<Value, String> {
    if open_first {
        open_page(url).await?;
    }
    run_script(CRAWL_PAGE_JS, &json!({})).await
}

pub(super) async fn run(arguments: &Value) -> Value {
    let plan = match plan(arguments).await {
        Ok(plan) => plan,
        Err(error) => return json!({ "error": error }),
    };
    let mut queue = VecDeque::from([plan.start_url.clone()]);
    let mut seen: HashSet<String> = HashSet::from([plan.start_url.clone()]);
    let mut pages: Vec<Value> = Vec::new();
    while let Some(url) = queue.pop_front() {
        if pages.len() >= plan.max_pages {
            queue.push_front(url);
            break;
        }
        let open_first = !pages.is_empty() || plan.needs_open;
        let info = match visit(&url, open_first).await {
            Ok(info) => info,
            Err(error) => {
                pages.push(json!({ "url": url, "error": error }));
                continue;
            }
        };
        let mut entry = page_entry(&info);
        if let Some(save_dir) = &plan.save_dir {
            entry["saved"] = save_visited_page(save_dir, pages.len() + 1, &url).await;
        }
        for link in links_to_follow(&info, &plan) {
            if seen.insert(link.clone()) {
                queue.push_back(link);
            }
        }
        if let Some(final_url) = info.get("url").and_then(Value::as_str).and_then(page_key) {
            seen.insert(final_url);
        }
        pages.push(entry);
    }
    json!({ "start_url": plan.start_url, "origin": plan.origin, "pages_visited": pages.len(), "not_visited": queue.len(), "pages": pages })
}
