# Change

`--by` is taken at its word, as in `muninn confirm`. Whoever can run the command could also edit the files.

- Text from standard input counts as pasted, because nobody types into a pipe. `--source typed` says otherwise.
- `forget` hides a fact and keeps its line. Only `purge` takes words out of the files and their history.
- The rules for `correct` and `forget` are in [Filing facts](../../CATALOG/design/hand.md).
