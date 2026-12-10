/**
 * The SDK kind table (`kinds.json`) that `scripts/kind-table.ts` writes from
 * the SDK's declarations, in the format of the agent language's grammar
 * (section 5, "The SDK kind table"): every receiver a program can hold, with
 * every member an instance has, so a static analyzer can give `obj.field` and
 * `obj.method()` a kind and list the keys (`tasks.create`, `Task.rename`) a
 * program may call. Agent permissions are written in those keys.
 *
 * Beyond the grammar's format the table carries what the permission settings
 * show: each receiver's `entity`, each member's `summary`, and the `entities`
 * with their labels. `crates/ai/code_mode/sdk_catalog` mirrors these types in Rust.
 */

/** The hint class from a member's `@readonly` / `@write` / `@send` / `@destructive` tag. */
export type Hint = 'read' | 'write' | 'send' | 'delete';

/**
 * What a value is, as far as the analyzer cares.
 *
 * - `data`: plain values with no SDK object, function or accessor inside
 *   (`void`, `Date`, `Map`s of data, and JSON typed `unknown` included).
 * - `opaque`: bytes, a `Blob`, a function, a `Map` of SDK objects, or a
 *   union of data and SDK objects: passed back to the SDK or dropped.
 * - `object`: an SDK object of one of these receivers (or `null`).
 * - `list`, `tuple`: arrays holding SDK objects; a list of data is `data`.
 * - `record`: a plain object, listing only its fields that are not data.
 * - `shape`: a named record, defined in `types`.
 * - `promise`, `stream`: a native promise, an SDK async iterable.
 * - `oneOf`: a union of records or classes, for the analyzer to join.
 */
export type Kind =
  | 'data'
  | 'opaque'
  | { object: readonly string[] }
  | { list: Kind }
  | { tuple: readonly Kind[] }
  | { record: Readonly<Record<string, Kind>> }
  | { shape: string }
  | { promise: Kind }
  | { stream: Kind }
  | { oneOf: readonly Kind[] };

/** A member read without a call: `task.id`, `macro.tasks`, `doc.access`. */
export type PropMember = {
  prop: {
    kind: Kind;
    /** Reading it reaches Macro (a getter returning a promise). */
    request?: true;
    hint?: Hint;
    /** The TSDoc's first sentence, for permission settings. */
    summary?: string;
  };
};

/** A member called: a method, or a property holding a function (a lazy field). */
export type CallMember = {
  call: {
    returns: Kind;
    /**
     * Whether calling it can reach Macro. A selector (`tasks.byId(id)`) or a
     * handle-only builder builds an object locally and needs no permission.
     */
    request: boolean;
    /** Required when `request` is true. */
    hint?: Hint;
    /** A property holding a function, such as the lazy field `doc.name()`. */
    lazy?: true;
    /** The class that declares it, when the receiver inherits it. */
    declaredIn?: string;
    /** The TSDoc's first sentence, for permission settings. */
    summary?: string;
  };
};

/**
 * One member of a receiver. `hidden` members exist at run time and must not
 * be used: private and protected members, `toJSON`, statics, members taking
 * a function, and `@agent-exclude`d ones.
 */
export type Member = 'hidden' | PropMember | CallMember;

/**
 * Something SDK members hang off: the root (`macro`), a namespace (`tasks`),
 * a class (`Task`), or a sub-object of one (`Task.access`). A key is
 * `<receiver>.<member>`.
 */
export type Receiver = {
  /** For a class receiver, the SDK class. */
  class?: string;
  /** For a class receiver, the SDK class it extends. */
  extends?: string;
  /** The permission entity its members belong to. */
  entity: string;
  /** Every member an instance has, inherited ones included, by name. */
  members: Readonly<Record<string, Member>>;
};

/** One permission entity, as settings screens list it. */
export type Entity = {
  entity: string;
  /** A human label, e.g. `Account managers`. */
  label: string;
  /** What the entity covers: its `@routing` sentence. */
  description: string;
};

export type KindTable = {
  version: 1;
  /** The SDK fingerprint the table was generated from. */
  sdk: string;
  /** What `main`'s parameter holds. */
  context: Readonly<Record<string, Kind>>;
  receivers: Readonly<Record<string, Receiver>>;
  /** Names usable in type annotations: SDK classes, `Macro`, and shared shapes. */
  types: Readonly<Record<string, Kind>>;
  /** Receivers whose instances may be returned in `images`. */
  images: readonly string[];
  /** Extra fields readable on a caught error, all data. */
  errorFields: readonly string[];
  /** Every entity a request-making member belongs to. */
  entities: readonly Entity[];
};
