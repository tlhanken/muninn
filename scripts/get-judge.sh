#!/usr/bin/env bash
# Fetches Qwen3.5 4B (Apache 2.0, 2.7 GB), the small model that judges on this
# computer which memories would help. Run scripts/get-qmd.sh first: QMD brings
# what runs the model. The copy is the one in Docker's catalogue of models, and
# it is checked.
#
#   scripts/get-judge.sh [FOLDER]
#
# FOLDER is where QMD was installed.
set -euo pipefail

folder=${1:-${XDG_DATA_HOME:-$HOME/.local/share}/muninn/qmd}
digest=00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4
if [ ! -d "$folder/node_modules/node-llama-cpp" ]; then
	echo "run scripts/get-qmd.sh first" >&2
	exit 1
fi
folder=$(cd "$folder" && pwd)
model=$folder/qwen3.5-4b-Q4_K_M.gguf
scripts=$(cd "$(dirname "$0")" && pwd)

if [ ! -f "$model" ]; then
	trap 'rm -f "$model.part"' EXIT
	token=$(curl --fail --silent --show-error \
		"https://auth.docker.io/token?service=registry.docker.io&scope=repository:ai/qwen3.5:pull" |
		node -p 'JSON.parse(require("fs").readFileSync(0, "utf8")).token')
	# The token is anonymous, and good for this one download.
	curl --fail --location --show-error --output "$model.part" \
		--header "Authorization: Bearer $token" \
		"https://registry-1.docker.io/v2/ai/qwen3.5/blobs/sha256:$digest"
	echo "$digest  $model.part" | sha256sum --check --quiet
	mv "$model.part" "$model"
fi
echo "Keep the judge running with:"
echo "node \"$scripts/judge.mjs\" \"$folder\" \"$model\""
echo "To use it, put these lines in registry/judge.toml in Muninn's home:"
echo 'address = "http://127.0.0.1:8766/v1/systemone"'
echo 'model = "local"'
echo 'clearance = "keep-local"'
echo "Then \`muninn ready\` tells how long it takes to answer."
