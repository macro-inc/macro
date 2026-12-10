import ts from "typescript";
import names from "./syntax-kinds.json" with { type: "json" };

function parseTypescriptUnchecked(
  src: string,
  kind: ts.ScriptKind,
): { file: ts.SourceFile; diagnostics: readonly ts.Diagnostic[] } {
  const name = kind === ts.ScriptKind.JS ? "main.js" : "main.ts";
  const file = ts.createSourceFile(
    name,
    src,
    ts.ScriptTarget.Latest,
    true,
    kind,
  );
  // Public Program API exposes parser diagnostics without a type checker or SDK.
  const host: ts.CompilerHost = {
    getSourceFile: (path) => path === name ? file : undefined,
    getDefaultLibFileName: () => "lib.d.ts",
    writeFile: () => {},
    getCurrentDirectory: () => "",
    getDirectories: () => [],
    fileExists: (path) => path === name,
    readFile: (path) => path === name ? src : undefined,
    getCanonicalFileName: (name) => name,
    useCaseSensitiveFileNames: () => true,
    getNewLine: () => "\n",
  };
  const program = ts.createProgram([name], {
    noLib: true,
    noResolve: true,
    allowJs: true,
  }, host);
  return { file, diagnostics: program.getSyntacticDiagnostics(file) };
}

/**
 * Parses as TypeScript, or as JavaScript with `ts.ScriptKind.JS`: transpiler
 * output is JavaScript, where `a < b > (c)` is two comparisons, not a call
 * with type arguments.
 */
export function parseTypescript(
  src: string,
  kind: ts.ScriptKind = ts.ScriptKind.TS,
): { file: ts.SourceFile; diagnostics: readonly ts.Diagnostic[] } {
  try {
    return parseTypescriptUnchecked(src, kind);
  } catch (error) {
    if (!(error instanceof RangeError)) throw error;
    const file = ts.createSourceFile(
      "main.ts",
      "",
      ts.ScriptTarget.Latest,
      true,
      ts.ScriptKind.TS,
    );
    return {
      file,
      diagnostics: [{
        category: ts.DiagnosticCategory.Error,
        code: 99999,
        file,
        start: 0,
        length: 0,
        messageText: "TypeScript parser nesting limit",
      }],
    };
  }
}

export function printTree(
  file: ts.SourceFile,
  options: {
    unwrapParentheses?: boolean;
    identifierName?: (identifier: ts.Identifier) => string;
    omitTrailingBindingElisions?: boolean;
    /** `a || (b || c)` and `(a || b) || c` print alike (also `&&`, `??`). */
    flattenLogicalChains?: boolean;
    /** A block holding one non-declaration statement under `if`/loops prints as it. */
    unwrapSingleStatementBlocks?: boolean;
    /** `-(2 * x)` prints as `(-2) * x` (also `/`): equal for a numeric literal. */
    distributeLiteralNegation?: boolean;
  } = {},
): string {
  const table: Record<string, string> = names;
  const logical = new Set([
    ts.SyntaxKind.BarBarToken,
    ts.SyntaxKind.AmpersandAmpersandToken,
    ts.SyntaxKind.QuestionQuestionToken,
  ]);
  // What a node is once parentheses (when unwrapped) and type syntax are erased.
  function erased(node: ts.Expression): ts.Expression {
    if (
      ts.isAsExpression(node) || ts.isNonNullExpression(node) ||
      ts.isSatisfiesExpression(node) || ts.isTypeAssertionExpression(node) ||
      (options.unwrapParentheses && ts.isParenthesizedExpression(node))
    ) return erased(node.expression);
    return node;
  }
  // The operands of a chain of one associative short-circuit operator.
  function chainOperands(
    node: ts.Expression,
    operator: ts.SyntaxKind,
  ): ts.Expression[] {
    const inner = erased(node);
    if (
      ts.isBinaryExpression(inner) && inner.operatorToken.kind === operator
    ) {
      return [
        ...chainOperands(inner.left, operator),
        ...chainOperands(inner.right, operator),
      ];
    }
    return [inner];
  }
  function print(node: ts.Node): string | undefined {
    if (
      options.distributeLiteralNegation && ts.isPrefixUnaryExpression(node) &&
      node.operator === ts.SyntaxKind.MinusToken
    ) {
      const operand = erased(node.operand);
      if (
        ts.isBinaryExpression(operand) &&
        [ts.SyntaxKind.AsteriskToken, ts.SyntaxKind.SlashToken].includes(
          operand.operatorToken.kind,
        ) && ts.isNumericLiteral(erased(operand.left))
      ) {
        const left = print(erased(operand.left));
        const operator = table[String(operand.operatorToken.kind)];
        return `(BinaryExpression (PrefixUnaryExpression - ${left}) (${operator}) ${
          print(operand.right)
        })`;
      }
    }
    if (
      options.flattenLogicalChains && ts.isBinaryExpression(node) &&
      logical.has(node.operatorToken.kind)
    ) {
      const operator = node.operatorToken.kind;
      const operands = chainOperands(node, operator).map(print);
      return `(LogicalChain ${table[String(operator)]} ${operands.join(" ")})`;
    }
    if (
      options.unwrapSingleStatementBlocks && ts.isBlock(node) &&
      node.statements.length === 1 &&
      (ts.isIfStatement(node.parent) ||
        ts.isIterationStatement(node.parent, false)) &&
      !ts.isVariableStatement(node.statements[0]) &&
      !ts.isFunctionDeclaration(node.statements[0]) &&
      !ts.isClassDeclaration(node.statements[0])
    ) return print(node.statements[0]);
    if (
      ts.isTypeNode(node) || ts.isTypeParameterDeclaration(node) ||
      node.kind === ts.SyntaxKind.EndOfFileToken
    ) return;
    if (
      (node.kind === ts.SyntaxKind.QuestionToken ||
        node.kind === ts.SyntaxKind.ExclamationToken) &&
      (ts.isParameter(node.parent) || ts.isVariableDeclaration(node.parent) ||
        ts.isPropertyDeclaration(node.parent))
    ) return;
    if (
      ts.isAsExpression(node) || ts.isNonNullExpression(node) ||
      ts.isSatisfiesExpression(node) || ts.isTypeAssertionExpression(node)
    ) return print(node.expression);
    if (options.unwrapParentheses && ts.isParenthesizedExpression(node)) {
      return print(node.expression);
    }
    const parts = [table[String(node.kind)]];
    if (!parts[0]) throw new Error(`No SyntaxKind name for ${node.kind}`);
    if (ts.isIdentifier(node)) {
      parts.push(options.identifierName?.(node) ?? node.text);
    } else if (ts.isStringLiteral(node) || ts.isTemplateLiteralToken(node)) {
      parts.push(JSON.stringify(node.text));
    } else if (ts.isNumericLiteral(node)) {
      const bits = new DataView(new ArrayBuffer(8));
      bits.setFloat64(0, Number(node.text), false);
      parts.push(bits.getBigUint64(0, false).toString(16).padStart(16, "0"));
    } else if (ts.isRegularExpressionLiteral(node)) {
      parts.push(JSON.stringify(node.getText(file)));
    } else if (ts.isVariableDeclarationList(node)) {
      parts.push(node.flags & ts.NodeFlags.Const ? "const" : "let");
    } else if (
      ts.isPrefixUnaryExpression(node) || ts.isPostfixUnaryExpression(node)
    ) parts.push(ts.tokenToString(node.operator) ?? "?");
    const trailingElisions = new Set<ts.Node>();
    if (options.omitTrailingBindingElisions && ts.isArrayBindingPattern(node)) {
      for (let i = node.elements.length - 1; i >= 0; i--) {
        const element = node.elements[i];
        if (!ts.isOmittedExpression(element)) break;
        trailingElisions.add(element);
      }
    }
    ts.forEachChild(node, (child) => {
      if (trailingElisions.has(child)) return;
      const value = print(child);
      if (value) parts.push(value);
    });
    return `(${parts.join(" ")})`;
  }
  return print(file) ?? "";
}

if (import.meta.main) {
  const src = Deno.args.length
    ? await Deno.readTextFile(Deno.args[0])
    : await new Response(Deno.stdin.readable).text();
  const { file, diagnostics } = parseTypescript(src);
  if (diagnostics.length) {
    console.error(
      diagnostics.map((d) =>
        ts.flattenDiagnosticMessageText(d.messageText, "\n")
      ).join("\n"),
    );
    Deno.exit(1);
  }
  console.log(printTree(file));
}

/** Format-aware normalization for SWC codegen; JSON payload parentheses stay intact. */
export function unwrapTreeParentheses(tree: string): string {
  const stack: boolean[] = [];
  let output = "";
  for (let i = 0; i < tree.length; i++) {
    const c = tree[i];
    if (c === '"') {
      const start = i++;
      while (i < tree.length) {
        if (tree[i] === "\\") i += 2;
        else if (tree[i] === '"') break;
        else i++;
      }
      output += tree.slice(start, i + 1);
    } else if (c === "(") {
      const prefix = "(ParenthesizedExpression ";
      const erase = tree.startsWith(prefix, i);
      stack.push(erase);
      if (erase) i += prefix.length - 1;
      else output += c;
    } else if (c === ")") {
      if (!stack.pop()) output += c;
    } else output += c;
  }
  return output;
}
