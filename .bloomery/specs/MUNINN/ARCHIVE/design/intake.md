# Intake

A message is on disk before Muninn says that it is saved.

- Every line of a message is written after `> `, so nothing in it can be mistaken for the start of another message.
- Each entry has a fingerprint of its words, speaker, time and origin. An entry cut short by a crash fails it and does not count as stored, so the client's second attempt is kept.
- The client's own ID for an entry makes it safe to send it again.
- Several programs may use one home. Each change holds the home's lock, so there is no server that has to be running.
