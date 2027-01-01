#!/usr/bin/env bash
# Files facts from the made-up conversations with three cheap models and writes
# one report for each. Sends nothing but made-up words. Also installs QMD,
# because facts have to add something to that. QMD needs Node 22 or later.
# QMD alone gets 50 of the 100 questions right. Facts have to reach 66, without
# a leak. Each model also sums up 10 made-up months and looks for double pages,
# as a dream does. It should do at least 8 months well, find 15 of 20 double
# pages, and take at most 1 of 20 different pairs for one.
#
#   scripts/compare-models.sh [MODEL...]
#
# Set MUNINN_QMD to a file like registry/qmd.toml to use a QMD you have.
# The key is read from ~/.config/muninn/key. Each model stops at 50 cents.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
key=${MUNINN_KEY_FILE:-$HOME/.config/muninn/key}
address=${MUNINN_ADDRESS:-https://openrouter.ai/api/v1}
muninn=${MUNINN:-muninn}
reports=$PWD/muninn-reports

if [ $# -eq 0 ]; then
	set -- deepseek/deepseek-v4.1-flash-1214 qwen/qwen4-35b-a3b mistralai/mistral-5-flash
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$reports"
qmd=${MUNINN_QMD:-}
if [ -z "$qmd" ]; then
	qmd=$work/qmd.toml
	"$root/scripts/get-qmd.sh" >"$work/fetched"
	grep -E '^(folder|model) = ' "$work/fetched" >"$qmd"
fi

for model in "$@"; do
	# These prices count only when a reply does not say what it cost, so they
	# are set high.
	cat >"$work/model.toml" <<TOML
address = "$address"
model = "$model"
key_file = "$key"
clearance = "private"
daily_limit_usd = 0.45
input_usd = 1.0
output_usd = 3.0

[extra.provider]
require_parameters = true
TOML
	report=$reports/$(printf %s "$model" | tr / _).md
	echo "Asking $model. This can take some minutes."
	if "$muninn" eval "$root/packages/rust/libs/muninn-eval/golden-hard" --gate \
		--qmd "$qmd" \
		--model "$work/model.toml" >"$work/report"; then
		mv "$work/report" "$report"
		grep -E '^- (Facts|Leaks)|^\| Category|\*\*All\*\*' "$report"
	elif [ -s "$work/report" ]; then
		mv "$work/report" "$report"
		echo "A LEAK was found, see $report"
	else
		echo "No result for $model."
	fi
	dreams=${report%.md}-dreams.md
	sed 's/^daily_limit_usd = .*/daily_limit_usd = 0.05/' "$work/model.toml" >"$work/dreams.toml"
	if "$muninn" eval "$root/packages/rust/libs/muninn-eval/golden-dreams" --gate \
		--model "$work/dreams.toml" >"$work/report"; then
		mv "$work/report" "$dreams"
		grep -E '^- (Months|Double|Different)' "$dreams"
	else
		echo "No dreams from $model."
	fi
done
echo "The reports are in $reports"
