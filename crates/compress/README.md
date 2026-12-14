# compress

Shorter command output for agents. Pure text in, text out: no process, no database, no network.

```rust
let result = compress::compress("cargo test", &output, Some(0));
// result.text, result.saved_bytes, result.filter
```

Rules: input under 2 KB is returned as is. A filter that panics or returns something
longer, or that hides an error or warning, falls back to the raw output.

NOTICE: the filters in `src/filters/` and the TOML rules in `src/rules/` are ported from
RTK (https://github.com/rtk-ai/rtk), Apache License 2.0. The licence text is `LICENSE-RTK`.
Nothing from RTK's `engine/`, `proxy/` or `plugin/` folders (BUSL-1.1) is used.
