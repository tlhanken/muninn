# Page

A page is a Markdown file with a short header and fixed sections: Card, Slots, Facts, Relations and History.

- The file is the only copy of what it says. Reading and writing it must lose nothing, so the parser keeps the original text of every line and the writer changes only what was asked.
- The header holds `id`, `format`, `type` and `title`, then optional fields. A field the parser does not know is kept as it is.
- `format: 1` is the first v2 format. A newer number is refused instead of guessed at, because a wrong guess could damage the file.
- A file with no number is a v1 page. Phase 0 only has to read v1 pages and write them back unchanged. Turning them into v2 pages is Phase 5 work.
- Quarto pages may say `format: html`. A format that does not start with a digit is not a format number, so such a page counts as v1.
