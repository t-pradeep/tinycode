# tinycode

A small coding agent for the terminal, written in Rust on the official Anthropic SDK.

## Set up on Windows

For 64-bit Windows 10 or 11. You don't need Rust, Java or Python. On a company laptop, ask IT first and
give them `SECURITY.md`.

1. Install [Git for Windows](https://git-scm.com). tinycode runs its commands in Git Bash.
2. Get `dist/tinycode-windows.zip` from this repository: clone it, or download that one file.
3. Right-click the zip, choose **Extract All**, and pick your home folder (`C:\Users\<your name>`).
4. Open PowerShell and add your API key:

       & "$HOME\tinycode-windows\tinycode.exe" --config

5. Start it in your project folder:

       cd C:\path\to\your-project
       & "$HOME\tinycode-windows\tinycode.exe"

To type only `tinycode`, as in the examples below, open **Edit environment variables for your account**
from the Start menu, add the `tinycode-windows` folder to `Path`, and open a new PowerShell.

If Windows or a company tool blocks the program, don't work around it. Ask IT to approve it.

## Set up on a Mac, or from source

With [Rust](https://rustup.rs) installed, in the source folder:

    cargo install --locked --path .

## Set your API key

    tinycode --config

This creates a private settings file in your home folder (`.tinycode.conf`) and opens it:

    model = opus
    api_key = your key from https://platform.claude.com

The key is never part of the program, so you can share the program but not this file. Claude's file
tool can't open it, but a command that you approve can, so take care with `a`. The
`ANTHROPIC_API_KEY` environment variable also works, and wins over the file. So does a sign-in with
`ant auth login`, if you set no key. API use is billed to your Claude Console organization.

## Use

    cd your-project
    tinycode                        # chat
    tinycode "add a test for foo"   # one task
    tinycode --model haiku          # use opus, sonnet, haiku or fable this time

In a chat, `/model` shows the models, `/model sonnet` switches, `/clear` forgets the chat, `/exit`
leaves, and Ctrl-C stops Claude without losing the chat.

It asks before it runs a command or changes a file. `a` approves everything until you exit, except
replacing a whole file. The file tool can't leave the current folder. **Shell commands can**: they run
with your full user rights, so read them before you approve.

Files that Claude reads are sent to the Anthropic API.

The models and their effort levels are listed in `src/config.rs`.

## Try it without an API key

`demo.py` uses a fake Claude with scripted replies. It needs Python.

- Mac: in the source folder, run `python3 demo.py`.
- Windows: copy `demo.py` from the source folder next to `tinycode.exe`, then run `python demo.py` there.

## Test

    cargo test
