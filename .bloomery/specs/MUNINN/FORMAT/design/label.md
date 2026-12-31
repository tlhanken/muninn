# Label

- `level` says which models may read a fact: `open`, `private` or `keep-local`. It never widens who can see the folder. Missing means `private`.
- `trust` is `yes` or `no`. Missing means untrusted, so a forgotten label can hide a fact from automatic recall but never let one in.
- `conf` is `confirmed`, `high`, `medium` or `low`. It is kept only in the file. For ranking, each word maps to a value in a settings file, which is Phase 3 work.
- When a fact rests on several pieces of evidence, it takes the strictest level, and one untrusted piece makes it untrusted.
- `keep` is `yes` or `pinned`. It puts a fact on the list that every conversation starts with. Missing means that search has to find it.
- An untrusted fact stops at `medium`. When its owner confirms it, `trust` becomes `yes` and `conf` can rise.

Phase 0 only defines and checks these labels. Which model may read what, and what is recalled automatically, are enforced from Phase 1.
