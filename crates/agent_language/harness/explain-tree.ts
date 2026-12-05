import ts from "typescript";
import { printTree } from "./tree.ts";

/** Explain only known emit rewrites after the unmodified tree judge disagrees. */
export function explainTreeDifference(
  originalSrc: string,
  emittedJs: string,
): string[] | undefined {
  function inspect(source: string, kind: ts.ScriptKind) {
    const name = kind === ts.ScriptKind.JS ? "main.js" : "main.ts";
    const file = ts.createSourceFile(
      name,
      source,
      ts.ScriptTarget.Latest,
      true,
      kind,
    );
    const host: ts.CompilerHost = {
      getSourceFile: (name) => name === file.fileName ? file : undefined,
      getDefaultLibFileName: () => "lib.d.ts",
      writeFile: () => {},
      getCurrentDirectory: () => "",
      getDirectories: () => [],
      fileExists: (name) => name === file.fileName,
      readFile: (name) => name === file.fileName ? source : undefined,
      getCanonicalFileName: (name) => name,
      useCaseSensitiveFileNames: () => true,
      getNewLine: () => "\n",
    };
    const program = ts.createProgram([file.fileName], {
      noLib: true,
      noResolve: true,
      allowJs: true,
    }, host);
    if (program.getSyntacticDiagnostics(file).length) return;
    const checker = program.getTypeChecker();
    const bindings = new Map<ts.Symbol, number>();
    const declarationNames: string[] = [];
    const holes: number[] = [];
    function collect(node: ts.Node) {
      if (ts.isTypeNode(node) || ts.isTypeParameterDeclaration(node)) return;
      if (
        (ts.isVariableDeclaration(node) || ts.isParameter(node) ||
          ts.isFunctionDeclaration(node) || ts.isBindingElement(node)) &&
        node.name && ts.isIdentifier(node.name)
      ) {
        const symbol = checker.getSymbolAtLocation(node.name);
        if (symbol && !bindings.has(symbol)) {
          bindings.set(symbol, bindings.size);
          declarationNames.push(node.name.text);
        }
      }
      if (ts.isArrayBindingPattern(node)) {
        let trailing = 0;
        for (let i = node.elements.length - 1; i >= 0; i--) {
          if (!ts.isOmittedExpression(node.elements[i])) break;
          trailing++;
        }
        holes.push(trailing);
      }
      ts.forEachChild(node, collect);
    }
    collect(file);
    function identifierName(node: ts.Identifier): string {
      const parent = node.parent;
      // A property spelling is observable even when it shares a local binding.
      if (
        (ts.isPropertyAccessExpression(parent) && parent.name === node) ||
        (ts.isPropertyAssignment(parent) && parent.name === node) ||
        ts.isShorthandPropertyAssignment(parent) ||
        (ts.isBindingElement(parent) && (parent.propertyName === node ||
          (!parent.propertyName &&
            ts.isObjectBindingPattern(parent.parent)))) ||
        (ts.isFunctionDeclaration(parent) && parent.name === node &&
          parent.modifiers?.some((modifier) =>
            modifier.kind === ts.SyntaxKind.ExportKeyword
          ))
      ) return node.text;
      const symbol = checker.getSymbolAtLocation(node);
      const binding = symbol && bindings.get(symbol);
      // Colon is impossible in an identifier, so no source name can collide.
      return binding === undefined ? node.text : `binding:${binding}`;
    }
    return { file, identifierName, declarationNames, holes };
  }
  const original = inspect(originalSrc, ts.ScriptKind.TS);
  const emitted = inspect(emittedJs, ts.ScriptKind.JS);
  if (!original || !emitted) return;
  const render = (
    input: NonNullable<typeof original>,
    alpha: boolean,
    holes: boolean,
    logical = true,
    blocks = true,
    negation = true,
  ) =>
    printTree(input.file, {
      unwrapParentheses: true,
      identifierName: alpha ? input.identifierName : undefined,
      omitTrailingBindingElisions: holes,
      flattenLogicalChains: logical,
      unwrapSingleStatementBlocks: blocks,
      distributeLiteralNegation: negation,
    });
  if (
    render(original, false, false, false, false, false) ===
      render(emitted, false, false, false, false, false)
  ) {
    return [];
  }
  // Compare by binding identity only when SWC renamed a declaration; with the
  // same names, plain spellings are exact (and the checker's symbol tables for
  // a .ts and a .js file can differ where the trees do not).
  const renamed =
    original.declarationNames.length !== emitted.declarationNames.length ||
    original.declarationNames.some((name, index) =>
      name !== emitted.declarationNames[index]
    );
  if (render(original, renamed, true) !== render(emitted, renamed, true)) {
    return;
  }
  if (
    original.holes.length !== emitted.holes.length ||
    emitted.holes.some((count, index) => count > original.holes[index])
  ) return;
  const reasons: string[] = [];
  if (
    original.declarationNames.some((name, index) =>
      name !== emitted.declarationNames[index]
    )
  ) {
    reasons.push("swc-hygienic-rename");
  }
  if (original.holes.some((count, index) => count !== emitted.holes[index])) {
    reasons.push("swc-trailing-binding-elision");
  }
  // SWC regroups `a || (b || c)` as `a || b || c` (also `&&`, `??`): the
  // operators are associative in value and in evaluation order.
  if (
    render(original, renamed, true, false) !==
      render(emitted, renamed, true, false)
  ) {
    reasons.push("swc-logical-regroup");
  }
  // SWC may brace a lone statement under `if` or a loop (seen after `as const`
  // is stripped from an `if` test); the tree is otherwise the same.
  if (
    render(original, renamed, true, true, false) !==
      render(emitted, renamed, true, true, false)
  ) {
    reasons.push("swc-block-wrap");
  }
  // SWC folds `-(2 * x)` into `-2 * x` (also `/`): exact in IEEE arithmetic,
  // with the same evaluation order, when the left operand is a literal.
  if (
    render(original, renamed, true, true, true, false) !==
      render(emitted, renamed, true, true, true, false)
  ) {
    reasons.push("swc-negated-literal");
  }
  // Both transforms have to account for every tree difference. Do not silently
  // forgive an unidentified shape change merely because the trees canonicalize.
  return reasons.length ? reasons : undefined;
}
