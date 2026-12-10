// What crosses between an ExecuteCode program and its module: plain data
// only (strings, finite numbers, booleans, null, arrays and plain objects),
// copied. Functions, class instances (SDK objects among them), symbols,
// bigints, getters and cycles are refused, so nothing that holds a client,
// a token or code can cross. The program's bootstrap loads this before any
// program code runs, so its built-ins are the realm's own.
const getPrototypeOf = Object.getPrototypeOf;
const getOwnPropertyDescriptor = Reflect.getOwnPropertyDescriptor;
const ownKeys = Reflect.ownKeys;
const isArray = Array.isArray;
const isFinite = Number.isFinite;
const objectPrototype = Object.prototype;
const arrayPrototype = Array.prototype;
const create = Object.create;
const defineProperty = Object.defineProperty;
const toString = Function.prototype.call.bind(Object.prototype.toString);
// Deep enough for any document's data, shallow enough to stop a cycle the
// path check below would miss in a proxy that answers with new objects.
const MAX_DEPTH = 64;

function kind(value) {
  if (typeof value === "function") return "a function";
  if (typeof value === "symbol") return "a symbol";
  if (typeof value === "bigint") return "a bigint";
  if (typeof value === "number") return `the number ${value}`;
  let name;
  try {
    name = getPrototypeOf(value)?.constructor?.name;
  } catch {
    name = undefined;
  }
  return typeof name === "string" && name !== "" && name !== "Object" ? `a ${name}` : `an object (${toString(value)})`;
}

class NotPlain extends Error {}

function copy(value, path, ancestors, depth) {
  if (value === null || typeof value === "string" || typeof value === "boolean") return value;
  if (typeof value === "number") {
    if (isFinite(value)) return value;
    throw new NotPlain(`${path} is ${kind(value)}`);
  }
  if (typeof value !== "object") throw new NotPlain(`${path} is ${kind(value)}`);
  if (depth >= MAX_DEPTH) throw new NotPlain(`${path} is nested more than ${MAX_DEPTH} deep`);
  if (ancestors.includes(value)) throw new NotPlain(`${path} contains itself`);
  const prototype = getPrototypeOf(value);
  const array = isArray(value);
  if (array ? prototype !== arrayPrototype : prototype !== objectPrototype && prototype !== null) {
    throw new NotPlain(`${path} is ${kind(value)}`);
  }
  ancestors.push(value);
  const result = array ? [] : create(objectPrototype);
  for (const key of ownKeys(value)) {
    if (typeof key === "symbol") throw new NotPlain(`${path} has a symbol key`);
    if (array && key === "length") continue;
    const descriptor = getOwnPropertyDescriptor(value, key);
    if (!descriptor || !descriptor.enumerable) continue;
    const at = array ? `${path}[${key}]` : `${path}.${key}`;
    if (!("value" in descriptor)) throw new NotPlain(`${at} is a getter`);
    // As JSON copies them: an undefined field is absent, an undefined or
    // missing array item is null.
    if (descriptor.value === undefined) {
      if (array) result[key] = null;
      continue;
    }
    const field = copy(descriptor.value, at, ancestors, depth + 1);
    if (array) result[key] = field;
    else {
      // A plain own property, even for "__proto__".
      defineProperty(result, key, {value: field, enumerable: true, writable: true, configurable: true});
    }
  }
  if (array) for (let index = 0; index < value.length; index++) if (!(index in result)) result[index] = null;
  ancestors.pop();
  return result;
}

/**
 * A plain-data copy of `value`, or an Error that says where it isn't plain:
 * `what` names it in the message ("module.render's argument 1").
 */
export function plainCopy(value, what) {
  if (value === undefined) return null;
  try {
    return copy(value, what, [], 0);
  } catch (error) {
    if (error instanceof NotPlain) {
      throw new TypeError(`${error.message}: only plain data (strings, numbers, booleans, null, arrays and plain objects) crosses between the program and its module. Pass ids and fields, not SDK objects, functions or class instances.`);
    }
    throw error;
  }
}
