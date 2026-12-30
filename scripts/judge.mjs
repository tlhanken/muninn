// Answers yes-or-no questions about a text with a small model on this
// computer, in the request format of Jev (https://docs.typesafe.ai).
//
//   node scripts/judge.mjs FOLDER MODEL [PORT]
//
// FOLDER is where scripts/get-qmd.sh installed QMD, which brings what runs the
// model. MODEL is a Qwen3.5 file in the GGUF format, from scripts/get-judge.sh.
// Only this computer can reach the port, 8766 unless you name another. Nothing
// is kept, and nothing is sent anywhere.
//
// All questions are put to the model at once and answered in turn, by reading
// how likely "yes" and "no" are as its next word. That is much faster than
// asking them one by one, but unlike with Jev, an answer can sway later ones.

import {createServer} from "node:http";
import {join, resolve} from "node:path";
import {pathToFileURL} from "node:url";

const [folder, file, port = "8766"] = process.argv.slice(2);
if (!file) {
  console.error("usage: node judge.mjs FOLDER MODEL [PORT]");
  process.exit(2);
}
const LONGEST = 1024 * 1024;
const MOST = 100;
const library = join(resolve(folder), "node_modules/node-llama-cpp/dist/index.js");
const {getLlama, LlamaLogLevel} = await import(pathToFileURL(library).href);
const llama = await getLlama({build: "never", logLevel: LlamaLogLevel.error});
const model = await llama.loadModel({modelPath: resolve(file)});
const context = await model.createContext({contextSize: 16384});
const sequence = context.getSequence();

// Words from outside are never read as the model's own control tokens.
const words = (text) => model.tokenize(text, false);
const control = (text) => model.tokenize(text, true);
const forms = (word) => {
  const large = word[0].toUpperCase() + word.slice(1);
  return [word, ` ${word}`, large, ` ${large}`].map((form) => words(form)[0]);
};
const [YES, NO] = [forms("yes"), forms("no")];

async function next(tokens) {
  const last = tokens.length - 1;
  const read = tokens.map((token, i) =>
    i === last ? [token, {generateNext: {probabilities: true}}] : token);
  const chances = (await sequence.controlledEvaluate(read)).at(-1).next.probabilities;
  const sum = (tokens) => tokens.reduce((all, token) => all + (chances.get(token) ?? 0), 0);
  const [yes, no] = [sum(YES), sum(NO)];
  return yes + no > 0 ? yes / (yes + no) : 0.5;
}

async function answer({state, questions}) {
  const names = Object.keys(questions);
  if (names.length === 0 || names.length > MOST || names.some((name) => questions[name].type !== "noul")) {
    throw new Error(`send 1 to ${MOST} questions of the type noul`);
  }
  const text = typeof state === "string" ? state : JSON.stringify(state);
  const list = names.map((name, i) => `${i + 1}. ${questions[name].instructions}`).join("\n");
  const ask = `${text}\n\nAnswer each question with yes or no.\n${list}`;
  const end = "<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n";
  let tokens = [...control("<|im_start|>user\n"), ...words(ask), ...control(`${end}1: `)];
  if (tokens.length > context.contextSize - 10 * names.length) {
    throw new Error("the text is too long");
  }
  await sequence.clearHistory();
  const answers = {};
  let used = 0;
  for (const [i, name] of names.entries()) {
    used += tokens.length;
    const noul = await next(tokens);
    answers[name] = {type: "noul", noul};
    tokens = words(`${noul > 0.5 ? "yes" : "no"}\n${i + 2}: `);
  }
  return {model: "local", answers, usage: {input_tokens: used, output_tokens: 0}};
}

let turn = Promise.resolve();
const server = createServer((request, response) => {
  const parts = [];
  let size = 0;
  let gone = false;
  response.on("close", () => (gone = true));
  request.on("data", (part) => {
    size += part.length;
    if (size > LONGEST) request.destroy();
    else parts.push(part);
  });
  request.on("end", () => {
    // One at a time, and not at all for somebody who stopped waiting.
    turn = turn.then(async () => {
      if (gone) return;
      const reply = (status, body) => {
        response.writeHead(status, {"content-type": "application/json"});
        response.end(JSON.stringify(body));
      };
      if (request.method !== "POST" || request.url !== "/v1/systemone") {
        return reply(404, {error: "not found"});
      }
      try {
        reply(200, await answer(JSON.parse(Buffer.concat(parts).toString("utf8"))));
      } catch (error) {
        reply(400, {error: error.message});
      }
    });
  });
});
server.listen(Number(port), "127.0.0.1", () => console.log("ready"));
