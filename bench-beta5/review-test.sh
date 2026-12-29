#!/bin/bash
set -eu
t="$1/beta5/Source/Guanyinma"
lib="$t/target/release/libguanyinma.a"
cargo +1.99.1 build --manifest-path "$t/Cargo.toml" --release --offline --locked
clang -I"$t/include" io.c "$lib" -framework Foundation -framework Security -lsqlite3 -o "$1/io"
python3 snapshot.py "$1/io" "$t/../Distributions/Takao/CookedDatabase/KeyKey.db" >"$1/sample.json"
echo 'let testID = "test.KeyKey." + UUID().uuidString' >"$1/main.swift"
sed 's/"io.github.ugotmessage.KeyKey.CorrectionReview"/testID/' ../Source/Loaders/OSX-IMK/CorrectionReview.swift >>"$1/main.swift"
cat review-test.swift >>"$1/main.swift"
swiftc -swift-version 5 "$1/main.swift" -o "$1/testreview"
"$1/testreview" "$1/sample.json"
