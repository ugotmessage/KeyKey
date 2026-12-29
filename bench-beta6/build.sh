#!/bin/bash
set -eu
for v in "$@"; do
  case "$v" in
    b4) rev=7253c18b3ad38a8b1d41aad64ea750c20d767111;;
    b5) rev=282f2163055db7cb7bb7da46d4bb6a6e2333c79c;;
    pmi) rev=HEAD;;
  esac
  mkdir -p "$WORK/$v"
  git -C .. archive "$rev" Source/Guanyinma Source/Shared Source/Distributions/Takao/CookedDatabase | tar -x -C "$WORK/$v"
  g="$WORK/$v/Source/Guanyinma"
  sed '/^mod context;$/d' "$g/tests/learning_session.rs" >"$g/tests/abprobe.rs"
  cat ../bench-beta5/probe.rs >>"$g/tests/abprobe.rs"
  flags=()
  if [ "$v" = pmi ]; then
    cp -R ../Source/Guanyinma/src "$g/"
    cp ../Source/Guanyinma/Cargo.toml "$g/"
    sed -i '' '/let elapsed = start.elapsed().as_nanos();/a\
        let now=Instant::now(); let ranking=s.nbest(5); let ns=now.elapsed().as_nanos(); println!("BEST\\t{}\\t{}\\t{}",ns,serde_json::to_string(\&ranking).unwrap(),serde_json::to_string(\&choices).unwrap());
' "$g/tests/abprobe.rs"
    flags=(--features corpus-pmi)
  fi
  cargo +1.99.1 test --offline --locked --manifest-path "$g/Cargo.toml" --release --test abprobe --no-run "${flags[@]}"
done
