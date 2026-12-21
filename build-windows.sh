#!/bin/bash
# Builds dist/tinycode-windows.zip on a Mac with Rust's linker and Microsoft's Windows libraries.
# Needs `cargo install xwin --locked` once. The first run shows Microsoft's license question;
# XWIN_ACCEPT_LICENSE=true answers yes.
set -euo pipefail
cd "$(dirname "$0")"
target=x86_64-pc-windows-msvc
libs=$PWD/target/windows-libs/microsoft

if [ ! -d "$libs" ]; then
    xwin --temp --log-level warn splat --output "$libs.new"
    mv "$libs.new" "$libs"
fi

# The name and version that Windows shows under Properties > Details.
python3 windows-details.py target/details.res

export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=rust-lld
# crt-static: the program needs no Visual C++ runtime on the PC. The remap keeps the builder's user
# name out of the program. Warning 4099 is about Microsoft's missing debug files. Unit separators allow spaces in paths.
s=$'\x1f'
flags="-Clinker-flavor=lld-link${s}-Ctarget-feature=+crt-static${s}-Clink-arg=$PWD/target/details.res${s}-Clink-arg=/ignore:4099"
for folder in crt/lib/x86_64 sdk/lib/um/x86_64 sdk/lib/ucrt/x86_64; do
    flags+="${s}-Lnative=$libs/$folder"
done
export CARGO_ENCODED_RUSTFLAGS="$flags${s}--remap-path-prefix=$HOME=~"
cargo build --locked --release --target $target

program=target/$target/release/tinycode.exe
if LC_ALL=C grep -aq "$HOME" "$program"; then
    echo "error: $program contains $HOME" >&2
    exit 1
fi
folder=$(mktemp -d)/tinycode-windows
mkdir -p "$folder" dist
cp "$program" README.md SECURITY.md "$folder/"
rm -f dist/tinycode-windows.zip
(cd "$folder/.." && zip -qr - tinycode-windows) >dist/tinycode-windows.zip
shasum -a 256 "$program" dist/tinycode-windows.zip
