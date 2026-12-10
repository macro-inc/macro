/**
 * Build the SDK kind table (`src/kind-table.ts` has its shape): every
 * receiver a program can hold, starting from `macro`, with every member an
 * instance has, inherited ones included, so `Task` lists `rename` with
 * `declaredIn: "Document"` and `Promise<this>` read as `Task`.
 *
 * Receivers are reached by walking what a program can hold: the namespaces
 * under `macro`, every SDK class a member returns, and the sub-objects owned
 * through readonly properties, argument-free calls and object literals
 * (`Task.access`, `Document.canvas`, `CodeExecution.reviews`), each its own
 * receiver per owner so keys stay per owner.
 *
 * `generate.ts` writes the table beside the MCP catalog (for tests and the
 * review snapshot); `packages/code-mode-sdk/scripts/generate.ts` writes it
 * into the code-mode assets that `crates/ai/code_mode/sdk_catalog` embeds. Building throws
 * on a request-making member without exactly one hint tag, or a member the
 * table can't describe soundly.
 */

import { relative } from 'node:path';
import ts from 'typescript6';
import type {
  Entity,
  Hint,
  Kind,
  KindTable,
  Member,
  Receiver,
} from '../src/kind-table';
import {
  checker,
  className,
  classOf,
  description,
  docText,
  extendsClass,
  groupOf,
  groupRouting,
  hasModifier,
  hintClasses,
  isSdkSource,
  macroClass,
  parentClass,
  program,
  sdkClasses,
  sdkRoot,
  staticById,
} from './sdk';

/** What `main`'s parameter holds (`crates/ai/code_mode/code_execution/core/src/context.rs`). */
const CONTEXT: Readonly<Record<string, string>> = {
  macro: 'Macro',
  session: 'AgentSession',
  execution: 'CodeExecution',
};

/** The base class of images a program may return in `images`. */
const IMAGE_BASE = 'StaticImage';

/** The base class of everything the SDK throws. */
const ERROR_BASE = 'MacroError';

const CONSTRUCTOR: string = 'constructor';

/** Members every instance has that are plumbing, never called by a program. */
const HIDDEN_NAMES = new Set(['constructor', 'toJSON']);

/**
 * Names the analyzer must never resolve on an SDK object: `Object.prototype`'s
 * and the grammar's banned property names (G7). An SDK member with one of
 * them is listed as hidden.
 */
const RESERVED_NAMES = new Set([
  '__defineGetter__',
  '__defineSetter__',
  '__lookupGetter__',
  '__lookupSetter__',
  '__proto__',
  'hasOwnProperty',
  'isPrototypeOf',
  'propertyIsEnumerable',
  'prototype',
  'toLocaleString',
  'toString',
  'valueOf',
]);

/** Built-in classes whose values are data (D in the grammar). */
const DATA_CLASSES = new Set(['Date', 'Error', 'RegExp']);

/** Built-in containers: data when what they hold is, else opaque. */
const CONTAINER_CLASSES = new Set([
  'Map',
  'ReadonlyMap',
  'ReadonlySet',
  'Set',
  'WeakMap',
  'WeakSet',
]);

/** Built-in classes a program can only pass back to the SDK or drop. */
const OPAQUE_CLASSES = new Set([
  'AbortSignal',
  'ArrayBuffer',
  'Blob',
  'File',
  'FormData',
  'Headers',
  'MediaStream',
  'MediaStreamTrack',
  'ReadableStream',
  'Request',
  'Response',
  'Uint8Array',
  'URL',
  'URLSearchParams',
  'WritableStream',
]);

/** Async iterables whose first type argument is what they yield. */
const ITERABLE_CLASSES = new Set([
  'AsyncGenerator',
  'AsyncIterable',
  'AsyncIterableIterator',
  'AsyncIterator',
]);

/** Words an entity label spells its own way. */
const LABEL_WORDS: Readonly<Record<string, string>> = {
  ai: 'AI',
  api: 'API',
  crm: 'CRM',
  github: 'GitHub',
  ui: 'UI',
  whatsapp: 'WhatsApp',
};

/**
 * What the entities MCP leaves in its catch-all `core` group cover. MCP
 * serves none of their methods; permissions need each as its own entity, so
 * a person can deny the agent vault without denying access requests.
 */
const SPLIT_ENTITY_ROUTING: Readonly<Record<string, string>> = {
  agent_approvals:
    'Use when an agent teammate asks people in a channel to approve one dangerous action before taking it.',
  audio: 'Use when storing an audio file to attach to a channel message.',
  passwords:
    "Use when an agent uses or asks for a credential from its team's vault.",
  sharing:
    'Use when requesting, granting or resolving access to one item, or reading who has it.',
};

/** `account_managers` → `Account managers`, `crm_merges` → `CRM merges`. */
export function entityLabel(entity: string) {
  const words = entity
    .split('_')
    .map((word) => LABEL_WORDS[word] ?? word)
    .join(' ');
  return words.charAt(0).toUpperCase() + words.slice(1);
}

/** The first sentence of a TSDoc comment, with link markup dropped. */
export function summaryOf(text: string) {
  const plain = text
    .replace(
      /\{@link(?:code|plain)?\s+([^}|\s]+)(?:\s*\|\s*|\s+)?([^}]*)\}/g,
      (_, target: string, label: string) => label.trim() || target
    )
    .split(/\n\s*\n/)[0]
    ?.replace(/\s+/g, ' ')
    .trim();
  if (!plain) return '';
  const sentence = /^(.+?(?<!\b(?:e\.g|i\.e|etc|vs))[.!?])(?=\s|$)/.exec(plain);
  return sentence?.[1] ?? plain;
}

/** `EmailThread` → `email thread`, `CRMCompany` → `crm company`. */
function classNoun(name: string) {
  return name
    .replace(/([a-z0-9])([A-Z])/g, '$1 $2')
    .replace(/([A-Z]+)([A-Z][a-z])/g, '$1 $2')
    .toLowerCase();
}

/**
 * An inherited member's summary, naming the class that exposes it: on a
 * Task, Document's "Rename the document." reads "Rename the task.", and
 * FavoritableEntity's "Add this entity to the user's favorites." reads
 * "Add this task to the user's favorites.". Only "the"/"this"/"a
 * soft-deleted" + the base class's noun (or its last word) changes; "a
 * markdown document" stays.
 */
export function inheritedSummary(
  summary: string,
  declaredIn: string,
  exposedBy: string
) {
  const exposing = classNoun(exposedBy);
  const base = classNoun(declaredIn);
  const nouns = [...new Set([base, base.split(' ').at(-1) ?? base])];
  return nouns.reduce(
    (text, noun) =>
      exposing === noun || exposing.endsWith(` ${noun}`)
        ? text
        : text.replace(
            new RegExp(`\\b(the|this|an? [a-z]+-[a-z]+) ${noun}\\b`, 'gi'),
            (_, determiner: string) => `${determiner} ${exposing}`
          ),
    summary
  );
}

/**
 * A class's entity: its MCP group, except that a class MCP puts in `core`
 * gets its own directory (`entities/passwords` → `passwords`).
 */
function entityOf(declaration: ts.ClassDeclaration) {
  const group = groupOf(declaration);
  if (group !== 'core') return group;
  const [top, directory] = relative(
    `${sdkRoot}src`,
    declaration.getSourceFile().fileName
  ).split('/');
  const name = top === 'entities' ? directory : top;
  return name && !name.endsWith('.ts') ? name.replaceAll('-', '_') : 'core';
}

function agentExcluded(node: ts.Node) {
  return /@agent-exclude\s+([^\n*]+)/.exec(docText(node))?.[1]?.trim();
}

/** `this.field('name')` / `this.mappedField(...)`: a lazy detail field. */
function isDetailField(declaration: ts.Declaration) {
  if (!ts.isPropertyDeclaration(declaration) || !declaration.initializer)
    return false;
  const call = declaration.initializer;
  return (
    ts.isCallExpression(call) &&
    ts.isPropertyAccessExpression(call.expression) &&
    call.expression.expression.kind === ts.SyntaxKind.ThisKeyword &&
    ['field', 'mappedField'].includes(call.expression.name.text)
  );
}

function isAbstract(declaration: ts.ClassDeclaration) {
  return hasModifier(declaration, ts.ModifierFlags.Abstract);
}

function isThisType(type: ts.Type) {
  return (
    (type.flags & ts.TypeFlags.TypeParameter) !== 0 &&
    (type as ts.Type & { isThisType?: boolean }).isThisType === true
  );
}

/** A generic type applied to arguments (`Page<Task>`, `Task[]`). */
function isReference(type: ts.Type) {
  return (
    (type.flags & ts.TypeFlags.Object) !== 0 &&
    ((type as ts.ObjectType).objectFlags & ts.ObjectFlags.Reference) !== 0
  );
}

function isAsyncIterable(type: ts.Type) {
  return checker
    .getPropertiesOfType(type)
    .some((property) => property.name.startsWith('__@asyncIterator'));
}

const NIL_FLAGS =
  ts.TypeFlags.Null | ts.TypeFlags.Undefined | ts.TypeFlags.Void;

const PRIMITIVE_FLAGS =
  ts.TypeFlags.StringLike |
  ts.TypeFlags.NumberLike |
  ts.TypeFlags.BigIntLike |
  ts.TypeFlags.BooleanLike |
  ts.TypeFlags.EnumLike |
  ts.TypeFlags.ESSymbolLike |
  ts.TypeFlags.Never;

/** A stable text for a kind, for snapshots and deduplication. */
export function kindText(kind: Kind): string {
  if (typeof kind === 'string') return kind;
  if ('object' in kind) return `object(${kind.object.join('|')})`;
  if ('list' in kind) return `list(${kindText(kind.list)})`;
  if ('tuple' in kind) return `tuple(${kind.tuple.map(kindText).join(',')})`;
  if ('record' in kind)
    return `record{${Object.entries(kind.record)
      .map(([field, value]) => `${field}:${kindText(value)}`)
      .join(',')}}`;
  if ('shape' in kind) return `shape(${kind.shape})`;
  if ('promise' in kind) return `promise(${kindText(kind.promise)})`;
  if ('stream' in kind) return `stream(${kindText(kind.stream)})`;
  return `oneOf(${kind.oneOf.map(kindText).join('|')})`;
}

/**
 * The union of several kinds, `nil` members already dropped: `data` when all
 * are, one `object` for several classes, `opaque` when data meets SDK
 * objects, otherwise `oneOf` for the analyzer to join.
 */
function union(kinds: readonly Kind[]): Kind {
  const flat = kinds.flatMap((kind) =>
    typeof kind === 'object' && 'oneOf' in kind ? kind.oneOf : [kind]
  );
  if (flat.every((kind) => kind === 'data')) return 'data';
  if (flat.some((kind) => kind === 'data' || kind === 'opaque'))
    return 'opaque';
  const receivers = new Set<string>();
  const rest = new Map<string, Kind>();
  for (const kind of flat) {
    if (typeof kind === 'object' && 'object' in kind)
      for (const receiver of kind.object) receivers.add(receiver);
    else rest.set(kindText(kind), kind);
  }
  const members: Kind[] = [
    ...(receivers.size ? [{ object: [...receivers].sort() }] : []),
    ...[...rest.entries()]
      .sort(([left], [right]) => left.localeCompare(right))
      .map(([, kind]) => kind),
  ];
  const [only] = members;
  return only && members.length === 1 ? only : { oneOf: members };
}

type Pending = {
  key: string;
  type: ts.Type;
  kind: 'namespace' | 'class' | 'object';
  entity: string;
  /** The SDK class behind the receiver, when there is one. */
  declaration?: ts.ClassDeclaration;
  /**
   * For a sub-object built with its owner (`new Canvas(client, this)`), the
   * members holding that owner, and the owner's receiver.
   */
  backReference?: { members: ReadonlySet<string>; owner: string };
};

export type KindTableReview = {
  /** Members whose results are typed `unknown`/`any` and taken as data. */
  unknownAsData: readonly string[];
};

/**
 * The SDK class behind a receiver at run time, for code execution's runtime
 * backstop (not part of `kinds.json`): one class can back several receivers
 * (`EntityAccess` is `Task.access`, `Document.access`, …), and `owner` names
 * the fields of a sub-object built with its owner (`new EntityAccess(…,
 * this)`), which tell those receivers apart. Object-literal sub-objects
 * (`execution.reviews`) have no class and no entry.
 */
export type ReceiverClass = { class: string; owner?: string[] };

export function buildKindTable(sdk: string): {
  table: KindTable;
  review: KindTableReview;
  runtime: Record<string, ReceiverClass>;
} {
  const errors = new Set<string>();
  const unknownAsData = new Set<string>();
  const receivers = new Map<string, Receiver>();
  const queued = new Set<string>();
  const pending: Pending[] = [];
  const shapes = new Map<string, Kind>();
  const shapeTypes = new Map<string, ts.Type>();
  /** Each receiver set a concrete class with subclasses widens to, by text. */
  const widened = new Map<string, ts.ClassDeclaration>();

  function classKey(declaration: ts.ClassDeclaration) {
    return declaration === macroClass ? 'macro' : className(declaration);
  }

  function instanceType(declaration: ts.ClassDeclaration) {
    if (!declaration.name) throw new Error('anonymous SDK class');
    const symbol = checker.getSymbolAtLocation(declaration.name);
    if (!symbol) throw new Error(`no symbol for ${className(declaration)}`);
    return checker.getDeclaredTypeOfSymbol(symbol);
  }

  function enqueue(item: Pending) {
    if (queued.has(item.key)) return;
    queued.add(item.key);
    pending.push(item);
  }

  function enqueueClass(declaration: ts.ClassDeclaration) {
    enqueue({
      key: classKey(declaration),
      type: instanceType(declaration),
      kind: declaration === macroClass ? 'namespace' : 'class',
      entity: declaration === macroClass ? 'me' : entityOf(declaration),
      declaration,
    });
  }

  function concreteSubclasses(declaration: ts.ClassDeclaration) {
    return sdkClasses.filter(
      (candidate) =>
        !isAbstract(candidate) && extendsClass(candidate, declaration)
    );
  }

  /**
   * Every class a value declared as `declaration` can be at run time: an
   * abstract class is its concrete subclasses; a concrete class with
   * subclasses (`Document` ← `Task`) is all of them.
   */
  function receiversOf(declaration: ts.ClassDeclaration): Kind {
    const classes = [
      ...(isAbstract(declaration) ? [] : [declaration]),
      ...concreteSubclasses(declaration),
    ];
    for (const each of classes) enqueueClass(each);
    if (classes.length > 1 && !isAbstract(declaration))
      widened.set(classes.map(classKey).sort().join('|'), declaration);
    if (!classes.length) {
      problem(`${className(declaration)}: an abstract class with no subclass`);
      return 'opaque';
    }
    return { object: classes.map(classKey).sort() };
  }

  /** A named, non-generic interface or alias, which `types` can name. */
  function shapeName(type: ts.Type) {
    if (type.aliasSymbol)
      return type.aliasTypeArguments?.length
        ? undefined
        : type.aliasSymbol.name;
    const symbol = type.getSymbol();
    if (!symbol || !(symbol.flags & ts.SymbolFlags.Interface)) return undefined;
    const reference = type as ts.TypeReference;
    if (isReference(type) && checker.getTypeArguments(reference).length)
      return undefined;
    return symbol.name;
  }

  const inProgress = new Set<ts.Type>();
  const known = new Map<ts.Type, Map<string, Kind | undefined>>();
  /**
   * While reading a parameter's type (an input shape, which only names
   * `types`), problems that would fail a result are not errors: the
   * value is the program's, checked by the analyzer, so it is read
   * as `opaque` where the table can't describe it.
   */
  let readingInput = false;

  function problem(message: string) {
    if (!readingInput) errors.add(message);
  }

  /**
   * What a value of `type` is, `nil` (`null`/`undefined`) as `undefined`;
   * `self` is the receiver `this` means, `where` names the member for errors.
   */
  function kindOf(
    type: ts.Type,
    self: string,
    where: string,
    depth = 0
  ): Kind | undefined {
    const bySelf = known.get(type);
    const cacheKey = readingInput ? `input:${self}` : self;
    if (bySelf?.has(cacheKey)) return bySelf.get(cacheKey);
    if (depth > 100) {
      problem(`${where}: nested too deep to read`);
      return 'opaque';
    }
    const kind = readKind(type, self, where, depth + 1);
    const cache = bySelf ?? new Map<string, Kind | undefined>();
    cache.set(cacheKey, kind);
    known.set(type, cache);
    return kind;
  }

  function readKind(
    type: ts.Type,
    self: string,
    where: string,
    depth: number
  ): Kind | undefined {
    if (isThisType(type)) return { object: [self] };
    if (type.flags & ts.TypeFlags.TypeParameter) {
      const constraint = checker.getBaseConstraintOfType(type);
      return constraint && constraint !== type
        ? kindOf(constraint, self, where, depth)
        : 'data';
    }
    if (type.flags & NIL_FLAGS) return undefined;
    if (type.flags & (ts.TypeFlags.Any | ts.TypeFlags.Unknown)) {
      if (!readingInput) unknownAsData.add(where);
      return 'data';
    }
    if (type.flags & (PRIMITIVE_FLAGS | ts.TypeFlags.NonPrimitive))
      return 'data';
    if (type.isUnion()) {
      const members = type.types.filter(
        (member) => !(member.flags & NIL_FLAGS)
      );
      if (!members.length) return undefined;
      // `T | undefined` is `T`.
      const [only] = members;
      if (only && members.length === 1) return kindOf(only, self, where, depth);
      // A union that contains itself (a formula tree) reads as data where it
      // recurs, as a recursive plain object does below.
      if (inProgress.has(type)) return 'data';
      inProgress.add(type);
      const kind = unionOf(members, self, where, depth);
      inProgress.delete(type);
      // A named union (`RoutineOptions`) is a shape too, so annotations can
      // name it, unless an SDK class already has that name.
      const name = shapeName(type);
      if (!name || kind === 'data' || kind === 'opaque') return kind;
      if (sdkClasses.some((declaration) => className(declaration) === name))
        return kind;
      const existing = shapeTypes.get(name);
      if (existing && existing !== type) return kind;
      shapeTypes.set(name, type);
      shapes.set(name, kind);
      return { shape: name };
    }
    if (
      type.isIntersection() &&
      type.types.some((member) => member.flags & PRIMITIVE_FLAGS)
    )
      // A branded primitive (`string & { brand }`).
      return 'data';

    const symbolName = type.getSymbol()?.name ?? '';
    if (symbolName === 'Promise') {
      const [value] = checker.getTypeArguments(type as ts.TypeReference);
      return {
        promise: (value && kindOf(value, self, where, depth)) ?? 'data',
      };
    }

    if (isAsyncIterable(type)) {
      const [item] = ITERABLE_CLASSES.has(symbolName)
        ? checker.getTypeArguments(type as ts.TypeReference)
        : [];
      if (!item) {
        problem(
          `${where}: an async iterable the table can't read (${checker.typeToString(type)})`
        );
        return 'opaque';
      }
      return { stream: kindOf(item, self, where, depth) ?? 'data' };
    }

    if (checker.isTupleType(type)) {
      const items = checker
        .getTypeArguments(type as ts.TypeReference)
        .map((item) => kindOf(item, self, where, depth) ?? 'data');
      return items.every((item) => item === 'data') ? 'data' : { tuple: items };
    }
    if (checker.isArrayType(type)) {
      const [item] = checker.getTypeArguments(type as ts.TypeReference);
      const items = (item && kindOf(item, self, where, depth)) ?? 'data';
      return items === 'data' ? 'data' : { list: items };
    }

    const declaration = classOf(type);
    if (declaration) {
      if (agentExcluded(declaration)) {
        problem(
          `${where}: returns ${className(declaration)}, which is @agent-exclude; exclude the member too`
        );
        return 'opaque';
      }
      return receiversOf(declaration);
    }

    if (DATA_CLASSES.has(symbolName)) return 'data';
    if (OPAQUE_CLASSES.has(symbolName)) return 'opaque';
    if (CONTAINER_CLASSES.has(symbolName)) {
      const held = checker
        .getTypeArguments(type as ts.TypeReference)
        .map((item) => kindOf(item, self, where, depth) ?? 'data');
      return held.every((item) => item === 'data') ? 'data' : 'opaque';
    }
    if (type.getCallSignatures().length) return 'opaque';

    // A plain object: data unless a field holds something else.
    if (inProgress.has(type)) return 'data';
    inProgress.add(type);
    const fields: Record<string, Kind> = {};
    let indexed = false;
    for (const property of checker.getPropertiesOfType(type)) {
      if (property.name.startsWith('__@')) continue;
      const field = kindOf(
        checker.getTypeOfSymbol(property),
        self,
        `${where}.${property.name}`,
        depth
      );
      if (field && field !== 'data') fields[property.name] = field;
    }
    for (const index of checker.getIndexInfosOfType(type)) {
      const value = kindOf(index.type, self, `${where}[]`, depth);
      if (value && value !== 'data') indexed = true;
    }
    inProgress.delete(type);
    // SDK objects under arbitrary keys: nothing the analyzer can type.
    if (indexed) return 'opaque';
    if (!Object.keys(fields).length) return 'data';
    const record: Kind = { record: fields };
    const name = shapeName(type);
    if (!name) return record;
    const existing = shapeTypes.get(name);
    if (existing && existing !== type) return record;
    shapeTypes.set(name, type);
    shapes.set(name, record);
    return { shape: name };
  }

  /** A plain object type: properties only, no index, class or call signature. */
  function isPlainObject(type: ts.Type): boolean {
    if (type.flags & (PRIMITIVE_FLAGS | ts.TypeFlags.NonPrimitive))
      return false;
    if (type.isIntersection())
      return type.types.every((member) => isPlainObject(member));
    if (!(type.flags & ts.TypeFlags.Object)) return false;
    if (checker.isArrayType(type) || checker.isTupleType(type)) return false;
    if (classOf(type) || type.getCallSignatures().length) return false;
    const symbolName = type.getSymbol()?.name ?? '';
    if (
      DATA_CLASSES.has(symbolName) ||
      OPAQUE_CLASSES.has(symbolName) ||
      CONTAINER_CLASSES.has(symbolName) ||
      symbolName === 'Promise' ||
      isAsyncIterable(type)
    )
      return false;
    return (
      checker.getIndexInfosOfType(type).length === 0 &&
      checker.getPropertiesOfType(type).length > 0
    );
  }

  /**
   * The kind of a union's members (nil already dropped). Members that are
   * plain objects are written as records that list every field some member
   * holds a non-data value in, as `data` where this member's is data, so the
   * loader's field-by-field join (5.1) is exact: a field absent from a
   * record is absent from that member, not data in it. A union of plain
   * objects all of data is data.
   */
  function unionOf(
    members: readonly ts.Type[],
    self: string,
    where: string,
    depth: number
  ): Kind {
    if (!members.every(isPlainObject))
      return union(
        members
          .map((member) => kindOf(member, self, where, depth))
          .filter((kind): kind is Kind => kind !== undefined)
      );

    const variants = members.map((member) => {
      const fields = new Map<string, Kind>();
      for (const property of checker.getPropertiesOfType(member)) {
        if (property.name.startsWith('__@')) continue;
        const type = checker.getTypeOfSymbol(property);
        // `steps?: never` says the member has no such field.
        if (checker.getNonNullableType(type).flags & ts.TypeFlags.Never)
          continue;
        const field = kindOf(type, self, `${where}.${property.name}`, depth);
        fields.set(property.name, field ?? 'data');
      }
      return fields;
    });
    const telling = new Set<string>();
    for (const fields of variants)
      for (const [name, kind] of fields) if (kind !== 'data') telling.add(name);
    if (!telling.size) return 'data';

    const records = new Map<string, Kind>();
    for (const fields of variants) {
      const record: Record<string, Kind> = {};
      for (const name of [...telling].sort()) {
        const field = fields.get(name);
        if (field !== undefined) record[name] = field;
      }
      const kind: Kind = { record };
      records.set(kindText(kind), kind);
    }
    const [only] = records.values();
    return only && records.size === 1
      ? only
      : {
          oneOf: [...records.entries()]
            .sort(([left], [right]) => left.localeCompare(right))
            .map(([, kind]) => kind),
        };
  }

  /** A class with no `byId`, reached only through its owner. */
  function ownedClass(type: ts.Type) {
    const declaration = classOf(type);
    if (
      !declaration ||
      declaration === macroClass ||
      staticById(declaration) ||
      isAbstract(declaration) ||
      concreteSubclasses(declaration).length ||
      agentExcluded(declaration)
    )
      return undefined;
    return declaration;
  }

  /** An object literal whose members include functions (`execution.reviews`). */
  function isObjectLiteral(type: ts.Type) {
    if (classOf(type) || type.getCallSignatures().length) return false;
    const symbol = type.getSymbol();
    if (!(symbol && symbol.flags & ts.SymbolFlags.ObjectLiteral)) return false;
    return checker
      .getPropertiesOfType(type)
      .some(
        (property) =>
          checker.getTypeOfSymbol(property).getCallSignatures().length > 0
      );
  }

  /** A sub-object owned by `parent` under `name`, as its own receiver. */
  function child(
    parent: Pending,
    name: string,
    type: ts.Type,
    declaration: ts.ClassDeclaration | undefined,
    step: ts.Declaration
  ): Kind {
    const namespace = parent.kind === 'namespace';
    const key = parent.key === 'macro' ? name : `${parent.key}.${name}`;
    const members =
      parent.kind === 'class' && declaration
        ? ownerParameters(step, declaration)
        : new Set<string>();
    enqueue({
      key,
      type,
      kind: namespace ? 'namespace' : 'object',
      // A namespace's sub-namespaces group by their own directory; a
      // handle's sub-objects by the handle's.
      entity: namespace && declaration ? entityOf(declaration) : parent.entity,
      declaration,
      ...(members.size
        ? { backReference: { members, owner: parent.key } }
        : {}),
    });
    return { object: [key] };
  }

  /**
   * The parameter properties of `owned` that the step building it
   * (`canvas() { return new Canvas(this.client, this); }`) fills with `this`.
   */
  function ownerParameters(
    step: ts.Declaration,
    owned: ts.ClassDeclaration
  ): Set<string> {
    const names = new Set<string>();
    const init = owned.members.find(ts.isConstructorDeclaration);
    const body = bodyOf(step);
    if (!init || !body) return names;
    const visit = (node: ts.Node): void => {
      if (
        ts.isNewExpression(node) &&
        classOf(checker.getTypeAtLocation(node)) === owned
      )
        node.arguments?.forEach((argument, index) => {
          const parameter = init.parameters[index];
          if (
            argument.kind === ts.SyntaxKind.ThisKeyword &&
            parameter &&
            ts.isIdentifier(parameter.name) &&
            ts.getModifiers(parameter)?.length
          )
            names.add(parameter.name.text);
        });
      ts.forEachChild(node, visit);
    };
    visit(body);
    return names;
  }

  /** The code a member runs: a method's or getter's body, a property's initializer. */
  function bodyOf(declaration: ts.Node): ts.Node | undefined {
    if (
      ts.isMethodDeclaration(declaration) ||
      ts.isGetAccessorDeclaration(declaration) ||
      ts.isFunctionDeclaration(declaration) ||
      ts.isFunctionExpression(declaration) ||
      ts.isArrowFunction(declaration)
    )
      return declaration.body;
    if (
      ts.isPropertyDeclaration(declaration) ||
      ts.isPropertyAssignment(declaration) ||
      ts.isVariableDeclaration(declaration)
    )
      return declaration.initializer;
    return undefined;
  }

  /** Whether a value of `type` can hold an instance of one of `family`. */
  function mentions(
    type: ts.Type,
    family: ReadonlySet<ts.ClassDeclaration>,
    depth = 0
  ): boolean {
    if (depth > 4) return false;
    const declaration = classOf(type);
    if (declaration) return family.has(declaration);
    if (isThisType(type)) {
      const constraint = checker.getBaseConstraintOfType(type);
      return constraint ? mentions(constraint, family, depth + 1) : false;
    }
    if (type.isUnionOrIntersection())
      return type.types.some((member) => mentions(member, family, depth + 1));
    if (!(type.flags & ts.TypeFlags.Object)) return false;
    const reference = type as ts.TypeReference;
    if (
      isReference(type) &&
      checker
        .getTypeArguments(reference)
        .some((argument) => mentions(argument, family, depth + 1))
    )
      return true;
    return checker
      .getPropertiesOfType(type)
      .some(
        (property) =>
          !property.name.startsWith('__@') &&
          mentions(checker.getTypeOfSymbol(property), family, depth + 1)
      );
  }

  /**
   * Whether every value of `declared`'s family that `body` returns is built
   * as exactly `declared` (`new Document(…)`, `Document.byId(…)`), following
   * one delegating call. Anything it can't follow (a returned field or
   * parameter, a deeper delegation, a subclass built) answers no.
   */
  function constructsExactly(
    body: ts.Node,
    declared: ts.ClassDeclaration
  ): boolean {
    const family = new Set([declared, ...concreteSubclasses(declared)]);
    const built = new Set<ts.ClassDeclaration>();
    let unsure = false;
    const followed = new Set<ts.Node>();

    const leaf = (expression: ts.Expression, seen: Set<ts.Node>): void => {
      let node: ts.Expression = expression;
      while (
        ts.isParenthesizedExpression(node) ||
        ts.isAwaitExpression(node) ||
        ts.isAsExpression(node) ||
        ts.isNonNullExpression(node) ||
        ts.isSatisfiesExpression(node) ||
        ts.isTypeAssertionExpression(node)
      )
        node = node.expression;
      if (ts.isConditionalExpression(node)) {
        leaf(node.whenTrue, seen);
        leaf(node.whenFalse, seen);
      } else if (
        ts.isBinaryExpression(node) &&
        [
          ts.SyntaxKind.QuestionQuestionToken,
          ts.SyntaxKind.BarBarToken,
          ts.SyntaxKind.AmpersandAmpersandToken,
        ].includes(node.operatorToken.kind)
      ) {
        leaf(node.left, seen);
        leaf(node.right, seen);
      } else if (ts.isObjectLiteralExpression(node)) {
        for (const property of node.properties)
          if (ts.isPropertyAssignment(property))
            leaf(property.initializer, seen);
          else if (ts.isShorthandPropertyAssignment(property))
            leaf(property.name, seen);
          else if (ts.isSpreadAssignment(property))
            leaf(property.expression, seen);
          else unsure = true;
      } else if (ts.isArrayLiteralExpression(node)) {
        for (const element of node.elements)
          leaf(
            ts.isSpreadElement(element) ? element.expression : element,
            seen
          );
      } else if (ts.isCallExpression(node) || ts.isNewExpression(node)) {
        // Built or delegated: the walk over the body covers it.
      } else if (ts.isIdentifier(node)) {
        const declaration = checker.getSymbolAtLocation(node)?.valueDeclaration;
        if (
          declaration &&
          ts.isVariableDeclaration(declaration) &&
          declaration.initializer &&
          !seen.has(declaration)
        ) {
          seen.add(declaration);
          leaf(declaration.initializer, seen);
        } else if (mentions(checker.getTypeAtLocation(node), family))
          unsure = true;
      } else if (mentions(checker.getTypeAtLocation(node), family))
        unsure = true;
    };

    const walk = (root: ts.Node, depth: number): void => {
      const visit = (node: ts.Node): void => {
        if (ts.isNewExpression(node)) {
          const constructed = classOf(checker.getTypeAtLocation(node));
          if (constructed && family.has(constructed)) built.add(constructed);
        } else if (ts.isCallExpression(node)) {
          const callee = node.expression;
          const target =
            ts.isPropertyAccessExpression(callee) && callee.name.text === 'byId'
              ? checker.getSymbolAtLocation(callee.expression)?.valueDeclaration
              : undefined;
          if (target && ts.isClassDeclaration(target) && family.has(target))
            built.add(target);
          else {
            const declaration = checker.getResolvedSignature(node)?.declaration;
            const declaredSignature =
              declaration && !ts.isJSDocSignature(declaration)
                ? checker.getSignatureFromDeclaration(declaration)
                : undefined;
            // A generic helper (`iterate`, `paginate`) returns what its
            // arguments build; those are walked where they are written.
            if (
              declaration &&
              declaredSignature &&
              mentions(declaredSignature.getReturnType(), family)
            ) {
              const callee = bodyOf(declaration);
              if (depth >= 1 || !callee) unsure = true;
              else if (!followed.has(callee)) {
                followed.add(callee);
                walk(callee, depth + 1);
              }
            }
          }
        }
        if (ts.isReturnStatement(node) && node.expression)
          leaf(node.expression, new Set());
        if (ts.isArrowFunction(node) && !ts.isBlock(node.body))
          leaf(node.body, new Set());
        ts.forEachChild(node, visit);
      };
      if (ts.isExpression(root)) leaf(root, new Set());
      visit(root);
    };

    walk(body, 0);
    return !unsure && built.size === 1 && built.has(declared);
  }

  /**
   * `kind` with each widened receiver set narrowed to the declared class
   * when the member's code builds exactly that class (N11).
   */
  function narrow(kind: Kind, body: ts.Node | undefined): Kind {
    if (!body || !widened.size) return kind;
    const answers = new Map<ts.ClassDeclaration, boolean>();
    const exact = (declared: ts.ClassDeclaration) => {
      let answer = answers.get(declared);
      if (answer === undefined) {
        answer = constructsExactly(body, declared);
        answers.set(declared, answer);
      }
      return answer;
    };
    const visit = (value: Kind): Kind => {
      if (typeof value === 'string' || 'shape' in value) return value;
      if ('object' in value) {
        const declared = widened.get(value.object.join('|'));
        return declared && exact(declared)
          ? { object: [classKey(declared)] }
          : value;
      }
      if ('list' in value) return { list: visit(value.list) };
      if ('tuple' in value) return { tuple: value.tuple.map(visit) };
      if ('promise' in value) return { promise: visit(value.promise) };
      if ('stream' in value) return { stream: visit(value.stream) };
      if ('record' in value)
        return {
          record: Object.fromEntries(
            Object.entries(value.record).map(([field, item]) => [
              field,
              visit(item),
            ])
          ),
        };
      return union(value.oneOf.map(visit));
    };
    return visit(kind);
  }

  function isHiddenDeclaration(name: string, declaration: ts.Declaration) {
    return (
      HIDDEN_NAMES.has(name) ||
      RESERVED_NAMES.has(name) ||
      name.startsWith('_') ||
      hasModifier(
        declaration,
        ts.ModifierFlags.Private |
          ts.ModifierFlags.Protected |
          ts.ModifierFlags.Static
      ) ||
      agentExcluded(declaration) !== undefined
    );
  }

  function takesFunction(signature: ts.Signature) {
    return signature.getParameters().some((parameter) => {
      const type = checker.getNonNullableType(
        checker.getTypeOfSymbol(parameter)
      );
      return (type.isUnion() ? type.types : [type]).some(
        (member) => member.getCallSignatures().length > 0
      );
    });
  }

  /** The hint a request-making member carries, or why it can't have one. */
  function hintOf(
    where: string,
    declaration: ts.Declaration,
    request: boolean,
    detailField: boolean
  ): Hint | undefined {
    const hints = hintClasses(declaration);
    if (hints.length > 1)
      errors.add(
        `${where}: needs exactly one of @readonly, @write, @send, @destructive (found ${hints.length})`
      );
    const hint = hints[0] ?? (detailField ? 'read' : undefined);
    if (request && !hint)
      errors.add(
        `${where}: reaches Macro, so needs exactly one of @readonly, @write, @send, @destructive`
      );
    return hint;
  }

  /** Whether a declared result is the polymorphic `this`, maybe in a promise. */
  function returnsThis(type: ts.Type): boolean {
    if (isThisType(type)) return true;
    if (type.isUnion()) return type.types.some(returnsThis);
    if (type.getSymbol()?.name === 'Promise') {
      const [value] = checker.getTypeArguments(type as ts.TypeReference);
      return value !== undefined && returnsThis(value);
    }
    return false;
  }

  function isRequest(kind: Kind) {
    return typeof kind === 'object' && ('promise' in kind || 'stream' in kind);
  }

  function describe(item: Pending) {
    const members: Record<string, Member> = {};
    const owner = item.declaration;
    const symbols = checker
      .getPropertiesOfType(item.type)
      .slice()
      .sort((left, right) => left.name.localeCompare(right.name));

    for (const symbol of symbols) {
      const name = symbol.name;
      // Symbol-keyed and `#private` members can't be named by a program.
      if (name.startsWith('__@') || name.startsWith('__#')) continue;
      const declaration = symbol.valueDeclaration ?? symbol.declarations?.[0];
      if (!declaration) continue;
      const where = `${item.key}.${name}`;
      if (name === 'then') {
        errors.add(`${where}: an SDK object must not be a thenable`);
        continue;
      }
      if (isHiddenDeclaration(name, declaration)) {
        members[name] = 'hidden';
        continue;
      }

      const type = checker.getTypeOfSymbol(symbol);
      const signatures = type.getCallSignatures();
      const declaring = declaration.parent;
      const declaredIn =
        owner &&
        declaring &&
        ts.isClassDeclaration(declaring) &&
        declaring !== owner
          ? classKey(declaring)
          : undefined;
      const summary =
        owner && declaredIn
          ? inheritedSummary(
              summaryOf(description(symbol)),
              declaredIn,
              className(owner)
            )
          : summaryOf(description(symbol));
      const isMethod =
        ts.isMethodDeclaration(declaration) ||
        ts.isMethodSignature(declaration);

      if (!isMethod && !signatures.length) {
        // Read without a call: a sub-object, or a value.
        const owned = ownedClass(type);
        const typeClass = classOf(type);
        if (typeClass && agentExcluded(typeClass)) {
          members[name] = 'hidden';
          continue;
        }
        const backReference =
          item.backReference?.members.has(name) &&
          kindOf(type, item.key, where);
        const kind =
          owned &&
          (item.kind === 'namespace' ||
            hasModifier(declaration, ts.ModifierFlags.Readonly))
            ? child(item, name, type, owned, declaration)
            : isObjectLiteral(type)
              ? child(item, name, type, undefined, declaration)
              : item.backReference &&
                  backReference &&
                  typeof backReference === 'object' &&
                  'object' in backReference &&
                  backReference.object.includes(item.backReference.owner)
                ? // The owner itself, per owner: `Task.canvas.document` is a Task.
                  { object: [item.backReference.owner] }
                : narrow(
                    kindOf(type, item.key, where) ?? 'data',
                    bodyOf(declaration)
                  );
        const request = isRequest(kind);
        const hint = request
          ? hintOf(where, declaration, true, false)
          : undefined;
        members[name] = {
          prop: {
            kind,
            ...(request ? { request: true as const } : {}),
            ...(hint ? { hint } : {}),
            ...(summary ? { summary } : {}),
          },
        };
        continue;
      }

      if (signatures.some(takesFunction)) {
        members[name] = 'hidden';
        continue;
      }
      if (!signatures.length) {
        errors.add(`${where}: a method without a call signature`);
        continue;
      }

      // Where `this` is returned (`favorite(): Promise<this>`), the value is
      // the receiver itself: read the declared signature, whose `this` is
      // still the polymorphic this-type, not the class it was declared on.
      const declared =
        isMethod || ts.isFunctionLike(declaration)
          ? checker.getSignatureFromDeclaration(
              declaration as ts.SignatureDeclaration
            )
          : undefined;
      const selfResult =
        declared && returnsThis(declared.getReturnType())
          ? declared.getReturnType()
          : undefined;
      // Input shapes: a parameter type whose fields can hold SDK objects
      // (`RoutineOptions`) becomes a name in `types`, so a program can
      // annotate a binding with it and have its literal checked.
      readingInput = true;
      for (const signature of signatures)
        for (const parameter of signature.getParameters())
          kindOf(
            checker.getTypeOfSymbol(parameter),
            item.key,
            `${where}(${parameter.name})`
          );
      readingInput = false;

      let request = false;
      const returned: Kind[] = [];
      for (const signature of signatures) {
        const result = selfResult ?? signature.getReturnType();
        const owned = ownedClass(result);
        // An argument-free call to an owned sub-object is a path to it
        // (`doc.canvas()`), like a readonly property.
        const kind =
          owned && signature.getParameters().length === 0
            ? child(item, name, result, owned, declaration)
            : narrow(
                kindOf(result, item.key, where) ?? 'data',
                bodyOf(declaration)
              );
        if (isRequest(kind)) request = true;
        returned.push(kind);
      }
      // A class property holding a function; an object literal's arrow
      // (`execution.reviews.create`) is a plain call.
      const lazy = !isMethod && ts.isPropertyDeclaration(declaration);
      const hint = hintOf(
        where,
        declaration,
        request,
        lazy && isDetailField(declaration)
      );
      members[name] = {
        call: {
          returns: union(returned),
          request,
          ...(hint ? { hint } : {}),
          ...(lazy ? { lazy: true as const } : {}),
          ...(declaredIn ? { declaredIn } : {}),
          ...(summary ? { summary } : {}),
        },
      };
    }

    // Statics live on the class, not the instance, but stay out of reach.
    for (
      let current = owner;
      current && item.kind === 'class';
      current = parentClass(current)
    )
      for (const member of current.members)
        if (
          hasModifier(member, ts.ModifierFlags.Static) &&
          member.name &&
          !ts.isComputedPropertyName(member.name) &&
          !ts.isPrivateIdentifier(member.name)
        )
          members[member.name.getText()] ??= 'hidden';
    // Every class instance inherits `constructor` from its prototype.
    if (item.kind === 'class') members[CONSTRUCTOR] = 'hidden';

    const parent = owner && parentClass(owner);
    receivers.set(item.key, {
      ...(item.kind === 'class' && owner ? { class: className(owner) } : {}),
      ...(item.kind === 'class' && parent
        ? { extends: className(parent) }
        : {}),
      entity: item.entity,
      members: Object.fromEntries(
        Object.entries(members).sort(([left], [right]) =>
          left.localeCompare(right)
        )
      ),
    });
  }

  function sdkClass(name: string) {
    const declaration = sdkClasses.find(
      (candidate) => className(candidate) === name
    );
    if (!declaration) throw new Error(`SDK class ${name} not found`);
    return declaration;
  }

  enqueueClass(macroClass);
  const context: Record<string, Kind> = {};
  for (const [name, contextClass] of Object.entries(CONTEXT)) {
    const declaration =
      contextClass === 'Macro' ? macroClass : sdkClass(contextClass);
    enqueueClass(declaration);
    context[name] = { object: [classKey(declaration)] };
  }
  const imageBase = sdkClass(IMAGE_BASE);
  const images = [imageBase, ...concreteSubclasses(imageBase)];
  for (const image of images) enqueueClass(image);

  const runtime = new Map<string, ReceiverClass>();
  for (let item = pending.shift(); item; item = pending.shift()) {
    if (item.declaration)
      runtime.set(item.key, {
        class: className(item.declaration),
        ...(item.backReference
          ? { owner: [...item.backReference.members].sort() }
          : {}),
      });
    describe(item);
  }

  for (const image of images)
    if (receivers.get(classKey(image))?.members.toJSON !== 'hidden')
      errors.add(`${className(image)}: an image class needs a toJSON`);

  // Names usable in annotations: every class receiver, `Macro`, and shapes.
  const types: Record<string, Kind> = { Macro: { object: ['macro'] } };
  for (const [key, receiver] of receivers)
    if (receiver.class) types[key] = { object: [key] };
  for (const [name, shape] of shapes) {
    if (types[name]) errors.add(`shape ${name} has the name of an SDK class`);
    types[name] = shape;
  }
  // A program names these in annotations, and the type check declares them
  // from the SDK root, so each must be exported there.
  const rootExports = new Set(
    (() => {
      const root = program.getSourceFile(`${sdkRoot}src/macro.ts`);
      const symbol = root && checker.getSymbolAtLocation(root);
      return symbol
        ? checker.getExportsOfModule(symbol).map((each) => each.name)
        : [];
    })()
  );
  for (const name of Object.keys(types))
    if (name !== 'Macro' && !rootExports.has(name))
      errors.add(
        `types: ${name} is not exported from the SDK root (src/macro.ts)`
      );

  // Data fields an error from the SDK carries beyond message, name and stack.
  const errorBase = sdkClass(ERROR_BASE);
  const errorFields = new Set<string>();
  for (const declaration of [
    errorBase,
    ...sdkClasses.filter((candidate) => extendsClass(candidate, errorBase)),
  ])
    for (const symbol of checker.getPropertiesOfType(
      instanceType(declaration)
    )) {
      const member = symbol.valueDeclaration;
      if (
        !member ||
        !isSdkSource(member.getSourceFile()) ||
        ['message', 'name', 'stack', 'cause'].includes(symbol.name) ||
        isHiddenDeclaration(symbol.name, member)
      )
        continue;
      const type = checker.getTypeOfSymbol(symbol);
      if (type.getCallSignatures().length) continue;
      const where = `${className(declaration)}.${symbol.name}`;
      // A field holding an SDK object (`TimerOverLimitError.timer`) stays
      // unreadable on a caught error, which the analyzer only reads as data.
      const kind = kindOf(type, ERROR_BASE, where);
      if (!kind || kind === 'data') errorFields.add(symbol.name);
    }

  const routing = groupRouting();
  const used = new Set<string>();
  for (const receiver of receivers.values())
    for (const member of Object.values(receiver.members))
      if (
        member !== 'hidden' &&
        ('call' in member ? member.call.request : member.prop.request)
      )
        used.add(receiver.entity);
  const entities: Entity[] = [...used].sort().map((entity) => {
    const text = routing[entity] ?? SPLIT_ENTITY_ROUTING[entity];
    if (!text) errors.add(`entity ${entity} has no @routing sentence`);
    return { entity, label: entityLabel(entity), description: text ?? '' };
  });

  if (errors.size)
    throw new Error(
      `${errors.size} SDK members can't go in the kind table:\n${[...errors]
        .sort()
        .map((error) => `  ${error}`)
        .join('\n')}`
    );

  return {
    table: {
      version: 1,
      sdk,
      context,
      receivers: Object.fromEntries(
        [...receivers].sort(([left], [right]) => left.localeCompare(right))
      ),
      types: Object.fromEntries(
        Object.entries(types).sort(([left], [right]) =>
          left.localeCompare(right)
        )
      ),
      images: images.map(classKey).sort(),
      errorFields: [...errorFields].sort(),
      entities,
    },
    review: { unknownAsData: [...unknownAsData].sort() },
    runtime: Object.fromEntries(
      [...runtime]
        .filter(([key]) => receivers.has(key))
        .sort(([left], [right]) => left.localeCompare(right))
    ),
  };
}

/**
 * The review snapshot: one line per receiver and member, so a pull request
 * that changes what a key returns, whether it is free, or its hint shows it.
 * Summaries and descriptions are left out, so TSDoc edits don't churn it.
 */
export function kindTableSnapshot(
  table: KindTable,
  review: KindTableReview
): string {
  const lines: string[] = [];
  for (const [name, kind] of Object.entries(table.context))
    lines.push(`context ${name} ${kindText(kind)}`);
  for (const entity of table.entities)
    lines.push(`entity ${entity.entity} "${entity.label}"`);
  for (const [key, receiver] of Object.entries(table.receivers)) {
    lines.push(
      [
        `receiver ${key}`,
        receiver.class ? `class ${receiver.class}` : '',
        receiver.extends ? `extends ${receiver.extends}` : '',
        `entity ${receiver.entity}`,
      ]
        .filter(Boolean)
        .join(' ')
    );
    for (const [name, member] of Object.entries(receiver.members)) {
      const memberKey = `${key}.${name}`;
      if (member === 'hidden') lines.push(`${memberKey} hidden`);
      else if ('prop' in member)
        lines.push(
          [
            memberKey,
            'prop',
            kindText(member.prop.kind),
            member.prop.request ? 'request' : '',
            member.prop.hint ?? '',
          ]
            .filter(Boolean)
            .join(' ')
        );
      else
        lines.push(
          [
            memberKey,
            member.call.lazy ? 'lazy' : 'call',
            kindText(member.call.returns),
            member.call.request ? 'request' : 'free',
            member.call.hint ?? '',
            member.call.declaredIn ? `<${member.call.declaredIn}>` : '',
            // Inherited summaries are rewritten per class: review sees them.
            member.call.declaredIn && member.call.summary
              ? JSON.stringify(member.call.summary)
              : '',
          ]
            .filter(Boolean)
            .join(' ')
        );
    }
  }
  for (const [name, kind] of Object.entries(table.types))
    lines.push(`type ${name} ${kindText(kind)}`);
  for (const image of table.images) lines.push(`image ${image}`);
  for (const field of table.errorFields) lines.push(`errorField ${field}`);
  for (const where of review.unknownAsData)
    lines.push(`unknownAsData ${where}`);
  return `[\n${lines.map((line) => JSON.stringify(line)).join(',\n')}\n]\n`;
}
