# Tools

Whoever starts the server sets who is present, which agent this is and what its model may read. There is no tool to confirm, purge or change any of these.

`recall` is for a program that asks once at the start of each turn, before its model has said anything. It follows the rules for what Muninn offers by itself, so untrusted notes and the conversation that is going on are left out. `search` is for an agent that is looking for something, and marks what is untrusted.

`recall` also takes `earlier` (the last three requests, 2,000 characters each), `project` (a name of up to 200 characters) and `seen` (500 IDs). Longer ones are cut. All are optional. The answer then has `recommended`, whose items look like those in `facts` and `entries` and add `kind` and `why`.

`save_messages` is for a program that sees the whole conversation. Behind Gate a sandbox may hold more than that program, so a person's words are kept as reported and untrusted there. A program that runs as the owner can be started with `--vouch`, and then a message from a person counts as typed. Tool text and pastes are always untrusted. The skill tools are described under Skills. Any of those messages may be the agent's own and repeat what it was shown, so all of them get the strictest level so far and go only to people who may know it all. Messages come in order. One that claims to be older than what was saved before it gets the time of that one.

`standing_facts` is for a program that builds the first prompt of a conversation. It sends the IDs back in `seen`, so that `recall` leaves them out. `keep_fact` adds one. The rules are under Catalog, in Kept facts. There is no tool to pin, confirm or take back a fact.

`timeline` is for questions about the past. It tells at most the latest 50 facts about one page and says how many it left out. The rules are under Recall, in History.
