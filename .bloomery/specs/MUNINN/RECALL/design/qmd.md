# QMD

[QMD](https://github.com/tobi/qmd) searches Muninn's memories when `registry/qmd.toml` names it. The owner chose QMD as the engine for now, and rebuilding what is needed of it in Rust stays possible later. That it is the original, version 2.9.0, and not the Rust port, is an assumed default: the original is the one that is widely used. It is the one part of Muninn that is not Rust.

- Muninn writes each entry and fact into a small Markdown file in `index.qmd`, inside its own home. These are copies. The folder can be deleted at any time and is left out of backups.
- The files are sorted into folders by space, level and trust. A question goes only to the folders that the conversation may read. Then every result is looked up again under the one access rule, so a mistake in QMD cannot show anything more.
- The file names are digests. QMD takes a name for a title, so a telling name would change the results.
- QMD runs in one Node process, started by Muninn and spoken to over its input and output. It listens on no port, and sends nothing anywhere.
- QMD's word search and its search by meaning are both asked, and their lists are joined by rank with what facts lead to. Muninn's own word search is left out, because adding it made the practice results slightly worse.
- QMD's `query` command also rewrites questions and ranks again with two more models. Without a graphics card that took far too long, and it scores by rank, so it cannot say that nothing fits. It is not used.
- Something counts as alike from 0.40. That was chosen with `golden-practice`. With no answer to find, it still returns something in half of the cases.
