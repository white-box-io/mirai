# onig 6.5.3, patched

This is the `onig` crate 6.5.3 from crates.io (MIT, see LICENSE.md), as rscode vendors it
(https://github.com/rokartur/rscode, native/vendor/onig at commit f8fa477fa156023e8a1daf303ef6a292cf2af68e).

The one change from crates.io: `Regex::search_with_encoding` and `Regex::match_with_encoding` read an
Oniguruma search error (the retry limit a backtracking pattern hits) as no match, as vscode-oniguruma
does, where the crate panics. A TextMate grammar with such a pattern would otherwise crash Mirai.
The `textmate` crate is the only user. Drop this copy once the crate returns the error itself.
