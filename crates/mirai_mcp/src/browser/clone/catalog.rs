//! The clone-and-analyse tools agents see: names, what they do, and their arguments.

use serde_json::{Value, json};

use crate::browser::catalog::{flag, number, text, tool};

pub fn tool_list() -> Vec<Value> {
    vec![
        tool(
            "browser_save_page",
            "Save the open page for offline use: the final HTML (index.html) plus every stylesheet, script, image and font it uses (from the document, CSS url() and @import, srcset) into dir/assets/, \
with all addresses rewritten to relative paths. Files are downloaded by the page itself, so cross-origin files without CORS are skipped. Returns the file count, total bytes and the skipped addresses with reasons.",
            &["dir"],
            json!({ "dir": text("Absolute folder to write into (created if missing)") }),
        ),
        tool(
            "browser_crawl",
            "Walk a site breadth-first by its links, one page at a time in the Browser pane, and return a site map: url, title, h1, HTTP status and the links on each page. \
Starts at start_url, or the open page. With save_dir every page is also saved (like browser_save_page) into its own subfolder. Leaves the pane on the last page visited.",
            &[],
            json!({
                "start_url": text("Where to start; default the open page"),
                "max_pages": number("Pages to visit, default 20, max 200"),
                "same_origin": flag("Only follow links on the start page's origin, default true"),
                "save_dir": text("Absolute folder; each page is saved in a numbered subfolder")
            }),
        ),
        tool(
            "browser_design_tokens",
            "Design tokens of the open page from computed styles over its visible elements, most used first: text, background and border colours (hex) with counts, font families, sizes, weights, line heights, \
spacing values (margins, paddings, gaps) and a spacing scale, border radii, box shadows, and the breakpoints found in CSS media queries.",
            &[],
            json!({}),
        ),
        tool(
            "browser_components",
            "Find repeated structures on the open page (same tag and classes at least 3 times: cards, list items, nav links, buttons, fields). Each has a CSS selector, a kind guess, the count, a sample outerHTML (capped) and the bounding box of the first one.",
            &[],
            json!({}),
        ),
        tool(
            "browser_responsive_shots",
            "Full-page screenshots of the open page at several widths, saved as dir/<width>.png. The width is set with a DevTools override and removed again afterwards. Returns the file paths.",
            &["dir"],
            json!({
                "dir": text("Absolute folder to write the PNGs into"),
                "widths": { "type": "array", "items": { "type": "integer" }, "description": "Widths in CSS pixels, default [390, 820, 1280]; 200 to 4000, at most 8" }
            }),
        ),
        tool(
            "browser_tech_stack",
            "Detect what the open page is built with: frameworks (React, Next.js, Vue, Nuxt, Angular, Svelte, Astro, Gatsby), libraries (jQuery, Alpine, htmx), CSS frameworks (Tailwind, Bootstrap), CMS and platforms (WordPress, Shopify, Webflow, Wix), \
analytics and hosting. Each result has a name, a category and the evidence. Also returns the meta generator and useful response headers.",
            &[],
            json!({}),
        ),
        tool(
            "browser_compare",
            "Check a clone against its original: opens both at the same width, saves full-page screenshots dir/original.png and dir/clone.png and dir/diff.png (changed pixels red), and returns the percentage of differing pixels, \
the largest differing regions (boxes) and the design token differences between the two. Leaves the pane on the clone.",
            &["original_url", "clone_url", "dir"],
            json!({
                "original_url": text("Address of the original page"),
                "clone_url": text("Address of the clone, e.g. http://localhost:3000"),
                "dir": text("Absolute folder for original.png, clone.png and diff.png"),
                "width": number("Viewport width in CSS pixels, default 1280")
            }),
        ),
    ]
}
