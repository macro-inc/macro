/** Independent section-2 acceptor. Deliberately has no SDK kind table. */
import ts from "typescript";
import { parseTypescript } from "./tree.ts";

const K = ts.SyntaxKind;
const allowed = new Set<ts.SyntaxKind>([
  K.SourceFile,
  K.EndOfFileToken,
  K.Identifier,
  K.NumericLiteral,
  K.StringLiteral,
  K.RegularExpressionLiteral,
  K.NoSubstitutionTemplateLiteral,
  K.TemplateHead,
  K.TemplateMiddle,
  K.TemplateTail,
  K.TemplateExpression,
  K.TemplateSpan,
  K.TrueKeyword,
  K.FalseKeyword,
  K.NullKeyword,
  K.ExportKeyword,
  K.AsyncKeyword,
  K.AwaitKeyword,
  K.VariableStatement,
  K.VariableDeclarationList,
  K.VariableDeclaration,
  K.FunctionDeclaration,
  K.Parameter,
  K.Block,
  K.EmptyStatement,
  K.ExpressionStatement,
  K.IfStatement,
  K.WhileStatement,
  K.ForStatement,
  K.ForOfStatement,
  K.ContinueStatement,
  K.BreakStatement,
  K.ReturnStatement,
  K.ThrowStatement,
  K.TryStatement,
  K.CatchClause,
  K.ObjectBindingPattern,
  K.ArrayBindingPattern,
  K.BindingElement,
  K.OmittedExpression,
  K.ArrowFunction,
  K.BinaryExpression,
  K.ConditionalExpression,
  K.PrefixUnaryExpression,
  K.PostfixUnaryExpression,
  K.TypeOfExpression,
  K.AwaitExpression,
  K.AsExpression,
  K.NonNullExpression,
  K.NewExpression,
  K.CallExpression,
  K.PropertyAccessExpression,
  K.ElementAccessExpression,
  K.ArrayLiteralExpression,
  K.ObjectLiteralExpression,
  K.PropertyAssignment,
  K.ShorthandPropertyAssignment,
  K.SpreadAssignment,
  K.SpreadElement,
  K.ComputedPropertyName,
  K.ParenthesizedExpression,
  K.ParenthesizedType,
  K.UnionType,
  K.TypeReference,
  K.TypeLiteral,
  K.ArrayType,
  K.TupleType,
  K.LiteralType,
  K.PropertySignature,
  K.AnyKeyword,
  K.UnknownKeyword,
  K.NumberKeyword,
  K.BooleanKeyword,
  K.StringKeyword,
  K.VoidKeyword,
  K.UndefinedKeyword,
  K.NeverKeyword,
  K.ObjectKeyword,
  K.QuestionToken,
  K.ExclamationToken,
  K.QuestionDotToken,
  K.DotDotDotToken,
  K.ColonToken,
  K.EqualsGreaterThanToken,
]);
const binary = new Set([
  K.EqualsToken,
  K.PlusEqualsToken,
  K.MinusEqualsToken,
  K.AsteriskEqualsToken,
  K.SlashEqualsToken,
  K.PercentEqualsToken,
  K.AsteriskAsteriskEqualsToken,
  K.AmpersandAmpersandEqualsToken,
  K.BarBarEqualsToken,
  K.QuestionQuestionEqualsToken,
  K.BarBarToken,
  K.AmpersandAmpersandToken,
  K.QuestionQuestionToken,
  K.EqualsEqualsToken,
  K.ExclamationEqualsToken,
  K.EqualsEqualsEqualsToken,
  K.ExclamationEqualsEqualsToken,
  K.LessThanToken,
  K.GreaterThanToken,
  K.LessThanEqualsToken,
  K.GreaterThanEqualsToken,
  K.InstanceOfKeyword,
  K.PlusToken,
  K.MinusToken,
  K.AsteriskToken,
  K.SlashToken,
  K.PercentToken,
  K.AsteriskAsteriskToken,
]);
for (const kind of binary) allowed.add(kind);
const banned = new Set([
  "constructor",
  "prototype",
  "__proto__",
  "__defineGetter__",
  "__defineSetter__",
  "__lookupGetter__",
  "__lookupSetter__",
]);
const values = new Set(["undefined", "NaN", "Infinity"]);
const directCalls = new Set([
  "Number",
  "String",
  "Boolean",
  "parseInt",
  "parseFloat",
  "isNaN",
  "isFinite",
  "encodeURIComponent",
  "decodeURIComponent",
  "encodeURI",
  "decodeURI",
]);
const constructors = new Set(["Date", "Map", "Set", "Error"]);
const members: Record<string, string[]> = {
  Promise: ["all", "allSettled", "race", "any", "resolve", "reject"],
  JSON: ["stringify", "parse"],
  Object: ["keys", "values", "entries", "fromEntries", "assign", "hasOwn"],
  Array: ["isArray", "from", "of"],
  Math:
    "abs ceil floor round trunc sign min max pow sqrt cbrt log log2 log10 exp hypot random"
      .split(" "),
  Number: [
    "isFinite",
    "isInteger",
    "isSafeInteger",
    "isNaN",
    "parseFloat",
    "parseInt",
  ],
  Date: ["now", "parse", "UTC"],
  console: ["log", "info", "debug", "warn", "error"],
};
const constants: Record<string, string[]> = {
  Math: ["PI", "E"],
  Number: ["MAX_SAFE_INTEGER", "MIN_SAFE_INTEGER", "EPSILON"],
};
const builtins = new Set([
  ...values,
  ...directCalls,
  ...constructors,
  ...Object.keys(members),
]);
const reserved = new Set(
  "await break case catch class const continue debugger default delete do else enum export extends false finally for function if import in instanceof new null return super switch this throw true try typeof var void while with yield let static implements interface package private protected public arguments eval"
    .split(" "),
);
const refusal = new Map<ts.SyntaxKind, string>([
  [K.ImportDeclaration, "E-IMPORT"],
  [K.ImportEqualsDeclaration, "E-IMPORT"],
  [K.ImportKeyword, "E-IMPORT"],
  [K.VoidExpression, "E-VOID"],
  [K.SatisfiesExpression, "E-SATISFIES"],
  [K.Decorator, "E-DECORATOR"],
  [K.ForInStatement, "E-FORIN"],
  [K.MethodDeclaration, "E-METHOD"],
  [K.GetAccessor, "E-METHOD"],
  [K.SetAccessor, "E-METHOD"],
  [K.ExportDeclaration, "E-EXPORT"],
  [K.ExportAssignment, "E-EXPORT"],
  [K.TypeAssertionExpression, "E-TYPEARGS"],
  [K.ClassDeclaration, "E-CLASS"],
  [K.ClassExpression, "E-CLASS"],
  [K.ThisKeyword, "E-THIS"],
  [K.SwitchStatement, "E-SWITCH"],
  [K.FunctionExpression, "E-FUNCEXPR"],
  [K.DeleteExpression, "E-DELETE"],
  [K.LabeledStatement, "E-LABEL"],
  [K.DoStatement, "E-DO"],
  [K.YieldExpression, "E-GENERATOR"],
  [K.TaggedTemplateExpression, "E-TAGGED"],
  [K.TypeAliasDeclaration, "E-TYPEDECL"],
  [K.InterfaceDeclaration, "E-TYPEDECL"],
  [K.EnumDeclaration, "E-TYPEDECL"],
  [K.ModuleDeclaration, "E-TYPEDECL"],
]);
export interface ReferenceResult {
  accepted: boolean;
  codes: string[];
  reason?: string;
  position?: number;
}
class Refusal extends Error {
  constructor(readonly code: string, readonly node: ts.Node, message: string) {
    super(message);
  }
}
interface Binding {
  node: ts.Identifier;
  mutable: boolean;
  hoisted: boolean;
  /** Nodes in which a use, not inside a nested function, is in its TDZ. */
  initializing: ts.Node[];
}
interface Scope {
  parent?: Scope;
  bindings: Map<string, Binding>;
}

export function checkReference(src: string): ReferenceResult {
  const { file, diagnostics } = parseTypescript(src);
  function fail(code: string, node: ts.Node, reason: string): never {
    throw new Refusal(code, node, reason);
  }
  const bindings = new Set<ts.Node>();
  const scopes = new Map<ts.Node, Scope>();
  const scopeOf = new Map<ts.Node, Scope>();
  function bind(
    name: ts.BindingName,
    scope: Scope,
    mutable: boolean,
    hoisted = false,
    main = false,
    initializing: ts.Node[] = [],
  ) {
    if (!ts.isIdentifier(name)) {
      for (const e of name.elements) {
        // A name is initialized when its own element is: an earlier
        // element's name may appear in a later default.
        if (ts.isBindingElement(e)) {
          bind(e.name, scope, mutable, false, false, [...initializing, e]);
        }
      }
      return;
    }
    bindings.add(name);
    if (reserved.has(name.text)) fail("E-RESERVED", name, "reserved binding");
    if (builtins.has(name.text) || (name.text === "main" && !main)) {
      fail("E-REBIND", name, "fixed name binding");
    }
    if (scope.bindings.has(name.text)) {
      fail("E-REDECLARE", name, "duplicate binding");
    }
    scope.bindings.set(name.text, {
      node: name,
      mutable,
      hoisted,
      initializing,
    });
  }
  function collect(node: ts.Node, inherited: Scope) {
    if (ts.isFunctionDeclaration(node) && node.name) {
      bind(
        node.name,
        inherited,
        false,
        true,
        node.parent === file && node.name.text === "main",
      );
    }
    let scope = inherited;
    if (
      ts.isSourceFile(node) || ts.isFunctionDeclaration(node) ||
      ts.isArrowFunction(node) || ts.isCatchClause(node) ||
      ts.isForStatement(node) || ts.isForOfStatement(node) ||
      (ts.isBlock(node) && !ts.isFunctionLike(node.parent) &&
        !ts.isCatchClause(node.parent))
    ) {
      scope = { parent: inherited, bindings: new Map() };
      scopes.set(node, scope);
    }
    scopeOf.set(node, scope);
    // A name is in its TDZ in its declaration's initializer, its own
    // pattern element, and for `for…of` the iterated expression.
    if (ts.isParameter(node)) {
      bind(node.name, scope, false, false, false, initializerOf(node));
    }
    if (ts.isVariableDeclaration(node)) {
      const forOf = node.parent.parent;
      bind(
        node.name,
        scope,
        ts.isVariableDeclarationList(node.parent) &&
          !!(node.parent.flags & ts.NodeFlags.Let),
        false,
        false,
        ts.isForOfStatement(forOf) ? [forOf.expression] : initializerOf(node),
      );
    }
    ts.forEachChild(node, (child) => collect(child, scope));
  }
  function resolve(node: ts.Identifier): Binding | undefined {
    let scope = scopeOf.get(node);
    while (scope) {
      const b = scope.bindings.get(node.text);
      if (b) return b;
      scope = scope.parent;
    }
  }
  function initializerOf(
    node: ts.ParameterDeclaration | ts.VariableDeclaration,
  ): ts.Node[] {
    return node.initializer ? [node.initializer] : [];
  }
  /** `node` lies inside `region` with no function boundary between them. */
  function withinFunction(node: ts.Node, region: ts.Node): boolean {
    for (let p: ts.Node | undefined = node; p; p = p.parent) {
      if (ts.isFunctionLike(p)) return false;
      if (p === region) return true;
    }
    return false;
  }
  function isTypePosition(node: ts.Node): boolean {
    for (let p: ts.Node | undefined = node; p; p = p.parent) {
      if (ts.isTypeNode(p)) return true;
    }
    return false;
  }
  function isNameOnly(node: ts.Identifier): boolean {
    const p = node.parent;
    return bindings.has(node) || isTypePosition(node) ||
      (ts.isPropertyAccessExpression(p) && p.name === node) ||
      ((ts.isPropertyAssignment(p) || ts.isPropertySignature(p)) &&
        p.name === node) ||
      (ts.isBindingElement(p) && p.propertyName === node);
  }
  function builtinUse(node: ts.Identifier) {
    if (values.has(node.text)) return;
    const p = node.parent;
    if (
      ts.isNewExpression(p) && p.expression === node &&
      constructors.has(node.text)
    ) return;
    if (
      ts.isBinaryExpression(p) && p.right === node &&
      p.operatorToken.kind === K.InstanceOfKeyword && node.text === "Error"
    ) return;
    if (
      ts.isCallExpression(p) && p.expression === node &&
      directCalls.has(node.text)
    ) return;
    if (
      ts.isCallExpression(p) && p.arguments.includes(node) &&
      ["String", "Number", "Boolean"].includes(node.text) &&
      ts.isPropertyAccessExpression(p.expression) &&
      ["map", "filter"].includes(p.expression.name.text)
    ) return;
    if (
      ts.isPropertyAccessExpression(p) && p.expression === node &&
      !p.questionDotToken
    ) {
      const member = p.name.text;
      if (constants[node.text]?.includes(member)) {
        if (ts.isCallExpression(p.parent) && p.parent.expression === p) {
          fail("E-NOTVALUE", p, "S2 constant called");
        }
        return;
      }
      if (
        members[node.text]?.includes(member) && ts.isCallExpression(p.parent) &&
        p.parent.expression === p && !p.parent.questionDotToken
      ) {
        const args = p.parent.arguments;
        if (
          node.text === "JSON" &&
          ((member === "parse" && args.length !== 1) ||
            (member === "stringify" &&
              !(args.length === 1 ||
                args.length === 3 && args[1].kind === K.NullKeyword)))
        ) fail("E-NOTVALUE", p, "JSON form");
        return;
      }
    }
    fail("E-NOTVALUE", node, "built-in outside its S2 forms");
  }
  function lastSemicolon(node: ts.Node) {
    if (node.getLastToken(file)?.kind !== K.SemicolonToken) {
      fail("E-SEMI", node, "explicit semicolon required");
    }
  }
  function lineBreak(a: number, b: number) {
    return /[\n\r\u2028\u2029]/.test(src.slice(a, b));
  }
  function restricted(node: ts.Node, before: ts.Node, after: ts.Node) {
    if (lineBreak(before.end, after.getStart(file))) {
      fail(
        ts.isThrowStatement(node) || ts.isArrowFunction(node)
          ? "E-LINEBREAK"
          : "E-SEMI",
        node,
        "restricted line terminator",
      );
    }
  }
  function check(node: ts.Node, async = false, loops = 0, depth = 0) {
    if (depth > 256) fail("E-DEPTH", node, "reference depth limit");
    if (!allowed.has(node.kind)) {
      fail(
        refusal.get(node.kind) ?? "E-SYNTAX",
        node,
        ts.SyntaxKind[node.kind],
      );
    }
    if (
      ts.isIdentifier(node) &&
      !/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(node.getText(file))
    ) fail("E-CHAR", node, "ASCII identifier required");
    if (ts.isIdentifier(node) && !isNameOnly(node)) {
      if (builtins.has(node.text)) builtinUse(node);
      else {
        const b = resolve(node);
        if (!b || !b.hoisted && b.node.getStart(file) >= node.getStart(file)) {
          fail("E-NAME", node, "unresolved or forward lexical name");
        }
        if (b.initializing.some((region) => withinFunction(node, region))) {
          fail("E-NAME", node, "used in its own initializer");
        }
      }
    }
    if (
      node.kind === K.ExportKeyword &&
      (!ts.isFunctionDeclaration(node.parent) || node.parent.parent !== file)
    ) fail("E-EXPORT", node, "nested export");
    if (
      (ts.isVariableStatement(node) || ts.isFunctionDeclaration(node)) &&
      !ts.isSourceFile(node.parent) && !ts.isBlock(node.parent)
    ) fail("E-SYNTAX", node, "declarations require a block");
    if (
      ts.isVariableDeclarationList(node) && (node.flags & ts.NodeFlags.Using)
    ) fail("E-SYNTAX", node, "using declaration");
    if (
      ts.isVariableDeclarationList(node) &&
      !(node.flags & (ts.NodeFlags.Let | ts.NodeFlags.Const))
    ) fail("E-VAR", node, "var declaration");
    if (
      ts.isVariableDeclaration(node) &&
      ts.isVariableDeclarationList(node.parent)
    ) {
      const forOf = ts.isForOfStatement(node.parent.parent);
      if (
        !forOf && !node.initializer &&
        ((node.parent.flags & ts.NodeFlags.Const) ||
          !ts.isIdentifier(node.name))
      ) fail("E-INIT", node, "initializer required");
      if (node.exclamationToken) {
        fail("E-SYNTAX", node, "definite assignment declaration");
      }
    }
    if (
      ts.isVariableStatement(node) || ts.isExpressionStatement(node) ||
      ts.isReturnStatement(node) || ts.isThrowStatement(node) ||
      ts.isBreakStatement(node) || ts.isContinueStatement(node)
    ) lastSemicolon(node);
    if (
      ts.isReturnStatement(node) || ts.isThrowStatement(node) ||
      ts.isBreakStatement(node) || ts.isContinueStatement(node)
    ) {
      const first = node.getFirstToken(file);
      const next = node.getChildren(file)[1];
      // `return` newline `;` is the production `return ;`: ECMAScript
      // restricts the line break only before an expression (or label).
      if (first && next && next.kind !== K.SemicolonToken) {
        restricted(node, first, next);
      }
    }
    if (
      (ts.isBreakStatement(node) || ts.isContinueStatement(node)) &&
      (!loops || node.label)
    ) fail("E-BREAK", node, "loop jump outside loop");
    if (ts.isFunctionDeclaration(node) || ts.isArrowFunction(node)) {
      async = !!node.modifiers?.some((m) => m.kind === K.AsyncKeyword);
      loops = 0;
      if (
        ts.isFunctionDeclaration(node) &&
        (node.asteriskToken || !node.body || !node.name)
      ) {
        fail(
          node.asteriskToken ? "E-GENERATOR" : "E-SYNTAX",
          node,
          "function declaration form",
        );
      }
      if (node.typeParameters?.length) {
        fail("E-TYPEARGS", node, "generic function");
      }
      if (ts.isArrowFunction(node) && node.type) {
        fail("E-ARROWTYPE", node, "arrow return annotation");
      }
      const mods = node.modifiers ?? [];
      if (
        mods.some((m) => ![K.AsyncKeyword, K.ExportKeyword].includes(m.kind))
      ) fail("E-SYNTAX", node, "function modifier");
      // `async export function` is TypeScript's grammar error, not its
      // parser's: only `export async` is the language's order.
      if (
        mods.length === 2 && mods[0].kind === K.AsyncKeyword
      ) fail("E-TOPLEVEL", node, "modifier order");
      const a = mods.find((m) => m.kind === K.AsyncKeyword);
      if (a) {
        const next = node.getChildren(file).find((c) =>
          c.getStart(file) >= a.end
        );
        if (next) restricted(node, a, next);
      }
      if (ts.isArrowFunction(node)) {
        const prev = node.getChildren(file).filter((c) =>
          c.end <= node.equalsGreaterThanToken.pos
        ).at(-1);
        if (prev) restricted(node, prev, node.equalsGreaterThanToken);
      }
    }
    if (ts.isParameter(node) && node.dotDotDotToken) {
      fail("E-REST", node, "rest parameter");
    }
    if (
      ts.isParameter(node) &&
      (node.modifiers?.length ||
        (!ts.isIdentifier(node.name) &&
          (node.initializer || node.questionToken)))
    ) fail("E-SYNTAX", node, "parameter form");
    if (
      ts.isBindingElement(node) &&
      (node.propertyName && ts.isComputedPropertyName(node.propertyName) ||
        node.dotDotDotToken &&
          (!ts.isIdentifier(node.name) || node.initializer ||
            node.propertyName))
    ) fail("E-SYNTAX", node, "binding form");
    if (ts.isObjectBindingPattern(node) || ts.isArrayBindingPattern(node)) {
      const rest = node.elements.findIndex((e) =>
        ts.isBindingElement(e) && !!e.dotDotDotToken
      );
      if (
        rest >= 0 &&
        (rest !== node.elements.length - 1 || node.elements.hasTrailingComma)
      ) {
        fail(
          "E-SYNTAX",
          node,
          "rest binding must be last without trailing comma",
        );
      }
    }
    if (ts.isTypeLiteralNode(node)) {
      for (const member of node.members.slice(0, -1)) {
        if (
          ![K.SemicolonToken, K.CommaToken].includes(
            member.getLastToken(file)?.kind ?? K.Unknown,
          )
        ) fail("E-SYNTAX", member, "type members require a separator");
      }
    }
    if (
      ts.isCatchClause(node) && node.variableDeclaration &&
      (!ts.isIdentifier(node.variableDeclaration.name) ||
        node.variableDeclaration.initializer)
    ) fail("E-SYNTAX", node, "catch pattern");
    if (ts.isForStatement(node)) {
      if (
        !node.initializer || !ts.isVariableDeclarationList(node.initializer)
      ) fail("E-SYNTAX", node, "for initializer must be lexical declaration");
      loops++;
    }
    if (ts.isForOfStatement(node)) {
      if (
        !ts.isVariableDeclarationList(node.initializer) ||
        node.initializer.declarations.length !== 1 ||
        node.initializer.declarations[0].initializer ||
        node.initializer.declarations[0].type
      ) fail("E-SYNTAX", node, "for-of declaration");
      if (node.awaitModifier && !async) {
        fail("E-AWAIT", node, "for await outside async");
      }
      loops++;
    }
    if (ts.isWhileStatement(node)) loops++;
    if (ts.isAwaitExpression(node) && !async) {
      fail("E-AWAIT", node, "await outside async");
    }
    if (ts.isAwaitExpression(node)) {
      for (
        let ancestor: ts.Node | undefined = node.parent;
        ancestor && !ts.isFunctionLike(ancestor);
        ancestor = ancestor.parent
      ) {
        if (ts.isParameter(ancestor)) {
          fail("E-AWAIT", node, "await in formal parameter initializer");
        }
      }
    }
    if (
      ts.isComputedPropertyName(node) && ts.isStringLiteral(node.expression) &&
      banned.has(node.expression.text)
    ) fail("E-BANNED", node, "banned computed literal property");
    if (
      ts.isOmittedExpression(node) && !ts.isArrayBindingPattern(node.parent)
    ) fail("E-SYNTAX", node, "array hole");
    if (
      ts.isShorthandPropertyAssignment(node) && node.objectAssignmentInitializer
    ) fail("E-SYNTAX", node, "cover initialized name");
    if (ts.isCallExpression(node)) {
      if (node.questionDotToken) fail("E-OPTCALL", node, "optional call");
      if (node.typeArguments?.length) {
        fail(
          node.expression.end === node.typeArguments.pos - 1
            ? "E-TYPEARGS"
            : "E-ANGLE",
          node,
          "call type arguments",
        );
      }
    }
    if (
      ts.isNewExpression(node) &&
      (!ts.isIdentifier(node.expression) ||
        !constructors.has(node.expression.text) || !node.arguments)
    ) fail("E-NEW", node, "constructor form");
    if (ts.isNewExpression(node) && ts.isIdentifier(node.expression)) {
      const name = node.expression.text;
      if (
        (name === "Map" || name === "Set") &&
          (node.arguments?.length ?? 0) > 1 ||
        name === "Error" && node.arguments?.length !== 1
      ) fail("E-NOTVALUE", node, "S2 constructor arguments");
    }
    if (ts.isBinaryExpression(node)) {
      const op = node.operatorToken.kind;
      if (!binary.has(op)) {
        fail(
          op === K.CommaToken
            ? "E-COMMA"
            : [K.InKeyword].includes(op)
            ? "E-IN"
            : "E-BITWISE",
          node,
          "binary operator",
        );
      }
      if (
        op === K.InstanceOfKeyword &&
        (!ts.isIdentifier(node.right) || node.right.text !== "Error")
      ) fail("E-INSTANCEOF", node, "instanceof Error only");
      if (
        op === K.AsteriskAsteriskToken &&
        (ts.isPrefixUnaryExpression(node.left) ||
          ts.isTypeOfExpression(node.left) || ts.isAwaitExpression(node.left))
      ) fail("E-PAREN", node, "unary exponent base");
      // Deno 2.9.6 strips the parentheses of `(await e) ** n` along with the
      // types, and V8 then refuses the module.
      let base: ts.Expression = node.left;
      while (
        ts.isParenthesizedExpression(base) || ts.isAsExpression(base) ||
        ts.isNonNullExpression(base)
      ) base = base.expression;
      if (op === K.AsteriskAsteriskToken && ts.isAwaitExpression(base)) {
        fail("E-PAREN", node, "parenthesized await as exponent base");
      }
      if (
        [K.QuestionQuestionToken, K.BarBarToken, K.AmpersandAmpersandToken]
          .includes(op) &&
        [node.left, node.right].some((n) =>
          ts.isBinaryExpression(n) &&
          (op === K.QuestionQuestionToken
            ? [K.BarBarToken, K.AmpersandAmpersandToken].includes(
              n.operatorToken.kind,
            )
            : n.operatorToken.kind === K.QuestionQuestionToken)
        )
      ) fail("E-PAREN", node, "mixed coalescing");
    }
    if (
      ts.isPrefixUnaryExpression(node) &&
      ![
        K.PlusToken,
        K.MinusToken,
        K.ExclamationToken,
        K.PlusPlusToken,
        K.MinusMinusToken,
      ].includes(node.operator)
    ) fail("E-BITWISE", node, "unary operator");
    const assignment = ts.isBinaryExpression(node) &&
      node.operatorToken.kind >= K.FirstAssignment &&
      node.operatorToken.kind <= K.LastAssignment;
    const update =
      (ts.isPrefixUnaryExpression(node) || ts.isPostfixUnaryExpression(node)) &&
      [K.PlusPlusToken, K.MinusMinusToken].includes(node.operator);
    if (assignment || update) {
      if (
        !(ts.isExpressionStatement(node.parent) &&
            node.parent.expression === node ||
          ts.isForStatement(node.parent) && node.parent.incrementor === node)
      ) fail("E-ASSIGN", node, "G3 write must be a statement");
      const target = ts.isBinaryExpression(node)
        ? node.left
        : (ts.isPrefixUnaryExpression(node) ||
            ts.isPostfixUnaryExpression(node))
        ? node.operand
        : node;
      if (ts.isIdentifier(target)) {
        if (!resolve(target)?.mutable) {
          fail("E-ASSIGN", target, "S4 only let may be assigned");
        }
      } else if (
        !(ts.isPropertyAccessExpression(target) ||
          ts.isElementAccessExpression(target)) ||
        target.flags & ts.NodeFlags.OptionalChain
      ) fail("E-ASSIGN", target, "invalid write target");
    }
    if (
      ts.isPostfixUnaryExpression(node) || ts.isNonNullExpression(node) ||
      ts.isAsExpression(node)
    ) {
      const expr = ts.isPostfixUnaryExpression(node)
        ? node.operand
        : node.expression;
      const rest = node.getChildren(file).find((c) =>
        c.getStart(file) >= expr.end
      );
      if (rest) restricted(node, expr, rest);
    }
    if (ts.isPropertyAccessExpression(node)) {
      // TypeScript reads `a.` newline `b c` as a missing name; no line
      // terminator may follow `.` or `?.`.
      const dot = node.getChildren(file).find((c) =>
        c.kind === K.DotToken || c.kind === K.QuestionDotToken
      );
      if (dot && lineBreak(dot.end, node.name.getStart(file))) {
        fail("E-LINEBREAK", node.name, "line break after a dot");
      }
    }
    const property = ts.isPropertyAccessExpression(node)
      ? node.name
      : ts.isPropertyAssignment(node) ||
          ts.isShorthandPropertyAssignment(node) || ts.isPropertySignature(node)
      ? node.name
      : ts.isBindingElement(node)
      ? node.propertyName ??
        (ts.isObjectBindingPattern(node.parent) ? node.name : undefined)
      : ts.isElementAccessExpression(node)
      ? node.argumentExpression
      : undefined;
    if (
      property && (ts.isIdentifier(property) || ts.isStringLiteral(property)) &&
      banned.has(property.text)
    ) fail("E-BANNED", property, "banned property name");
    if (ts.isRegularExpressionLiteral(node)) {
      const raw = node.getText(file);
      const slash = raw.lastIndexOf("/");
      try {
        new RegExp(raw.slice(1, slash), raw.slice(slash + 1));
      } catch {
        fail("E-REGEX", node, "invalid regex");
      }
    }
    if (
      ts.isLiteralTypeNode(node) &&
      ts.isNoSubstitutionTemplateLiteral(node.literal)
    ) fail("E-SYNTAX", node, "template literal type");
    if (
      ts.isTypeReferenceNode(node) && ts.isIdentifier(node.typeName) &&
      reserved.has(node.typeName.text) &&
      !(node.typeName.text === "const" && ts.isAsExpression(node.parent))
    ) fail("E-SYNTAX", node, "reserved word as a type name");
    if (ts.isTypeReferenceNode(node) && !ts.isIdentifier(node.typeName)) {
      fail("E-SYNTAX", node, "qualified type");
    }
    if (ts.isUnionTypeNode(node) && node.getText(file).startsWith("|")) {
      fail("E-SYNTAX", node, "leading union separator");
    }
    if (
      ts.isPropertySignature(node) &&
      (!node.type || node.modifiers?.length ||
        ts.isComputedPropertyName(node.name))
    ) fail("E-SYNTAX", node, "type property form");
    ts.forEachChild(node, (child) => check(child, async, loops, depth + 1));
  }
  try {
    if (src.includes("<!--") || src.includes("-->") || src.startsWith("#!")) {
      fail("E-COMMENT", file, "forbidden comment syntax");
    }
    if (diagnostics.length) {
      const text = ts.flattenDiagnosticMessageText(
        diagnostics[0].messageText,
        " ",
      );
      fail(
        diagnostics[0].code === 99999
          ? "E-DEPTH"
          : /regular expression/i.test(text)
          ? "E-REGEX"
          : /escape|octal/i.test(text)
          ? "E-ESCAPE"
          : /exponentiation/i.test(text)
          ? "E-PAREN"
          : /line break/i.test(text)
          ? "E-LINEBREAK"
          : "E-SYNTAX",
        file,
        text,
      );
    }
    // AST tokens retain contextual regex/template rescanning. Inspect only trivia in
    // gaps, so Unicode literal contents and escaped strings are never treated as code.
    const tokens: ts.Node[] = [];
    // JSDoc nodes are comments, not code.
    const leaves = (n: ts.Node) => {
      if (ts.isJSDoc(n)) return;
      const children = n.getChildren(file);
      if (!children.length) tokens.push(n);
      else for (const c of children) leaves(c);
    };
    leaves(file);
    let previous = 0;
    for (const token of tokens) {
      const start = token.getStart(file);
      const gap = src.slice(previous, start).replace(/\/\*[\s\S]*?\*\//g, "")
        .replace(/\/\/[^\r\n\u2028\u2029]*/g, "");
      if (/[^\t\x20\r\n\u2028\u2029]/.test(gap)) {
        fail("E-CHAR", token, "unsupported whitespace");
      }
      previous = token.end;
    }
    // G4 operates across comma-separated arguments at the same bracket level:
    // there any binary `>` after a binary `<` is refused, until `&&`, `||`,
    // `??` or `;` at that level. A pending `<` also reaches into brackets (and
    // `${…}` substitutions) opened after it: TypeScript's speculative
    // type-argument parse crosses them, since a missing closer is only an
    // error (`a < (b > (c))`). There a `>` pairs with it when TypeScript could
    // close type arguments with it: `(`, a template or a line break follows.
    // Each template substitution is its own level.
    const angle = [false];
    const typeRanges: [number, number][] = [];
    const types = (n: ts.Node) => {
      if (ts.isTypeAssertionExpression(n)) {
        fail("E-TYPEARGS", n, "angle type assertion");
      }
      if (ts.isTypeNode(n)) {
        typeRanges.push([n.getStart(file), n.end]);
        return;
      }
      ts.forEachChild(n, types);
    };
    types(file);
    const typeArgumentBracket = (t: ts.Node) =>
      (t.kind === K.LessThanToken || t.kind === K.GreaterThanToken) &&
      (ts.isNewExpression(t.parent) || ts.isCallExpression(t.parent)) &&
      !!t.parent.typeArguments;
    let typeIndex = 0;
    for (const [index, t] of tokens.entries()) {
      while (
        typeRanges[typeIndex] && typeRanges[typeIndex][1] <= t.getStart(file)
      ) typeIndex++;
      const range = typeRanges[typeIndex];
      if (range && t.getStart(file) >= range[0] && t.end <= range[1]) continue;
      if (typeArgumentBracket(t)) {
        // G8 permits type arguments on `new`; they are not comparisons.
        if (ts.isNewExpression(t.parent)) continue;
        if (t.kind === K.GreaterThanToken) {
          const call = t.parent as ts.CallExpression;
          fail(
            call.typeArguments &&
              call.expression.end === call.typeArguments.pos - 1
              ? "E-TYPEARGS"
              : "E-ANGLE",
            t,
            "call type arguments",
          );
        }
      }
      if (
        [K.OpenParenToken, K.OpenBracketToken, K.OpenBraceToken, K.TemplateHead]
          .includes(t.kind)
      ) angle.push(false);
      else if (t.kind === K.TemplateMiddle) {
        angle.pop();
        angle.push(false);
      } else if (
        [
          K.CloseParenToken,
          K.CloseBracketToken,
          K.CloseBraceToken,
          K.TemplateTail,
        ].includes(t.kind)
      ) {
        angle.pop();
        if (!angle.length) angle.push(false);
      } else if (
        [
          K.SemicolonToken,
          K.AmpersandAmpersandToken,
          K.BarBarToken,
          K.QuestionQuestionToken,
        ].includes(t.kind)
      ) angle[angle.length - 1] = false;
      else if (t.kind === K.LessThanToken) angle[angle.length - 1] = true;
      else if (t.kind === K.GreaterThanToken && angle.at(-1)) {
        fail("E-ANGLE", t, "unseparated < and >");
      } else if (t.kind === K.GreaterThanToken && angle.includes(true)) {
        const next = tokens[index + 1];
        if (
          next &&
          ([
            K.OpenParenToken,
            K.NoSubstitutionTemplateLiteral,
            K.TemplateHead,
          ].includes(next.kind) || lineBreak(t.end, next.getStart(file)))
        ) fail("E-ANGLE", t, "inner > can close type arguments");
      }
    }
    collect(file, { bindings: new Map() });
    for (const s of file.statements) {
      if (!ts.isFunctionDeclaration(s) && !ts.isVariableStatement(s)) {
        fail(
          refusal.get(s.kind) ?? "E-TOPLEVEL",
          s,
          "top-level declaration required",
        );
      }
    }
    for (const s of file.statements) {
      if (
        ts.canHaveModifiers(s) && ts.getModifiers(s)?.some((m) =>
          m.kind === K.ExportKeyword
        ) && (!ts.isFunctionDeclaration(s) || !s.modifiers?.some((m) =>
          m.kind === K.AsyncKeyword
        ) || s.modifiers.some((m) => m.kind === K.DefaultKeyword))
      ) fail("E-EXPORT", s, "export form");
    }
    const exports = file.statements.filter((s) =>
      ts.canHaveModifiers(s) &&
      ts.getModifiers(s)?.some((m) => m.kind === K.ExportKeyword)
    );
    if (
      exports.length !== 1 || !ts.isFunctionDeclaration(exports[0]) ||
      exports[0].name?.text !== "main" || !exports[0].modifiers?.some((m) =>
        m.kind === K.AsyncKeyword
      )
    ) fail("E-CONTEXT", file, "exactly one exported async main");
    const main = exports[0];
    const p = main.parameters[0];
    if (
      main.parameters.length !== 1 || !p ||
      !ts.isObjectBindingPattern(p.name) || p.initializer || p.questionToken ||
      p.dotDotDotToken || !p.type || !ts.isTypeReferenceNode(p.type) ||
      p.type.typeName.getText(file) !== "CodeContext" ||
      p.type.typeArguments?.length
    ) fail("E-CONTEXT", main, "main parameter shape");
    const seen = new Set<string>();
    for (const e of p.name.elements) {
      if (
        !ts.isIdentifier(e.name) ||
        !["macro", "session", "execution", "module"].includes(e.name.text) ||
        e.propertyName || e.initializer || e.dotDotDotToken ||
        seen.has(e.name.text)
      ) fail("E-CONTEXT", e, "main context member");
      seen.add(e.name.text);
    }
    check(file);
    return { accepted: true, codes: [] };
  } catch (e) {
    if (e instanceof Refusal) {
      return {
        accepted: false,
        codes: [e.code],
        reason: e.message,
        position: e.node.getStart(file),
      };
    }
    // A deeply nested upstream corpus must not crash a differential batch.
    if (e instanceof RangeError) {
      return {
        accepted: false,
        codes: ["E-DEPTH"],
        reason: "reference recursion limit",
      };
    }
    throw e;
  }
}

if (import.meta.main) {
  const src = Deno.args.length
    ? await Deno.readTextFile(Deno.args[0])
    : await new Response(Deno.stdin.readable).text();
  console.log(JSON.stringify(checkReference(src)));
}
