/** Real-SDK integration checks for receiver mapping and mismatch detection. */
import { CheckerOracle, type CheckerTable } from "./oracle-checker.ts";
import type { CheckResult } from "./io.ts";

export function runCheckerSmoke(): {
  programs: number;
  sites: number;
  mutations: number;
} {
  const names = [
    "macro",
    "tasks",
    "documents",
    "Task",
    "Document",
    "Task.access",
    "Document.access",
    "Document.canvas",
    "Task.canvas",
    "CodeExecution",
    "CodeExecution.reviews",
    "SessionReview",
    "PropertyDefinition",
    "AgentVault",
  ];
  const table: CheckerTable = {
    receivers: Object.fromEntries(names.map((name) => [name, { members: {} }])),
    types: { Task: {}, Document: {}, SessionReview: {}, AgentRunVault: {} },
  };
  const oracle = new CheckerOracle(table);
  if (oracle.missingAmbientTypes.length) {
    throw new Error(
      `SDK ambient types missing: ${oracle.missingAmbientTypes.join(", ")}`,
    );
  }
  const cases = [
    {
      src: `export async function main({ macro }: CodeContext) {
  const task = await macro.tasks.create({ name: 'sample' });
  await task.rename('changed');
  return { data: task.id };
}`,
      sites: [{ needle: "create(", keys: ["tasks.create"] }, {
        needle: "rename(",
        keys: ["Task.rename"],
      }],
    },
    {
      src:
        `async function rename(item: Task | Document) { await item.rename('changed'); }
export async function main({ macro }: CodeContext) { return { data: null }; }`,
      sites: [{
        needle: "item.rename",
        offset: 5,
        keys: ["Task.rename", "Document.rename"],
      }],
    },
    {
      src: `export async function main({ macro, execution }: CodeContext) {
  const doc = macro.documents.byId('doc');
  const access = doc.access;
  await access.grant('user', 'view');
  const review = await execution.reviews.create({});
  return { data: null };
}`,
      sites: [
        { needle: "byId(", keys: ["documents.byId"] },
        { needle: "grant(", keys: ["Document.access.grant"] },
        { needle: "create(", keys: ["CodeExecution.reviews.create"] },
      ],
    },
    {
      src: `export async function main({ macro }: CodeContext) {
  const task = macro.tasks.byId('task');
  const canvas = task.canvas();
  await canvas.edit('draw');
  const access = task.access;
  await access.grant('user', 'view');
  return { data: null };
}`,
      sites: [
        { needle: "byId(", keys: ["tasks.byId"] },
        { needle: "canvas()", keys: ["Task.canvas"] },
        { needle: "edit(", keys: ["Task.canvas.edit"] },
        { needle: "grant(", keys: ["Task.access.grant"] },
      ],
    },
    {
      src: `export async function main({ macro }: CodeContext) {
  const task = macro.tasks.byId('task'); const text = '😀'; await task.rename(text);
  return { data: null };
}`,
      sites: [{ needle: "rename(", keys: ["Task.rename"] }],
    },
    {
      src: `export async function main({ macro }: CodeContext) {
  const task = macro.tasks.byId('task');
  const { access: permissions } = task;
  await permissions.grant('user', 'view');
  return { data: null };
}`,
      sites: [{ needle: "grant(", keys: ["Task.access.grant"] }],
    },
    {
      src:
        `async function read(property: PropertyDefinition) { return await property.displayName; }
export async function main({ macro }: CodeContext) { return { data: null }; }`,
      sites: [{
        needle: "displayName",
        keys: ["PropertyDefinition.displayName"],
      }],
    },
    {
      src: `export async function main({ macro }: CodeContext) {
  await (await macro.tasks.create({ name: 'task' })).rename('changed');
  return { data: null };
}`,
      sites: [{ needle: "rename(", keys: ["Task.rename"] }],
    },
    {
      src: `export async function main({ macro }: CodeContext) {
  await (macro.documents.byId('doc') as Task).rename('changed');
  return { data: null };
}`,
      sites: [{ needle: "rename(", keys: ["Task.rename"] }],
    },
    {
      // TypeScript can recover an overloaded call as an intersection of
      // instantiations; it maps to the class each member maps to.
      src:
        `async function fetch(vault: AgentVault & AgentRunVault, item: PasswordItem) { await vault.fetchCredential(item, 'password'); }
export async function main({ macro }: CodeContext) { return { data: null }; }`,
      sites: [{
        needle: "fetchCredential(",
        keys: ["AgentVault.fetchCredential"],
      }],
    },
  ];
  let count = 0;
  for (const [index, entry] of cases.entries()) {
    const sites = entry.sites.flatMap((site) => {
      const start = entry.src.indexOf(site.needle) +
        ("offset" in site ? site.offset ?? 0 : 0);
      if (start < 0) throw new Error(`Smoke marker missing: ${site.needle}`);
      const before = entry.src.slice(0, start).split("\n");
      const line = before.length;
      const col = [...(before.at(-1) ?? "")].length + 1;
      return site.keys.map((key) => ({ key, line, col }));
    });
    const result: CheckResult = {
      id: `checker-smoke-${index}`,
      accepted: true,
      codes: [],
      tree: null,
      analysis: {
        methods: sites.map((site) => site.key),
        module: [],
        free: [],
        sites,
      },
    };
    const program = { id: result.id, src: entry.src };
    const comparisons = oracle.check(program, result);
    if (
      comparisons.length !== entry.sites.length ||
      comparisons.some((site) => site.status !== "agree")
    ) {
      throw new Error(
        `SDK checker integration failed: ${JSON.stringify(comparisons)}`,
      );
    }
    count += comparisons.length;
    const altered: CheckResult = {
      ...result,
      analysis: {
        methods: [],
        module: [],
        free: [],
        sites: sites.map((site) => ({ ...site, key: "Wrong.receiver" })),
      },
    };
    const mutations = oracle.check(program, altered);
    if (mutations.some((site) => site.status !== "mismatch")) {
      throw new Error(
        `Checker failed to detect an altered key: ${JSON.stringify(mutations)}`,
      );
    }
  }
  return { programs: cases.length, sites: count, mutations: count };
}

if (import.meta.main) {
  console.log(
    JSON.stringify({
      oracle: "typescript-checker-smoke",
      ...runCheckerSmoke(),
    }),
  );
}
