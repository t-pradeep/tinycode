# Security sheet

For an IT or security team that reviews tinycode before it is used on a company computer.

**What it is:** a command-line coding assistant. The user types a request; Claude, an AI service from
Anthropic, answers and can ask to run commands or change files on the user's computer.

## What it does

| Area | Behavior |
|---|---|
| Network | HTTPS to `api.anthropic.com`, port 443. `ANTHROPIC_BASE_URL` can point it elsewhere. Uses the system's proxy settings and certificates. Commands that the user approves can reach other addresses |
| Data sent | The user's messages, files that Claude reads in the current folder, command output, the folder path, and the system type and SDK version. **Source code can leave the computer** |
| Files | Its file tool reads files in the current folder without asking, and asks before each change unless the user chose "always". Replacing a whole file always asks |
| Commands | Runs `bash` commands (Git Bash on Windows) with the user's rights, after approval. "Always" approves all later ones until the program exits. Commands are not limited to the folder |
| API key | In `.tinycode.conf` in the user's home folder, as plain text (only the user can read it on a Mac), or in `ANTHROPIC_API_KEY`. Not in the program |
| Not present | No administrator rights, installer, service, automatic start, automatic update or usage tracking |

## Why security software may react

- The Windows program is **not signed**, so SmartScreen warns about it.
- It is new and rare, so reputation-based tools do not know it.
- It starts `bash.exe`, `taskkill.exe` when a command runs too long, and Notepad for `--config`. An AI
  tool that runs commands can match behavior rules.
- On a Mac, the program is not signed by a registered developer or notarized. Gatekeeper can block a
  copy that was downloaded or received, and company tools can report it.
- Data loss protection or a web filter can block AI services.

Do not turn off or work around these protections. Ask the security team to approve the program, or
build it from source on a company computer and sign it with the company's certificate.

## Checks on 20 December 2026

- `cargo audit` (RustSec database, 1,667 advisories): no known vulnerabilities, and no unmaintained or
  withdrawn libraries. This covers the Rust libraries, not Git for Windows or Python. New ones can
  appear at any time, so run it again before a release.
- Built with Rust 1.100.1. The Windows program has ASLR and DEP turned on. It does not have Control
  Flow Guard.
- All 165 libraries come from crates.io, the official Rust registry, with checksums in `Cargo.lock`.
- The Windows program cannot read the clipboard. A library that could was removed.
- VirusTotal: **2 of 69 scanners flagged the Windows program**, Google (`Detected`) and Ikarus
  (`Trojan.Win64.Spy`). The other 67 did not, Microsoft, CrowdStrike Falcon and Sophos among them. We
  believe these are false alarms, but no vendor has confirmed that. CrowdStrike flagged earlier builds
  made with the GNU toolchain. On a PC, Falcon also judges behavior, so it can still react.
  Report: https://www.virustotal.com/gui/file/57a57279ca2fb9be172f685f8e059b2598cd21a0871499d2712446a935986780
- VirusTotal sandboxes (CAPE and Zenbox), on an earlier build, before the clipboard removal and without an
  API key: no detections, network traffic or dropped files. The program opened its own settings,
  Anthropic sign-in settings, and proxy and system settings. Low-level notes mention process injection
  and debugger checks. The program does not import `OpenProcess`, `WriteProcessMemory` or
  `CreateRemoteThread`; Rust and the C runtime install the error handlers.
- Not done: an independent security review, or normal use on a real Windows computer.
