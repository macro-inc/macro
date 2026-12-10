/** Independent SDK call-site oracle, using the TypeScript 5.9 compiler API. */
import ts from "typescript";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { type CheckResult, type Program, programs, rustBatch } from "./io.ts";

export interface CheckerTable {
  receivers: Record<
    string,
    { class?: string; extends?: string; members: Record<string, unknown> }
  >;
  types?: Record<string, unknown>;
}

/**
 * Why a Rust key the checker did not name is still sound:
 * - `subclass`: the analyzer lists every subclass of a declared class (Q7/N11);
 *   the receiver is a transitive table subclass of a checker receiver.
 * - `unresolved-union`: the receiver is (a subclass of) a union constituent the
 *   checker could not resolve the member on.
 * - `narrowing`: TypeScript narrowed the receiver by control flow, which the
 *   analyzer does not do (Q8); the receiver is in its declared type.
 */
export type Explanation = "subclass" | "unresolved-union" | "narrowing";
const explanationOrder: Explanation[] = [
  "subclass",
  "unresolved-union",
  "narrowing",
];

/**
 * `unresolved`: the checker named no key because TypeScript could not resolve
 * the receiver (typically after an upstream type error). No checker key can be
 * missing from Rust's set, so it cannot show a soundness failure.
 */
export type SiteStatus = "agree" | "over-report" | "mismatch" | "unresolved";

export interface SiteContext {
  /** Table receivers at the site whose member the checker could not resolve. */
  unresolved?: string[];
  /** Table receivers in the receiver's un-narrowed type that have the member. */
  narrowed?: string[];
}

export interface SiteClassification {
  status: SiteStatus;
  /** Set on an over-report whose every extra key is explained. */
  explanation?: Explanation;
  /** Rust keys the checker did not name, with their explanation if any. */
  extra: { key: string; explanation?: Explanation }[];
  /** Checker keys missing from the Rust set: soundness failures. */
  missing: string[];
}

export interface SiteComparison extends SiteClassification {
  id: string;
  line: number;
  col: number;
  rust: string[];
  checker: string[];
  /** Why the checker resolved the site only partially, if it did. */
  reason?: string;
  /**
   * No single member access starts at the reported location: the Rust site
   * itself is misplaced. Counted apart from `unresolved`, and fails the run.
   */
  unlocated?: true;
  declarations: string[];
}

/** Class -> parent class, from the table's `class`/`extends` entries. */
export function superclassesOf(table: CheckerTable): Map<string, string> {
  const parents = new Map<string, string>();
  for (const receiver of Object.values(table.receivers)) {
    if (receiver.class && receiver.extends) {
      parents.set(receiver.class, receiver.extends);
    }
  }
  return parents;
}

function splitKey(key: string): { receiver: string; member: string } {
  const dot = key.lastIndexOf(".");
  return { receiver: key.slice(0, dot), member: key.slice(dot + 1) };
}

function isStrictSubclass(
  child: string,
  ancestor: string,
  parents: ReadonlyMap<string, string>,
): boolean {
  const seen = new Set<string>([child]);
  for (
    let current = parents.get(child);
    current !== undefined && !seen.has(current);
    current = parents.get(current)
  ) {
    if (current === ancestor) return true;
    seen.add(current);
  }
  return false;
}

/** `receiver` is `base` or the same path on a transitive subclass of its owner. */
function covers(
  receiver: string,
  base: string,
  parents: ReadonlyMap<string, string>,
): boolean {
  if (receiver === base) return true;
  const [head = "", ...rest] = receiver.split(".");
  const [baseHead = "", ...baseRest] = base.split(".");
  return rest.join(".") === baseRest.join(".") &&
    isStrictSubclass(head, baseHead, parents);
}

/** Classify one site by comparing the Rust key set with the checker's. */
export function classifySite(
  rust: readonly string[],
  checker: readonly string[],
  parents: ReadonlyMap<string, string>,
  context: SiteContext = {},
): SiteClassification {
  if (!checker.length && rust.length) {
    return { status: "unresolved", extra: [], missing: [] };
  }
  const rustSet = new Set(rust);
  const checkerSet = new Set(checker);
  const missing = sorted(checker.filter((key) => !rustSet.has(key)));
  const extra = sorted(rust.filter((key) => !checkerSet.has(key))).map(
    (key) => {
      const { receiver, member } = splitKey(key);
      const explanation = explanationOrder.find((kind) => {
        if (kind === "subclass") {
          return checker.some((known) => {
            const base = splitKey(known);
            return base.member === member &&
              covers(receiver, base.receiver, parents);
          });
        }
        const bases = kind === "unresolved-union"
          ? context.unresolved
          : context.narrowed;
        return (bases ?? []).some((base) => covers(receiver, base, parents));
      });
      return explanation ? { key, explanation } : { key };
    },
  );
  if (missing.length) return { status: "mismatch", extra, missing };
  if (!extra.length) return { status: "agree", extra, missing };
  if (extra.some((entry) => !entry.explanation)) {
    return { status: "over-report", extra, missing };
  }
  const explanation = explanationOrder.findLast((kind) =>
    extra.some((entry) => entry.explanation === kind)
  );
  return { status: "over-report", explanation, extra, missing };
}

interface TypeExport {
  path: string;
  name: string;
}

const defaultSdk = fileURLToPath(
  new URL("../../../../../packages/sdk/src/", import.meta.url),
);
const options: ts.CompilerOptions = {
  target: ts.ScriptTarget.ESNext,
  module: ts.ModuleKind.ESNext,
  moduleResolution: ts.ModuleResolutionKind.Bundler,
  strict: true,
  noEmit: true,
  skipLibCheck: true,
  allowImportingTsExtensions: true,
  types: [],
  lib: ["lib.esnext.d.ts", "lib.dom.d.ts", "lib.dom.iterable.d.ts"],
};

function constituents(type: ts.Type): ts.Type[] {
  return type.isUnion() ? type.types.flatMap(constituents) : [type];
}

/**
 * An intersection's members. A receiver typed `A<X> & A<Y>` maps to the table
 * receivers its members map to; mapping goes by class symbol, so type
 * arguments are ignored.
 */
function intersectionMembers(type: ts.Type): ts.Type[] {
  return type.isIntersection()
    ? type.types.flatMap(intersectionMembers)
    : [type];
}

function useful(type: ts.Type): boolean {
  return !(type.flags &
    (ts.TypeFlags.Null | ts.TypeFlags.Undefined | ts.TypeFlags.Never));
}

function unwrap(expression: ts.Expression): ts.Expression {
  while (
    ts.isParenthesizedExpression(expression) ||
    ts.isNonNullExpression(expression)
  ) {
    expression = expression.expression;
  }
  return expression;
}

function sorted(values: Iterable<string>): string[] {
  return [...new Set(values)].sort();
}

function declarationLocation(node: ts.Node): string {
  const source = node.getSourceFile();
  const { line, character } = source.getLineAndCharacterOfPosition(
    node.getStart(source),
  );
  return `${source.fileName}:${line + 1}:${character + 1}`;
}

/**
 * The table supplies names only. No table kinds or reported keys are used to
 * infer the receiver or the called member; those come from SDK declarations.
 */
export class CheckerOracle {
  private readonly host: ts.CompilerHost;
  private readonly sdk: string;
  private readonly sourcePath: string;
  private readonly ambientPath: string;
  private readonly virtual = new Map<string, string>();
  private readonly sourceTypes: string;
  private previous: ts.Program;
  private readonly parents: Map<string, string>;
  readonly missingAmbientTypes: string[] = [];
  /** TypeScript diagnostics for the program last passed to `check`. */
  typeErrors: string[] = [];

  constructor(private readonly table: CheckerTable, sdk = defaultSdk) {
    this.sdk = resolve(sdk);
    this.parents = superclassesOf(table);
    this.sourcePath = resolve(this.sdk, "__agent_language_oracle__.ts");
    this.ambientPath = resolve(this.sdk, "__agent_language_context__.d.ts");
    this.host = ts.createCompilerHost(options, true);
    const readFile = this.host.readFile.bind(this.host);
    const fileExists = this.host.fileExists.bind(this.host);
    const getSourceFile = this.host.getSourceFile.bind(this.host);
    const cache = new Map<string, ts.SourceFile>();
    this.host.fileExists = (path) => this.virtual.has(path) || fileExists(path);
    this.host.readFile = (path) => this.virtual.get(path) ?? readFile(path);
    this.host.getSourceFile = (
      path,
      languageVersion,
      onError,
      shouldCreateNew,
    ) => {
      const text = this.virtual.get(path);
      if (text !== undefined) {
        return ts.createSourceFile(path, text, languageVersion, true);
      }
      const cached = cache.get(path);
      if (cached) return cached;
      const source = getSourceFile(
        path,
        languageVersion,
        onError,
        shouldCreateNew,
      );
      if (source) cache.set(path, source);
      return source;
    };
    const entry = resolve(this.sdk, "macro.ts");
    this.previous = ts.createProgram([entry], options, this.host);
    const checker = this.previous.getTypeChecker();
    const exports = new Map<string, TypeExport>();
    const classes = new Set<string>();
    for (const source of this.previous.getSourceFiles()) {
      if (!source.fileName.startsWith(`${this.sdk}/`)) continue;
      for (const statement of source.statements) {
        if (
          (ts.isClassDeclaration(statement) ||
            ts.isInterfaceDeclaration(statement) ||
            ts.isTypeAliasDeclaration(statement)) &&
          statement.name &&
          statement.modifiers?.some((m) =>
            m.kind === ts.SyntaxKind.ExportKeyword
          )
        ) {
          exports.set(statement.name.text, {
            path: source.fileName,
            name: statement.name.text,
          });
          if (ts.isClassDeclaration(statement)) {
            classes.add(statement.name.text);
          }
        }
      }
    }
    const root = this.previous.getSourceFile(entry);
    const rootSymbol = root && checker.getSymbolAtLocation(root);
    if (!rootSymbol) throw new Error(`Cannot load SDK module ${entry}`);
    for (const symbol of checker.getExportsOfModule(rootSymbol)) {
      exports.set(symbol.name, { path: entry, name: symbol.name });
    }
    const names = sorted([
      ...classes,
      ...Object.keys(table.types ?? {}),
      "Macro",
      "AgentSession",
      "CodeExecution",
    ]);
    const ambient: string[] = [];
    for (const name of names) {
      if (!/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(name)) continue;
      const entry = exports.get(name);
      if (!entry) {
        this.missingAmbientTypes.push(name);
        continue;
      }
      ambient.push(
        `export type ${name} = import(${
          JSON.stringify(entry.path)
        }).${entry.name};`,
      );
    }
    // module is intentionally unrestricted in the language contract, not a type
    // escape used by this oracle. SDK receivers are always real imported types.
    ambient.push(
      "export interface CodeContext { macro: Macro; session: AgentSession; execution: CodeExecution; module: any; }",
    );
    this.virtual.set(this.ambientPath, ambient.join("\n"));
    // Keep SDK names module-local: Document also exists in the DOM library.
    // Appending aliases preserves every original source coordinate.
    this.sourceTypes = [
      ...names.filter((name) => exports.has(name)),
      "CodeContext",
    ]
      .map((name) =>
        `type ${name} = import(${JSON.stringify(this.ambientPath)}).${name};`
      ).join("\n");
  }

  check(program: Program, result: CheckResult): SiteComparison[] {
    this.typeErrors = [];
    if (!result.accepted || !result.analysis) return [];
    this.virtual.set(this.sourcePath, program.src + "\n" + this.sourceTypes);
    this.previous = ts.createProgram({
      rootNames: [this.sourcePath, this.ambientPath],
      options,
      host: this.host,
      oldProgram: this.previous,
    });
    const source = this.previous.getSourceFile(this.sourcePath);
    const ambient = this.previous.getSourceFile(this.ambientPath);
    if (!source || !ambient) {
      throw new Error("Virtual checker sources are missing");
    }
    const checker = this.previous.getTypeChecker();
    this.typeErrors = [
      ...this.previous.getSyntacticDiagnostics(source),
      ...this.previous.getSemanticDiagnostics(source),
    ].map((diagnostic) => {
      const point = diagnostic.start === undefined
        ? undefined
        : source.getLineAndCharacterOfPosition(diagnostic.start);
      const where = point ? `${point.line + 1}:${point.character + 1} ` : "";
      return `${where}TS${diagnostic.code} ${
        ts.flattenDiagnosticMessageText(diagnostic.messageText, " ")
      }`;
    });
    const aliases = new Map<string, ts.Type>();
    for (const statement of ambient.statements) {
      if (!ts.isTypeAliasDeclaration(statement)) continue;
      aliases.set(
        statement.name.text,
        checker.getTypeFromTypeNode(statement.type),
      );
    }
    const receiverTypes = new Map<string, ts.Type>();
    for (const [name, receiver] of Object.entries(this.table.receivers)) {
      let type = receiver.class
        ? aliases.get(receiver.class)
        : aliases.get(name);
      if (!type) {
        const path = name.split(".");
        const first = path[0];
        type = first && /^[A-Z]/.test(first)
          ? aliases.get(first)
          : aliases.get("Macro");
        const steps = first && /^[A-Z]/.test(first) ? path.slice(1) : path;
        if (name === "macro") steps.length = 0;
        for (const member of steps) {
          if (!type) break;
          const property = checker.getPropertyOfType(type, member);
          if (!property) {
            type = undefined;
            break;
          }
          type = checker.getTypeOfSymbolAtLocation(
            property,
            property.valueDeclaration ?? source,
          );
          const signature = type.getCallSignatures()[0];
          if (signature) type = checker.getReturnTypeOfSignature(signature);
        }
      }
      if (type && !(type.flags & (ts.TypeFlags.Any | ts.TypeFlags.Unknown))) {
        receiverTypes.set(name, type);
      }
    }

    const namesForType = (type: ts.Type): string[] => {
      if (type.isIntersection()) {
        return sorted(intersectionMembers(type).flatMap(namesForType));
      }
      const symbol = type.getSymbol();
      if (!symbol) return [];
      const names: string[] = [];
      for (const [name, receiverType] of receiverTypes) {
        if (receiverType.getSymbol() === symbol) names.push(name);
      }
      // A concrete class remains the receiver even if its method was inherited.
      const concrete = names.filter((name) =>
        !name.includes(".") &&
        (this.table.receivers[name]?.class === symbol.name ||
          name === symbol.name)
      );
      return concrete.length ? concrete : names;
    };

    const receiverNames = (
      expression: ts.Expression,
      seen = new Set<ts.Node>(),
    ): string[] => {
      expression = unwrap(expression);
      if (seen.has(expression)) return [];
      seen = new Set(seen).add(expression);
      let access: ts.PropertyAccessExpression | undefined;
      if (ts.isPropertyAccessExpression(expression)) access = expression;
      if (
        ts.isCallExpression(expression) &&
        ts.isPropertyAccessExpression(expression.expression)
      ) {
        access = expression.expression;
      }
      if (access) {
        const member = access.name.text;
        const paths = receiverNames(access.expression, seen).map((owner) =>
          owner === "macro" ? member : `${owner}.${member}`
        ).filter((name) => receiverTypes.has(name));
        if (paths.length) return sorted(paths);
      }
      const type = checker.getTypeAtLocation(expression);
      const inferred = sorted(
        constituents(type).filter(useful).flatMap(namesForType),
      );
      if (
        inferred.length === 1 || inferred.every((name) => !name.includes("."))
      ) return inferred;
      if (ts.isAwaitExpression(expression)) {
        const origin = receiverNames(expression.expression, seen);
        if (origin.length) return origin;
      }
      // Shared sub-object classes such as EntityAccess need the owner's path.
      // Follow local aliases to their initializers without reading table kinds.
      if (ts.isIdentifier(expression)) {
        const symbol = checker.getSymbolAtLocation(expression);
        for (const declaration of symbol?.declarations ?? []) {
          if (
            ts.isVariableDeclaration(declaration) && declaration.initializer
          ) {
            const origin = receiverNames(declaration.initializer, seen);
            if (origin.length) return origin;
          }
          if (
            ts.isBindingElement(declaration) &&
            ts.isObjectBindingPattern(declaration.parent)
          ) {
            const binding = declaration.parent.parent;
            const member = declaration.propertyName ?? declaration.name;
            if (
              ts.isVariableDeclaration(binding) && binding.initializer &&
              (ts.isIdentifier(member) || ts.isStringLiteral(member))
            ) {
              const paths = receiverNames(binding.initializer, seen).map((
                owner,
              ) => owner === "macro" ? member.text : `${owner}.${member.text}`)
                .filter((name) => receiverTypes.has(name));
              if (paths.length) return sorted(paths);
            }
          }
        }
      }
      return [];
    };

    // The receiver's type before control-flow narrowing (Q8: the analyzer
    // does not narrow): identifiers by declared type, then member types.
    const declaredTypes = (expression: ts.Expression): ts.Type[] => {
      expression = unwrap(expression);
      if (ts.isIdentifier(expression)) {
        const symbol = checker.getSymbolAtLocation(expression);
        if (symbol) return constituents(checker.getTypeOfSymbol(symbol));
      }
      if (ts.isPropertyAccessExpression(expression)) {
        const member = expression.name.text;
        return declaredTypes(expression.expression).flatMap((owner) => {
          const property = checker.getPropertyOfType(owner, member);
          return property
            ? constituents(checker.getTypeOfSymbol(property))
            : [];
        });
      }
      return constituents(checker.getTypeAtLocation(expression));
    };

    const accesses: ts.PropertyAccessExpression[] = [];
    const visit = (node: ts.Node): void => {
      if (ts.isPropertyAccessExpression(node)) accesses.push(node);
      ts.forEachChild(node, visit);
    };
    visit(source);
    const grouped = new Map<
      string,
      { line: number; col: number; keys: string[] }
    >();
    for (const site of result.analysis.sites) {
      const location = `${site.line}:${site.col}`;
      const group: { line: number; col: number; keys: string[] } =
        grouped.get(location) ?? { line: site.line, col: site.col, keys: [] };
      group.keys.push(site.key);
      grouped.set(location, group);
    }
    const position = (node: ts.Node): string => {
      const point = source.getLineAndCharacterOfPosition(node.getStart(source));
      const start = source.getPositionOfLineAndCharacter(point.line, 0);
      // Rust columns count Unicode scalar values; TypeScript offsets use UTF-16.
      const col = [...source.text.slice(start, node.getStart(source))].length +
        1;
      return `${point.line + 1}:${col}`;
    };
    const comparisons: SiteComparison[] = [];
    for (const [location, site] of grouped) {
      const rust = sorted(site.keys);
      const matching = accesses.filter((node) =>
        position(node.name) === location
      );
      if (matching.length !== 1) {
        comparisons.push({
          id: program.id,
          line: site.line,
          col: site.col,
          rust,
          checker: [],
          ...classifySite(rust, [], this.parents),
          unlocated: true,
          reason:
            `Location identifies ${matching.length} SDK member accesses; use the member identifier's start`,
          declarations: [],
        });
        continue;
      }
      const access = matching[0];
      if (!access) throw new Error("Missing matched access");
      const receivers = receiverNames(access.expression);
      const keys = new Set<string>();
      const declarations = new Set<string>();
      const missing: string[] = [];
      const unresolved: string[] = [];
      const receiverUnion = constituents(
        checker.getTypeAtLocation(access.expression),
      ).filter(useful);
      for (const receiver of receivers) {
        const type = receiverTypes.get(receiver);
        if (!type) continue;
        const property = checker.getPropertyOfType(type, access.name.text);
        if (!property) {
          missing.push(
            `${receiver}.${access.name.text} has no SDK declaration`,
          );
          unresolved.push(receiver);
          continue;
        }
        const memberType = checker.getTypeOfSymbolAtLocation(property, access);
        const called = ts.isCallExpression(access.parent) &&
          access.parent.expression === access;
        const signatures = memberType.getCallSignatures();
        if (called && !signatures.length) {
          missing.push(`${receiver}.${access.name.text} has no call signature`);
          unresolved.push(receiver);
          continue;
        }
        const memberDeclarations = called
          ? signatures.map((signature) => signature.getDeclaration()).filter((
            node,
          ) => node !== undefined)
          : property.declarations ?? [];
        if (!memberDeclarations.length) {
          missing.push(
            `${receiver}.${access.name.text} has no signature declaration`,
          );
          continue;
        }
        for (const declaration of memberDeclarations) {
          declarations.add(declarationLocation(declaration));
        }
        keys.add(`${receiver}.${access.name.text}`);
      }
      if (
        ts.isCallExpression(access.parent) &&
        access.parent.expression === access
      ) {
        const resolved = checker.getResolvedSignature(access.parent)
          ?.getDeclaration();
        if (resolved) declarations.add(declarationLocation(resolved));
        else missing.push("TypeScript could not resolve the call signature");
      }
      if (!receivers.length) {
        missing.push(
          "Static receiver type cannot be mapped to a table receiver",
        );
      }
      for (const constituent of receiverUnion) {
        if (
          !(constituent.flags & (ts.TypeFlags.Any | ts.TypeFlags.Unknown)) &&
          !receivers.some((receiver) => {
            const mapped = receiverTypes.get(receiver);
            return mapped &&
              intersectionMembers(constituent).some((member) =>
                mapped === member ||
                (mapped.getSymbol() !== undefined &&
                  mapped.getSymbol() === member.getSymbol())
              );
          })
        ) {
          missing.push(
            `Unmapped receiver constituent: ${
              checker.typeToString(constituent)
            }`,
          );
          for (const member of intersectionMembers(constituent)) {
            const name = member.getSymbol()?.name;
            if (name) unresolved.push(name);
          }
        }
      }
      if (
        receiverUnion.some((type) =>
          type.flags & (ts.TypeFlags.Any | ts.TypeFlags.Unknown)
        )
      ) {
        missing.push("Receiver has an unresolved any/unknown constituent");
      }
      const narrowed = sorted(
        declaredTypes(access.expression).filter(useful).flatMap(namesForType),
      ).filter((name) => {
        const type = receiverTypes.get(name);
        return type && checker.getPropertyOfType(type, access.name.text);
      });
      const checkerKeys = sorted(keys);
      comparisons.push({
        id: program.id,
        line: site.line,
        col: site.col,
        rust,
        checker: checkerKeys,
        ...classifySite(rust, checkerKeys, this.parents, {
          unresolved: sorted(unresolved),
          narrowed,
        }),
        ...(missing.length ? { reason: missing.join("; ") } : {}),
        declarations: sorted(declarations),
      });
    }
    return comparisons;
  }
}

async function main(): Promise<void> {
  let tablePath: string | undefined;
  let sdk = defaultSdk;
  let output = fileURLToPath(new URL(".triage/checker/", import.meta.url));
  let command: string[] | undefined;
  const paths: string[] = [];
  for (let i = 0; i < Deno.args.length; i++) {
    const arg = Deno.args[i];
    if (arg === "--table") tablePath = Deno.args[++i];
    else if (arg === "--sdk") sdk = Deno.args[++i] ?? "";
    else if (arg === "--out") output = Deno.args[++i] ?? "";
    else if (arg === "--command") {
      const parsed: unknown = JSON.parse(Deno.args[++i] ?? "null");
      if (
        !Array.isArray(parsed) ||
        !parsed.every((part): part is string => typeof part === "string")
      ) {
        throw new Error("--command must be a JSON array of command arguments");
      }
      command = parsed;
    } else if (arg?.startsWith("--")) throw new Error(`Unknown option ${arg}`);
    else if (arg) paths.push(arg);
  }
  if (!tablePath || !paths.length) {
    throw new Error(
      "Usage: oracle-checker.ts --table T.json [--sdk packages/sdk/src] [--out DIR] [--command '[...]'] INPUT...",
    );
  }
  const table: CheckerTable = JSON.parse(await Deno.readTextFile(tablePath));
  const oracle = new CheckerOracle(table, sdk);
  if (oracle.missingAmbientTypes.length) {
    console.error(
      JSON.stringify({ missingAmbientTypes: oracle.missingAmbientTypes }),
    );
  }
  const counts = {
    programs: 0,
    accepted: 0,
    rejected: 0,
    typeErrorPrograms: 0,
    sites: 0,
    agree: 0,
    overReport: 0,
    explainedBySubclass: 0,
    explainedByUnresolvedUnion: 0,
    explainedByNarrowing: 0,
    unexplainedOverReport: 0,
    unresolved: 0,
    unlocated: 0,
    mismatch: 0,
    partiallyResolved: 0,
  };
  // Over-reported keys, by their own explanation (a site counts once above,
  // under the weakest explanation any of its keys needed).
  const extraKeys = {
    subclass: 0,
    unresolvedUnion: 0,
    narrowing: 0,
    unexplained: 0,
  };
  const keyBucket: Record<Explanation, keyof typeof extraKeys> = {
    "subclass": "subclass",
    "unresolved-union": "unresolvedUnion",
    "narrowing": "narrowing",
  };
  const byExplanation: Record<Explanation, keyof typeof counts> = {
    "subclass": "explainedBySubclass",
    "unresolved-union": "explainedByUnresolvedUnion",
    "narrowing": "explainedByNarrowing",
  };
  for await (
    const { program, result } of rustBatch(programs(paths), tablePath, command)
  ) {
    counts.programs++;
    if (!result.accepted) {
      counts.rejected++;
      continue;
    }
    counts.accepted++;
    if (!result.analysis) {
      throw new Error(
        `Accepted program ${program.id} has no analysis; pass --table to the CLI`,
      );
    }
    const comparisons = oracle.check(program, result);
    if (oracle.typeErrors.length) {
      counts.typeErrorPrograms++;
      console.log(
        JSON.stringify({ id: program.id, typeErrors: oracle.typeErrors }),
      );
    }
    for (const comparison of comparisons) {
      counts.sites++;
      if (comparison.reason) counts.partiallyResolved++;
      for (const { explanation } of comparison.extra) {
        extraKeys[explanation ? keyBucket[explanation] : "unexplained"]++;
      }
      if (comparison.status === "agree") {
        counts.agree++;
        continue;
      }
      if (comparison.unlocated) counts.unlocated++;
      else if (comparison.status === "unresolved") counts.unresolved++;
      else if (comparison.status === "mismatch") counts.mismatch++;
      else {
        counts.overReport++;
        if (comparison.explanation) {
          counts[byExplanation[comparison.explanation]]++;
        } else counts.unexplainedOverReport++;
      }
      console.log(JSON.stringify(comparison));
      await Deno.mkdir(output, { recursive: true });
      const path = resolve(
        output,
        `${counts.programs}-${comparison.line}-${comparison.col}.json`,
      );
      await Deno.writeTextFile(
        path,
        JSON.stringify({ ...comparison, src: program.src }, null, 2) + "\n",
      );
    }
  }
  console.log(
    JSON.stringify({ oracle: "typescript-checker", ...counts, extraKeys }),
  );
  if (counts.mismatch || counts.unexplainedOverReport || counts.unlocated) {
    Deno.exitCode = 1;
  }
}

if (import.meta.main) await main();
