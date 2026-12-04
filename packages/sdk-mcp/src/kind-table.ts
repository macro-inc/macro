/**
 * The SDK kind table `scripts/kind-table.ts` writes from the SDK's
 * declarations: every public SDK method keyed the way a program calls it,
 * with its entity, its kind, what it returns and whether it makes a request,
 * plus each receiver's members so a static analyzer can give every
 * `obj.field` and `obj.method()` a kind.
 *
 * Agent permissions are written in these method keys; `crates/sdk_catalog`
 * mirrors these types in Rust.
 */

/** A method's permission kind, from its required TSDoc tag. */
export type Kind = 'read' | 'write' | 'send' | 'delete';

/**
 * What an expression holds, as far as permissions care.
 *
 * - `data`: plain values with no SDK object inside (strings, numbers, plain
 *   objects and arrays of those, `null`, `undefined`, dates, bytes).
 * - `object`: an SDK object, named by the receiver key its members are under.
 * - `list`: an array whose items hold SDK objects.
 * - `stream`: an async iterable, read with `for await`; each item is `of`.
 * - `record`: a plain object some of whose fields hold SDK objects; the
 *   fields listed hold those, every other field is data.
 * - `container`: a `Map` or `Set` whose keys or values hold this.
 * - `union`: any one of these at run time (`data` stands for `null` and
 *   `undefined` too).
 */
export type ValueKind =
  | 'data'
  | { object: string }
  | { list: ValueKind }
  | { stream: ValueKind }
  | { record: Readonly<Record<string, ValueKind>> }
  | { container: ValueKind }
  | { union: readonly ValueKind[] };

/** One callable member, keyed `<receiver>.<name>`. */
export type KindTableMethod = {
  /** How a program calls it: `tasks.create`, `Task.rename`, `Document.access.grant`. */
  key: string;
  /** The receiver key this method is called on. */
  receiver: string;
  name: string;
  /** The SDK entity group it belongs to: its receiver's group. */
  entity: string;
  /**
   * From its `@readonly` / `@write` / `@send` / `@destructive` tag; lazy
   * fields are `read`. Absent only on a method that makes no request
   * (`byId`) and carries no tag.
   */
  kind?: Kind;
  /** What the call gives once awaited (or directly, when `sync`). */
  returns: ValueKind;
  /** The call returns its value directly, not a promise. */
  sync: boolean;
  /**
   * Whether calling it can reach Macro. A selector (`tasks.byId(id)`) or a
   * handle-only builder builds an object locally and needs no permission.
   */
  request: boolean;
  /** A lazy detail field (`doc.name()`), a property holding a getter function. */
  lazy: boolean;
  /** The class (or receiver, for an object-literal member) that declares it. */
  declaredIn: string;
  /** The TSDoc's first sentence. */
  summary: string;
  /** Why agents may not call it at all (`@agent-exclude <reason>`). */
  excluded?: string;
};

/**
 * Something a program can hold and call members on: the `macro` root and
 * its namespaces (`tasks`), an SDK class (`Task`), or a sub-object reached
 * through a readonly property or argument-free call (`Document.access`).
 */
export type KindTableReceiver = {
  kind: 'namespace' | 'class' | 'object';
  /** The SDK class behind it, when there is one. */
  class?: string;
  /** For a class: the SDK classes it extends, nearest first. */
  extends?: readonly string[];
  entity: string;
  /** Members read without a call (`task.id`, `doc.access`), by name. */
  properties: Readonly<Record<string, ValueKind>>;
  /** Members called (`task.rename(...)`), by name; each is `methods[<key>.<name>]`. */
  methods: readonly string[];
};

export type KindTableEntity = {
  entity: string;
  /** A human label for settings screens, e.g. `Account managers`. */
  label: string;
  /** The entity's `@routing` sentence: what it covers. */
  description: string;
};

export type KindTable = {
  version: 1;
  /** The global every SDK call starts from; its receiver key. */
  root: 'macro';
  kinds: readonly Kind[];
  /** Every entity a method needing permission belongs to, by name. */
  entities: readonly KindTableEntity[];
  receivers: Readonly<Record<string, KindTableReceiver>>;
  /** Sorted by key. */
  methods: readonly KindTableMethod[];
};
