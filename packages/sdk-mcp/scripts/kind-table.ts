/**
 * Build the SDK kind table (`src/kind-table.ts` has its shape): every public
 * SDK method keyed the way a program calls it, its entity and kind, what it
 * returns and whether it makes a request, and each receiver's members.
 *
 * It walks what a program can actually hold, starting from `macro`: the
 * namespaces under it, every SDK class a member returns, and the sub-objects
 * reached through readonly properties or argument-free calls. A class's
 * members include everything it inherits, so a method declared on
 * `Document` is listed again as `Task.rename` on every subclass that
 * exposes it, with `this` read as the exposing class.
 *
 * `generate.ts` writes the table beside the MCP catalog (for tests and the
 * review snapshot); `packages/code-mode-sdk/scripts/generate.ts` writes it
 * into the code-mode assets `crates/sdk_catalog` embeds. Building throws on a
 * method that can reach Macro without exactly one kind tag, or a member
 * whose value the table can't describe.
 */

import { relative } from 'node:path';
import ts from 'typescript6';
import type {
  Kind,
  KindTable,
  KindTableEntity,
  KindTableMethod,
  KindTableReceiver,
  ValueKind,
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
  isPublicMember,
  macroClass,
  parentClass,
  sdkClasses,
  sdkRoot,
  staticById,
} from './sdk';

const KINDS: readonly Kind[] = ['read', 'write', 'send', 'delete'];

/** Members that are plumbing, never part of what a program calls. */
const SKIPPED_MEMBERS = new Set(['constructor', 'toJSON']);

/**
 * Built-in classes whose values are data: their own methods (`blob.text()`)
 * never reach Macro.
 */
const DATA_CLASSES = new Set([
  'AbortSignal',
  'ArrayBuffer',
  'Blob',
  'Date',
  'Error',
  'File',
  'FormData',
  'Headers',
  'MediaStream',
  'MediaStreamTrack',
  'ReadableStream',
  'RegExp',
  'Request',
  'Response',
  'Uint8Array',
  'URL',
  'URLSearchParams',
]);

/** Built-in containers: data when what they hold is. */
const CONTAINER_CLASSES = new Set([
  'Map',
  'ReadonlyMap',
  'Set',
  'ReadonlySet',
  'WeakMap',
]);

/** Async iterables whose first type argument is what they yield. */
const ITERABLE_CLASSES = new Set([
  'AsyncGenerator',
  'AsyncIterable',
  'AsyncIterableIterator',
  'AsyncIterator',
]);

/** `this.field('name')` / `this.mappedField(...)`: a lazy detail field. */
function isLazyField(declaration: ts.Declaration) {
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

function agentExcluded(node: ts.Node) {
  return /@agent-exclude\s+([^\n*]+)/.exec(docText(node))?.[1]?.trim();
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

/** Words an entity label spells its own way. */
const LABEL_WORDS: Readonly<Record<string, string>> = {
  ai: 'AI',
  api: 'API',
  crm: 'CRM',
  github: 'GitHub',
  ui: 'UI',
  whatsapp: 'WhatsApp',
};

/** `account_managers` → `Account managers`, `crm_merges` → `CRM merges`. */
export function entityLabel(entity: string) {
  const words = entity
    .split('_')
    .map((word) => LABEL_WORDS[word] ?? word)
    .join(' ');
  return words.charAt(0).toUpperCase() + words.slice(1);
}

/**
 * What the entities MCP leaves in its catch-all `core` group cover. MCP
 * serves none of their methods; permissions need each as its own entity, so
 * a person can deny the agent vault without denying access requests.
 */
const SPLIT_ENTITY_ROUTING: Readonly<Record<string, string>> = {
  audio: 'Use when storing an audio file to attach to a channel message.',
  events: "Use when handling live events about the user's items.",
  passwords:
    "Use when an agent uses or asks for a credential from its team's vault.",
  sharing:
    "Use when requesting, granting or resolving access to one item, or reading who has it.",
};

/**
 * A class's entity: its MCP group, except that a class MCP puts in `core`
 * gets its own directory (`entities/passwords` → `passwords`, `src/events`
 * → `events`).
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

function isAbstract(declaration: ts.ClassDeclaration) {
  return hasModifier(declaration, ts.ModifierFlags.Abstract);
}

function isThisType(type: ts.Type) {
  return (
    (type.flags & ts.TypeFlags.TypeParameter) !== 0 &&
    (type as ts.Type & { isThisType?: boolean }).isThisType === true
  );
}

function isAsyncIterable(type: ts.Type) {
  return checker
    .getPropertiesOfType(type)
    .some((property) => property.name.startsWith('__@asyncIterator'));
}

const DATA_FLAGS =
  ts.TypeFlags.Any |
  ts.TypeFlags.Unknown |
  ts.TypeFlags.StringLike |
  ts.TypeFlags.NumberLike |
  ts.TypeFlags.BigIntLike |
  ts.TypeFlags.BooleanLike |
  ts.TypeFlags.EnumLike |
  ts.TypeFlags.ESSymbolLike |
  ts.TypeFlags.Null |
  ts.TypeFlags.Undefined |
  ts.TypeFlags.Void |
  ts.TypeFlags.Never |
  ts.TypeFlags.NonPrimitive;

function keyOf(value: ValueKind) {
  return JSON.stringify(value);
}

/** One kind for several possibilities: `data` when all are, else a union. */
function combine(values: readonly ValueKind[]): ValueKind {
  const unique = new Map<string, ValueKind>();
  for (const value of values)
    for (const member of typeof value === 'object' && 'union' in value
      ? value.union
      : [value])
      unique.set(keyOf(member), member);
  const members = [...unique.entries()]
    .sort(([left], [right]) => left.localeCompare(right))
    .map(([, value]) => value);
  if (members.every((member) => member === 'data')) return 'data';
  const [only] = members;
  return only && members.length === 1 ? only : { union: members };
}

type Pending = {
  key: string;
  type: ts.Type;
  kind: KindTableReceiver['kind'];
  entity: string;
  declaration?: ts.ClassDeclaration;
};

export function buildKindTable(): KindTable {
  const errors = new Set<string>();
  const receivers = new Map<string, KindTableReceiver>();
  const methods = new Map<string, KindTableMethod>();
  const queued = new Set<string>();
  const pending: Pending[] = [];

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

  /** The concrete classes a value of an abstract class can be. */
  function concreteSubclasses(declaration: ts.ClassDeclaration) {
    return sdkClasses.filter(
      (candidate) =>
        !isAbstract(candidate) && extendsClass(candidate, declaration)
    );
  }

  const inProgress = new Set<ts.Type>();
  const known = new Map<ts.Type, Map<string, ValueKind>>();

  /** What a value of `type` holds; `self` is the receiver `this` means. */
  function valueKind(
    type: ts.Type,
    self: string,
    where: string,
    depth = 0
  ): ValueKind {
    const cached = known.get(type)?.get(self);
    if (cached) return cached;
    if (depth > 100) {
      errors.add(`${where}: nested too deep to read`);
      return 'data';
    }
    const value = readValueKind(type, self, where, depth + 1);
    const bySelf = known.get(type) ?? new Map<string, ValueKind>();
    bySelf.set(self, value);
    known.set(type, bySelf);
    return value;
  }

  function readValueKind(
    type: ts.Type,
    self: string,
    where: string,
    depth: number
  ): ValueKind {
    if (isThisType(type)) return { object: self };
    if (type.flags & ts.TypeFlags.TypeParameter) {
      const constraint = checker.getBaseConstraintOfType(type);
      return constraint && constraint !== type
        ? valueKind(constraint, self, where, depth)
        : 'data';
    }
    if (type.flags & DATA_FLAGS) return 'data';
    if (type.isUnion())
      return combine(
        type.types.map((member) => valueKind(member, self, where, depth))
      );
    if (
      type.isIntersection() &&
      type.types.some((member) => member.flags & DATA_FLAGS)
    )
      // A branded primitive (`string & { brand }`).
      return 'data';

    if (isAsyncIterable(type)) {
      const reference = type as ts.TypeReference;
      const [item] =
        type.getSymbol() && ITERABLE_CLASSES.has(type.getSymbol()?.name ?? '')
          ? checker.getTypeArguments(reference)
          : [];
      if (!item) {
        errors.add(
          `${where}: an async iterable the table can't read (${checker.typeToString(type)})`
        );
        return 'data';
      }
      return { stream: valueKind(item, self, where, depth) };
    }

    if (checker.isArrayType(type) || checker.isTupleType(type)) {
      const items = combine(
        checker
          .getTypeArguments(type as ts.TypeReference)
          .map((item) => valueKind(item, self, where, depth))
      );
      return items === 'data' ? 'data' : { list: items };
    }

    const declaration = classOf(type);
    if (declaration) {
      if (isAbstract(declaration)) {
        const subclasses = concreteSubclasses(declaration);
        for (const subclass of subclasses) enqueueClass(subclass);
        return combine(
          subclasses.map((subclass) => ({ object: classKey(subclass) }))
        );
      }
      enqueueClass(declaration);
      return { object: classKey(declaration) };
    }

    const symbolName = type.getSymbol()?.name ?? '';
    if (DATA_CLASSES.has(symbolName)) return 'data';
    if (CONTAINER_CLASSES.has(symbolName) || symbolName === 'Promise') {
      const held = combine(
        checker
          .getTypeArguments(type as ts.TypeReference)
          .map((item) => valueKind(item, self, where, depth))
      );
      if (held !== 'data' && symbolName === 'Promise')
        errors.add(
          `${where}: SDK objects inside a nested promise (${checker.typeToString(type)})`
        );
      return held === 'data' ? 'data' : { container: held };
    }

    if (type.getCallSignatures().length) {
      errors.add(
        `${where}: a function value (${checker.typeToString(type)}); return data or an SDK object`
      );
      return 'data';
    }

    // A plain object: data unless a field holds an SDK object.
    if (inProgress.has(type)) return 'data';
    inProgress.add(type);
    const fields: Record<string, ValueKind> = {};
    for (const property of checker.getPropertiesOfType(type)) {
      if (property.name.startsWith('__@')) continue;
      const field = valueKind(
        checker.getTypeOfSymbol(property),
        self,
        `${where}.${property.name}`,
        depth
      );
      if (field !== 'data') fields[property.name] = field;
    }
    for (const index of checker.getIndexInfosOfType(type))
      if (valueKind(index.type, self, `${where}[]`, depth) !== 'data')
        errors.add(
          `${where}: SDK objects under an index signature (${checker.typeToString(type)})`
        );
    inProgress.delete(type);
    return Object.keys(fields).length ? { record: fields } : 'data';
  }

  function isPublic(symbol: ts.Symbol, declaration: ts.Declaration) {
    if (symbol.name.startsWith('__@')) return false;
    if (SKIPPED_MEMBERS.has(symbol.name)) return false;
    if (symbol.name.startsWith('_') || symbol.name.startsWith('#'))
      return false;
    // Constructor parameter properties (`protected readonly client`) too.
    if (
      hasModifier(
        declaration,
        ts.ModifierFlags.Private |
          ts.ModifierFlags.Protected |
          ts.ModifierFlags.Static
      )
    )
      return false;
    return !ts.isClassElement(declaration) || isPublicMember(declaration);
  }

  /** A class with methods and no `byId`: reached only through its owner. */
  function subObjectClass(type: ts.Type) {
    const declaration = classOf(type);
    if (!declaration || staticById(declaration) || isAbstract(declaration))
      return undefined;
    return declaration === macroClass ? undefined : declaration;
  }

  function childKey(parent: Pending, name: string) {
    return parent.key === 'macro' ? name : `${parent.key}.${name}`;
  }

  /** A sub-object owned by `parent` under `name`, as its own receiver. */
  function enqueueChild(
    parent: Pending,
    name: string,
    type: ts.Type,
    declaration: ts.ClassDeclaration | undefined
  ): ValueKind {
    const namespace = parent.kind === 'namespace';
    const key = childKey(parent, name);
    enqueue({
      key,
      type,
      kind: namespace ? 'namespace' : 'object',
      // A namespace's sub-namespaces group by their own directory; a
      // handle's sub-objects by the handle's.
      entity: namespace && declaration ? entityOf(declaration) : parent.entity,
      declaration,
    });
    return { object: key };
  }

  /** An object literal whose members include functions (`session.reviews`). */
  function isObjectLiteralReceiver(type: ts.Type) {
    if (classOf(type) || type.getCallSignatures().length) return false;
    if (!(type.flags & ts.TypeFlags.Object)) return false;
    const symbol = type.getSymbol();
    if (!(symbol && symbol.flags & ts.SymbolFlags.ObjectLiteral)) return false;
    return checker
      .getPropertiesOfType(type)
      .some(
        (property) =>
          checker.getTypeOfSymbol(property).getCallSignatures().length > 0
      );
  }

  function describe(item: Pending) {
    const properties: Record<string, ValueKind> = {};
    const names: string[] = [];
    const members = checker
      .getPropertiesOfType(item.type)
      .slice()
      .sort((left, right) => left.name.localeCompare(right.name));
    for (const symbol of members) {
      const declaration = symbol.valueDeclaration ?? symbol.declarations?.[0];
      if (!declaration || !isPublic(symbol, declaration)) continue;
      const name = symbol.name;
      const where = `${item.key}.${name}`;
      const type = checker.getTypeOfSymbol(symbol);
      const isMethod =
        ts.isMethodDeclaration(declaration) ||
        ts.isMethodSignature(declaration);
      const signatures = type.getCallSignatures();

      if (!isMethod && !signatures.length) {
        // Read without a call: a sub-object, or a value.
        const owned = subObjectClass(type);
        if (
          owned &&
          (item.kind === 'namespace' ||
            hasModifier(declaration, ts.ModifierFlags.Readonly))
        )
          properties[name] = enqueueChild(item, name, type, owned);
        else if (isObjectLiteralReceiver(type))
          properties[name] = enqueueChild(item, name, type, undefined);
        else properties[name] = valueKind(type, item.key, where);
        continue;
      }

      const excluded =
        agentExcluded(declaration) ??
        (item.declaration ? agentExcluded(item.declaration) : undefined);
      const lazy = isLazyField(declaration);
      let sync = true;
      let request = false;
      const returned: ValueKind[] = [];
      for (const signature of signatures) {
        const result = signature.getReturnType();
        const awaited = checker.getAwaitedType(result) ?? result;
        const promise = awaited !== result;
        if (promise) sync = false;
        if (promise || isAsyncIterable(awaited)) request = true;
        // An argument-free call to an owned sub-object is a path to it
        // (`doc.canvas()`), like a readonly property.
        const owned = !promise && subObjectClass(awaited);
        // Agents never call an excluded member, so what it returns is moot.
        if (excluded) returned.push('data');
        else if (owned && signature.getParameters().length === 0)
          returned.push(enqueueChild(item, name, awaited, owned));
        else returned.push(valueKind(awaited, item.key, where));
      }
      if (!signatures.length)
        errors.add(`${where}: a method without a call signature`);

      const hints = hintClasses(declaration);
      if (hints.length > 1)
        errors.add(
          `${where}: needs exactly one of @readonly, @write, @send, @destructive (found ${hints.length})`
        );
      const kind: Kind | undefined = hints[0] ?? (lazy ? 'read' : undefined);
      if (request && !kind && !excluded)
        errors.add(
          `${where}: can reach Macro, so needs exactly one of @readonly, @write, @send, @destructive`
        );

      const owner = declaration.parent;
      names.push(name);
      methods.set(where, {
        key: where,
        receiver: item.key,
        name,
        entity: item.entity,
        ...(kind ? { kind } : {}),
        returns: combine(returned),
        sync,
        request,
        lazy,
        declaredIn:
          owner && ts.isClassDeclaration(owner)
            ? classKey(owner)
            : item.declaration
              ? classKey(item.declaration)
              : item.key,
        summary: summaryOf(description(symbol)),
        ...(excluded ? { excluded } : {}),
      });
    }

    const ancestors: string[] = [];
    for (
      let parent = item.declaration && parentClass(item.declaration);
      parent;
      parent = parentClass(parent)
    )
      ancestors.push(className(parent));

    receivers.set(item.key, {
      kind: item.kind,
      ...(item.declaration ? { class: className(item.declaration) } : {}),
      ...(item.kind === 'class' && ancestors.length
        ? { extends: ancestors }
        : {}),
      entity: item.entity,
      properties,
      methods: names,
    });
  }

  enqueueClass(macroClass);
  for (let item = pending.shift(); item; item = pending.shift()) describe(item);

  const routing = groupRouting();
  const used = new Set(
    [...methods.values()]
      .filter((method) => method.request && !method.excluded)
      .map((method) => method.entity)
  );
  const entities: KindTableEntity[] = [...used].sort().map((entity) => {
    const text = routing[entity] ?? SPLIT_ENTITY_ROUTING[entity];
    if (!text) errors.add(`entity ${entity} has no @routing sentence`);
    return {
      entity,
      label: entityLabel(entity),
      description: text ?? '',
    };
  });

  if (errors.size)
    throw new Error(
      `${errors.size} SDK members can't go in the kind table:\n${[...errors]
        .sort()
        .map((error) => `  ${error}`)
        .join('\n')}`
    );

  return {
    version: 1,
    root: 'macro',
    kinds: KINDS,
    entities,
    receivers: Object.fromEntries(
      [...receivers].sort(([left], [right]) => left.localeCompare(right))
    ),
    methods: [...methods.values()].sort((left, right) =>
      left.key.localeCompare(right.key)
    ),
  };
}
