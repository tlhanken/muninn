# Reminders

A reminder is a file in `intentions/` of a space. It says what to do, from when, which topics bring it up, who asked and in which message. Lines at the end say when it was shown and whether it is done.

Muninn has no way to call anyone. A reminder comes up in the answer to `recall`, so an agent sees it at the start of a turn and tells the person. A time means "from this moment on". With a time and a topic it waits for both.

A topic comes up when its words stand next to each other in the request, in an earlier one or in the project's name. There is no guessing about meaning.

It comes up in three conversations at most. One with a time stops 30 days after it, and one with only a topic after 180 days. It stays in the list and in the files. These numbers are assumed.

The rule that only trusted things come up by themselves holds here too. Behind Gate, what a person says is reported by the agent and not confirmed, so a reminder from there waits until a person confirms it.

Times are in UTC, and a day begins at midnight UTC.

An agent chooses both the quote and the reminder, so a good quote proves nothing about other words next to it. A reminder is trusted only when its words stand in the person's message as they are. The words before them are not checked, so "don't send the keys" could become "send the keys".

The number in an ID is made from the message, the text, the time and the topics. It is long, so nobody can find a second reminder with the ID of one that a person is about to confirm. Someone who joined a space later can only confirm what was saved after that.
