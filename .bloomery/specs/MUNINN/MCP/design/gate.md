# Gate

`muninn serve` listens on a Unix socket for Gate, the only way out of an agent's
sandbox. This handover is an assumed default and still open to change.

- The kernel says which user opened a connection, and only Gate's user is
  answered. Muninn needs a user of its own, apart from Gate's and the agents'.
- Gate removes every header beginning with `Gate-` that an agent sent, and adds
  one `Gate-Caller` header to each request. It holds base64url JSON:

      {"version":1,"instance":"coder-1-20261229t083000z-7k2m","agent":"coder",
       "people":["alex"],"clearance":"private"}

- `instance` is one run and is never used again. Muninn treats it as one
  conversation, so an agent's words cannot reach someone who may not know what
  that run was shown.
- `people` is everyone who can read the agent's replies, including through
  another agent. When it is empty, nobody knows who that is, and Muninn neither
  searches nor saves.
- `clearance` is what the agent's model may read. When it is missing, it is
  `open`.
- Muninn adds `p_` and `a_` to the names itself, so a person can never be the
  name of an agent. Everyone has to be in the registry.
- Each POST to `/mcp` gets one JSON answer, without streams or sessions.

A second machine would need another proof than the user of a connection.
