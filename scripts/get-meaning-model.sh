#!/usr/bin/env bash
# Fetches all-MiniLM-L6-v2 (Apache 2.0, 90 MB), the small model that search by
# meaning runs on this computer. The copy is the one Chroma serves for its own
# users, and it is checked before it is used.
#
#   scripts/get-meaning-model.sh [FOLDER]
set -euo pipefail

folder=${1:-${XDG_DATA_HOME:-$HOME/.local/share}/muninn/all-MiniLM-L6-v2}
address=https://chroma-onnx-models.s3.amazonaws.com/all-MiniLM-L6-v2/onnx.tar.gz
digest=913d7300ceae3b2dbc2c50d1de4baacab4be7b9380491c27fab7418616a16ec3

if [ ! -f "$folder/model.onnx" ] || [ ! -f "$folder/vocab.txt" ]; then
	work=$(mktemp -d)
	trap 'rm -rf "$work"' EXIT
	curl --fail --location --silent --show-error --output "$work/model.tar.gz" "$address"
	echo "$digest  $work/model.tar.gz" | sha256sum --check --quiet
	tar -xzf "$work/model.tar.gz" -C "$work" onnx/model.onnx onnx/vocab.txt
	mkdir -p "$folder"
	mv "$work/onnx/vocab.txt" "$work/onnx/model.onnx" "$folder/"
fi
echo "The model is in $folder"
echo "To use it, put this line in registry/meaning.toml in Muninn's home:"
echo "folder = \"$folder\""
