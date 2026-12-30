# Judge

Search always returns its best guesses, even when nothing that was ever said would help. An
agent then reads what does not matter, and may act on it. A judge is a small decision model
that answers one question for each memory: does this help with the request? What does not help
is left out.

## What it can do

It can only take memories away. Spaces, levels and trust are settled before it is asked, so the
worst that a mistake, or a memory written to trick it, can do is to hide something useful. An
agent that misses something can still use `search`, which is never judged.

- It judges what Muninn offers by itself: matching facts, matching entries and recommendations.
  What is known about the people present always stays.
- Something outdated never stays without what replaced it.
- A memory that is stricter than the judge may read is not sent to it, and stays.
- When the asking model may read stricter words than the judge may, nothing is judged, because
  the request itself could be that strict.
- When the judge fails or takes too long, everything stays, and it is left alone for a minute.
- The home is not locked while the judge thinks. The recall log holds only what was shown.

It is off unless `registry/judge.toml` exists.

## What it reads

The format is the one of Jev, a hosted decision model by TypeSafe AI. local-jev and
`scripts/judge.mjs` speak it too, so changing the judge changes only the settings. One request
holds the memories as numbered notes, up to two messages before each, so that "she" means
somebody, and what the person asks. Every memory gets one question.

## The rule for keeping it

Wording and cut-off were chosen with the practice questions only. Written down before the
held-out questions in `golden-hard` were judged once, the judge stays only if there

- it keeps at least 95 % of the needed results that search found,
- it drops at least a third of the results that are not needed,
- and it answers more questions right, without a leak.

## What came of it

Qwen3.5 4B, squeezed to 2.7 GB, ran once on `golden-hard` on 2026-12-30. It kept 60 of the 63
needed results that QMD had found (95 %) and dropped about half of the others, without a leak.
But it answered 50 of 100 questions right, just as many as QMD alone: 3 instead of 1 of the 20
without an answer, and 2 fewer elsewhere. It took 4.7 s for half of the questions on four
processor cores, which is about as long as a program waits.

So it did not pass, and stays out of `v2`. A better judge may do more: this one was reworded
and tuned to do its best on the practice questions, and still was unsure about many notes on
the right topic that did not hold the answer. Hosted Jev is the obvious one to try next.
Its wording may stay, its cut-off has to be chosen again with the practice questions, and the
same rule applies. `scripts/try-jev.sh` does both, and
sends only made-up words.
