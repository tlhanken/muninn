# Meaning

A small open model, all-MiniLM-L6-v2, turns each text into numbers that are close when the meaning is. It runs inside Muninn on the owner's computer, in Rust, and sends nothing anywhere. It is optional: without `registry/meaning.toml`, only words are searched. That Muninn runs a model itself is an assumed default.

- The numbers are in the index and nowhere else. They are made from the files, so nothing is lost with them.
- Everything found by meaning passes the one access rule, before it is ranked.
- Lists by words, by meaning and by facts are joined by rank.
- Something is only close enough above a cut-off, which was chosen with `golden-practice`. When there is no answer, this search more often returns something that does not help than word search does.
- All numbers are compared one by one. That is quick for thousands of entries, but has not been tried with millions.
- On 2026-12-29 five texts gave the same numbers as ONNX Runtime with the original tokenizer. The tests cannot repeat that, because the model is too large for the repository.
- The model knows English best.
