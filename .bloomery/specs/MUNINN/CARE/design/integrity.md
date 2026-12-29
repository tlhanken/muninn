# Integrity

`muninn verify` compares each file with its own fingerprints, its count of entries and the last commit.

- An episode that disappears from the folder stays in every later commit, so it is named until someone puts it back.
- A backup is opened and compared, entry by entry, before it replaces the one before it.
