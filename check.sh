#!/bin/bash
# Runs every check: format, lint (Mac and Windows), unit tests, real terminal sessions, known CVEs.
cd "$(dirname "$0")" || exit 1
out=$(mktemp -d)
program=target/release/tinycode

step() { # step NAME COMMAND...: runs in the background and keeps the output for a failure
    local name=$1; shift
    { "$@" >"$out/$name" 2>&1; echo $? >"$out/$name.code"; } &
}
step format cargo fmt --check
step unit cargo test --locked
step lint-mac cargo clippy --locked --all-targets -- -D warnings
step lint-windows cargo clippy --locked --all-targets --target x86_64-pc-windows-msvc -- -D warnings
step build cargo build --locked --release
if cargo audit --version >/dev/null 2>&1; then
    step cve cargo audit --deny warnings
else
    echo "SKIP  cve (run: cargo install cargo-audit --locked)"
fi
wait
for test in chat settings demo; do step "$test" python3 "tests/e2e/$test.py" "$program"; done
wait

failed=0
for code in "$out"/*.code; do
    name=$(basename "$code" .code)
    if [ "$(cat "$code")" = 0 ]; then echo "ok    $name"; else echo "FAIL  $name"; tail -30 "$out/$name"; failed=1; fi
done
exit $failed
