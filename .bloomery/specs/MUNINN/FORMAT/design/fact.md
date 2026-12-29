# Fact

    - [f_8K1] drinks tea in the morning {since:2026-10 learned:2026-10-18 by:p_trevor via:stated conf:high level:private trust:yes ev:ep_0518#L42-43}

- The order is ID, statement, then one `{...}` block of labels. The label block is the last `{...}` on the line, so the statement may contain braces.
- Label order: `since until learned by via conf level trust ev seen replaced_by flag`.
- `learned by via conf ev` are required. `level` and `trust` have safe meanings when missing; see [Label](label.md).
- Dates are written as precisely as they are known: `2026`, `2026-10`, `2026-10-18` or `~2026-10`.
- A line that cannot be read is reported and kept. It is never dropped or repaired silently.
