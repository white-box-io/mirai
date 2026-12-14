# Agents and accounts

## Accounts

Open with **Ctrl+Shift+A**, the people icon, a click on the status bar, or Settings → Accounts. Accounts are grouped by provider as cards with state, turns, RAM, quota and limits, plus a 30-day scorecard per provider. Each card has Enabled and Keep warm switches, a default star and restart. The page also adds new worker accounts. Adding an account opens the provider's login in a new terminal tab; each account gets its own data folder.

| Provider | Kept apart by | What it's good for |
|---|---|---|
| Codex | `CODEX_HOME` | Careful code changes (gpt-6-luna); free weekly limit per account |
| OpenCode | `XDG_DATA_HOME` | Free DeepSeek Flash models; good for bulk, simple edits |
| Kiro | `KIRO_HOME`, `KIRO_DATA_DIR` | Qwen3 Coder Next by default; 50 free credits a month per account |
| Qoder | `QODER_CONFIG_DIR` | Free plan, one model; small tasks |
| Antigravity | its own Windows user | Gemini Flash by default; CLI accounts also run Claude Sonnet and Opus |
| Kaggle | — | Your own notebook model (Kaggle mini); free while the notebook runs |

Accounts live in `~/.mirai/agents.json`.

## Quota-aware routing

Mirai picks workers by quota left, frozen state and turns today, and can move a thread before a turn that would hit a limit.

## Scorecard

Every turn is logged in `~/.mirai/turns.jsonl`. The Accounts page and the `scorecard` tool show how each worker does.

## Long chats

Leader chats and worker threads show the newest 200 blocks. **Show earlier** loads older ones; **Latest** jumps to the end. Only the rows on screen are drawn, so a chat of any length stays smooth.
