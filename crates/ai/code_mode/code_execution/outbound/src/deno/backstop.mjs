// The runtime backstop of a permission-gated run, in audit mode: loaded only
// when the run carries the set of SDK members the analyzer approved. It
// wraps every member of every SDK class the kind table lists, so each call
// the program makes records its key as the analyzer names it (`tasks.create`,
// `Task.rename`, `Task.name` for a lazy field, `Task.access.grant` for a
// sub-object), and a request-making call outside the approved set is reported
// (never refused: audit mode). Calls the SDK makes itself (a method calling
// another, a stream fetching its next page) are not the program's and aren't
// recorded: a call counts only when the frame calling it is outside the SDK
// and this runtime. It also tells the bootstrap's fetch which handle the
// program called through, so a backend can check the handle's class against
// the entity its id really is (`x-macro-sdk-receiver`).
import { sdkReceivers } from "@macro-inc/sdk";
import { AsyncLocalStorage } from "node:async_hooks";

const getPrototypeOf = Object.getPrototypeOf;
const getOwnPropertyDescriptor = Object.getOwnPropertyDescriptor;
const getOwnPropertyNames = Object.getOwnPropertyNames;
const defineProperty = Object.defineProperty;
const hasOwn = Object.hasOwn;
const freeze = Object.freeze;
const apply = Reflect.apply;
const ErrorConstructor = Error;
// A frame of the SDK bundle or of this runtime: a call from one is the SDK's.
const RUNTIME_FRAME = /\/(?:sdk|bootstrap|backstop)\.mjs:\d+:\d+\)?$/;
// A built-in's frame (`Array.map`, `new Promise`) says nothing about who called.
const NATIVE_FRAME = /\((?:<anonymous>|native)\)$|^\s*at (?:async )?(?:new )?[\w.$<>]+ \(?<anonymous>\)?$/;
// Keys are receiver and member names; anything else is not a key.
const KEY = /^[A-Za-z_$?][\w$.?]{0,255}$/;
// A handle id the backend can compare, sent beside its class.
const HANDLE_ID = /^[\w-]{1,128}$/;

/**
 * Wrap the SDK for audit. `kinds` is the kind table, `approved` the keys the
 * program may call, `emit` writes a frame to the host, and `context` holds
 * the objects main receives (their object-literal sub-objects are per
 * instance, so they are wrapped here). Returns `handle()`, the class and id
 * of the handle the current call went through, if any.
 */
export function installBackstop({kinds, approved, emit, context}) {
  const receivers = kinds.receivers;
  const approvedKeys = new Set(approved);
  const called = new Set();
  const current = new AsyncLocalStorage();

  // Each SDK class's prototype, and the receivers it backs.
  const byPrototype = new Map();
  for (const [name, entry] of Object.entries(sdkReceivers)) {
    if (!hasOwn(receivers, name)) continue;
    const prototype = entry.class.prototype;
    if (!byPrototype.has(prototype)) byPrototype.set(prototype, []);
    byPrototype.get(prototype).push(name);
  }
  // Objects whose receiver is known exactly: object-literal sub-objects, and
  // sub-objects told apart by their owner.
  const tagged = new WeakMap();

  const memberOf = (receiver, name) => {
    const member = receivers[receiver]?.members?.[name];
    return member === undefined || member === "hidden" ? undefined : member;
  };
  const isFree = (member) => member.call ? member.call.request === false : member.prop.request !== true;
  const isClass = (receiver) => typeof receivers[receiver]?.class === "string";

  // The receivers `value` can be: its tag, or those of its nearest SDK class,
  // narrowed by the owner a sub-object was built with.
  const receiversOf = (value, depth = 0) => {
    if (value === null || (typeof value !== "object" && typeof value !== "function")) return [];
    const tag = tagged.get(value);
    if (tag) return [tag];
    let found = [];
    for (let prototype = getPrototypeOf(value); prototype; prototype = getPrototypeOf(prototype)) {
      const backs = byPrototype.get(prototype);
      if (backs) {
        found = backs;
        break;
      }
    }
    if (found.length < 2 || depth > 3) return found;
    const owned = found.filter((receiver) => {
      const fields = sdkReceivers[receiver]?.owner;
      if (!fields) return false;
      const dot = receiver.lastIndexOf(".");
      const [owner, property] = [receiver.slice(0, dot), receiver.slice(dot + 1)];
      return fields.some((field) => {
        const held = getOwnPropertyDescriptor(value, field)?.value;
        return receiversOf(held, depth + 1).includes(owner) && memberOf(owner, property) !== undefined;
      });
    });
    if (owned.length === 1) tagged.set(value, owned[0]);
    return owned.length ? owned : found;
  };

  // Whether the frame that called the wrapper is the program's. Built-ins'
  // frames are skipped, so `ids.map(macro.users.byId)` is the program's.
  const fromProgram = () => {
    const limit = ErrorConstructor.stackTraceLimit;
    ErrorConstructor.stackTraceLimit = 12;
    const stack = new ErrorConstructor().stack;
    ErrorConstructor.stackTraceLimit = limit;
    const lines = typeof stack === "string" ? stack.split("\n") : [];
    for (let index = 1; index < lines.length; index++) {
      const line = lines[index];
      if (line.includes("/backstop.mjs:")) continue;
      if (NATIVE_FRAME.test(line)) continue;
      return !RUNTIME_FRAME.test(line);
    }
    return true;
  };

  const record = (key, approvedCall) => {
    if (called.has(key) || !KEY.test(key)) return;
    called.add(key);
    emit({type: "method", key, approved: approvedCall});
  };

  // Record a call of `name` on `self`, whose wrapper serves `fallback`
  // receivers when `self` names none: the key the analyzer would report, and
  // whether the approved set allows it. A sub-object reached two ways
  // (`view.table` and `macro.crm…table`) is the same object at run time, so
  // any of its keys being approved approves the call.
  const audit = (self, name, fallback) => {
    let candidates = receiversOf(self).filter((receiver) => memberOf(receiver, name) !== undefined);
    if (!candidates.length) candidates = fallback;
    const keys = candidates.map((receiver) => `${receiver}.${name}`);
    const approvedKey = keys.find((key) => approvedKeys.has(key));
    const member = memberOf(candidates[0], name);
    const free = member !== undefined && candidates.every((receiver) => isFree(memberOf(receiver, name) ?? member));
    const key = approvedKey ?? keys.find((_, index) => isClass(candidates[index])) ?? keys[0] ?? `?.${name}`;
    record(key, approvedKey !== undefined || free);
    wrapLiterals(self);
    return handleOf(self, candidates);
  };

  // The handle a call on `self` goes through: `self` when it is an SDK class
  // instance, or the owner a sub-object was built with (`doc.access`,
  // `doc.canvas()`), so a sub-object of a mismatched handle is caught too.
  const handleOf = (self, candidates) => {
    const receiver = candidates.find(isClass);
    if (receiver) return {receiver, self};
    for (const candidate of candidates) {
      for (const field of sdkReceivers[candidate]?.owner ?? []) {
        const owner = getOwnPropertyDescriptor(self, field)?.value;
        const ownerClass = receiversOf(owner).find(isClass);
        if (ownerClass) return {receiver: ownerClass, self: owner};
      }
    }
    return undefined;
  };

  // The class and id a backend compares for `handle`: its own, or, for a
  // handle numbered within its document (`DocumentVersion`), that
  // document's handle, whose id its requests' paths name.
  const named = (handle) => {
    const self = handle?.self;
    if (self === null || typeof self !== "object") return undefined;
    const id = getOwnPropertyDescriptor(self, "id")?.value;
    if (typeof id === "string" && HANDLE_ID.test(id)) return {receiver: handle.receiver, id};
    const document = getOwnPropertyDescriptor(self, "document")?.value;
    const receiver = receiversOf(document).find(isClass);
    const documentId = receiver ? getOwnPropertyDescriptor(document, "id")?.value : undefined;
    if (typeof documentId === "string" && HANDLE_ID.test(documentId)) return {receiver, id: documentId};
    return undefined;
  };

  // Run `call` as a call through `handle`, so its requests carry the
  // handle's class and id. A gated run's request on a document without them
  // is refused, so every document handle must name itself here.
  const through = (handle, call) => {
    const context = named(handle);
    if (!context) return call();
    return current.run(context, call);
  };

  const wrappedHolders = new Map();
  const wrapped = (holder, name) => {
    if (!wrappedHolders.has(holder)) wrappedHolders.set(holder, new Set());
    const names = wrappedHolders.get(holder);
    if (names.has(name)) return true;
    names.add(name);
    return false;
  };

  // A method: on its holder's prototype, keyed by the receiver it is called on.
  const wrapMethod = (holder, name, descriptor, fallback) => {
    const original = descriptor.value;
    const replacement = {
      [name](...args) {
        if (!fromProgram()) return apply(original, this, args);
        const handle = audit(this, name, fallback);
        return through(handle, () => apply(original, this, args));
      },
    }[name];
    defineProperty(replacement, "length", {value: original.length});
    defineProperty(holder, name, {...descriptor, value: replacement});
  };

  // A getter that awaits (`PropertyDefinition.displayName`).
  const wrapGetter = (holder, name, descriptor, fallback) => {
    const original = descriptor.get;
    const replacement = {
      get [name]() {
        if (!fromProgram()) return apply(original, this, []);
        const handle = audit(this, name, fallback);
        return through(handle, () => apply(original, this, []));
      },
    };
    defineProperty(holder, name, {...descriptor, get: getOwnPropertyDescriptor(replacement, name).get});
  };

  // Lazy fields are functions each handle gets from `field`/`mappedField`
  // as it is built (`readonly name = this.field('documentName')`): wrapping
  // those factories wraps every lazy field of every handle. A lazy field's
  // name is the handle's own property holding it.
  const wrapFactory = (holder, name, descriptor) => {
    const original = descriptor.value;
    const replacement = {
      [name](...args) {
        const field = apply(original, this, args);
        // The handle is being built: its literals above this field exist.
        wrapLiterals(this);
        if (typeof field !== "function") return field;
        const handle = this;
        let property;
        const lazy = (...fieldArgs) => {
          if (fromProgram()) {
            if (property === undefined) {
              property = getOwnPropertyNames(handle).find((own) => getOwnPropertyDescriptor(handle, own)?.value === lazy) ?? null;
            }
            if (property !== null) {
              return through(audit(handle, property, []), () => apply(field, undefined, fieldArgs));
            }
          }
          return apply(field, undefined, fieldArgs);
        };
        defineProperty(lazy, "name", {value: field.name});
        return lazy;
      },
    }[name];
    defineProperty(replacement, "length", {value: original.length});
    defineProperty(holder, name, {...descriptor, value: replacement});
  };

  // An object-literal sub-object (`execution.reviews`, `call.recording`) is
  // made per handle: its functions are wrapped where the handle is first
  // seen: here for main's context, as the handle is built (its lazy-field
  // factory runs after the literal's initializer), and on any call through
  // it. An owner is done once every literal it should hold was there.
  const literalReceivers = Object.keys(receivers).filter((name) => name.includes(".") && !hasOwn(sdkReceivers, name));
  const literalsDone = new WeakSet();
  const wrapLiterals = (owner) => {
    if (owner === null || typeof owner !== "object" || literalsDone.has(owner)) return;
    let complete = true;
    const ownerReceivers = receiversOf(owner);
    for (const receiver of literalReceivers) {
      const dot = receiver.lastIndexOf(".");
      const ownerName = receiver.slice(0, dot);
      const property = receiver.slice(dot + 1);
      if (!ownerReceivers.includes(ownerName)) continue;
      const literal = getOwnPropertyDescriptor(owner, property)?.value;
      if (literal === null || typeof literal !== "object") {
        complete = false;
        continue;
      }
      if (tagged.has(literal)) continue;
      tagged.set(literal, receiver);
      for (const name of Object.keys(receivers[receiver].members)) {
        if (memberOf(receiver, name) === undefined) continue;
        const descriptor = getOwnPropertyDescriptor(literal, name);
        if (typeof descriptor?.value === "function" && descriptor.writable && descriptor.configurable) {
          wrapMethod(literal, name, descriptor, [receiver]);
        }
      }
    }
    if (complete) literalsDone.add(owner);
  };

  // Every request-making member with nowhere to hook it at install.
  const unwatched = [];
  for (const [receiver, {members}] of Object.entries(receivers)) {
    const entry = hasOwn(sdkReceivers, receiver) ? sdkReceivers[receiver] : undefined;
    for (const [name, member] of Object.entries(members)) {
      if (member === "hidden") continue;
      if (!entry) {
        // A literal of an SDK class is wrapped as each handle is built.
        const owner = receiver.slice(0, receiver.lastIndexOf("."));
        if (literalReceivers.includes(receiver) && hasOwn(sdkReceivers, owner)) continue;
        if (!isFree(member)) unwatched.push(`${receiver}.${name}`);
        continue;
      }
      const lazy = member.call?.lazy === true;
      if (!member.call && !member.prop.request) continue;
      let holder = entry.class.prototype;
      let hooked = false;
      for (; holder && holder !== Object.prototype; holder = getPrototypeOf(holder)) {
        const lookup = lazy ? ["field", "mappedField"] : [name];
        for (const own of lookup) {
          const descriptor = getOwnPropertyDescriptor(holder, own);
          if (!descriptor) continue;
          hooked = true;
          if (wrapped(holder, own)) continue;
          if (lazy && typeof descriptor.value === "function") wrapFactory(holder, own, descriptor);
          else if (!lazy && typeof descriptor.value === "function") wrapMethod(holder, own, descriptor, byPrototype.get(holder) ?? [receiver]);
          else if (!lazy && typeof descriptor.get === "function") wrapGetter(holder, own, descriptor, byPrototype.get(holder) ?? [receiver]);
          else hooked = false;
        }
        if (hooked && !lazy) break;
      }
      if (!hooked && !isFree(member)) unwatched.push(`${receiver}.${name}`);
    }
  }
  for (const value of Object.values(context)) wrapLiterals(value);
  const contextLiterals = new Set();
  for (const value of Object.values(context)) {
    for (const receiver of receiversOf(value)) {
      for (const literal of literalReceivers) if (literal.startsWith(`${receiver}.`)) contextLiterals.add(literal);
    }
  }
  emit({type: "unwatched", keys: unwatched.filter((key) => !contextLiterals.has(key.slice(0, key.lastIndexOf("."))))});

  return {
    handle: () => current.getStore(),
  };
}

/**
 * Close the doors analyzed code never needs, after the SDK and this runtime
 * have loaded: code from strings (`Function`, `eval` and the async and
 * generator function constructors) and changes to the built-in prototypes a
 * call could be hidden behind. Error prototypes stay open: SDK errors set
 * their own `name`, which a frozen `Error.prototype` would forbid.
 */
export function hardenIntrinsics() {
  const refuse = function () {
    throw new TypeError("Code from strings is unavailable in this program.");
  };
  refuse.prototype = Function.prototype;
  const constructors = [
    Function,
    (async function () {}).constructor,
    (function* () {}).constructor,
    (async function* () {}).constructor,
  ];
  for (const constructor of constructors) {
    defineProperty(constructor.prototype, "constructor", {value: refuse, writable: false, configurable: false});
  }
  defineProperty(globalThis, "Function", {value: refuse, writable: false, configurable: false});
  defineProperty(globalThis, "eval", {value: refuse, writable: false, configurable: false});
  const iteratorPrototype = getPrototypeOf(getPrototypeOf([][Symbol.iterator]()));
  const asyncGeneratorPrototype = getPrototypeOf(async function* () {}).prototype;
  const asyncIteratorPrototype = getPrototypeOf(asyncGeneratorPrototype);
  const typedArrayPrototype = getPrototypeOf(Uint8Array.prototype);
  for (const intrinsic of [
    Object.prototype, Function.prototype, Array.prototype, String.prototype, Number.prototype,
    Boolean.prototype, Symbol.prototype, BigInt.prototype, RegExp.prototype, Date.prototype,
    Map.prototype, Set.prototype, WeakMap.prototype, WeakSet.prototype, Promise.prototype,
    ArrayBuffer.prototype, typedArrayPrototype, iteratorPrototype, asyncIteratorPrototype,
    getPrototypeOf([][Symbol.iterator]()), getPrototypeOf(new Map()[Symbol.iterator]()),
    getPrototypeOf(new Set()[Symbol.iterator]()), getPrototypeOf(""[Symbol.iterator]()),
    getPrototypeOf(function* () {}).prototype, asyncGeneratorPrototype,
    (async function () {}).constructor.prototype, (function* () {}).constructor.prototype,
    (async function* () {}).constructor.prototype,
    JSON, Math, Reflect,
  ]) {
    if (intrinsic) freeze(intrinsic);
  }
}
