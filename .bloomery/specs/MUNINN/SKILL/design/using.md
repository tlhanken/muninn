# Using

A list has one line for each skill. With a task, a skill fits when it shares two words with it, and a word in the name or description counts twice. This is a simple rule and has not been measured.

Each use, success and failure is a line in `log.md`. The counts and the date of the last use are worked out from it. These lines are committed with the next change in the space.

Tidying follows Hermes. A skill that nobody used or changed for 14 days is stale and is listed last. After 30 days it is put away, which is a line in the log and nothing more. `muninn serve` tidies every ten minutes, `muninn mcp` when it starts, and `muninn tidy` by hand. What a person wrote, changed or wants to keep is never put away. Skills that overlap can be [merged](merging.md).

A report can carry a key. A program that was stopped halfway can send it again without counting twice.
