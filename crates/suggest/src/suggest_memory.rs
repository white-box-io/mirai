//! VS Code suggestion memory, ported from `vs/editor/contrib/suggest/browser/suggestMemory.ts`.

use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemMode {
    First,
    RecentlyUsed,
    RecentlyUsedByPrefix,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SuggestItem {
    pub label: String,
    pub kind: u32,
    pub insert_text: String,
    pub preselect: bool,
    pub score: f64,
}

impl SuggestItem {
    pub fn new(label: impl Into<String>, kind: u32, insert_text: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            kind,
            insert_text: insert_text.into(),
            preselect: false,
            score: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemItem {
    pub kind: u32,
    pub insert_text: String,
    pub touch: usize,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MemoryContext<'a> {
    pub language_id: &'a str,
    pub line_before_cursor: &'a str,
    pub word: &'a str,
}

pub fn default_select(items: &[SuggestItem]) -> usize {
    if items.is_empty() {
        return 0;
    }
    let top_score = items[0].score;
    for (i, item) in items.iter().enumerate() {
        if item.score != top_score {
            break;
        }
        if item.preselect {
            return i;
        }
    }
    0
}

pub trait Memory {
    fn name(&self) -> MemMode;
    fn select(&self, ctx: &MemoryContext<'_>, items: &[SuggestItem]) -> usize;
    fn memorize(&mut self, ctx: &MemoryContext<'_>, item: &SuggestItem);
    fn to_json(&self) -> Option<Vec<(String, MemItem)>>;
    fn load_json(&mut self, data: Vec<(String, MemItem)>);
}

#[derive(Clone, Debug, Default)]
pub struct NoMemory;

impl NoMemory {
    pub fn new() -> Self {
        Self
    }
}

impl Memory for NoMemory {
    fn name(&self) -> MemMode {
        MemMode::First
    }

    fn select(&self, _ctx: &MemoryContext<'_>, items: &[SuggestItem]) -> usize {
        default_select(items)
    }

    fn memorize(&mut self, _ctx: &MemoryContext<'_>, _item: &SuggestItem) {}

    fn to_json(&self) -> Option<Vec<(String, MemItem)>> {
        None
    }

    fn load_json(&mut self, _data: Vec<(String, MemItem)>) {}
}

#[derive(Clone, Debug)]
struct LruCache {
    limit: usize,
    ratio: f64,
    entries: VecDeque<(String, MemItem)>,
}

impl LruCache {
    fn new(limit: usize, ratio: f64) -> Self {
        Self {
            limit,
            ratio,
            entries: VecDeque::new(),
        }
    }

    fn clear(&mut self) {
        self.entries.clear();
    }

    fn len(&self) -> usize {
        self.entries.len()
    }

    fn peek(&self, key: &str) -> Option<&MemItem> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn set(&mut self, key: String, value: MemItem) {
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == &key) {
            self.entries.remove(pos);
        }
        self.entries.push_back((key, value));
        if self.entries.len() > self.limit {
            let target = ((self.limit as f64) * self.ratio).round() as usize;
            while self.entries.len() > target {
                self.entries.pop_front();
            }
        }
    }

    fn to_json(&self) -> Vec<(String, MemItem)> {
        self.entries.iter().cloned().collect()
    }
}

#[derive(Clone, Debug)]
pub struct LRUMemory {
    cache: LruCache,
    seq: usize,
}

impl Default for LRUMemory {
    fn default() -> Self {
        Self::new()
    }
}

impl LRUMemory {
    pub fn new() -> Self {
        Self {
            cache: LruCache::new(300, 0.66),
            seq: 0,
        }
    }
}

impl Memory for LRUMemory {
    fn name(&self) -> MemMode {
        MemMode::RecentlyUsed
    }

    fn memorize(&mut self, ctx: &MemoryContext<'_>, item: &SuggestItem) {
        let key = format!("{}/{}", ctx.language_id, item.label);
        let touch = self.seq;
        self.seq += 1;
        self.cache.set(
            key,
            MemItem {
                kind: item.kind,
                insert_text: item.insert_text.clone(),
                touch,
            },
        );
    }

    fn select(&self, ctx: &MemoryContext<'_>, items: &[SuggestItem]) -> usize {
        if items.is_empty() {
            return 0;
        }

        if ctx.line_before_cursor.ends_with(char::is_whitespace) {
            return default_select(items);
        }

        let top_score = items[0].score;
        let index_preselect: Option<usize> = None;
        let mut index_recency: Option<usize> = None;
        let mut best_seq: Option<usize> = None;

        for (i, item) in items.iter().enumerate() {
            if item.score != top_score {
                break;
            }
            let key = format!("{}/{}", ctx.language_id, item.label);
            if let Some(mem_item) = self.cache.peek(&key) {
                let is_newer = best_seq.is_none_or(|seq| mem_item.touch > seq);
                if is_newer && mem_item.kind == item.kind && mem_item.insert_text == item.insert_text {
                    best_seq = Some(mem_item.touch);
                    index_recency = Some(i);
                }
            }
            if item.preselect && index_preselect.is_none() {
                return i;
            }
        }

        index_recency.or(index_preselect).unwrap_or(0)
    }

    fn to_json(&self) -> Option<Vec<(String, MemItem)>> {
        Some(self.cache.to_json())
    }

    fn load_json(&mut self, data: Vec<(String, MemItem)>) {
        self.cache.clear();
        for (key, mut value) in data {
            value.touch = 0;
            self.cache.set(key, value);
        }
        self.seq = self.cache.len();
    }
}

#[derive(Clone, Debug, Default)]
pub struct PrefixMemory {
    trie: BTreeMap<String, MemItem>,
    seq: usize,
}

impl PrefixMemory {
    pub fn new() -> Self {
        Self::default()
    }

    fn find_substr(&self, key: &str) -> Option<&MemItem> {
        for (idx, _) in key.char_indices().rev() {
            if let Some(item) = self.trie.get(&key[..idx]) {
                return Some(item);
            }
        }
        None
    }
}

impl Memory for PrefixMemory {
    fn name(&self) -> MemMode {
        MemMode::RecentlyUsedByPrefix
    }

    fn memorize(&mut self, ctx: &MemoryContext<'_>, item: &SuggestItem) {
        let key = format!("{}/{}", ctx.language_id, ctx.word);
        let touch = self.seq;
        self.seq += 1;
        self.trie.insert(
            key,
            MemItem {
                kind: item.kind,
                insert_text: item.insert_text.clone(),
                touch,
            },
        );
    }

    fn select(&self, ctx: &MemoryContext<'_>, items: &[SuggestItem]) -> usize {
        if ctx.word.is_empty() {
            return default_select(items);
        }
        let key = format!("{}/{}", ctx.language_id, ctx.word);
        let found = self.trie.get(&key).or_else(|| self.find_substr(&key));
        if let Some(mem_item) = found {
            for (i, item) in items.iter().enumerate() {
                if item.kind == mem_item.kind && item.insert_text == mem_item.insert_text {
                    return i;
                }
            }
        }
        default_select(items)
    }

    fn to_json(&self) -> Option<Vec<(String, MemItem)>> {
        let mut entries: Vec<(String, MemItem)> =
            self.trie.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.1.touch));
        for (i, (_, item)) in entries.iter_mut().enumerate() {
            item.touch = i;
        }
        entries.truncate(200);
        Some(entries)
    }

    fn load_json(&mut self, data: Vec<(String, MemItem)>) {
        self.trie.clear();
        if let Some((_, first)) = data.first() {
            self.seq = first.touch + 1;
            for (key, value) in data {
                self.trie.insert(key, value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_item(label: &str) -> SuggestItem {
        SuggestItem::new(label, 0, label)
    }

    #[test]
    fn default_select_honors_preselect() {
        let item1 = create_item("fazz");
        let mut item2 = create_item("bazz");
        let mut item3 = create_item("bazz");
        let item4 = create_item("bazz");
        item2.preselect = true;
        item3.preselect = true;

        assert_eq!(default_select(&[item1, item2, item3, item4]), 1);
    }

    #[test]
    fn no_prefix_lru_memory_honor_selection_boost() {
        let item1 = create_item("fazz");
        let mut item2 = create_item("bazz");
        let mut item3 = create_item("bazz");
        let item4 = create_item("bazz");
        item2.preselect = true;
        item3.preselect = true;
        let items = [item1, item2, item3, item4];
        let ctx = MemoryContext::default();

        assert_eq!(NoMemory::new().select(&ctx, &items), 1);
        assert_eq!(LRUMemory::new().select(&ctx, &items), 1);
        assert_eq!(PrefixMemory::new().select(&ctx, &items), 1);
    }

    #[test]
    fn no_memory() {
        let mut mem = NoMemory::new();
        let items = [create_item("foo"), create_item("bar")];
        let ctx = MemoryContext::default();

        assert_eq!(mem.select(&ctx, &items), 0);
        assert_eq!(mem.select(&ctx, &[]), 0);
        mem.memorize(&ctx, &items[0]);
    }

    #[test]
    fn lru_memory() {
        let items = [create_item("foo"), create_item("bar")];
        let ctx_this = MemoryContext {
            language_id: "plaintext",
            line_before_cursor: "this.",
            word: "",
        };
        let ctx_this_space = MemoryContext {
            language_id: "plaintext",
            line_before_cursor: "Th",
            word: "Th",
        };

        let mut mem = LRUMemory::new();
        mem.memorize(&ctx_this, &items[1]);

        assert_eq!(mem.select(&ctx_this, &items), 1);
        assert_eq!(mem.select(&ctx_this_space, &items), 1);

        mem.memorize(&ctx_this, &items[0]);
        assert_eq!(mem.select(&ctx_this, &items), 0);

        assert_eq!(
            mem.select(&ctx_this, &[create_item("new"), create_item("bar")]),
            1
        );
        assert_eq!(
            mem.select(&ctx_this, &[create_item("new1"), create_item("new2")]),
            0
        );
    }

    #[test]
    fn lru_memory_sticky_78571() {
        let mut item1 = create_item("gamma");
        let item2 = create_item("game");
        let mut items = [item1.clone(), item2.clone()];

        let mut mem = LRUMemory::new();
        let ctx_start = MemoryContext {
            language_id: "plaintext",
            line_before_cursor: "",
            word: "",
        };
        mem.memorize(&ctx_start, &item2);

        let ctx_ws = MemoryContext {
            language_id: "plaintext",
            line_before_cursor: " ",
            word: "",
        };
        assert_eq!(mem.select(&ctx_ws, &items), 0);

        let ctx_foo_dot = MemoryContext {
            language_id: "plaintext",
            line_before_cursor: "    foo.",
            word: "",
        };
        mem.memorize(&ctx_foo_dot, &item2);
        assert_eq!(mem.select(&ctx_foo_dot, &items), 1);

        let ctx_foo_g = MemoryContext {
            language_id: "plaintext",
            line_before_cursor: "    foo.g",
            word: "g",
        };
        assert_eq!(mem.select(&ctx_foo_g, &items), 1);

        item1.score = 10.0;
        items[0] = item1;
        assert_eq!(mem.select(&ctx_foo_g, &items), 0);
    }

    #[test]
    fn lru_memory_whitespace_prefix_43429() {
        let items = [create_item("foo"), create_item("bar")];
        let ctx_this = MemoryContext {
            language_id: "plaintext",
            line_before_cursor: "this.",
            word: "",
        };
        let mut mem = LRUMemory::new();
        mem.memorize(&ctx_this, &items[1]);
        assert_eq!(mem.select(&ctx_this, &items), 1);

        let ctx_ws = MemoryContext {
            language_id: "plaintext",
            line_before_cursor: "foo: ",
            word: "",
        };
        assert_eq!(mem.select(&ctx_ws, &items), 0);

        let ctx_comma = MemoryContext {
            language_id: "plaintext",
            line_before_cursor: "foo: ,",
            word: "",
        };
        assert_eq!(mem.select(&ctx_comma, &items), 1);
    }

    #[test]
    fn prefix_memory() {
        let mut mem = PrefixMemory::new();
        let item0 = create_item("console");
        let item1 = create_item("const");
        let item2 = create_item("constructor");
        let item3 = create_item("constant");
        let items = [item0.clone(), item1.clone(), item2.clone(), item3];

        let ctx = |word: &'static str| MemoryContext {
            language_id: "plaintext",
            line_before_cursor: word,
            word,
        };

        mem.memorize(&ctx("c"), &item1);
        mem.memorize(&ctx("co"), &item0);
        mem.memorize(&ctx("con"), &item2);

        assert_eq!(mem.select(&ctx(""), &items), 0);
        assert_eq!(mem.select(&ctx("c"), &items), 1);
        assert_eq!(mem.select(&ctx("co"), &items), 0);
        assert_eq!(mem.select(&ctx("con"), &items), 2);
        assert_eq!(mem.select(&ctx("constr"), &items), 2);
    }
}
