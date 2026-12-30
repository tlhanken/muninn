#!/usr/bin/env bash
# Tries hosted Jev, by TypeSafe AI, as the judge that leaves out memories which
# would not help. Sends nothing but made-up words, about 540 small requests.
# Also installs QMD, which finds the memories. QMD needs Node 22 or later.
#
#   scripts/try-jev.sh
#
# The key is read from ~/.config/muninn/jev-key. Set MUNINN_QMD to a file like
# registry/qmd.toml to use a QMD you have.
#
# The cut-off is chosen on the practice questions: the strictest one that keeps
# 95 % of what they need. Then the held-out questions are asked once. The rule
# for keeping the judge is in .bloomery/specs/MUNINN/RECALL/design/judge.md.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
key=${MUNINN_KEY_FILE:-$HOME/.config/muninn/jev-key}
address=${MUNINN_ADDRESS:-https://api.typesafe.ai/v1/systemone}
model=${MUNINN_JEV_MODEL:-jev-1.14.0}
muninn=${MUNINN:-muninn}
sets=$root/packages/rust/libs/muninn-eval
reports=$PWD/muninn-reports

if [ ! -s "$key" ]; then
	echo "There is no key in $key" >&2
	exit 1
fi
if [ -e "$reports/jev.md" ]; then
	echo "The held-out questions were asked already, see $reports/jev.md" >&2
	exit 1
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

# ask SET CUT-OFF REPORT
ask() {
	# The strictest level is fine here, because every word is made up.
	cat >"$work/judge.toml" <<TOML
address = "$address"
model = "$model"
key_file = "$key"
clearance = "keep-local"
enough = $2
seconds = 20
TOML
	local status=0
	"$muninn" eval "$sets/$1" --gate --qmd "$qmd" --judge "$work/judge.toml" >"$3" || status=$?
	# The report itself says when something leaked.
	if [ "$status" -ne 0 ] && ! grep -q '^- Leaks' "$3"; then
		echo "Jev gave no result. Nothing was kept, so you can run this again." >&2
		exit 1
	fi
}

# needed REPORT: how many needed results were found by QMD, and with the judge
needed() {
	awk -F'|' '/^\| Needed results found/ {
		split($(NF - 2), qmd, " "); split($(NF - 1), judge, " "); print qmd[1], judge[1]
	}' "$1"
}

best=0
for cut in 0.1 0.2 0.35 0.5 0.65; do
	found=0
	kept=0
	for set in golden-practice golden-hard-practice; do
		ask "$set" "$cut" "$work/$set.md"
		read -r qmd_found judge_kept < <(needed "$work/$set.md")
		found=$((found + qmd_found))
		kept=$((kept + judge_kept))
	done
	echo "Practice, cut-off $cut: keeps $kept of $found needed memories" | tee -a "$work/practice"
	if [ $((kept * 100)) -ge $((found * 95)) ]; then
		best=$cut
	fi
done
if [ "$best" = 0 ]; then
	cp "$work/practice" "$reports/jev-practice.md"
	echo "No cut-off keeps enough, so the held-out questions were not asked."
	exit 0
fi
echo "Asking the held-out questions once, with cut-off $best."
ask golden-hard "$best" "$work/report"
{
	cat "$work/report"
	printf '\n## How the cut-off was chosen\n\nModel: %s, cut-off: %s\n\n' "$model" "$best"
	sed 's/^/- /' "$work/practice"
} >"$reports/jev.md"
grep -E '^- Leaks|^\| Category|\*\*All\*\*|^\| (no answer|Results|Needed|Time)' "$reports/jev.md"
echo "The report is $reports/jev.md"
