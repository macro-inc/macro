/**
 * The analyzer: every SDK method an accepted program can call, under a
 * namespace config, or a refusal with the rule broken (RULES.md section 3).
 *
 * It first runs the acceptor, then gives every expression a kind (data, a
 * handle of type T, a list of handles, a mix, a promise) and resolves every
 * call to one of the five callee forms of S8. A named function is analyzed
 * once per distinct tuple of argument kinds (T6); functions no call reaches
 * are analyzed with data arguments. Branches are not pruned: every call
 * written anywhere counts (T10).
 */

import type {
  ArrowFunctionExpression,
  CallExpression,
  Expression,
  MemberExpression,
  Node,
  Pattern,
  Program,
  SpreadElement,
  Statement,
  Super,
} from 'acorn';
import { Acceptor, parseOrDiagnose } from './accept';
import {
  findMethod,
  hasProp,
  type MethodSpec,
  type NamespaceConfig,
  type Returns,
} from './config';
import {
  BUILTIN_FUNCTIONS,
  BUILTIN_MEMBERS,
  CALLBACK_METHODS,
  type Diagnostic,
  type Location,
  locationOf,
  PLAIN_DATA_METHODS,
  Violation,
} from './language';

/** The static kind of a value (RULES.md section 3). */
export type Kind =
  | { k: 'data' }
  | { k: 'handle'; t: string }
  | { k: 'handles'; t: string }
  | { k: 'mixed' }
  | { k: 'promise'; of: Kind }
  /** A list of promises from `.map`, only for `Promise.all` (T7). */
  | { k: 'promises'; of: Kind };

/** One SDK method the program can call. */
export type AnalyzedCall = {
  /** `tasks.create` for a namespace method, `Document.rename` for a handle method. */
  method: string;
  /** For a handle method, the handle types it was called on (`Task`). */
  receivers: string[];
  locations: Location[];
};

export type AnalyzeResult =
  | { ok: true; calls: AnalyzedCall[] }
  | { ok: false; errors: Diagnostic[] };

const DATA: Kind = { k: 'data' };

/** The violation to throw: `throw fail(...)`. */
function fail(rule: string, message: string, node: Node): Violation {
  return new Violation(rule, message, locationOf(node));
}

function describe(kind: Kind): string {
  switch (kind.k) {
    case 'data':
      return 'data';
    case 'handle':
      return `a ${kind.t} handle`;
    case 'handles':
      return `a list of ${kind.t} handles`;
    case 'mixed':
      return 'a mix of handles and data';
    case 'promise':
      return 'a promise';
    case 'promises':
      return 'a list of promises';
  }
}

function same(a: Kind, b: Kind): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** The kind of a list whose elements have kind `element` (T7). */
function listOf(element: Kind): Kind {
  switch (element.k) {
    case 'data':
      return DATA;
    case 'handle':
      return { k: 'handles', t: element.t };
    case 'promise':
      return { k: 'promises', of: element.of };
    default:
      return { k: 'mixed' };
  }
}

/** The kind of a list whose elements have the given kinds. */
function listOfAll(elements: Kind[]): Kind {
  const [first] = elements;
  if (first === undefined) return DATA;
  if (elements.every((e) => same(e, first))) return listOf(first);
  return elements.every((e) => e.k === 'data') ? DATA : { k: 'mixed' };
}

function join(kinds: Kind[]): Kind {
  const [first] = kinds;
  if (first === undefined) return DATA;
  return kinds.every((k) => same(k, first)) ? first : { k: 'mixed' };
}

function fromReturns(returns: Returns): Kind {
  if (returns === 'data') return DATA;
  if (returns === 'mixed') return { k: 'mixed' };
  if ('handle' in returns) return { k: 'handle', t: returns.handle };
  return { k: 'handles', t: returns.handles };
}

function callKind(spec: MethodSpec): Kind {
  const result = fromReturns(spec.returns);
  return spec.sync ? result : { k: 'promise', of: result };
}

/** Reject anything but data in a position that only takes data (T4, T5). */
function needData(kind: Kind, node: Node, where: string): void {
  if (kind.k === 'data') return;
  if (kind.k === 'promise' || kind.k === 'promises')
    throw fail(
      'T4',
      `${where} takes data, not ${describe(kind)}; await it first`,
      node
    );
  throw fail(
    'T5',
    `${where} takes data, not ${describe(kind)}; a handle is only chained on, passed to the SDK, or passed to a named function`,
    node
  );
}

/** Can control reach the end of these statements (so the function returns undefined)? */
function completesNormally(statements: Statement[]): boolean {
  const last = statements.at(-1);
  if (!last) return true;
  switch (last.type) {
    case 'ReturnStatement':
    case 'ThrowStatement':
      return false;
    case 'BlockStatement':
      return completesNormally(last.body);
    case 'IfStatement':
      return (
        !last.alternate ||
        completesNormally([last.consequent]) ||
        completesNormally([last.alternate])
      );
    default:
      return true;
  }
}

class Scope {
  readonly names = new Map<string, Kind>();
  constructor(readonly parent?: Scope) {}

  lookup(name: string): Kind | undefined {
    return this.names.get(name) ?? this.parent?.lookup(name);
  }
}

type Frame =
  | { kind: 'program' }
  | { kind: 'named'; async: boolean; returns: Kind[] }
  | { kind: 'inline'; async: boolean; returns: Kind[] };

type Ctx = { scope: Scope; frame: Frame };

type NamedFunction = {
  name: string;
  node: ArrowFunctionExpression;
  /** The scope it was declared in (the program's top level). */
  scope: Scope;
};

type Recorded = { receivers: Set<string>; locations: Map<string, Location> };

class Analyzer {
  private readonly functions = new Map<string, NamedFunction>();
  private readonly declared: NamedFunction[] = [];
  private readonly memo = new Map<string, Kind>();
  private readonly analyzedNames = new Set<string>();
  private readonly calls = new Map<string, Recorded>();

  constructor(private readonly config: NamespaceConfig) {}

  run(program: Program): AnalyzedCall[] {
    const scope = new Scope();
    const ctx: Ctx = { scope, frame: { kind: 'program' } };
    for (const statement of program.body)
      this.statement(statement as Statement, ctx);
    for (const fn of this.declared)
      if (!this.analyzedNames.has(fn.name))
        this.analyzeFunction(
          fn,
          fn.node.params.map(() => DATA)
        );
    return [...this.calls.entries()]
      .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
      .map(([method, recorded]) => ({
        method,
        receivers: [...recorded.receivers].sort(),
        locations: [...recorded.locations.values()].sort(
          (a, b) => a.line - b.line || a.column - b.column
        ),
      }));
  }

  private record(method: string, receiver: string | undefined, at: Node): void {
    let recorded = this.calls.get(method);
    if (!recorded) {
      recorded = { receivers: new Set(), locations: new Map() };
      this.calls.set(method, recorded);
    }
    if (receiver !== undefined) recorded.receivers.add(receiver);
    const location = locationOf(at);
    recorded.locations.set(`${location.line}:${location.column}`, location);
  }

  // ---- statements -----------------------------------------------------------

  private bindPattern(pattern: Pattern, ctx: Ctx): void {
    switch (pattern.type) {
      case 'Identifier':
        ctx.scope.names.set(pattern.name, DATA);
        return;
      case 'ObjectPattern':
        for (const property of pattern.properties)
          if (property.type === 'Property')
            this.bindPattern(property.value, ctx);
        return;
      case 'ArrayPattern':
        for (const element of pattern.elements)
          if (element) this.bindPattern(element, ctx);
        return;
      default:
        throw fail('G', `A ${pattern.type}`, pattern);
    }
  }

  private block(statements: Statement[], ctx: Ctx): void {
    const inner: Ctx = { ...ctx, scope: new Scope(ctx.scope) };
    for (const statement of statements) this.statement(statement, inner);
  }

  private statement(node: Statement, ctx: Ctx): void {
    switch (node.type) {
      case 'VariableDeclaration': {
        const declarator = node.declarations[0]!;
        const init = declarator.init!;
        if (
          init.type === 'ArrowFunctionExpression' &&
          declarator.id.type === 'Identifier'
        ) {
          const fn = { name: declarator.id.name, node: init, scope: ctx.scope };
          this.functions.set(fn.name, fn);
          this.declared.push(fn);
          return;
        }
        needData(
          this.kindOf(init, ctx),
          init,
          `\`${node.kind}\` (names hold only data; a handle is named only as a function parameter)`
        );
        this.bindPattern(declarator.id, ctx);
        return;
      }
      case 'IfStatement':
        needData(this.kindOf(node.test, ctx), node.test, 'An `if` test');
        this.statement(node.consequent, ctx);
        if (node.alternate) this.statement(node.alternate, ctx);
        return;
      case 'ForOfStatement': {
        needData(
          this.kindOf(node.right, ctx),
          node.right,
          'A for-of (it iterates data; map a list of handles with `.map`)'
        );
        const scope = new Scope(ctx.scope);
        const left = node.left as Extract<
          typeof node.left,
          { type: 'VariableDeclaration' }
        >;
        this.bindPattern(left.declarations[0]!.id, { ...ctx, scope });
        this.block(
          (node.body as Extract<Statement, { type: 'BlockStatement' }>).body,
          {
            ...ctx,
            scope,
          }
        );
        return;
      }
      case 'TryStatement': {
        this.block(node.block.body, ctx);
        const scope = new Scope(ctx.scope);
        if (node.handler?.param)
          this.bindPattern(node.handler.param, { ...ctx, scope });
        this.block(node.handler!.body.body, { ...ctx, scope });
        return;
      }
      case 'ReturnStatement':
        this.returnValue(
          node.argument ? this.kindOf(node.argument, ctx) : DATA,
          node,
          ctx
        );
        return;
      case 'ThrowStatement':
        needData(this.kindOf(node.argument, ctx), node.argument, '`throw`');
        return;
      case 'BreakStatement':
      case 'ContinueStatement':
        return;
      case 'BlockStatement':
        this.block(node.body, ctx);
        return;
      case 'ExpressionStatement': {
        const e = node.expression;
        if (e.type === 'AssignmentExpression') {
          needData(this.kindOf(e.right, ctx), e.right, 'An assignment');
          return;
        }
        if (e.type === 'UpdateExpression') return;
        const kind = this.kindOf(e, ctx);
        // A statement's value is discarded, so a handle result is fine here.
        if (kind.k === 'promise' || kind.k === 'promises')
          throw fail(
            'T4',
            'This promise is never awaited; `await` every call that does work',
            e
          );
        return;
      }
      default:
        throw fail('G', `A ${node.type}`, node);
    }
  }

  private returnValue(kind: Kind, node: Node, ctx: Ctx): void {
    const frame = ctx.frame;
    if (frame.kind === 'program') {
      needData(kind, node, "The program's result");
      return;
    }
    const settled = frame.async && kind.k === 'promise' ? kind.of : kind;
    if (frame.kind === 'named') {
      if (frame.async) needData(settled, node, "A named function's result");
      else if (settled.k === 'promise') {
        if (settled.of.k !== 'data')
          throw fail(
            'T5',
            `A named function returns data or a promise of data, not a promise of ${describe(settled.of)}`,
            node
          );
      } else needData(settled, node, "A named function's result");
    }
    frame.returns.push(settled);
  }

  // ---- functions ------------------------------------------------------------

  private analyzeFunction(fn: NamedFunction, args: Kind[]): Kind {
    const params = fn.node.params.map((_, i) => args[i] ?? DATA);
    const key = `${fn.name}(${JSON.stringify(params)})`;
    const known = this.memo.get(key);
    if (known) return known;
    this.analyzedNames.add(fn.name);
    const scope = new Scope(fn.scope);
    fn.node.params.forEach((param, i) => {
      if (param.type === 'Identifier') scope.names.set(param.name, params[i]!);
    });
    const frame: Frame = { kind: 'named', async: fn.node.async, returns: [] };
    const ctx: Ctx = { scope, frame };
    this.body(fn.node, ctx);
    const settled = join(frame.returns);
    let result: Kind;
    if (fn.node.async) result = { k: 'promise', of: settled };
    else {
      if (settled.k === 'mixed')
        throw fail(
          'T4',
          'A named function returns data on some paths and a promise on others',
          fn.node
        );
      result = settled;
    }
    this.memo.set(key, result);
    return result;
  }

  /** T4/T7: `.map`'s list, never a list of lists of promises (Promise.all awaits one level). */
  private mapResult(result: Kind, arrow: Node): Kind {
    if (result.k === 'promises')
      throw fail(
        'T4',
        "This arrow returns a list of promises, and Promise.all doesn't await nested ones",
        arrow
      );
    return listOf(result);
  }

  private body(node: ArrowFunctionExpression, ctx: Ctx): void {
    if (node.body.type === 'BlockStatement') {
      for (const statement of node.body.body) this.statement(statement, ctx);
      if (completesNormally(node.body.body) && ctx.frame.kind !== 'program')
        ctx.frame.returns.push(DATA);
    } else this.returnValue(this.kindOf(node.body, ctx), node.body, ctx);
  }

  /** An inline arrow callback: its params' kinds in, its result's kind out. */
  private inlineArrow(
    node: ArrowFunctionExpression,
    params: Kind[],
    ctx: Ctx
  ): Kind {
    const scope = new Scope(ctx.scope);
    node.params.forEach((param, i) => {
      if (param.type === 'Identifier')
        scope.names.set(param.name, params[i] ?? DATA);
    });
    const frame: Frame = { kind: 'inline', async: node.async, returns: [] };
    this.body(node, { scope, frame });
    const settled = join(frame.returns);
    if (
      settled.k === 'mixed' &&
      frame.returns.some((k) => k.k === 'promise' || k.k === 'promises')
    )
      throw fail(
        'T4',
        'This arrow returns a promise on some paths and not on others, so a promise could float',
        node
      );
    return node.async ? { k: 'promise', of: settled } : settled;
  }

  // ---- expressions ----------------------------------------------------------

  private kindOf(node: Expression, ctx: Ctx): Kind {
    switch (node.type) {
      case 'Identifier': {
        if (node.name === 'undefined') return DATA;
        const kind = ctx.scope.lookup(node.name);
        if (!kind) throw fail('S1', `"${node.name}" is not bound`, node);
        return kind;
      }
      case 'Literal':
        return DATA;
      case 'TemplateLiteral':
        for (const e of node.expressions)
          needData(this.kindOf(e, ctx), e, 'A template');
        return DATA;
      case 'ArrayExpression':
        for (const element of node.elements) {
          const e = element as Expression | SpreadElement;
          const value = e.type === 'SpreadElement' ? e.argument : e;
          needData(
            this.kindOf(value, ctx),
            value,
            'An array literal (outside an SDK argument)'
          );
        }
        return DATA;
      case 'ObjectExpression':
        for (const property of node.properties) {
          const value =
            property.type === 'SpreadElement'
              ? property.argument
              : (property.value as Expression);
          needData(
            this.kindOf(value, ctx),
            value,
            'An object literal (outside an SDK argument)'
          );
        }
        return DATA;
      case 'UnaryExpression':
        needData(
          this.kindOf(node.argument, ctx),
          node.argument,
          `\`${node.operator}\``
        );
        return DATA;
      case 'BinaryExpression':
        needData(
          this.kindOf(node.left as Expression, ctx),
          node.left,
          `\`${node.operator}\``
        );
        needData(
          this.kindOf(node.right, ctx),
          node.right,
          `\`${node.operator}\``
        );
        return DATA;
      case 'LogicalExpression':
        needData(
          this.kindOf(node.left, ctx),
          node.left,
          `\`${node.operator}\``
        );
        needData(
          this.kindOf(node.right, ctx),
          node.right,
          `\`${node.operator}\``
        );
        return DATA;
      case 'ConditionalExpression':
        needData(this.kindOf(node.test, ctx), node.test, 'A condition');
        needData(
          this.kindOf(node.consequent, ctx),
          node.consequent,
          '`?:` (outside an SDK argument)'
        );
        needData(
          this.kindOf(node.alternate, ctx),
          node.alternate,
          '`?:` (outside an SDK argument)'
        );
        return DATA;
      case 'AwaitExpression': {
        const kind = this.kindOf(node.argument, ctx);
        if (kind.k !== 'promise')
          throw fail(
            'T4',
            `\`await\` takes a promise, not ${describe(kind)}`,
            node
          );
        return kind.of;
      }
      case 'MemberExpression':
        return this.read(node, ctx);
      case 'CallExpression':
        return this.call(node, ctx);
      case 'ChainExpression':
        return this.kindOf(node.expression as Expression, ctx);
      case 'NewExpression':
        for (const arg of node.arguments) {
          const value = arg as Expression;
          needData(this.kindOf(value, ctx), value, '`new Date`');
        }
        return DATA;
      default:
        throw fail('G', `A ${node.type}`, node);
    }
  }

  /** A property read (not a call). */
  private read(node: MemberExpression, ctx: Ctx): Kind {
    const object = this.kindOf(node.object as Expression, ctx);
    if (node.optional && object.k !== 'data')
      throw fail('D2', `\`?.\` is only on data, not ${describe(object)}`, node);
    if (node.computed && object.k !== 'data')
      throw fail(
        'D2',
        `Computed access is only on data, not ${describe(object)}`,
        node
      );
    const name = node.computed
      ? undefined
      : (node.property as { name: string }).name;
    switch (object.k) {
      case 'data':
        if (node.computed)
          needData(
            this.kindOf(node.property as Expression, ctx),
            node.property,
            'A computed key'
          );
        return DATA;
      case 'handle':
        if (name === undefined)
          throw fail(
            'D2',
            'Computed access is only on data, not on a handle',
            node
          );
        if (hasProp(this.config, object.t, name)) return DATA;
        if (findMethod(this.config, object.t, name))
          throw fail(
            'T2',
            `${object.t}.${name} is a method; it is only called, never read`,
            node
          );
        throw fail('T2', `${object.t} has no prop or method "${name}"`, node);
      case 'handles':
        if (name === 'length') return DATA;
        throw fail(
          'T5',
          `A list of handles has only \`.length\` and \`.map\``,
          node
        );
      case 'mixed':
        throw fail(
          'T5',
          'A mix of handles and data is only passed to the SDK',
          node
        );
      case 'promise':
      case 'promises':
        throw fail(
          'T4',
          `This is ${describe(object)}; await it first: \`(await x).y\``,
          node
        );
    }
  }

  /** The root chain's names, if `node` is `root.a.b...` with static steps. */
  private rootPath(node: MemberExpression): string[] | undefined {
    const names: string[] = [];
    let current: Expression | Super = node;
    while (current.type === 'MemberExpression') {
      if (current.computed || current.property.type !== 'Identifier')
        return undefined;
      names.unshift(current.property.name);
      current = current.object;
    }
    if (current.type === 'Identifier' && current.name === this.config.root)
      return names;
    return undefined;
  }

  private call(node: CallExpression, ctx: Ctx): Kind {
    const callee = node.callee;
    const args = node.arguments as (Expression | ArrowFunctionExpression)[];
    if (callee.type === 'Identifier') {
      const fn = this.functions.get(callee.name);
      if (fn && !ctx.scope.lookup(callee.name)) {
        const kinds = args.map((arg) => {
          const kind = this.kindOf(arg as Expression, ctx);
          if (kind.k === 'promise' || kind.k === 'promises')
            throw fail(
              'T4',
              'A promise is not an argument; await it first',
              arg
            );
          return kind;
        });
        return this.analyzeFunction(fn, kinds);
      }
      if (BUILTIN_FUNCTIONS.has(callee.name)) {
        for (const arg of args)
          needData(
            this.kindOf(arg as Expression, ctx),
            arg,
            `\`${callee.name}\``
          );
        return DATA;
      }
      throw fail('S8', `"${callee.name}" is not a named function`, callee);
    }
    if (
      callee.type !== 'MemberExpression' ||
      callee.computed ||
      callee.property.type !== 'Identifier'
    )
      throw fail('S8', 'This callee', callee);
    const name = callee.property.name;

    const path = this.rootPath(callee);
    if (path) return this.namespaceCall(node, path, ctx);

    if (
      callee.object.type === 'Identifier' &&
      !ctx.scope.lookup(callee.object.name)
    ) {
      const builtin = callee.object.name;
      if (BUILTIN_MEMBERS.has(builtin))
        return this.builtinCall(node, builtin, name, ctx);
    }

    const receiver = this.kindOf(callee.object as Expression, ctx);
    if (callee.optional && receiver.k !== 'data')
      throw fail(
        'D2',
        `\`?.\` is only on data, not ${describe(receiver)}`,
        callee
      );
    switch (receiver.k) {
      case 'handle': {
        const found = findMethod(this.config, receiver.t, name);
        if (!found)
          throw fail(
            'T2',
            `${receiver.t} has no method "${name}"`,
            callee.property
          );
        this.record(`${found.declaredOn}.${name}`, receiver.t, callee.property);
        for (const arg of args) this.sdkArgument(arg, ctx);
        return callKind(found.spec);
      }
      case 'handles': {
        if (name !== 'map')
          throw fail(
            'T5',
            `A list of ${receiver.t} handles has only \`.length\` and \`.map\``,
            callee.property
          );
        const [arrow] = args;
        if (arrow?.type !== 'ArrowFunctionExpression' || args.length !== 1)
          throw fail('B2', '`.map` takes one inline arrow', node);
        const result = this.inlineArrow(
          arrow,
          [{ k: 'handle', t: receiver.t }, DATA, receiver],
          ctx
        );
        return this.mapResult(result, arrow);
      }
      case 'data':
        return this.dataMethodCall(node, name, ctx);
      case 'mixed':
        throw fail(
          'T5',
          'A mix of handles and data is only passed to the SDK',
          callee
        );
      case 'promise':
      case 'promises':
        throw fail(
          'T4',
          `This is ${describe(receiver)}; await it first: \`(await x).${name}()\``,
          callee
        );
    }
  }

  /** T1: `root.ns...method(args)`. */
  private namespaceCall(node: CallExpression, path: string[], ctx: Ctx): Kind {
    const where = [this.config.root];
    let namespaces = this.config.namespaces;
    let methods: Record<string, MethodSpec> = {};
    for (const [i, name] of path.entries()) {
      const last = i === path.length - 1;
      if (last) {
        if (!Object.hasOwn(methods, name))
          throw fail(
            'T1',
            `${where.join('.')} has no method "${name}"`,
            node.callee
          );
        break;
      }
      if (!Object.hasOwn(namespaces, name))
        throw fail(
          'T1',
          `${where.join('.')} has no namespace "${name}"`,
          node.callee
        );
      const ns = namespaces[name]!;
      where.push(name);
      namespaces = ns.namespaces ?? {};
      methods = ns.methods ?? {};
    }
    const method = path.at(-1)!;
    const spec = methods[method]!;
    this.record(
      path.join('.'),
      undefined,
      (node.callee as MemberExpression).property
    );
    for (const arg of node.arguments) this.sdkArgument(arg as Expression, ctx);
    return callKind(spec);
  }

  /** T8: an SDK argument may hold handles, but no promise and no arrow. */
  private sdkArgument(node: Expression | SpreadElement, ctx: Ctx): void {
    switch (node.type) {
      case 'ArrowFunctionExpression':
        throw fail('T8', 'An SDK argument is never a function', node);
      case 'SpreadElement':
        this.sdkArgument(node.argument, ctx);
        return;
      case 'ArrayExpression':
        for (const element of node.elements)
          if (element) this.sdkArgument(element, ctx);
        return;
      case 'ObjectExpression':
        for (const property of node.properties)
          this.sdkArgument(
            property.type === 'SpreadElement'
              ? property.argument
              : (property.value as Expression),
            ctx
          );
        return;
      case 'ConditionalExpression':
        needData(this.kindOf(node.test, ctx), node.test, 'A condition');
        this.sdkArgument(node.consequent, ctx);
        this.sdkArgument(node.alternate, ctx);
        return;
      case 'LogicalExpression':
        this.sdkArgument(node.left, ctx);
        this.sdkArgument(node.right, ctx);
        return;
      default: {
        const kind = this.kindOf(node, ctx);
        if (kind.k === 'promise' || kind.k === 'promises')
          throw fail(
            'T8',
            'An SDK argument is never a promise; await it first',
            node
          );
      }
    }
  }

  private builtinCall(
    node: CallExpression,
    builtin: string,
    name: string,
    ctx: Ctx
  ): Kind {
    const args = node.arguments as Expression[];
    if (builtin === 'Promise' && name === 'all')
      return this.promiseAll(node, ctx);
    for (const arg of args)
      needData(this.kindOf(arg, ctx), arg, `\`${builtin}.${name}\``);
    return DATA;
  }

  /** T7. */
  private promiseAll(node: CallExpression, ctx: Ctx): Kind {
    const args = node.arguments as Expression[];
    if (args.length !== 1)
      throw fail('T7', '`Promise.all` takes one argument', node);
    const arg = args[0]!;
    if (arg.type === 'ArrayExpression') {
      const settled = arg.elements.map((element) => {
        if (!element || element.type === 'SpreadElement')
          throw fail(
            'T7',
            "`Promise.all`'s array holds promises, written out",
            arg
          );
        const kind = this.kindOf(element, ctx);
        if (kind.k !== 'promise')
          throw fail(
            'T7',
            `\`Promise.all\` takes promises, not ${describe(kind)}`,
            element
          );
        return kind.of;
      });
      return { k: 'promise', of: listOfAll(settled) };
    }
    const kind = this.kindOf(arg, ctx);
    if (kind.k !== 'promises')
      throw fail(
        'T7',
        `\`Promise.all\` takes an array of promises or \`xs.map(...)\` of them, not ${describe(kind)}`,
        arg
      );
    return { k: 'promise', of: listOf(kind.of) };
  }

  /** B2: a data method on data. */
  private dataMethodCall(node: CallExpression, name: string, ctx: Ctx): Kind {
    const args = node.arguments as Expression[];
    if (CALLBACK_METHODS.has(name)) {
      const [callback, ...rest] = args;
      if (callback !== undefined || name !== 'sort') {
        if (callback?.type !== 'ArrowFunctionExpression')
          throw fail('B2', `\`.${name}\` takes an inline arrow`, node);
        const params =
          name === 'reduce' ? [DATA, DATA, DATA, DATA] : [DATA, DATA, DATA];
        const result = this.inlineArrow(callback, params, ctx);
        for (const extra of rest)
          needData(this.kindOf(extra, ctx), extra, `\`.${name}\``);
        if (name === 'map') return this.mapResult(result, callback);
        needData(result, callback, `\`.${name}\`'s callback result`);
      }
      return DATA;
    }
    if (PLAIN_DATA_METHODS.has(name)) {
      for (const arg of args)
        needData(this.kindOf(arg, ctx), arg, `\`.${name}\``);
      return DATA;
    }
    throw fail(
      'B2',
      `"${name}" is not a data method, and the receiver here is data`,
      node.callee
    );
  }
}

/** The SDK methods `source` can call under `config` (RULES.md T10), or why not. */
export function analyze(
  source: string,
  config: NamespaceConfig
): AnalyzeResult {
  const parsed = parseOrDiagnose(source);
  if ('error' in parsed) return { ok: false, errors: [parsed.error] };
  try {
    new Acceptor({ root: config.root }).check(parsed.program);
    return { ok: true, calls: new Analyzer(config).run(parsed.program) };
  } catch (error) {
    if (error instanceof Violation)
      return { ok: false, errors: [error.toDiagnostic()] };
    throw error;
  }
}

/** Just the method names an analysis found. */
export function methodNames(result: AnalyzeResult): string[] {
  return result.ok ? result.calls.map((c) => c.method) : [];
}
