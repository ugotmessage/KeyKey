#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
for rev in 71bfd9307a3ca2e710330768155ebfa097a581e0 7253c18b3ad38a8b1d41aad64ea750c20d767111; do
 t="$1/${rev:0:7}"
 mkdir -p "$t"
 git -C .. archive "$rev" Source/Shared Source/Guanyinma Source/Distributions/Takao/CookedDatabase | tar -x -C "$t"
 g="$t/Source/Guanyinma"
 sed '/^mod context;$/d' "$g/tests/learning_session.rs" >"$g/tests/abprobe.rs"
 cat probe.rs >> "$g/tests/abprobe.rs"
 cargo +1.99.1 test --manifest-path "$g/Cargo.toml" --locked --release --offline --test abprobe --no-run
done
