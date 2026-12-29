# Purge

This is the only case where Muninn destroys anything.

- The history of every repository is rewritten, and the old one is deleted.
- Fingerprints are made again, because an old one could be used to test guesses.
- Backups that Muninn made are replaced. A purge names every place that it cannot reach, such as a Git remote.
- Deleted files can remain on the disk until they are overwritten, which is one more reason to encrypt it.
