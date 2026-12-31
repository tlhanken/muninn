# Skills

A skill says how to do something. It lives in the space of the people who may know it:

```
skills/restart-the-pump/
  skill.md        what is used now
  versions/1.md   every version there ever was
  log.md          when it was used, undone or put away
```

`skill.md` is a copy of one of the versions. The header has a name, a description of at most 60 characters, the version, who wrote it, its level and the quotes it was learned from. Everything below the header is the writer's text and is kept byte for byte.

A person can write `skill.md` with a text editor. Only the description and the text are needed. When `skill.md` differs from its version, somebody changed it by hand, so it counts as a person's. Nothing is stored anywhere else, so the folder can be copied, read and searched without Muninn.
