// Lets Muninn use QMD's own library. Reads one JSON request per line and
// writes one JSON answer per line. Answers begin with "muninn ", because
// llama.cpp may print to the same place.
import { readdirSync } from "node:fs";
import { join } from "node:path";
import { createInterface } from "node:readline";

// llama.cpp is tried out in a copy of this process, which must not run this
// program again.
process.execArgv = [];
const { createStore, Maintenance } = await import("@tobilu/qmd");

const [root, model] = process.argv.slice(1);
const memories = join(root, "memories");
const folders = () => readdirSync(memories).sort();
const collection = (name) => ({ path: join(memories, name), pattern: "*.md" });
const known = new Set(folders());
const store = await createStore({
  dbPath: join(root, "index.sqlite"),
  config: {
    collections: Object.fromEntries(folders().map((n) => [n, collection(n)])),
    models: { embed: model },
  },
});

async function refresh({ milliseconds }) {
  const now = new Set(folders());
  for (const name of known) {
    if (!now.has(name)) {
      await store.removeCollection(name);
      known.delete(name);
    }
  }
  for (const name of now) {
    if (!known.has(name)) {
      await store.addCollection(name, collection(name));
      known.add(name);
    }
  }
  const { needsEmbedding } = await store.update();
  // QMD keeps the text of files that are gone until it is told to clean up.
  const care = new Maintenance(store.internal);
  care.deleteInactiveDocs();
  care.cleanupOrphanedContent();
  care.cleanupOrphanedVectors();
  care.optimizeFts();
  if (needsEmbedding > 0) {
    const signal = milliseconds ? AbortSignal.timeout(milliseconds) : undefined;
    try {
      await store.embed({ signal });
    } catch (error) {
      // Out of time, or another process is reading. The rest comes later.
      if (!signal?.aborted && error.name !== "EmbedLockBusyError") throw error;
    }
  }
  return { left: (await store.getStatus()).needsEmbedding };
}

async function search({ text, words, collections, limit, enough }) {
  const options = { collections, limit };
  const names = (found) =>
    found.map((one) => one.filepath.split("/").pop().replace(/\.md$/, ""));
  const alike = await store.searchVector(text, options);
  return {
    meaning: names(alike.filter((one) => one.score >= enough)),
    words: words ? names(await store.searchLex(words, options)) : [],
  };
}

const answer = (value) =>
  process.stdout.write(`\nmuninn ${JSON.stringify(value)}\n`);
answer({ ready: true });
for await (const line of createInterface({ input: process.stdin })) {
  const request = JSON.parse(line);
  try {
    answer(await (request.search ? search(request.search) : refresh(request.refresh)));
  } catch (error) {
    answer({ error: String(error.message ?? error) });
  }
}
await store.close();
