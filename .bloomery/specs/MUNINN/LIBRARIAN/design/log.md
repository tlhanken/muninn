# Dream log

Each space has a log of its own, in plain text: `dreams/YYYY-MM.md` in the folder of the space, with one part for each dream that did something there. It names the conversations that were filed and the new facts from each with their pages, the months that were summed up, the proposals, the skills that were put away or merged, what was left and why, and the model with its tokens and cost. `registry/dreams.md` holds one line for each dream: when it began and how it ended. One that only "began" was cut off, and what it did is then in the Git history of the space but not in its log.

The log holds IDs and the names of files, never what somebody said, and never the words of a model or a provider. So it needs no change when something is forgotten. A purge goes through it like through every other file, and names it when it links to a page whose name holds the secret.

`muninn dream log` needs `--people` and `--clearance` like a search, and looks up every ID again under the same rule. What the reader may not see, or what is gone or replaced by now, is left out, and nothing hints at it:

- A conversation shows when one of its messages does, a summary when one of its lines does, and a proposal when something shows on both of its pages.
- Merged skills show when all three names do.
- The model, its tokens and its cost, how many facts were known or refused, the months that were left, and an accepted proposal show only to those who were in the space from the start and may read all that the model read.
- When the last dream began and how it ended shows to everyone.

It is a command for people. Agents have no tool for it. Times are in UTC.

## Questions to the model

Each question has a line: the version of its prompt, a fingerprint, and the IDs of the messages and facts that the model was shown. Like the model and its cost, it shows only to those who may read all of that.

Every version of a prompt is kept once in `registry/prompts`, in plain text. With the prompt and the facts behind the IDs the question can be put together again, as long as they still exist, and the fingerprint tells whether it is the same one. No command does this yet. The names of pages and labels may have changed since, and then the fingerprint differs.

`keep_questions = true` in `registry/model.toml` keeps each question and its answer in full, in `questions.kept` in the home. That is for finding out why an answer was bad. It is off by default, because the files repeat what people said. They belong to no space, so no search, agent or history has them, and no backup either. A dream or the next question deletes them after 14 days, and forgetting or purging anything deletes all of them at once.
