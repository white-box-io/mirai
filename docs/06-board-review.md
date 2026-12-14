# Reviews and task chains

## Review

When a leader's worker finishes with file changes, its thread waits for review (yellow dot in the sidebar).
There is no approve step: the files are already on disk, like in Claude Code.

- `review_list`: finished worker threads the leader has not read yet.
- `thread_read` or `thread_diff`: the leader reads the work; the thread is marked reviewed and a short entry goes to `_Memory/log.md`.
- `review_fix`: send a short note; the worker tries again and the note is saved as a lesson.

## Task chains

`task_chain` runs steps one after another; each step starts when the one before finishes well. A failed step stops the chain. Cancel with `chain_cancel`.
