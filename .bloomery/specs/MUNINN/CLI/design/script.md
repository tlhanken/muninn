# Script

Muninn, Huginn, Gladsheim and Gate use the same rules, so a script can treat them alike.

- With `--json` there is exactly one document, also after a mistake: `{"error": "...", "code": "..."}`.
- Characters that hide or reorder text are written out as `\u202e` and the like. In JSON they keep their meaning.
- 0 means all is well, 1 that a problem was found, and 2 that the command could not run.
- `mcp`, `serve` and `hook` speak a language of their own and refuse `--json`.
