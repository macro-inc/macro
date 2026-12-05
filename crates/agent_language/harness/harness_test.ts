import { checkReference } from "./reference.ts";
import { parseTypescript, printTree } from "./tree.ts";
import { programs, rustBatch } from "./io.ts";
import { runCheckerSmoke } from "./oracle-checker-smoke.ts";
import { classifySite, superclassesOf } from "./oracle-checker.ts";

function equal(actual: unknown, expected: unknown, context: string) {
  if (JSON.stringify(actual) !== JSON.stringify(expected)) {
    throw new Error(
      `${context}\nexpected ${JSON.stringify(expected)}\nactual ${
        JSON.stringify(actual)
      }`,
    );
  }
}
Deno.test("independent handwritten grammar expectations", async () => {
  let count = 0;
  for await (
    const input of programs([new URL("cases", import.meta.url).pathname])
  ) {
    const result = checkReference(input.src);
    equal(result.accepted, input.expected?.accepted, input.id);
    if (input.expected?.code) {
      equal(result.codes, [input.expected.code], input.id);
    }
    count++;
  }
  if (count < 100) throw new Error(`Hand corpus unexpectedly small: ${count}`);
});
Deno.test("tree preserves association, cooked literals and IEEE-754 payloads", () => {
  const { file } = parseTypescript("const x: number = (1 + 2) * 3;");
  equal(
    printTree(file),
    "(SourceFile (VariableStatement (VariableDeclarationList const (VariableDeclaration (Identifier x) (BinaryExpression (ParenthesizedExpression (BinaryExpression (NumericLiteral 3ff0000000000000) (PlusToken) (NumericLiteral 4000000000000000))) (AsteriskToken) (NumericLiteral 4008000000000000))))))",
    "tree",
  );
  const literals = printTree(
    parseTypescript('const x = "a\\n\\ud800"; const y = /a+/gi;').file,
  );
  if (
    !literals.includes('(StringLiteral "a\\n\\ud800")') ||
    !literals.includes('(RegularExpressionLiteral "/a+/gi")')
  ) throw new Error(literals);
});
Deno.test("batch protocol streams thousands through one child", async () => {
  async function* inputs() {
    for (let i = 0; i < 2000; i++) {
      yield {
        id: String(i),
        src:
          "export async function main({}: CodeContext) { return { data: 1 }; }",
      };
    }
  }
  let count = 0;
  for await (
    const { result } of rustBatch(inputs(), undefined, [
      Deno.execPath(),
      "run",
      "-A",
      "--config",
      new URL("deno.json", import.meta.url).pathname,
      new URL("scripts/stub.ts", import.meta.url).pathname,
    ])
  ) {
    equal(result.id, String(count++), "stream ordering");
    equal(result.accepted, true, "stub acceptance");
  }
  equal(count, 2000, "stream count");
});
Deno.test("checker resolves real SDK declarations and catches changed reports", () => {
  equal(
    runCheckerSmoke(),
    { programs: 10, sites: 16, mutations: 16 },
    "SDK checker",
  );
});

Deno.test("checker sites classify as agree, over-report, mismatch or unresolved", () => {
  const parents = superclassesOf({
    receivers: {
      Document: { class: "Document", extends: "PropertiedEntity", members: {} },
      Task: { class: "Task", extends: "Document", members: {} },
      Spreadsheet: { class: "Spreadsheet", extends: "Document", members: {} },
      Message: { class: "Message", extends: "FavoritableEntity", members: {} },
      "Task.access": { members: {} },
      "Document.access": { members: {} },
    },
  });
  const site = (
    rust: string[],
    checker: string[],
    context?: { unresolved?: string[]; narrowed?: string[] },
  ) => {
    const { status, explanation, missing } = classifySite(
      rust,
      checker,
      parents,
      context,
    );
    return { status, explanation, missing };
  };
  equal(
    site(["Document.content", "Task.content"], [
      "Task.content",
      "Document.content",
    ]),
    { status: "agree", missing: [] },
    "equal sets",
  );
  equal(
    site(["Document.content", "Spreadsheet.content", "Task.content"], [
      "Document.content",
    ]),
    { status: "over-report", explanation: "subclass", missing: [] },
    "subclasses of a checker class",
  );
  equal(
    site(["Document.access.grant", "Task.access.grant"], [
      "Document.access.grant",
    ]),
    { status: "over-report", explanation: "subclass", missing: [] },
    "sub-object on a subclass owner",
  );
  equal(
    site(["Document.content", "Message.content"], ["Document.content"]),
    { status: "over-report", missing: [] },
    "Message is not a Document subclass and nothing else explains it",
  );
  equal(
    site(["Document.content", "Task.title"], ["Document.content"]),
    { status: "over-report", missing: [] },
    "a subclass key with a different member",
  );
  equal(
    site(["Document.webUrl", "Message.webUrl"], ["Document.webUrl"], {
      unresolved: ["Message"],
    }),
    {
      status: "over-report",
      explanation: "unresolved-union",
      missing: [],
    },
    "member of an unresolved union constituent",
  );
  equal(
    site(["Document.content", "Message.content", "Task.content"], [
      "Document.content",
    ], { narrowed: ["Document", "Message"] }),
    { status: "over-report", explanation: "narrowing", missing: [] },
    "TypeScript narrowed the receiver",
  );
  equal(
    site(["Document.content", "Message.content"], []),
    { status: "unresolved", missing: [] },
    "TypeScript resolved no receiver: no checker key can be missing",
  );
  equal(
    site(["Task.content"], ["Document.content", "Task.content"]),
    { status: "mismatch", missing: ["Document.content"] },
    "checker key missing from the Rust set",
  );
});

Deno.test("deep malformed input remains a diagnostic instead of killing the batch", () => {
  const src = `export async function main({}: CodeContext) { return ${
    "(".repeat(4096)
  }1${")".repeat(4096)}; }`;
  equal(checkReference(src).codes, ["E-DEPTH"], "nesting limit");
});

Deno.test("runtime fake validates kinds and preserves requests on timeout", async () => {
  const { readTable, createFakeSdk } = await import("./fake-sdk.ts");
  const { runProgram } = await import("./oracle-runtime.ts");
  const table = readTable(
    JSON.parse(
      await Deno.readTextFile(
        new URL("fixtures/runtime-table.json", import.meta.url),
      ),
    ),
  );
  for (let seed = 1; seed <= 8; seed++) {
    const sdk = createFakeSdk(table, seed);
    if (await sdk.checkMembers() === 0 || sdk.checks.values === 0) {
      throw new Error("fake did not check members and values");
    }
  }
  const source =
    'export async function main({macro}: CodeContext) { const task = await macro.tasks.create({}); await task.rename("x"); return {data:1}; }';
  const result = await runProgram(source, table, 1);
  equal(result.failures, [], "runtime selfcheck");
  equal(result.timedOut, false, "finite program");
  equal(
    result.requests.sort(),
    ["Task.rename", "tasks.create"],
    "observed requests",
  );
  const loop = await runProgram(
    source.replace("return {data:1};", "while (true) {}"),
    table,
    1,
    1000,
  );
  equal(loop.timedOut, true, "infinite loop was killed");
  equal(
    loop.requests.sort(),
    ["Task.rename", "tasks.create"],
    "requests before timeout retained",
  );
});

Deno.test("pinned Deno preserves trailing binding elisions through type stripping", async () => {
  const src =
    "export function main() { const it = [1,2,3].values(); const [,] = it; return [...it]; }";
  const typed = await import(
    `data:application/typescript,${encodeURIComponent(src)}`
  );
  const javascript = await import(
    `data:text/javascript,${encodeURIComponent(src)}`
  );
  equal(typed.main(), [2, 3], "Deno TypeScript iterator advancement");
  equal(javascript.main(), [2, 3], "Deno JavaScript iterator advancement");
});

Deno.test("explained SWC rewrites preserve binding identity and property spellings", async () => {
  const { runExplainedTreeSmoke } = await import("./explain-tree-smoke.ts");
  equal(
    runExplainedTreeSmoke(),
    { checked: 22, passed: 22 },
    "rewrite classification",
  );
});
