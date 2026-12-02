/**
 * The acceptor: is a program in the language? It parses with acorn, then
 * walks the tree allowing only the nodes GRAMMAR.md's ESTree table lists and
 * enforcing the config-free rules of RULES.md section 2 (S, F, D, B). It
 * stops at the first violation.
 *
 * Every node type is handled by an explicit case; the default of every switch
 * rejects, so syntax this file doesn't know is outside the language.
 */

import type {
  AnyNode,
  ArrowFunctionExpression,
  CallExpression,
  Expression,
  Identifier,
  MemberExpression,
  Node,
  Pattern,
  PrivateIdentifier,
  Program,
  Statement,
  Super,
  VariableDeclaration,
} from 'acorn';
import {
  BANNED_NAMES,
  BUILTIN_FUNCTIONS,
  BUILTIN_MEMBERS,
  BUILTIN_NAMES,
  CALLBACK_METHODS,
  type Diagnostic,
  locationOf,
  PLAIN_DATA_METHODS,
  parseProgram,
  Violation,
} from './language';

export type AcceptResult = { ok: true } | { ok: false; errors: Diagnostic[] };

export type AcceptOptions = { root?: string };

type BindingKind = 'const' | 'let' | 'param' | 'loop' | 'catch' | 'function';

class Scope {
  readonly names = new Map<string, BindingKind>();
  constructor(readonly parent?: Scope) {}

  lookup(name: string): BindingKind | undefined {
    return this.names.get(name) ?? this.parent?.lookup(name);
  }
}

type Context = {
  scope: Scope;
  /** Statements directly in the program body. */
  topLevel: boolean;
  /** Inside a for-of body, not crossing a function. */
  inLoop: boolean;
  /** The named function whose body is being checked (no recursion: F2). */
  defining?: string;
};

const ASSIGN_OPS = new Set([
  '=',
  '+=',
  '-=',
  '*=',
  '/=',
  '%=',
  '??=',
  '||=',
  '&&=',
]);
const BINARY_OPS = new Set([
  '===',
  '!==',
  '<',
  '<=',
  '>',
  '>=',
  '+',
  '-',
  '*',
  '/',
  '%',
  '**',
]);
const LOGICAL_OPS = new Set(['&&', '||', '??']);
const UNARY_OPS = new Set(['!', '-', '+', 'typeof']);

/** The violation to throw: `throw fail(...)`. */
function fail(rule: string, message: string, node: Node): Violation {
  return new Violation(rule, message, locationOf(node));
}

function outside(node: Node, what: string): Violation {
  return fail('G', `${what} is not in the language`, node);
}

/** The name a static member or object key spells, if it is static. */
function staticKey(
  key: Expression | PrivateIdentifier,
  computed: boolean
): string | undefined {
  if (!computed && key.type === 'Identifier') return key.name;
  if (key.type === 'Literal' && typeof key.value === 'string') return key.value;
  return undefined;
}

function checkKeyName(name: string | undefined, node: Node): void {
  if (name !== undefined && BANNED_NAMES.has(name))
    throw fail('D1', `"${name}" is a banned property name`, node);
}

/** The head of a member chain (`a` in `a.b.c`), walking members only. */
function memberHead(node: MemberExpression): Expression | Super {
  let object: Expression | Super = node.object;
  while (object.type === 'MemberExpression') object = object.object;
  return object;
}

export class Acceptor {
  readonly root: string;
  /** Every name the program declares anywhere, to tell S3/F2 from S1. */
  private declaredLater = new Map<string, 'function' | 'other'>();

  constructor(options: AcceptOptions = {}) {
    this.root = options.root ?? 'macro';
  }

  check(program: Program): void {
    this.declaredLater = collectDeclarations(program);
    const scope = new Scope();
    for (const statement of program.body) {
      if (
        statement.type === 'ImportDeclaration' ||
        statement.type.startsWith('Export')
      )
        throw outside(statement, 'Module syntax (import/export)');
      this.statement(statement as Statement, {
        scope,
        topLevel: true,
        inLoop: false,
      });
    }
  }

  // ---- bindings -------------------------------------------------------------

  private declare(ctx: Context, id: Identifier, kind: BindingKind): void {
    const name = id.name;
    if (name === this.root)
      throw fail('S2', `"${name}" is the root and can't be rebound`, id);
    if (BUILTIN_NAMES.has(name))
      throw fail('S2', `"${name}" is a builtin and can't be rebound`, id);
    if (ctx.scope.lookup(name) !== undefined || name === ctx.defining)
      throw fail(
        'S2',
        `"${name}" is already bound; names can't be shadowed`,
        id
      );
    ctx.scope.names.set(name, kind);
  }

  private pattern(pattern: Pattern, ctx: Context, kind: BindingKind): void {
    switch (pattern.type) {
      case 'Identifier':
        this.declare(ctx, pattern, kind);
        return;
      case 'ObjectPattern':
        for (const property of pattern.properties) {
          if (property.type !== 'Property')
            throw outside(property, 'A rest pattern');
          if (property.computed)
            throw outside(property, 'A computed key in a pattern');
          const key = staticKey(property.key, false);
          if (key === undefined)
            throw outside(property.key, 'This pattern key');
          checkKeyName(key, property.key);
          if (property.value.type !== 'Identifier')
            throw outside(property.value, 'A nested pattern or default value');
          this.declare(ctx, property.value, kind);
        }
        return;
      case 'ArrayPattern':
        for (const element of pattern.elements) {
          if (element === null)
            throw outside(pattern, 'A hole in an array pattern');
          if (element.type !== 'Identifier')
            throw outside(element, 'A nested, rest or default pattern');
          this.declare(ctx, element, kind);
        }
        return;
      default:
        throw outside(pattern, `A ${pattern.type}`);
    }
  }

  // ---- statements -----------------------------------------------------------

  private block(statements: Statement[], ctx: Context): void {
    const inner: Context = {
      ...ctx,
      scope: new Scope(ctx.scope),
      topLevel: false,
    };
    for (const statement of statements) this.statement(statement, inner);
  }

  private requireBlock(node: Statement, ctx: Context): void {
    if (node.type !== 'BlockStatement')
      throw outside(node, 'A body without braces');
    this.block(node.body, ctx);
  }

  private statement(node: Statement, ctx: Context): void {
    switch (node.type) {
      case 'VariableDeclaration':
        this.variableDeclaration(node, ctx);
        return;
      case 'IfStatement':
        this.expression(node.test, ctx);
        this.requireBlock(node.consequent, ctx);
        if (node.alternate) {
          if (node.alternate.type === 'IfStatement')
            this.statement(node.alternate, ctx);
          else this.requireBlock(node.alternate, ctx);
        }
        return;
      case 'ForOfStatement': {
        if (node.await) throw outside(node, '`for await`');
        const left = node.left;
        if (left.type !== 'VariableDeclaration' || left.kind !== 'const')
          throw outside(left, 'A for-of without `const`');
        if (left.declarations.length !== 1 || left.declarations[0]?.init)
          throw outside(left, 'This for-of binding');
        this.expression(node.right, ctx);
        if (node.body.type !== 'BlockStatement')
          throw outside(node.body, 'A body without braces');
        const scope = new Scope(ctx.scope);
        const loopCtx: Context = {
          ...ctx,
          scope,
          topLevel: false,
          inLoop: true,
        };
        this.pattern(left.declarations[0]!.id, loopCtx, 'loop');
        this.block(node.body.body, loopCtx);
        return;
      }
      case 'TryStatement': {
        if (node.finalizer) throw outside(node.finalizer, '`finally`');
        if (!node.handler) throw outside(node, '`try` without `catch`');
        this.block(node.block.body, ctx);
        const scope = new Scope(ctx.scope);
        const catchCtx: Context = { ...ctx, scope, topLevel: false };
        const param = node.handler.param;
        if (param) {
          if (param.type !== 'Identifier')
            throw outside(param, 'A destructured catch binding');
          this.declare(catchCtx, param, 'catch');
        }
        this.block(node.handler.body.body, catchCtx);
        return;
      }
      case 'ReturnStatement':
        if (node.argument) this.expression(node.argument, ctx);
        return;
      case 'ThrowStatement':
        this.expression(node.argument, ctx);
        return;
      case 'BreakStatement':
      case 'ContinueStatement':
        if (node.label) throw outside(node, 'A label');
        if (!ctx.inLoop)
          throw fail(
            'S7',
            '`break`/`continue` only inside a for-of body',
            node
          );
        return;
      case 'ExpressionStatement':
        this.expressionStatement(node.expression, ctx);
        return;
      case 'BlockStatement':
        this.block(node.body, ctx);
        return;
      case 'FunctionDeclaration':
        throw outside(node, 'The `function` keyword');
      case 'ClassDeclaration':
        throw outside(node, 'A class');
      case 'WhileStatement':
      case 'DoWhileStatement':
      case 'ForStatement':
      case 'ForInStatement':
        throw outside(node, 'This loop (only for-of)');
      default:
        throw outside(node, `A ${node.type}`);
    }
  }

  private variableDeclaration(node: VariableDeclaration, ctx: Context): void {
    if (node.kind !== 'const' && node.kind !== 'let')
      throw outside(node, `\`${node.kind}\``);
    if (node.declarations.length !== 1)
      throw outside(node, 'Several declarators in one declaration');
    const [declarator] = node.declarations;
    if (!declarator?.init)
      throw outside(node, 'A declaration without an initializer');
    const init = declarator.init;
    if (init.type === 'ArrowFunctionExpression') {
      if (!ctx.topLevel || node.kind !== 'const')
        throw fail(
          'F1',
          'Named functions are `const` declarations at the top level only',
          node
        );
      if (declarator.id.type !== 'Identifier')
        throw outside(declarator.id, 'A destructured function');
      const name = declarator.id.name;
      this.arrow(init, { ...ctx, defining: name });
      this.declare(ctx, declarator.id, 'function');
      return;
    }
    this.expression(init, ctx);
    this.pattern(declarator.id, ctx, node.kind);
  }

  private expressionStatement(node: Expression, ctx: Context): void {
    switch (node.type) {
      case 'AssignmentExpression': {
        if (!ASSIGN_OPS.has(node.operator))
          throw outside(node, `\`${node.operator}\``);
        if (node.left.type === 'MemberExpression')
          throw fail('S5', 'Members are never assigned', node.left);
        if (node.left.type !== 'Identifier')
          throw outside(node.left, 'Destructuring assignment');
        this.assignable(node.left, ctx);
        this.expression(node.right, ctx);
        return;
      }
      case 'UpdateExpression':
        if (node.argument.type === 'MemberExpression')
          throw fail('S5', 'Members are never assigned', node.argument);
        if (node.argument.type !== 'Identifier')
          throw outside(node.argument, 'This update target');
        this.assignable(node.argument, ctx);
        return;
      case 'AwaitExpression':
      case 'CallExpression':
        this.expression(node, ctx);
        return;
      case 'ChainExpression':
        if (node.expression.type !== 'CallExpression')
          throw outside(node, 'An expression statement of an optional read');
        this.expression(node, ctx);
        return;
      default:
        throw outside(node, `An expression statement of a ${node.type}`);
    }
  }

  private assignable(id: Identifier, ctx: Context): void {
    const kind = ctx.scope.lookup(id.name);
    if (kind === undefined) {
      if (id.name === this.root || BUILTIN_NAMES.has(id.name))
        throw fail('S4', `"${id.name}" can't be assigned`, id);
      throw this.unbound(id.name, id);
    }
    if (kind !== 'let')
      throw fail(
        'S4',
        `"${id.name}" is not a \`let\` and can't be assigned`,
        id
      );
  }

  // ---- functions ------------------------------------------------------------

  private arrow(node: ArrowFunctionExpression, ctx: Context): void {
    if (node.generator) throw outside(node, 'A generator');
    const scope = new Scope(ctx.scope);
    const inner: Context = {
      scope,
      topLevel: false,
      inLoop: false,
      defining: ctx.defining,
    };
    for (const param of node.params) {
      if (param.type !== 'Identifier')
        throw fail('F4', 'Parameters are plain names', param);
      this.declare(inner, param, 'param');
    }
    if (node.body.type === 'BlockStatement') {
      for (const statement of node.body.body) this.statement(statement, inner);
    } else this.expression(node.body, inner);
  }

  // ---- expressions ----------------------------------------------------------

  private expression(node: Expression, ctx: Context): void {
    switch (node.type) {
      case 'Identifier':
        this.reference(node, ctx);
        return;
      case 'Literal':
        if ('regex' in node && node.regex)
          throw outside(node, 'A regular expression');
        if ('bigint' in node && node.bigint !== undefined)
          throw outside(node, 'A BigInt');
        return;
      case 'TemplateLiteral':
        for (const e of node.expressions) this.expression(e, ctx);
        return;
      case 'ArrayExpression':
        for (const element of node.elements) {
          if (element === null)
            throw fail('D3', 'Array literals have no holes', node);
          this.expression(
            element.type === 'SpreadElement' ? element.argument : element,
            ctx
          );
        }
        return;
      case 'ObjectExpression':
        for (const property of node.properties) {
          if (property.type === 'SpreadElement') {
            this.expression(property.argument, ctx);
            continue;
          }
          if (property.computed)
            throw fail('D3', 'Object keys are never computed', property);
          if (property.kind !== 'init' || property.method)
            throw fail(
              'D3',
              'Object literals have no getters, setters or methods',
              property
            );
          const key = staticKey(property.key, false);
          if (
            key === undefined ||
            (property.key.type === 'Literal' &&
              typeof property.key.value !== 'string')
          )
            throw outside(property.key, 'This object key');
          checkKeyName(key, property.key);
          if (PLAIN_DATA_METHODS.has(key) || CALLBACK_METHODS.has(key))
            throw fail(
              'D5',
              `"${key}" is a data method's name, so it is never an object key`,
              property.key
            );
          this.expression(property.value as Expression, ctx);
        }
        return;
      case 'UnaryExpression':
        if (!UNARY_OPS.has(node.operator))
          throw outside(node, `\`${node.operator}\``);
        this.expression(node.argument, ctx);
        return;
      case 'BinaryExpression':
        if (!BINARY_OPS.has(node.operator))
          throw outside(node, `\`${node.operator}\``);
        if (node.left.type === 'PrivateIdentifier')
          throw outside(node.left, 'A private name');
        this.expression(node.left, ctx);
        this.expression(node.right, ctx);
        return;
      case 'LogicalExpression':
        if (!LOGICAL_OPS.has(node.operator))
          throw outside(node, `\`${node.operator}\``);
        this.expression(node.left, ctx);
        this.expression(node.right, ctx);
        return;
      case 'ConditionalExpression':
        this.expression(node.test, ctx);
        this.expression(node.consequent, ctx);
        this.expression(node.alternate, ctx);
        return;
      case 'AwaitExpression':
        this.expression(node.argument, ctx);
        return;
      case 'MemberExpression':
        this.member(node, ctx);
        return;
      case 'CallExpression':
        this.call(node, ctx);
        return;
      case 'ChainExpression':
        this.expression(node.expression, ctx);
        return;
      case 'NewExpression':
        if (node.callee.type !== 'Identifier' || node.callee.name !== 'Date')
          throw fail('B3', '`new` is only `new Date(...)`', node);
        if (ctx.scope.lookup('Date') !== undefined)
          throw fail('S2', '"Date" is rebound', node);
        this.arguments(node.arguments, ctx, () => false);
        return;
      case 'ArrowFunctionExpression':
        throw fail(
          'F3',
          'An arrow is only a callback argument of a data method or `.map`',
          node
        );
      case 'AssignmentExpression':
      case 'UpdateExpression':
        throw outside(node, 'Assignment inside an expression');
      default:
        throw outside(node, `A ${node.type}`);
    }
  }

  /** A name read as a value. */
  private reference(id: Identifier, ctx: Context): void {
    const name = id.name;
    if (name === ctx.defining)
      throw fail('F2', `"${name}" can't refer to itself (no recursion)`, id);
    const kind = ctx.scope.lookup(name);
    if (kind === 'function')
      throw fail('F2', `"${name}" is a function; it can only be called`, id);
    if (kind !== undefined) return;
    if (name === 'undefined') return;
    if (name === this.root)
      throw fail('S6', `"${name}" is only the head of a member chain`, id);
    if (BUILTIN_NAMES.has(name))
      throw fail('B1', `"${name}" is only called as a builtin`, id);
    throw this.unbound(name, id);
  }

  private member(node: MemberExpression, ctx: Context, asCallee = false): void {
    if (node.property.type === 'PrivateIdentifier')
      throw outside(node.property, 'A private name');
    const key = staticKey(node.property, node.computed);
    checkKeyName(key, node.property);
    const head = memberHead(node);
    if (head.type === 'Super') throw outside(head, '`super`');
    if (
      head.type === 'Identifier' &&
      ctx.scope.lookup(head.name) === undefined
    ) {
      if (head.name === this.root) {
        this.rootChain(node);
        if (!asCallee)
          throw fail(
            'S6',
            'A chain from the root ends in a call; namespaces and methods are not values',
            node
          );
        return;
      }
      if (BUILTIN_NAMES.has(head.name) && head.name !== 'undefined')
        throw fail(
          'B1',
          `"${head.name}" members are only called, never read`,
          node
        );
    }
    if (
      head.type === 'Identifier' &&
      ctx.scope.lookup(head.name) === 'function'
    )
      throw fail(
        'F2',
        `"${head.name}" is a function; it can only be called`,
        head
      );
    if (node.object.type === 'Super') throw outside(node.object, '`super`');
    this.expression(node.object, ctx);
    if (node.computed) this.expression(node.property as Expression, ctx);
  }

  /** S6: from the root to the first call, every step is `.name`. */
  private rootChain(node: MemberExpression): void {
    let current: Expression | Super = node;
    while (current.type === 'MemberExpression') {
      if (current.computed)
        throw fail('S6', 'The root chain uses only `.name` steps', current);
      if (current.optional)
        throw fail('S6', 'The root chain has no `?.`', current);
      current = current.object;
    }
  }

  private call(node: CallExpression, ctx: Context): void {
    if (node.optional)
      throw fail('D4', 'Optional calls (`f?.()`) are not allowed', node);
    const callee = node.callee;
    if (callee.type === 'Super') throw outside(callee, '`super`');
    if (callee.type === 'Identifier') {
      const kind = ctx.scope.lookup(callee.name);
      if (callee.name === ctx.defining)
        throw fail('F2', 'No recursion', callee);
      if (kind === 'function') {
        this.arguments(node.arguments, ctx, () => false);
        return;
      }
      if (kind === undefined && BUILTIN_FUNCTIONS.has(callee.name)) {
        this.arguments(node.arguments, ctx, () => false);
        return;
      }
      if (callee.name === this.root)
        throw fail('S6', `"${callee.name}" itself is not called`, callee);
      if (kind === undefined && !BUILTIN_NAMES.has(callee.name))
        throw this.unbound(callee.name, callee);
      if (kind === undefined && BUILTIN_NAMES.has(callee.name))
        throw fail('B1', `"${callee.name}" is not a callable builtin`, callee);
      throw fail(
        'S8',
        `"${callee.name}" is not a named function and can't be called`,
        callee
      );
    }
    if (callee.type !== 'MemberExpression') {
      // Syntax outside the grammar (a sequence) is reported as such; any
      // other callee is a value being called.
      if (
        callee.type !== 'ArrowFunctionExpression' &&
        callee.type !== 'CallExpression'
      )
        this.expression(callee, ctx);
      throw fail(
        'S8',
        'Only named functions and `.name` methods are called',
        callee
      );
    }
    const calleeHead = memberHead(callee);
    if (calleeHead.type === 'Identifier' && calleeHead.name === this.root)
      this.rootChain(callee);
    if (callee.computed)
      throw fail(
        'D4',
        'A callee is never reached through computed access',
        callee
      );
    if (callee.property.type !== 'Identifier')
      throw outside(callee.property, 'This callee');
    const name = callee.property.name;
    checkKeyName(name, callee.property);
    const object = callee.object;
    if (
      object.type === 'Identifier' &&
      ctx.scope.lookup(object.name) === undefined
    ) {
      const members = BUILTIN_MEMBERS.get(object.name);
      if (members !== undefined) {
        if (!members.has(name))
          throw fail('B1', `${object.name}.${name} is not a builtin`, callee);
        if (object.name === 'JSON' && name === 'stringify') {
          const replacer = node.arguments[1];
          if (
            replacer &&
            !(replacer.type === 'Literal' && replacer.value === null)
          )
            throw fail(
              'B1',
              "JSON.stringify's second argument is `null`",
              replacer
            );
        }
        this.arguments(node.arguments, ctx, () => false);
        return;
      }
    }
    if (name === 'replaceAll') {
      const replacement = node.arguments[1];
      if (
        replacement &&
        !(
          (replacement.type === 'Literal' &&
            typeof replacement.value === 'string') ||
          replacement.type === 'TemplateLiteral'
        )
      )
        throw fail(
          'B2',
          "replaceAll's replacement is a string literal or template",
          replacement
        );
    }
    if (this.isData(object, ctx)) this.dataMethod(node, name);
    this.member(callee, ctx, true);
    this.arguments(
      node.arguments,
      ctx,
      (i) => i === 0 && CALLBACK_METHODS.has(name)
    );
  }

  /** S1 vs S3 vs F2: a name that isn't bound here. */
  private unbound(name: string, node: Node): Violation {
    const later = this.declaredLater.get(name);
    if (later === 'function')
      return fail(
        'F2',
        `"${name}" is declared later; a function calls only functions declared before it`,
        node
      );
    if (later === 'other')
      return fail('S3', `"${name}" is used before its declaration`, node);
    return fail('S1', `"${name}" is not bound`, node);
  }

  /**
   * Is this expression written as data: built from literals alone, so it is
   * data whatever the config says? Names are left to the analyzer, which
   * reports a handle bound by `const` as T5 at the binding rather than B2 at
   * its use.
   */
  private isData(node: Expression | Super, ctx: Context): boolean {
    switch (node.type) {
      case 'Literal':
      case 'TemplateLiteral':
      case 'ArrayExpression':
      case 'ObjectExpression':
      case 'NewExpression':
        return true;
      case 'BinaryExpression':
      case 'LogicalExpression':
        return (
          this.isData(node.left as Expression, ctx) &&
          this.isData(node.right, ctx)
        );
      case 'UnaryExpression':
        return this.isData(node.argument, ctx);
      case 'MemberExpression':
        return this.isData(node.object, ctx);
      case 'ChainExpression':
        return this.isData(node.expression, ctx);
      case 'CallExpression': {
        const callee = node.callee;
        if (callee.type === 'Identifier')
          return (
            BUILTIN_FUNCTIONS.has(callee.name) &&
            ctx.scope.lookup(callee.name) === undefined
          );
        if (
          callee.type !== 'MemberExpression' ||
          callee.computed ||
          callee.property.type !== 'Identifier'
        )
          return false;
        const name = callee.property.name;
        if (
          callee.object.type === 'Identifier' &&
          BUILTIN_MEMBERS.has(callee.object.name)
        )
          return !(callee.object.name === 'Promise');
        return name !== 'map' && this.isData(callee.object, ctx);
      }
      default:
        return false;
    }
  }

  /** B2 on a receiver known to be data. */
  private dataMethod(node: CallExpression, name: string): void {
    if (PLAIN_DATA_METHODS.has(name)) return;
    if (!CALLBACK_METHODS.has(name))
      throw fail('B2', `"${name}" is not a data method`, node.callee);
    const [callback] = node.arguments;
    if (callback === undefined && name === 'sort') return;
    if (callback?.type !== 'ArrowFunctionExpression')
      throw fail('B2', `\`.${name}\` takes an inline arrow`, node);
  }

  private arguments(
    args: CallExpression['arguments'],
    ctx: Context,
    arrowAllowed: (index: number) => boolean
  ): void {
    args.forEach((arg, index) => {
      if (arg.type === 'SpreadElement') throw outside(arg, 'Spread in a call');
      if (arg.type === 'ArrowFunctionExpression') {
        if (!arrowAllowed(index))
          throw fail(
            'F3',
            'An arrow is only a callback argument of a data method or `.map`',
            arg
          );
        this.arrow(arg, { ...ctx, inLoop: false });
        return;
      }
      this.expression(arg, ctx);
    });
  }
}

/** Every declared name: functions (top-level `const f = () => ...`) and the rest. */
function collectDeclarations(
  program: Program
): Map<string, 'function' | 'other'> {
  const names = new Map<string, 'function' | 'other'>();
  const addPattern = (pattern: unknown): void => {
    const p = pattern as {
      type?: string;
      name?: string;
      properties?: unknown[];
      elements?: unknown[];
      value?: unknown;
    };
    if (p?.type === 'Identifier' && p.name && !names.has(p.name))
      names.set(p.name, 'other');
    for (const prop of p?.properties ?? [])
      addPattern((prop as { value?: unknown }).value);
    for (const element of p?.elements ?? []) addPattern(element);
  };
  const visit = (node: unknown, topLevel: boolean): void => {
    if (Array.isArray(node)) {
      for (const child of node) visit(child, topLevel);
      return;
    }
    if (typeof node !== 'object' || node === null) return;
    const n = node as Record<string, unknown> & { type?: string };
    if (typeof n.type !== 'string') return;
    if (n.type === 'VariableDeclaration') {
      for (const d of n.declarations as {
        id: { type: string; name?: string };
        init?: { type: string } | null;
      }[]) {
        if (
          topLevel &&
          d.init?.type === 'ArrowFunctionExpression' &&
          d.id.type === 'Identifier'
        )
          names.set(d.id.name!, 'function');
        else addPattern(d.id);
      }
    }
    if (n.type === 'ArrowFunctionExpression')
      for (const p of n.params as unknown[]) addPattern(p);
    if (n.type === 'CatchClause') addPattern(n.param);
    for (const [key, value] of Object.entries(n))
      if (key !== 'loc') visit(value, n.type === 'Program' && key === 'body');
  };
  visit(program, false);
  return names;
}

/** Parse a program, or the `parse` diagnostic. */
export function parseOrDiagnose(
  source: string
): { program: Program } | { error: Diagnostic } {
  try {
    return { program: parseProgram(source) };
  } catch (error) {
    const loc = (error as { loc?: { line: number; column: number } }).loc;
    const message = error instanceof Error ? error.message : String(error);
    return {
      error: {
        rule: 'parse',
        message,
        line: loc?.line ?? 1,
        column: (loc?.column ?? 0) + 1,
      },
    };
  }
}

/** Is `source` a program in the language? (GRAMMAR.md plus RULES.md section 2.) */
export function accept(
  source: string,
  options: AcceptOptions = {}
): AcceptResult {
  const parsed = parseOrDiagnose(source);
  if ('error' in parsed) return { ok: false, errors: [parsed.error] };
  try {
    new Acceptor(options).check(parsed.program);
    return { ok: true };
  } catch (error) {
    if (error instanceof Violation)
      return { ok: false, errors: [error.toDiagnostic()] };
    throw error;
  }
}

export type { AnyNode };
