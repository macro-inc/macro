import ts from "typescript";
import { createFakeSdk, readTable, type Table } from "./fake-sdk.ts";
import {
  type CheckResult,
  lines,
  type Program,
  programs,
  rustBatch,
} from "./io.ts";

export interface RuntimeRun {
  seed: number;
  requests: string[];
  checks: number;
  thrown?: string;
  timedOut: boolean;
  failures: string[];
}

let fakeSource: Promise<string> | undefined;

function compiledFake(): Promise<string> {
  fakeSource ??= Deno.readTextFile(new URL("./fake-sdk.ts", import.meta.url))
    .then((source) =>
      ts.transpileModule(source, {
        compilerOptions: {
          target: ts.ScriptTarget.ES2022,
          module: ts.ModuleKind.ESNext,
        },
      }).outputText
    );
  return fakeSource;
}

/** One fresh permission-denied Deno process per seed, with a killable deadline. */
export async function runProgram(
  source: string,
  table: Table,
  seed: number,
  timeoutMs = 2000,
): Promise<RuntimeRun> {
  // Deno itself strips the original program's types, as the production runtime
  // does. TypeScript's compiler is used only to package the trusted fake helper.
  const programUrl = `data:application/typescript;charset=utf-8,${
    encodeURIComponent(source)
  }`;
  const childSource = `${await compiledFake()}
const output = console.log.bind(console);
const send = (message) => output(JSON.stringify(message));
const sendFailure = (error) => send({ type: "failure", message: String(error) });
try {
  // Assert the permission boundary before importing the corpus program.
  for (const name of ["read", "write", "net", "env", "run", "ffi", "sys"]) {
    const permission = await Deno.permissions.query({ name });
    if (permission.state !== "denied") throw new Error("child permission not denied: " + name);
  }
  const sdk = createFakeSdk(${JSON.stringify(table)}, ${seed >>> 0},
    (key) => send({ type: "request", key }), sendFailure);
  // Keep corpus console output out of the parent's machine-readable report.
  for (const name of ["log", "info", "warn", "error", "debug", "trace", "table"]) {
    console[name] = () => {};
  }
  let thrown;
  try {
    const program = await import(${JSON.stringify(programUrl)});
    if (typeof program.main !== "function") throw new Error("program has no main function");
    await program.main(sdk.context);
  } catch (error) {
    thrown = String(error);
  }
  // A message task runs after outstanding promise microtasks, including helpers
  // the program started without awaiting. A microtask loop hits the outer deadline.
  const completion = new MessageChannel();
  completion.port1.onmessage = () => {
    send({ type: "done", thrown, checks: sdk.checks.values });
    completion.port1.close();
    completion.port2.close();
    Deno.exit(0);
  };
  completion.port2.postMessage(null);
} catch (error) {
  sendFailure(error);
  send({ type: "done", checks: 0 });
  Deno.exit(1);
}
`;
  // Deno 2.9.6 Worker.terminate() does not stop a synchronous infinite loop.
  // An OS process is necessary here: SIGKILL actually reclaims that CPU and memory.
  const child = new Deno.Command(Deno.execPath(), {
    args: [
      "run",
      "--quiet",
      "--no-prompt",
      "--no-config",
      "--no-remote",
      "--no-npm",
      "--deny-read",
      "--deny-write",
      "--deny-net",
      "--deny-env",
      "--deny-run",
      "--deny-ffi",
      "--deny-sys",
      "--deny-import",
      "-",
    ],
    stdin: "piped",
    stdout: "piped",
    stderr: "piped",
  }).spawn();
  const result: RuntimeRun = {
    seed,
    requests: [],
    checks: 0,
    timedOut: false,
    failures: [],
  };
  const keys = new Set<string>();
  let completed = false;
  let stderr = "";
  const timer = setTimeout(() => {
    result.timedOut = true;
    try {
      child.kill("SIGKILL");
    } catch { /* Process already exited. */ }
  }, timeoutMs);
  try {
    const writer = child.stdin.getWriter();
    const write = (async () => {
      try {
        await writer.write(new TextEncoder().encode(childSource));
        await writer.close();
      } catch (error) {
        if (!result.timedOut) {
          result.failures.push(`child input: ${String(error)}`);
        }
      } finally {
        writer.releaseLock();
      }
    })();
    const stdout = (async () => {
      for await (const line of lines(child.stdout)) {
        let message: unknown;
        try {
          message = JSON.parse(line);
        } catch {
          result.failures.push(
            `unexpected child output: ${line.slice(0, 300)}`,
          );
          continue;
        }
        if (typeof message !== "object" || message === null) continue;
        if (
          "type" in message && message.type === "request" && "key" in message &&
          typeof message.key === "string"
        ) {
          keys.add(message.key);
        } else if (
          "type" in message && message.type === "failure" &&
          "message" in message && typeof message.message === "string"
        ) {
          result.failures.push(message.message);
        } else if ("type" in message && message.type === "done") {
          completed = true;
          if ("checks" in message && typeof message.checks === "number") {
            result.checks = message.checks;
          }
          if ("thrown" in message && typeof message.thrown === "string") {
            result.thrown = message.thrown;
          }
        }
      }
    })();
    const errors = (async () => {
      for await (const line of lines(child.stderr)) {
        if (stderr.length < 4000) {
          stderr += line.slice(0, 4000 - stderr.length) + "\n";
        }
      }
    })();
    const [status] = await Promise.all([child.status, stdout, errors, write]);
    if (!result.timedOut && (!completed || !status.success)) {
      result.failures.push(
        `child exited ${status.code} without successful completion: ${stderr}`,
      );
    }
  } finally {
    clearTimeout(timer);
  }
  result.requests = [...keys].sort();
  return result;
}

async function* savedResults(
  inputs: AsyncIterable<Program>,
  path: string,
): AsyncGenerator<{ program: Program; result: CheckResult }> {
  const file = await Deno.open(path);
  const lines = file.readable.pipeThrough(new TextDecoderStream());
  const reader = lines.getReader();
  let pending = "";
  let ended = false;
  async function nextLine(): Promise<string | undefined> {
    while (true) {
      const newline = pending.indexOf("\n");
      if (newline >= 0) {
        const line = pending.slice(0, newline).trim();
        pending = pending.slice(newline + 1);
        if (line) return line;
      } else if (ended) {
        const line = pending.trim();
        pending = "";
        return line || undefined;
      } else {
        const chunk = await reader.read();
        ended = chunk.done;
        pending += chunk.value ?? "";
      }
    }
  }
  try {
    for await (const program of inputs) {
      const line = await nextLine();
      if (!line) throw new Error(`missing saved result for ${program.id}`);
      const result: CheckResult = JSON.parse(line);
      if (result.id !== program.id || typeof result.accepted !== "boolean") {
        throw new Error(
          `saved results must match input order: expected ${program.id}, got ${result.id}`,
        );
      }
      yield { program, result };
    }
    if (await nextLine()) {
      throw new Error("saved result file has more entries than program input");
    }
  } finally {
    await reader.cancel();
    reader.releaseLock();
  }
}

async function main(): Promise<void> {
  const paths: string[] = [];
  let tablePath: string | undefined;
  let resultsPath: string | undefined;
  let command: string[] | undefined;
  let runs = 16;
  let seed = 1;
  let timeoutMs = 2000;
  let out = new URL(".triage/runtime/", import.meta.url).pathname;
  let selfCheckOnly = false;
  const args = [...Deno.args];
  while (args.length) {
    const arg = args.shift();
    const value = () => {
      const next = args.shift();
      if (next === undefined) throw new Error(`${arg} requires a value`);
      return next;
    };
    switch (arg) {
      case "--table":
        tablePath = value();
        break;
      case "--results":
        resultsPath = value();
        break;
      case "--runs":
        runs = Number(value());
        break;
      case "--seed":
        seed = Number(value());
        break;
      case "--timeout-ms":
        timeoutMs = Number(value());
        break;
      case "--out":
        out = value();
        break;
      case "--self-check":
        selfCheckOnly = true;
        break;
      case "--command": {
        const parsed: unknown = JSON.parse(value());
        if (
          !Array.isArray(parsed) || !parsed.every((item) =>
            typeof item === "string"
          ) || !parsed.length
        ) {
          throw new Error("--command requires a nonempty JSON string array");
        }
        command = parsed;
        break;
      }
      case "--help":
        console.log(
          "oracle-runtime.ts --table T.json [--runs 16] [--seed 1] [--timeout-ms 2000] [--results reports.jsonl | --command '[argv...]'] [--self-check] [--out DIR] INPUT...",
        );
        return;
      default:
        if (!arg || arg.startsWith("--")) {
          throw new Error(`unknown option ${arg}`);
        }
        paths.push(arg);
    }
  }
  if (!tablePath) throw new Error("--table is required");
  for (const [name, value] of [["runs", runs], ["timeout-ms", timeoutMs]]) {
    if (
      typeof value !== "number" || !Number.isSafeInteger(value) || value < 1
    ) throw new Error(`invalid --${name}`);
  }
  if (!Number.isSafeInteger(seed) || seed < 0 || seed > 0xffffffff) {
    throw new Error("--seed must be uint32");
  }
  if (!paths.length && !selfCheckOnly) {
    throw new Error("at least one corpus path is required");
  }
  const table = readTable(JSON.parse(await Deno.readTextFile(tablePath)));
  const stats = {
    programs: 0,
    accepted: 0,
    rejected: 0,
    runs: 0,
    thrown: 0,
    timeouts: 0,
    requestKeysObserved: 0,
    soundnessBugs: 0,
    selfCheckFailures: 0,
    memberSelfChecks: 0,
    valueSelfChecks: 0,
    deno: Deno.version.deno,
  };
  // Exhaust the table's member census before testing analyzer programs. This
  // verifies the fake, not whether the generated table describes the real SDK.
  for (let iteration = 0; iteration < runs; iteration++) {
    const fake = createFakeSdk(table, (seed + iteration) >>> 0);
    stats.memberSelfChecks += await fake.checkMembers();
    stats.valueSelfChecks += fake.checks.values;
  }
  if (!selfCheckOnly) {
    const inputs = programs(paths);
    const reports = resultsPath
      ? savedResults(inputs, resultsPath)
      : rustBatch(inputs, tablePath, command);
    for await (const { program, result } of reports) {
      stats.programs++;
      if (!result.accepted) {
        stats.rejected++;
        continue;
      }
      if (!result.analysis) {
        throw new Error(
          `${program.id}: accepted result has no analysis; pass --table to the CLI`,
        );
      }
      stats.accepted++;
      const allowed = new Set(result.analysis.methods);
      for (let iteration = 0; iteration < runs; iteration++) {
        const run = await runProgram(
          program.src,
          table,
          (seed + iteration) >>> 0,
          timeoutMs,
        );
        stats.runs++;
        stats.valueSelfChecks += run.checks;
        stats.requestKeysObserved += run.requests.length;
        stats.thrown += Number(run.thrown !== undefined);
        stats.timeouts += Number(run.timedOut);
        const missing = run.requests.filter((key) => !allowed.has(key));
        stats.soundnessBugs += missing.length;
        stats.selfCheckFailures += run.failures.length;
        if (missing.length || run.failures.length || run.timedOut) {
          await Deno.mkdir(out, { recursive: true });
          const name = `${
            stats.programs.toString().padStart(6, "0")
          }-${run.seed}`;
          await Deno.writeTextFile(`${out}/${name}.ts`, program.src);
          await Deno.writeTextFile(
            `${out}/${name}.json`,
            JSON.stringify(
              {
                id: program.id,
                seed: run.seed,
                missing,
                analysis: result.analysis,
                requests: run.requests,
                timedOut: run.timedOut,
                thrown: run.thrown,
                failures: run.failures,
                table: tablePath,
              },
              null,
              2,
            ) + "\n",
          );
        }
      }
    }
  }
  console.log(JSON.stringify(stats, null, 2));
  // A timeout is inconclusive, never an agreement; fail the invocation so CI
  // cannot report soundness coverage from programs that did not finish.
  if (stats.soundnessBugs || stats.selfCheckFailures || stats.timeouts) {
    Deno.exitCode = 1;
  }
}

if (import.meta.main) {
  await main().catch((error) => {
    console.error(String(error));
    Deno.exitCode = 1;
  });
}
