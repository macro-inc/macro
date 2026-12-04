// First thing an ExecuteCode module's worker loads, before the module: it
// sends console output to the program as log messages, and sends every
// fetch through the run's module proxy, the one address the worker may
// connect to. The proxy refuses Macro's hosts and private addresses and
// follows no redirects; this fetch follows them, each hop through the proxy.
// None of this is the boundary (the worker's permissions and the proxy
// are): the module can undo it and only loses its own fetch and logs.
import config from "./module_config.json" with {type: "json"};

const post = globalThis.postMessage.bind(globalThis);
const stringify = JSON.stringify.bind(JSON);
const inspect = Deno.inspect.bind(Deno);
const nativeFetch = globalThis.fetch.bind(globalThis);
// A log message is cut well below what the program accepts in one message.
const MAX_LOG_CHARS = 32 * 1024;
const MAX_REDIRECTS = 20;
const REDIRECTS = new Set([301, 302, 303, 307, 308]);

const consoleMethod = (level) => (...args) => {
  const message = args.map(value => typeof value === "string" ? value : inspect(value, {colors: false, depth: 4, customInspect: false})).join(" ");
  post(stringify({type: "log", level, message: message.length <= MAX_LOG_CHARS ? message : `${message.slice(0, MAX_LOG_CHARS)}…`}));
};
globalThis.console = {
  log: consoleMethod("info"), info: consoleMethod("info"),
  debug: consoleMethod("debug"), warn: consoleMethod("warn"), error: consoleMethod("error"),
};

const proxy = `http://${config.proxy}/`;
globalThis.fetch = async (input, init) => {
  const request = new Request(input, init);
  let url = request.url;
  let method = request.method;
  let body = method === "GET" || method === "HEAD" ? undefined : await request.arrayBuffer();
  for (let hop = 0; ; hop++) {
    const headers = new Headers(request.headers);
    headers.set(config.targetHeader, url);
    const response = await nativeFetch(proxy, {method, headers, body, redirect: "manual", signal: request.signal});
    const refused = response.headers.get(config.refusedHeader);
    if (refused !== null) {
      throw new TypeError(`fetch ${url} was refused: ${await response.text()}`);
    }
    if (response.headers.get(config.failedHeader) !== null) {
      await response.body?.cancel();
      throw new TypeError(`fetch ${url} failed: the host did not answer`);
    }
    const location = response.headers.get("location");
    if (REDIRECTS.has(response.status) && location !== null && request.redirect !== "manual") {
      if (request.redirect === "error") throw new TypeError(`fetch ${url} was redirected, and its redirect mode is "error"`);
      if (hop >= MAX_REDIRECTS) throw new TypeError(`fetch ${request.url} was redirected more than ${MAX_REDIRECTS} times`);
      await response.body?.cancel();
      url = new URL(location, url).href;
      // As fetch does: a 303, or a 301 or 302 after a POST, becomes a GET
      // without a body.
      if ((response.status === 303 && method !== "HEAD") || ((response.status === 301 || response.status === 302) && method === "POST")) {
        method = "GET";
        body = undefined;
      }
      continue;
    }
    Object.defineProperty(response, "url", {value: url});
    Object.defineProperty(response, "redirected", {value: hop > 0});
    return response;
  }
};
