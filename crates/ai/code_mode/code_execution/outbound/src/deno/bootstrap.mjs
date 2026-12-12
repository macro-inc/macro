import { Macro, gateRequests, limitSearches, observeRequests, sendVerbHeaders } from "@macro-inc/sdk";
import { plainCopy } from "./plain.mjs";

// Trusted bootstrap: credentials arrive once on stdin, then user code is imported
// dynamically so module reads are checked against the scratch-only read grant.
const write = Deno.stdout.writeSync.bind(Deno.stdout);
const exit = Deno.exit.bind(Deno);
const inspect = Deno.inspect.bind(Deno);
const stringify = JSON.stringify.bind(JSON);
const parse = JSON.parse.bind(JSON);
const encoder = new TextEncoder();
const decoder = new TextDecoder();
const isArray = Array.isArray;
const entries = Object.entries;
const hasOwn = Object.hasOwn;
// Each search is heavy for the search cluster's few threads, so a program that
// fans searches out makes every other user's search wait behind it. Four at once
// still lets a program with dozens of searches finish inside its deadline.
const SEARCHES_IN_FLIGHT = 4;
// Calls of one operation that, unfinished at the deadline, read as a loop.
const LOOP_HINT_CALLS = 50;
// Names the SDK handle a permission-gated program's request was made
// through: `<class>;id=<id>` (`macro_authorization::SDK_RECEIVER_HEADER`).
const SDK_RECEIVER_HEADER = "x-macro-sdk-receiver";
// main's session and execution, when a gated run's backstop made them.
let preparedContext;
// With a module, every frame starts with the run's frame key: its worker
// shares this process's stdout, and a line without the key is its output,
// never a frame. The key never leaves this realm.
let framePrefix = "";
function emit(frame) {
  const bytes = encoder.encode(`${framePrefix}${stringify(frame)}\n`);
  let offset = 0;
  while (offset < bytes.length) offset += write(bytes.subarray(offset));
}
// A promise that rejects before anything awaits or catches it (one started
// early and awaited after other work) makes Deno exit with no frame, and the
// run reads only "Deno exited without a result". Report the rejection instead.
globalThis.addEventListener("unhandledrejection", (event) => {
  event.preventDefault();
  // A reason whose string form throws (a null-prototype object) still reports.
  let reason;
  try {
    reason = String(event.reason);
  } catch {
    reason = inspect(event.reason, {colors: false, depth: 4, customInspect: false});
  }
  emit({
    type: "error",
    message: `${reason}\nThis promise rejected before the program awaited or caught it, which ends the run. Calls already started, writes included, may have taken effect: check what they did before running anything again. Await or catch each promise where it starts, or collect them with Promise.allSettled.`,
  });
  exit(0);
});
function cut(text, bytes) {
  const encoded = encoder.encode(text);
  return encoded.length <= bytes ? text : decoder.decode(encoded.subarray(0, bytes));
}
function outline(value, depth) {
  if (value === null) return "null";
  if (isArray(value)) {
    if (value.length === 0) return "[]";
    return `Array(${value.length}) of ${depth < 4 ? outline(value[0], depth + 1) : "..."}`;
  }
  if (typeof value !== "object") return typeof value;
  if (depth >= 4) return "{...}";
  const fields = entries(value);
  const shown = fields.slice(0, 20).map(([key, field]) => `${key}: ${outline(field, depth + 1)}`);
  if (fields.length > 20) shown.push(`...${fields.length - 20} more`);
  return `{${shown.join(", ")}}`;
}
// The result is read by a model: an oversized `data` becomes its outline and
// the start of its JSON instead of failing the whole run.
function resultFrame(value, limitBytes) {
  const text = stringify(value);
  const bytes = encoder.encode(text).length;
  if (bytes <= limitBytes) return {type: "result", value};
  // Outline the JSON form, so handles appear as what they serialize to.
  const json = parse(text);
  const wrapped = json !== null && typeof json === "object" && !isArray(json) && hasOwn(json, "data");
  const data = wrapped ? json.data : json;
  const summary = {
    truncated: true, bytes, limitBytes,
    outline: cut(outline(data, 0), limitBytes / 4),
    preview: cut(stringify(data) ?? "null", limitBytes / 4),
    hint: `The result was ${bytes} bytes, over the ${limitBytes}-byte limit, so only its outline and start are returned. Return only the fields and items you need, filter in code, or use batched reads such as macro.tasks.summaries and macro.initiatives.summaries.`,
  };
  return {type: "result", value: wrapped ? {...json, data: summary} : summary, summarized_from_bytes: bytes};
}
const consoleMethod = (level) => (...args) => emit({
  type: "log", level,
  message: args.map(value => typeof value === "string" ? value : inspect(value, {colors: false, depth: 4, customInspect: false})).join(" "),
});
// Node-compatible SDK dependencies lazily attach stream properties to console.
// Keep this object extensible; all emitted frames remain untrusted and bounded.
globalThis.console = {
  log: consoleMethod("info"), info: consoleMethod("info"),
  debug: consoleMethod("debug"), warn: consoleMethod("warn"), error: consoleMethod("error"),
};
// Sleeping to wait for something burns the execution deadline and blocks the
// turn. A worker would bring fresh timers; imports of node timer modules are
// remapped to timers.mjs.
// A function, not an arrow, so `new Worker(...)` reaches the throw.
// The bootstrap keeps one timer for itself: the loop report before the deadline.
const bootstrapTimeout = globalThis.setTimeout.bind(globalThis);
// Kept for the module's worker, the one worker a run may start.
const ModuleWorker = globalThis.Worker;
const revokePermission = Deno.permissions.revoke.bind(Deno.permissions);
const sleepBanned = (name) => function () {
  throw new Error(`${name} is unavailable in ExecuteCode: Custom timers are unsupported, including Promise.race deadline guards. The host already enforces the execution deadline (30 s by default in ExecuteCode). Use bounded batches with Promise.allSettled and return successful results with any failures before the deadline. Promise.allSettled does not add a timeout. To check back later, create a routine with macro.routines.create.`);
};
for (const name of ["setTimeout", "setInterval", "setImmediate", "Worker"]) globalThis[name] = sleepBanned(name);
AbortSignal.timeout = sleepBanned("AbortSignal.timeout");
Atomics.wait = sleepBanned("Atomics.wait");
Atomics.waitAsync = sleepBanned("Atomics.waitAsync");
// The program's module runs in a worker with every permission off except
// network to the run's module proxy, which reaches only the public
// internet. This realm then gives up that address, so only the worker has
// it. The program calls the module through `module`, a stand-in whose
// every function sends plain data and receives plain data, as JSON text.
async function startModule(config) {
  framePrefix = `${config.frameKey} `;
  const worker = new ModuleWorker(new URL("./module_host.mjs", import.meta.url).href, {
    type: "module",
    name: "module",
    deno: {permissions: {net: [config.proxy], read: false, write: false, env: false, run: false, ffi: false, sys: false, import: false}},
  });
  const pending = new Map();
  let nextId = 0;
  let calls = 0;
  let broken;
  const stop = (why) => {
    if (broken) return;
    broken = why;
    worker.terminate();
    for (const waiting of pending.values()) waiting.reject(new Error(why));
    pending.clear();
  };
  const bytesOf = (text) => encoder.encode(text).length;
  // A reply's envelope beside the value it carries.
  const maxMessageBytes = config.maxValueBytes + 1024;
  worker.onmessage = (event) => {
    const data = event.data;
    if (typeof data !== "string" || bytesOf(data) > maxMessageBytes) {
      return stop(`The module stopped: it sent a message over the ${config.maxValueBytes}-byte limit, or one that isn't a reply. Return less from each call.`);
    }
    let message;
    try {
      message = parse(data);
    } catch {
      return stop("The module stopped: it sent a message that isn't JSON.");
    }
    if (message?.type === "log") {
      const level = ["debug", "info", "warn", "error"].includes(message.level) ? message.level : "info";
      emit({type: "log", level, message: `module: ${String(message.message)}`});
      return;
    }
    const waiting = message?.type === "reply" ? pending.get(message.id) : undefined;
    if (!waiting) return stop("The module stopped: it sent a reply to no call.");
    pending.delete(message.id);
    if (typeof message.error === "string") waiting.reject(new Error(`module.${waiting.fn} failed: ${message.error}`));
    else waiting.resolve(message.value ?? null);
  };
  worker.onmessageerror = () => stop("The module stopped: it sent a message that can't be read.");
  worker.onerror = (event) => {
    // Otherwise the worker's error ends this process too.
    event.preventDefault();
    stop(`The module failed: ${event.message}`);
  };
  // After the handlers: the worker may fail to load while this waits.
  await revokePermission({name: "net", host: config.proxy});
  const call = (fn, args) => {
    if (broken) return Promise.reject(new Error(broken));
    if (++calls > config.maxCalls) {
      return Promise.reject(new Error(`This program called its module more than ${config.maxCalls} times. Pass the module lists and do the work in fewer calls.`));
    }
    let text;
    try {
      text = stringify(plainCopy(args, `module.${fn}'s arguments`));
    } catch (error) {
      return Promise.reject(error);
    }
    if (bytesOf(text) > config.maxValueBytes) {
      return Promise.reject(new Error(`module.${fn}'s arguments are ${bytesOf(text)} bytes as JSON; at most ${config.maxValueBytes} bytes cross to the module in one call.`));
    }
    const id = ++nextId;
    return new Promise((resolve, reject) => {
      pending.set(id, {fn, resolve, reject});
      worker.postMessage(`{"id":${id},"fn":${stringify(fn)},"args":${text}}`);
    });
  };
  // Any name is a function of the module's; one it doesn't export fails when
  // called, naming those it does. `then` is none, so `await module` is the
  // stand-in itself.
  return new Proxy(Object.freeze(Object.create(null)), {
    get: (_, name) => typeof name === "string" && name !== "then" ? (...args) => call(name, args) : undefined,
    set: () => false,
    defineProperty: () => false,
  });
}
// A static import of a blocked built-in fails to link before unavailable.mjs
// can throw; the catch below explains it the same way.
const unavailable = new Set(entries(parse(Deno.readTextFileSync(new URL("./imports.json", import.meta.url))).imports)
  .filter(([, target]) => target === "./unavailable.mjs").map(([specifier]) => specifier));
try {
  const {maxResultBytes, maxCallsPerOperation, remainingMs, operations, unattended, module: moduleConfig, approvedMethods, ...context} = await new Response(Deno.stdin.readable).json();
  // A permission-gated run's backstop (backstop.mjs), set before the program
  // loads; a run without an approved set has none and runs as before.
  let backstop;
  // Started first, so npm packages load while the program does.
  const module = moduleConfig ? await startModule(moduleConfig) : undefined;
  // A dry run answers each write with an empty result, so it shows what the
  // program would do. Operations missing from the catalog count as writes.
  const dryRun = unattended?.dryRun === true;
  const catalog = new Map((operations ?? []).map(operation => [operation.key, operation]));
  const routes = (operations ?? []).map(operation => ({
    ...operation,
    pattern: new RegExp(`${operation.path.replace(/[.*+?^$()|[\]\\]/g, "\\$&").replace(/\{[^}]+\}/g, "[^/]+")}$`),
  }));
  // A program stuck in a loop (reading the same thread over and over, walking
  // every page of a search for a match that never comes) would call one API
  // until the deadline and end with only "timed out", which tells the agent
  // nothing. So the run stops, naming the operation, when one operation passes
  // its budget, or near the deadline if one has been called often enough to
  // look like a loop. Either way it stops at once, even if the program catches
  // errors: a catch-and-retry loop must not spin on to the deadline.
  const calls = new Map();
  const mostCalled = () => {
    let top = ["", 0];
    for (const entry of calls) if (entry[1] > top[1]) top = entry;
    return top;
  };
  const advice = "Calls already started, writes included, may have taken effect: check what they did before running anything again. Then rewrite the program: stop iterating once you have what you need (break out of for await loops), read each item once and reuse it, prefer list and batch reads over one read per item, or narrow the search.";
  const stop = (message) => {
    emit({type: "error", message});
    exit(0);
  };
  gateRequests(({service, operation}) => {
    const key = `${service}.${operation}`;
    const count = (calls.get(key) ?? 0) + 1;
    if (count > maxCallsPerOperation) {
      stop(`Stopped: this program called ${key} more than ${maxCallsPerOperation} times, so it is probably looping. ${advice} A job that truly needs more calls of one operation must be split into smaller jobs.`);
    }
    calls.set(key, count);
    if (dryRun && catalog.get(key)?.write !== false) return {skip: {data: {}}};
    return undefined;
  });
  if (remainingMs > 0) {
    const timer = bootstrapTimeout(() => {
      const [key, count] = mostCalled();
      if (count >= LOOP_HINT_CALLS) {
        stop(`Stopped near the deadline: this program called ${key} ${count} times and did not finish, so it may be looping, or the job is too big for one run. ${advice}`);
      }
    }, remainingMs - Math.min(1500, remainingMs / 4));
    Deno.unrefTimer(timer);
  }
  const originalFetch = globalThis.fetch.bind(globalThis);
  sendVerbHeaders(true);
  // `--allow-net` lets `host.` through as `host`, but the URL keeps the dot.
  const originOf = (url) => {
    const parsed = new URL(url);
    parsed.hostname = parsed.hostname.replace(/\.$/, "");
    return parsed.origin;
  };
  const origins = new Set(Object.values(context.hosts).map(originOf));
  const normalized = (url) => {
    const parsed = new URL(url);
    parsed.hostname = parsed.hostname.replace(/\.$/, "");
    return parsed.href;
  };
  // A run reaches only its forwarder: a request to a host's base is sent to
  // that service under the forwarder, longest base first. The forwarder sets
  // the mark and trace context again outside this realm.
  const forwarded = Object.entries(context.forwarder ?? {})
    .map(([service, local]) => [context.hosts[service].replace(/\/$/, ""), local])
    .sort(([left], [right]) => right.length - left.length);
  globalThis.fetch = (input, init) => {
    const request = new Request(input, init);
    // Every request to an SDK origin, whatever credential it carries.
    if (origins.has(originOf(request.url))) {
      // Marks the request as a program's, not a person's in the app, so an API
      // can ask it to confirm what a person would have chosen by opening it.
      request.headers.set("x-macro-code-execution", "1");
      // The handle a gated program's call went through, so the backend can
      // refuse one whose class isn't what its id really is.
      const handle = backstop?.handle();
      if (handle) request.headers.set(SDK_RECEIVER_HEADER, `${handle.receiver};id=${handle.id}`);
      // A dry run's backstop: a request to an SDK origin that didn't come
      // through the gate is sent only if a read matches its route.
      if (dryRun && request.method !== "GET" && request.method !== "HEAD") {
        const path = new URL(request.url).pathname;
        const read = routes.some(route => route.method === request.method && route.pattern.test(path) && !route.write);
        if (!read) return Promise.reject(new Error("A dry run doesn't send changes."));
      }
    }
    // `host.` is forwarded as `host`, as its origin was marked above.
    const url = normalized(request.url);
    for (const [base, local] of forwarded) {
      if (url === base || url.startsWith(`${base}/`) || url.startsWith(`${base}?`)) {
        return originalFetch(new Request(`${local}${url.slice(base.length)}`, request));
      }
    }
    return originalFetch(request);
  };
  const activeRequests = new Set();
  let observedRequests = 0;
  observeRequests(value => {
    // A gated operation reports once, as skipped or refused, with no start.
    if (value.status === "started" || value.status === "skipped" || value.status === "refused") {
      if (++observedRequests > 128) {
        if (observedRequests === 129) emit({type: "progress", value: {truncated: true}});
        return;
      }
      if (value.status === "started") activeRequests.add(value.id);
    } else if (!activeRequests.delete(value.id)) return;
    emit({type: "progress", value});
  });
  limitSearches(SEARCHES_IN_FLIGHT);
  const macro = new Macro({token: context.token, hosts: context.hosts, webAppUrl: context.webAppUrl});
  // A literal dynamic import joins Deno's initial static graph, bypassing read
  // permissions. Compute this specifier so the entire generated graph is loaded
  // at runtime and every local module read requires the scratch permission.
  const program = new URL("./main.ts", import.meta.url).href;
  // Every request must go through the fetch above, which marks it as the
  // program's and holds back a dry run's writes. Nothing else may reach the
  // network (raw sockets, listeners, websockets), start a realm with its own
  // fetch (workers), or reach Node's or Deno's internals past the import map.
  for (const name of ["connect", "connectTls", "startTls", "listen", "listenTls", "serve", "serveHttp", "upgradeWebSocket"]) {
    Object.defineProperty(Deno, name, {value: undefined});
  }
  delete Deno[Deno.internal];
  for (const name of ["WebSocket", "EventSource"]) globalThis[name] = undefined;
  // An unattended program gets no Worker at all; an attended one keeps the
  // Worker above, which throws like a timer.
  if (unattended) globalThis.Worker = undefined;
  // `node:process` exports its own getBuiltinModule, so the import map blocks
  // that module too.
  if (globalThis.process) {
    for (const name of ["getBuiltinModule", "binding"]) globalThis.process[name] = undefined;
  }
  if (approvedMethods) {
    const {installBackstop, hardenIntrinsics} = await import(new URL("./backstop.mjs", import.meta.url).href);
    const contextHandles = {};
    if (!unattended && context.sessionId) {
      contextHandles.session = macro.agentSessions.byId(context.sessionId);
      if (context.executionId) contextHandles.execution = contextHandles.session.codeExecutions.byId(context.executionId);
    }
    backstop = installBackstop({
      kinds: parse(Deno.readTextFileSync(new URL("./kinds.json", import.meta.url))),
      approved: approvedMethods,
      emit,
      context: contextHandles,
    });
    hardenIntrinsics();
    preparedContext = contextHandles;
  }
  const { main } = await import(program);
  let value;
  if (unattended) {
    if (typeof main !== "function") throw new Error("Export an async main(context: StepContext) function.");
    // Never the credential, hosts or trace context: only the SDK and the step's inputs.
    const args = {...unattended.arguments, macro};
    // A routine's entity knob arrives as its item marked `$entity`; code gets
    // the SDK's handle for it, never the id. One call per kind, as
    // routine_program's `EntityKind::factory` names it.
    if (args.knobs) {
      const handles = {
        channel: (id) => macro.channels.byId(id),
        document: (id) => macro.documents.byId(id),
        project: (id) => macro.projects.byId(id),
        database: (id) => macro.databases.byId(id),
        user: (id) => macro.users.byId(id),
        task: (id) => macro.tasks.byId(id),
        email_thread: (id) => macro.email.byId(id),
        chat: (id) => macro.chats.byId(id),
        crm_company: (id) => macro.crm.companyById(id),
        crm_contact: (id) => macro.crm.contactById(id),
        initiative: (id) => macro.initiatives.byId(id),
      };
      args.knobs = Object.fromEntries(Object.entries(args.knobs).map(([name, knob]) => {
        const item = knob?.$entity;
        if (!item) return [name, knob];
        const handle = Object.hasOwn(handles, item.type) ? handles[item.type] : undefined;
        if (!handle) throw new Error(`Knob ${name} names a ${item.type}, which code can't use.`);
        return [name, handle(item.id)];
      }));
    }
    // A routine's sub-routines arrive as their ids; code gets a `spawn` for
    // each, which creates one through the SDK.
    args.subRoutines = Object.fromEntries((Array.isArray(args.subRoutines) ? args.subRoutines : [])
      .map((id) => [id, {spawn: (options) => macro.routines.spawn(id, options)}]));
    args.inputs ??= {};
    value = await main(args);
  } else {
    // A gated run's backstop already made (and wrapped) them.
    const session = preparedContext ? preparedContext.session : context.sessionId ? macro.agentSessions.byId(context.sessionId) : undefined;
    const execution = preparedContext ? preparedContext.execution : session && context.executionId ? session.codeExecutions.byId(context.executionId) : undefined;
    if (typeof main !== "function") throw new Error("Export an async main(context: CodeContext) function.");
    value = await main(module ? {...context, macro, session, execution, module} : {...context, macro, session, execution});
  }
  if (unattended) {
    // A step's output feeds later steps whole; one too large fails instead
    // of being summarized.
    const bytes = encoder.encode(stringify(value ?? null) ?? "null").length;
    if (bytes > maxResultBytes) {
      emit({type: "error", message: `The step's output is ${Math.ceil(bytes / 1024)} KB as JSON; a step's output can be at most ${Math.floor(maxResultBytes / 1024)} KB. Return only what later steps need.`});
      exit(0);
    }
    emit({type: "result", value: value ?? null});
  } else {
    emit(resultFrame(value ?? null, maxResultBytes));
  }
  exit(0);
} catch (error) {
  const link = /^SyntaxError: The requested module '([^']+)' does not provide an export named/.exec(String(error));
  const message = link && unavailable.has(link[1])
    ? `Error: ${link[1]} is unavailable in ExecuteCode. Make requests with fetch or the macro SDK.`
    : String(error);
  emit({type: "error", message});
  exit(0);
}
