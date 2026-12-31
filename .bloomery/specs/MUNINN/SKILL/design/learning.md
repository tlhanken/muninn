# Learning

Muninn does not decide what is worth learning. An agent's program notices a lesson and sends the skill with one to five quotes. Muninn looks for each quote in the messages that were saved in the same conversation, and refuses the skill when one is missing.

The owner decided that learned skills are used without approval and can be undone. What limits the damage:

- Where words were said first decides what they are. If all quotes first came from a tool or a paste, the skill is refused, because a web page could have written them. An agent that repeats them later does not make them its own. This is our assumption, and the owner may drop it.
- A skill that holds a line of 25 letters or more from a tool or a paste is refused too, even next to a good quote. An agent that found a useful command on a page has to say in its own words what it does with it. The description is held to the same rule, and so is text that recall brought in from an earlier conversation. Shorter or changed lines are let through, so a client should still check for itself what counts as proof. A page's line with `Always` put in front gets through, for example.
- An agent cannot change what a person wrote.
- Behind Gate, Muninn has only the client's word for who said what, and an agent can write its own proof with `note`. The sandbox is what limits such an agent, so its skills are used only in there. Its pages say `trust: no`. `muninn skill confirm NAME VERSION` lets agents outside use that version, and from then on the sandbox can no longer change it.
- A name that was undone cannot be used again until a person restores the skill, so the same lesson does not return by itself. A later change that was undone is refused too when its text or its key is the same.

This does not stop an agent that was fooled earlier and now says the wrong thing in its own words. Such a skill shows its quotes, and undo is the answer to it.

Whatever an agent writes may repeat anything it has seen. So a skill goes to the people who may know the whole conversation, at its strictest level. A conversation is private unless marked, so a model that may read only open data cannot learn skills from it, and is told so.

An undo takes back the version in use. Going further back means undoing again. Numbers are never used again, so a program that holds an old number cannot change the wrong version.

An agent outside cannot see a skill that was learned behind Gate, but the name is taken all the same. It is told so and can use another name.
