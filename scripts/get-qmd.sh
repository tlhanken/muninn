#!/usr/bin/env bash
# Installs QMD 2.9.0 (MIT), and fetches embeddinggemma-300M (330 MB), the small
# model that it searches by meaning with on this computer. Google's Gemma terms
# apply to the model: https://ai.google.dev/gemma/terms
# The copy is the one in Docker's catalogue of models, and it is checked.
#
#   scripts/get-qmd.sh [FOLDER]
set -euo pipefail

folder=${1:-${XDG_DATA_HOME:-$HOME/.local/share}/muninn/qmd}
version=2.9.0
digest=a0f7b4e13c397a6e1b32c2de75b1f65a14c92ec524d5f674d94a4290a1c4969b
model=$folder/embeddinggemma-300M-Q8_0.gguf

mkdir -p "$folder"
folder=$(cd "$folder" && pwd)
model=$folder/${model##*/}
if [ "$(node -p 'process.versions.node.split(".")[0]')" -lt 22 ]; then
	echo "QMD needs Node 22 or later" >&2
	exit 1
fi
[ -f "$folder/package.json" ] || echo '{"private": true}' >"$folder/package.json"
npm install --prefix "$folder" --save-exact --no-fund --no-audit "@tobilu/qmd@$version"

if [ ! -f "$model" ]; then
	trap 'rm -f "$model.part"' EXIT
	token=$(curl --fail --silent --show-error \
		"https://auth.docker.io/token?service=registry.docker.io&scope=repository:ai/embeddinggemma:pull" |
		node -p 'JSON.parse(require("fs").readFileSync(0, "utf8")).token')
	# The token is anonymous, and good for this one download.
	curl --fail --location --show-error --output "$model.part" \
		--header "Authorization: Bearer $token" \
		"https://registry-1.docker.io/v2/ai/embeddinggemma/blobs/sha256:$digest"
	echo "$digest  $model.part" | sha256sum --check --quiet
	mv "$model.part" "$model"
fi
echo "QMD is in $folder"
echo "To use it, put these lines in registry/qmd.toml in Muninn's home:"
echo "folder = \"$folder\""
echo "model = \"$model\""
