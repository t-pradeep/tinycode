# tinycode

A small Claude coding agent for the terminal: Rust, official `anthropic` SDK, Mac and Windows.
This file is enough for most tasks. Read `docs/history.md` only for the reason behind a decision.

## Commands

- `./check.sh`: every check (format, lint for both systems, unit, terminal sessions, CVEs). About
  1 minute the first time. Run it after each change; it must be all `ok`, with
  no `SKIP`. Needs a Mac or Linux, and `cargo install cargo-audit --locked` once.
- `./build-windows.sh`: makes `dist/tinycode-windows.zip`. Rerun it after a change to the code,
  `README.md` or `SECURITY.md`. Needs `cargo install xwin --locked` once.
- `cargo install --locked --path .`: updates the `tinycode` command on this Mac.

## Files

- `src/main.rs`: arguments, chat loop, API request (`new_chat`, `set_model`), streaming (`answer`).
- `src/tools.rs`: the `bash` and file tools, approvals, path safety (`resolve`).
- `src/input.rs`: reads what the user types. Windows uses the plain console, so that the program has no
  clipboard access.
- `src/config.rs`: the model list and `~/.tinycode.conf` (model and API key).
- `demo.py`: runs tinycode against a fake Claude, no key needed.
- `tests/e2e/`: terminal tests with a fake API. `SECURITY.md`: the sheet for IT teams.

## Skills

- `claude-api`: load it only to change the API request, models, tools or streaming. Then read just its
  `rust/claude-api/` pages. It is large, so skip it for other work.
- `ponytail:ponytail`: for all code changes. Smallest complete change, no new dependency for a few lines.

## Rules

- Never put a key in the code, tests, logs or error messages. Never ask for one in chat.
- Every command and file change needs the user's approval; `a` must not cover replacing a whole file.
- File paths from Claude go through `resolve`. Text from Claude goes through `clean` before printing.
- Push to `chat.messages` only in complete steps, so Ctrl-C and errors leave a valid chat. Never edit
  earlier messages: the API checks that reasoning blocks still match their chat.
- Offer only models that are not deprecated, and set `effort` and `updates` for each. Haiku has no
  progress updates.

## Traps

- A terminal test must keep reading output while it waits, or macOS blocks the program and it looks hung.
- The SDK sends the key as `Authorization: Bearer`. That is current; `x-api-key` is the legacy form.
- Commands on Windows run in Git Bash. A plain `bash` there can start WSL instead.
- Rust is pinned in `rust-toolchain.toml` for this folder only.

## Not tested yet

- The real Claude API (no key was available) and any real Windows computer.
