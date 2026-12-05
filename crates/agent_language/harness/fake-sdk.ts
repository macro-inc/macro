/** Independent section 5.1 table reader and section 3.7 recording SDK. */
export type Kind =
  | "data"
  | "opaque"
  | { object: string[] }
  | { list: Kind }
  | { tuple: Kind[] }
  | { record: Record<string, Kind> }
  | { shape: string }
  | { promise: Kind }
  | { stream: Kind }
  | { oneOf: Kind[] };

export type Member =
  | "hidden"
  | { prop: { kind: Kind; request?: boolean; hint?: string } }
  | { call: { returns: Kind; request: boolean; hint?: string } };

export interface Table {
  version: number;
  context: Record<string, Kind>;
  receivers: Record<string, {
    class?: string;
    extends?: string;
    members: Record<string, Member>;
  }>;
  types: Record<string, Kind>;
  images: string[];
  errorFields: string[];
}

function object(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function stringList(value: unknown, path: string): string[] {
  if (
    !Array.isArray(value) || !value.every((item) => typeof item === "string")
  ) {
    throw new Error(`${path}: expected an array of strings`);
  }
  return value;
}

function kindMap(value: unknown, path: string): Record<string, Kind> {
  if (!object(value)) throw new Error(`${path}: expected an object`);
  return Object.fromEntries(
    Object.entries(value).map((
      [key, child],
    ) => [key, readKind(child, `${path}.${key}`)]),
  );
}

export function readKind(value: unknown, path = "kind"): Kind {
  if (value === "data" || value === "opaque") return value;
  if (!object(value) || Object.keys(value).length !== 1) {
    throw new Error(`${path}: expected one section 5.1 kind tag`);
  }
  if ("object" in value) {
    const names = stringList(value.object, path);
    if (!names.length) throw new Error(`${path}: empty receiver set`);
    return { object: names };
  }
  if ("list" in value) return { list: readKind(value.list, path) };
  if ("promise" in value) return { promise: readKind(value.promise, path) };
  if ("stream" in value) return { stream: readKind(value.stream, path) };
  if ("record" in value) return { record: kindMap(value.record, path) };
  if (typeof value.shape === "string") return { shape: value.shape };
  if (Array.isArray(value.tuple)) {
    return { tuple: value.tuple.map((child) => readKind(child, path)) };
  }
  if (Array.isArray(value.oneOf) && value.oneOf.length) {
    return { oneOf: value.oneOf.map((child) => readKind(child, path)) };
  }
  throw new Error(`${path}: unknown kind`);
}

const forbiddenMembers = new Set([
  ...Object.getOwnPropertyNames(Object.prototype),
  "prototype",
  "then",
]);

/** Validate before executing anything, including references and request hints. */
export function readTable(value: unknown): Table {
  if (!object(value) || value.version !== 1 || !object(value.receivers)) {
    throw new Error("expected a version 1 kind table");
  }
  const table: Table = {
    version: 1,
    context: kindMap(value.context, "context"),
    receivers: {},
    types: kindMap(value.types ?? {}, "types"),
    images: stringList(value.images ?? [], "images"),
    errorFields: stringList(value.errorFields ?? [], "errorFields"),
  };
  for (const [name, entry] of Object.entries(value.receivers)) {
    if (!object(entry) || !object(entry.members)) {
      throw new Error(`receivers.${name}: expected members`);
    }
    const members: Record<string, Member> = {};
    for (const [key, member] of Object.entries(entry.members)) {
      const path = `${name}.${key}`;
      if (member === "hidden") {
        members[key] = "hidden";
        continue;
      }
      if (!object(member) || forbiddenMembers.has(key)) {
        throw new Error(`${path}: invalid or forbidden member`);
      }
      const spec = member.call ?? member.prop;
      if (!object(spec) || ("call" in member) === ("prop" in member)) {
        throw new Error(`${path}: expected exactly one of call/prop`);
      }
      if (spec.request !== undefined && typeof spec.request !== "boolean") {
        throw new Error(`${path}: request must be boolean`);
      }
      if (
        spec.request &&
        !["read", "write", "send", "delete"].includes(String(spec.hint))
      ) {
        throw new Error(`${path}: request requires a valid hint`);
      }
      const hint = typeof spec.hint === "string" ? spec.hint : undefined;
      if ("call" in member) {
        if (typeof spec.request !== "boolean") {
          throw new Error(`${path}: call requires request`);
        }
        members[key] = {
          call: {
            returns: readKind(spec.returns, path),
            request: spec.request,
            hint,
          },
        };
      } else {
        members[key] = {
          prop: {
            kind: readKind(spec.kind, path),
            request: spec.request,
            hint,
          },
        };
      }
    }
    table.receivers[name] = {
      class: typeof entry.class === "string" ? entry.class : undefined,
      extends: typeof entry.extends === "string" ? entry.extends : undefined,
      members,
    };
  }
  const check = (kind: Kind, shapes = new Set<string>()): void => {
    if (typeof kind === "string") return;
    if ("object" in kind) {
      for (const name of kind.object) {
        if (!Object.hasOwn(table.receivers, name)) {
          throw new Error(`missing receiver ${name}`);
        }
      }
    } else if ("shape" in kind) {
      const shape = table.types[kind.shape];
      if (!shape) throw new Error(`missing shape ${kind.shape}`);
      if (!shapes.has(kind.shape)) {
        check(shape, new Set([...shapes, kind.shape]));
      }
    } else if ("record" in kind) {
      Object.values(kind.record).forEach((child) => check(child, shapes));
    } else if ("tuple" in kind || "oneOf" in kind) {
      ("tuple" in kind ? kind.tuple : kind.oneOf).forEach((child) =>
        check(child, shapes)
      );
    } else {
      check(
        "list" in kind
          ? kind.list
          : "promise" in kind
          ? kind.promise
          : kind.stream,
        shapes,
      );
    }
  };
  Object.values(table.context).forEach((kind) => check(kind));
  Object.values(table.types).forEach((kind) => check(kind));
  for (const receiver of Object.values(table.receivers)) {
    for (const member of Object.values(receiver.members)) {
      if (member !== "hidden") {
        check("call" in member ? member.call.returns : member.prop.kind);
      }
    }
  }
  for (const name of table.images) {
    if (table.receivers[name]?.members.toJSON !== "hidden") {
      throw new Error(`image receiver ${name} requires hidden toJSON`);
    }
  }
  return table;
}

export class Random {
  private state: number;

  constructor(seed: number) {
    this.state = seed >>> 0 || 0x9e3779b9;
  }

  next(): number {
    let state = this.state;
    state ^= state << 13;
    state ^= state >>> 17;
    state ^= state << 5;
    this.state = state >>> 0;
    return this.state / 0x100000000;
  }

  int(limit: number): number {
    return Math.floor(this.next() * limit);
  }
}

export interface FakeSdk {
  context: Record<string, unknown>;
  requests: Set<string>;
  checks: { values: number; members: number };
  instance(receiver: string): object;
  generate(kind: Kind): unknown;
  assertKind(value: unknown, kind: Kind, path?: string): void;
  checkMembers(): Promise<number>;
}

/** No transport, SDK implementation, or analyzer code is used by this fake. */
export function createFakeSdk(
  table: Table,
  seed: number,
  onRequest: (key: string) => void = () => {},
  onFailure: (message: string) => void = () => {},
): FakeSdk {
  const random = new Random(seed);
  const requests = new Set<string>();
  const checks = { values: 0, members: 0 };
  const receivers = new WeakMap<object, string>();
  const promises = new WeakMap<Promise<unknown>, unknown>();
  const streams = new WeakMap<object, unknown[]>();
  const classes = new Map<string, new () => object>();

  function fail(message: string): never {
    onFailure(message);
    throw new Error(`fake SDK invariant: ${message}`);
  }

  function json(depth = 0): unknown {
    switch (random.int(depth < 3 ? 7 : 5)) {
      case 0:
        return null;
      case 1:
        return random.int(2) === 0;
      case 2:
        return random.int(7) - 3;
      case 3:
        return ["", "name", "document", "task", "ok", "text"][random.int(6)];
      case 4:
        return random.next();
      case 5:
        return Array.from({ length: random.int(4) }, () => json(depth + 1));
      default:
        return {
          id: json(depth + 1),
          name: json(depth + 1),
          value: json(depth + 1),
        };
    }
  }

  function isData(value: unknown, seen = new Set<object>()): boolean {
    if (value === null || value === undefined) return true;
    if (["string", "number", "boolean"].includes(typeof value)) return true;
    if (typeof value !== "object" || receivers.has(value) || seen.has(value)) {
      return false;
    }
    seen.add(value);
    const proto = Object.getPrototypeOf(value);
    if (
      proto !== Object.prototype && proto !== Array.prototype && proto !== null
    ) return false;
    const valid = Object.values(Object.getOwnPropertyDescriptors(value)).every((
      descriptor,
    ) => "value" in descriptor && isData(descriptor.value, seen));
    seen.delete(value);
    return valid;
  }

  function fits(value: unknown, kind: Kind, depth = 0): boolean {
    if (depth > 100) return false;
    if (value === null || value === undefined || kind === "opaque") return true;
    if (kind === "data") return isData(value);
    if ("shape" in kind) return fits(value, table.types[kind.shape], depth + 1);
    if ("object" in kind) {
      return typeof value === "object" &&
        kind.object.includes(receivers.get(value) ?? "");
    }
    if ("oneOf" in kind) {
      return kind.oneOf.some((variant) => fits(value, variant, depth + 1));
    }
    if ("promise" in kind) {
      return value instanceof Promise && promises.has(value) &&
        fits(promises.get(value), kind.promise, depth + 1);
    }
    if ("stream" in kind) {
      if (typeof value !== "object") return false;
      const values = streams.get(value);
      return values !== undefined &&
        values.every((child) => fits(child, kind.stream, depth + 1));
    }
    if ("list" in kind || "tuple" in kind) {
      if (
        !Array.isArray(value) ||
        Object.getPrototypeOf(value) !== Array.prototype
      ) return false;
      if (Object.keys(value).some((key) => !/^(0|[1-9][0-9]*)$/.test(key))) {
        return false;
      }
      if ("list" in kind) {
        return value.every((child) => fits(child, kind.list, depth + 1));
      }
      return value.length === kind.tuple.length &&
        kind.tuple.every((child, index) =>
          fits(value[index], child, depth + 1)
        );
    }
    if (!object(value) || Object.getPrototypeOf(value) !== Object.prototype) {
      return false;
    }
    for (const [key, child] of Object.entries(kind.record)) {
      if (!fits(value[key], child, depth + 1)) return false;
    }
    return Object.entries(Object.getOwnPropertyDescriptors(value)).every((
      [key, descriptor],
    ) =>
      "value" in descriptor &&
      (Object.hasOwn(kind.record, key) || isData(descriptor.value))
    );
  }

  function assertKind(value: unknown, kind: Kind, path = "value"): void {
    checks.values++;
    if (!fits(value, kind)) {
      fail(`${path} does not fit ${JSON.stringify(kind)}`);
    }
  }

  function generate(kind: Kind, depth = 0): unknown {
    // Nil fits every kind. Bound recursive shapes without inventing a wrong value.
    if (depth > 12) return null;
    let value: unknown;
    if (kind === "data") value = json();
    else if (kind === "opaque") value = new Uint8Array([random.int(256)]);
    else if ("shape" in kind) {
      value = generate(table.types[kind.shape], depth + 1);
    } else if ("object" in kind) {
      value = instance(kind.object[random.int(kind.object.length)]);
    } else if ("oneOf" in kind) {
      value = generate(kind.oneOf[random.int(kind.oneOf.length)], depth + 1);
    } else if ("list" in kind) {
      value = Array.from(
        { length: random.int(4) },
        () => generate(kind.list, depth + 1),
      );
    } else if ("tuple" in kind) {
      value = kind.tuple.map((child) => generate(child, depth + 1));
    } else if ("record" in kind) {
      value = Object.fromEntries([
        ["id", json()],
        ["name", json()],
        ["type", json()],
        ["value", json()],
        ...Object.entries(kind.record).map((
          [key, child],
        ) => [key, generate(child, depth + 1)]),
      ]);
    } else if ("promise" in kind) {
      const inner = generate(kind.promise, depth + 1);
      const promise = Promise.resolve(inner);
      // Promise.resolve flattens nested promises; the stored witness is the actual
      // fulfillment, not the input to resolve, so a bad nested table is detected.
      promises.set(
        promise,
        inner instanceof Promise ? promises.get(inner) : inner,
      );
      value = promise;
    } else {
      const values = Array.from(
        { length: random.int(4) },
        () => generate(kind.stream, depth + 1),
      );
      const stream = {
        async *[Symbol.asyncIterator]() {
          for (const child of values) {
            const yielded = await child;
            assertKind(yielded, kind.stream, "stream yield");
            yield yielded;
          }
        },
      };
      streams.set(stream, values);
      value = stream;
    }
    assertKind(value, kind);
    return value;
  }

  function record(key: string): void {
    if (requests.has(key)) return;
    requests.add(key);
    onRequest(key);
  }

  function memberValue(
    receiver: string,
    name: string,
    member: Exclude<Member, "hidden">,
  ): unknown {
    checks.members++;
    const spec = "call" in member ? member.call : member.prop;
    if (spec.request) record(`${receiver}.${name}`);
    const before = requests.size;
    const kind = "returns" in spec ? spec.returns : spec.kind;
    const value = generate(kind);
    if (requests.size !== before) {
      fail(`${receiver}.${name}: constructing a result made a nested request`);
    }
    assertKind(value, kind, `${receiver}.${name}`);
    return value;
  }

  for (const [receiver, spec] of Object.entries(table.receivers)) {
    const FakeReceiver = class {};
    Object.defineProperty(FakeReceiver, "name", { value: receiver });
    Object.setPrototypeOf(FakeReceiver.prototype, null);
    Reflect.deleteProperty(FakeReceiver.prototype, "constructor");
    for (const [name, member] of Object.entries(spec.members)) {
      const descriptor: PropertyDescriptor = {
        enumerable: true,
        configurable: false,
      };
      if (member === "hidden") {
        descriptor.get = () => {
          throw new Error(`hidden SDK member ${receiver}.${name}`);
        };
      } else if ("call" in member) {
        descriptor.value = () => memberValue(receiver, name, member);
        descriptor.writable = false;
      } else {
        descriptor.get = () => memberValue(receiver, name, member);
      }
      Object.defineProperty(FakeReceiver.prototype, name, descriptor);
    }
    classes.set(receiver, FakeReceiver);
  }

  function instance(receiver: string): object {
    const Class = classes.get(receiver);
    if (!Class) return fail(`unknown receiver ${receiver}`);
    const value = new Class();
    receivers.set(value, receiver);
    return value;
  }

  const context = Object.fromEntries(
    Object.entries(table.context).map(([key, kind]) => [key, generate(kind)]),
  );
  context.module = new Proxy(Object.create(null), {
    get(_target, property) {
      if (typeof property !== "string" || forbiddenMembers.has(property)) {
        return undefined;
      }
      return () => Promise.resolve(json());
    },
  });

  async function checkMembers(): Promise<number> {
    let count = 0;
    for (const [receiver, spec] of Object.entries(table.receivers)) {
      const value = instance(receiver);
      const actual = Object.getOwnPropertyNames(Object.getPrototypeOf(value))
        .sort();
      const expected = Object.keys(spec.members).sort();
      if (JSON.stringify(actual) !== JSON.stringify(expected)) {
        fail(`${receiver}: T1 member census differs`);
      }
      let absent = "__oracle_absent__";
      while (Object.hasOwn(spec.members, absent)) absent += "_";
      if (Reflect.get(value, absent) !== undefined) {
        fail(`${receiver}: absent member is present`);
      }
      for (const [name, member] of Object.entries(spec.members)) {
        count++;
        requests.clear();
        if (member === "hidden") {
          let threw = false;
          try {
            Reflect.get(value, name);
          } catch {
            threw = true;
          }
          if (!threw || requests.size !== 0) {
            fail(`${receiver}.${name}: hidden member did not throw cleanly`);
          }
          continue;
        }
        const spec = "call" in member ? member.call : member.prop;
        const result = Reflect.get(value, name);
        let returned = result;
        if ("call" in member) {
          if (typeof result !== "function") {
            fail(`${receiver}.${name}: call is not a function`);
          }
          returned = result();
        }
        const kind = "returns" in spec ? spec.returns : spec.kind;
        assertKind(returned, kind, `${receiver}.${name}`);
        if (typeof kind !== "string" && "promise" in kind) {
          assertKind(
            await returned,
            kind.promise,
            `${receiver}.${name} fulfillment`,
          );
        }
        if (typeof kind !== "string" && "stream" in kind && object(returned)) {
          const iterator = Reflect.get(returned, Symbol.asyncIterator);
          if (typeof iterator !== "function") {
            fail(`${receiver}.${name}: stream has no async iterator`);
          }
          const cursor = iterator.call(returned);
          while (true) {
            const next = await cursor.next();
            if (next.done) break;
            assertKind(next.value, kind.stream, `${receiver}.${name} yield`);
          }
        }
        const expected = spec.request ? [`${receiver}.${name}`] : [];
        if (JSON.stringify([...requests]) !== JSON.stringify(expected)) {
          fail(`${receiver}.${name}: T4 request mismatch`);
        }
      }
    }
    requests.clear();
    return count;
  }

  return {
    context,
    requests,
    checks,
    instance,
    generate,
    assertKind,
    checkMembers,
  };
}
