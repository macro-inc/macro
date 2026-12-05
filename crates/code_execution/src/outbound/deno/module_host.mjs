// An ExecuteCode module's worker: no credentials, no files, no environment,
// and a network that reaches only the run's module proxy. It loads the
// module (module.ts) and answers the program's calls to its exported
// functions, one message per call. Messages both ways are JSON text; the
// program checks every reply, since anything here, this code included, is
// the module's to change.
import "./module_setup.mjs";
import {plainCopy} from "./plain.mjs";
import * as exports from "./module.ts";
import config from "./module_config.json" with {type: "json"};

const post = globalThis.postMessage.bind(globalThis);
const stringify = JSON.stringify.bind(JSON);
const parse = JSON.parse.bind(JSON);
const hasOwn = Object.hasOwn;
const MAX_ERROR_CHARS = 32 * 1024;
const cut = text => text.length <= MAX_ERROR_CHARS ? text : `${text.slice(0, MAX_ERROR_CHARS)}…`;
const functions = () => Object.keys(exports).filter(name => typeof exports[name] === "function");

globalThis.onmessage = async (event) => {
  let id;
  try {
    const request = parse(event.data);
    id = request.id;
    const {fn, args} = request;
    const exported = hasOwn(exports, fn) ? exports[fn] : undefined;
    if (typeof exported !== "function") {
      const names = functions();
      throw new Error(`the module exports no function ${stringify(fn)}; ${names.length ? `it exports ${names.join(", ")}` : "it exports no functions"}.`);
    }
    const value = stringify(plainCopy(await exported(...args), `What module.${fn} returned`));
    const bytes = new TextEncoder().encode(value).length;
    if (bytes > config.maxValueBytes) {
      throw new Error(`What module.${fn} returned is ${bytes} bytes as JSON; at most ${config.maxValueBytes} bytes cross to the program in one call. Return less.`);
    }
    post(`{"type":"reply","id":${stringify(id)},"value":${value}}`);
  } catch (error) {
    let message;
    try {
      message = error instanceof Error ? `${error.name}: ${error.message}` : String(error);
    } catch {
      message = "the module threw a value that has no text";
    }
    post(stringify({type: "reply", id, error: cut(message)}));
  }
};
