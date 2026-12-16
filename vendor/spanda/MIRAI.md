# spanda in Mirai

This is Mirai's own copy of [spanda](https://github.com/aarambh-darshan/spanda) 0.9.3
(MIT OR Apache-2.0), taken on 2026-12-16 from the upstream default branch.

We keep a copy so that upstream changes can never break Mirai. Upstream's README says
spanda is no longer maintained and has moved to "Animato", so this copy is the version we
build on. Change it here when Mirai needs something.

What was changed from upstream:

- Removed benches/, examples/, tests/, the .github and .agents folders, .gitignore and .git.
- Cargo.toml: dropped dev-dependencies, [[bench]]/[[test]]/[[example]] entries and the
  package's own [profile.release] (a non-root profile is ignored and warns in a workspace);
  added `publish = false`.
- src/ is unchanged.

How Mirai uses it: the `ui` crate depends on it with `default-features = false,
features = ["std"]` (only num-traits comes along). `ui::motion` turns spanda's easing
curves into gpui easing functions for `.with_animation(...)`.
