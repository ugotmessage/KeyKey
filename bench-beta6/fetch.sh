#!/bin/bash
set -eu
cd "$1"
fetch(){
 mkdir -p "$1"
 for f in "$4" config.json tokenizer.json tokenizer_config.json special_tokens_map.json added_tokens.json; do
 curl -fsSL --retry 2 --max-time 300 "https://huggingface.co/$2/resolve/$3/$f" -o "$1/$f"
 done
}
fetch mac hfl/chinese-macbert-base a986e004d2a7f2a1c2f5a3edef4e20604a974ed1 pytorch_model.bin &
a=$!
fetch qwen mlx-community/Qwen2.5-0.5B-4bit 8b4323d7cf06a376179d6eb5358ed1c66902529a model.safetensors
wait "$a"
