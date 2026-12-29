#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
for version in 7253c18 beta5; do
 t="$1/$version"
 mkdir -p "$t"
 git -C .. archive 7253c18b3ad38a8b1d41aad64ea750c20d767111 Source/Shared Source/Guanyinma Source/Distributions/Takao/CookedDatabase | tar -x -C "$t"
 g="$t/Source/Guanyinma"
 if [[ "$version" == beta5 ]]; then
    cp ../Source/Guanyinma/src/{walker.rs,context-followers.tsv} "$g/src/"
 fi
 sed '/^mod context;$/d' "$g/tests/learning_session.rs" >"$g/tests/abprobe.rs"
 cat probe.rs >>"$g/tests/abprobe.rs"
 cargo +1.99.1 test --manifest-path "$g/Cargo.toml" --locked --release --offline --test abprobe --no-run
done
