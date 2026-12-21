# History and decisions

Read this only when you need the reason behind something. Dates are in 2026.

## Decisions

| Decision | Why |
|---|---|
| Rust | One small program, no runtime, about 3 ms to start, about 15 MB of memory in a short chat |
| Messages API with its own loop, not Managed Agents | It has to work on the user's own files |
| Claude's built-in `bash` and text editor tools | Claude is trained on them, and they need no schema |
| Streaming, prompt caching, 128K output limit | Fast first words, cheap repeated context, no cut-off files |
| Server-side fallback | If a safety check declines a request, another Claude model answers. Haiku has none |
| Effort: medium, high for Fable | Anthropic's suggested starting points for coding agents |
| `native-tls` | Uses the system's TLS and certificates: smaller, and works with company certificates |
| `opt-level = "z"` | 45% smaller on Mac; speed depends on the network anyway |
| Settings file, not only environment variables | Easier to set up. Environment variables still win |
| Git Bash on Windows, not PowerShell | Same commands and same code path on both systems |
| No colors on Windows | The classic console prints color codes as text |
| `windows-msvc` target | The usual choice for Windows. `xwin` gets Microsoft's libraries; the user accepted the license |

## Timeline

- **Dec 19:** first version, with approvals, path safety, unit tests and terminal tests. Installed on
  the Mac. Added `demo.py`, because no API key was available.
- **Dec 20:** Windows version. Keeps Windows line breaks in files.
- **Dec 20:** model choice, settings file, smaller program. A review fixed: edits that could overwrite
  a file saved during an approval question, Ctrl-C ending the program, unknown options sent as paid
  requests, and file reads that were not shown.
- **Dec 20:** moved the Windows build from the GNU to the Microsoft toolchain. On VirusTotal, Rust
  programs built with Microsoft's tools (rustup, jaq, biome) had 0 detections, the GNU build of rustup 1.
  This cleared CrowdStrike for tinycode: 2 of 69 left (Google, Ikarus), cause unknown.
- **Dec 20:** added a product name and version to the Windows program (`windows-details.py`), as other
  programs have. `opa.exe`, also unsigned but with these details, is not flagged by the same
  scanners. The details did not change the result for tinycode.
- **Dec 20:** removed `rustyline` from the Windows program (clipboard access, 5% of its size) and
  `demo.py` from the zip.
- **Dec 20:** security check. No known CVEs in the libraries. Removed the builder's user name from the
  Windows program, moved to Rust 1.100.1, and added `check.sh`, `build-windows.sh` and these documents.

## Known limits

- Each command starts a new shell and stops after 2 minutes. `cd` does not carry over.
- On Mac, a timeout can leave background processes that a command started.
- Chats are not saved. Replacing a file keeps no backup, but always asks.
- The Windows program is not signed. On Dec 20, 3 of 69 VirusTotal scanners
  flagged it, CrowdStrike included (`SECURITY.md`), in all three GNU builds: with `rustyline`, without it, and with a product name. Do not change code to dodge scanners: sign the
  program or report the false alarm.
- Commands that the user approves can read the settings file, and so the key.

## Keeping it current

1. `cargo update`, and check for new major versions of the libraries in `Cargo.toml`.
2. Set the new version in `rust-toolchain.toml`. To update Microsoft's libraries, delete
   `target/windows-libs` and run `build-windows.sh`.
3. Compare the models in `src/config.rs` with
   https://platform.claude.com/docs/en/about-claude/model-deprecations
4. `./check.sh`, then `./build-windows.sh`.
