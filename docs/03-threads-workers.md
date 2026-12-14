# Threads and workers

## What a thread is

A thread is one conversation with one worker account in one project folder. It keeps its messages, tool calls, plan and file changes.

## Start a thread

- **Ctrl+N** or the sidebar "+".
- Pick the agent (account), model and thinking level in the composer.
- **Enter** sends, **Shift+Enter** adds a line, **Stop** ends a running turn.
- Type **@** to attach a file. The **Templates** menu inserts saved prompts.

## Workers run in full access

Workers never ask for approval. Keep tasks small and say which files they own.

## Sending while it runs

Send (Enter, or **Queue**) while a thread or leader chat is working: the message waits above the message box. When the turn ends, every queued message goes as one. Each row has **Edit** (back into the box) and **Remove**; **Send now** stops the turn and sends them at once. The queue is saved with the thread. `thread_send` on a busy thread queues the same way and answers `queued: true`.

## Moving a thread

When an account hits its limit, switch the thread to another account. The chat carries over. Mirai can also move a thread before a limited turn on its own (quota-aware routing).

## Thread header

- **Rename, archive, export, delete.**
- **Changes:** the files touched, read live from disk while the worker runs.

## Brain tags

Start a task with `#brain:code`, `#brain:ui` or `#brain:both` to add the matching lessons to the worker's prompt.
