# Working on Muninn v2

- Run `just check` (it runs `bloomery check`) before you commit. After changing a `Cargo.toml`, run `bloomery sync`.
- Each requirement in `.bloomery/specs` needs a test that carries its ID. Change the requirement first, then the code.
- The files are the only copy of what they say. Nothing may exist only in an index, and a page is never rewritten beyond the line that changed.
- After changing the vocabulary, run `muninn schema > packages/rust/libs/muninn-vocab/schema/extraction.json`.
- Run the Hermes adapter tests as its README says. `bloomery check` does not run them.
- Use only made-up people and facts in tests. This repository is public.
- `main` holds version 1, which is in use. Do not push to it.
