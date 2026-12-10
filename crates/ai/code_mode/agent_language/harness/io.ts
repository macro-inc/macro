export interface Program {
  id: string;
  src: string;
  expected?: { accepted: boolean; code?: string };
}
export interface CheckResult {
  id: string;
  accepted: boolean;
  codes: string[];
  tree: string | null;
  analysis: null | {
    methods: string[];
    module: string[];
    free: string[];
    sites: { key: string; line: number; col: number }[];
  };
}
export async function* lines(
  stream: ReadableStream<Uint8Array>,
): AsyncGenerator<string> {
  let pending = "";
  for await (const chunk of stream.pipeThrough(new TextDecoderStream())) {
    pending += chunk;
    let start = 0;
    for (
      let end = pending.indexOf("\n");
      end >= 0;
      end = pending.indexOf("\n", start)
    ) {
      yield pending.slice(start, end).replace(/\r$/, "");
      start = end + 1;
    }
    pending = pending.slice(start);
  }
  if (pending) yield pending;
}
export async function* programs(paths: string[]): AsyncGenerator<Program> {
  for (const path of paths) {
    const info = await Deno.stat(path);
    if (info.isDirectory) {
      const entries = await Array.fromAsync(Deno.readDir(path));
      entries.sort((a, b) => a.name.localeCompare(b.name));
      for (const e of entries) {
        if (!e.name.startsWith(".")) yield* programs([`${path}/${e.name}`]);
      }
    } else if (path.endsWith(".jsonl")) {
      const file = await Deno.open(path);
      for await (const line of lines(file.readable)) {
        if (!line.trim()) continue;
        const input = JSON.parse(line);
        if (typeof input.id !== "string" || typeof input.src !== "string") {
          throw new Error(`Invalid input in ${path}: expected {id,src}`);
        }
        yield input;
      }
    } else if (/\.[cm]?[jt]sx?$/.test(path)) {
      yield { id: path, src: await Deno.readTextFile(path) };
    }
  }
}
/** One persistent process, bounded to one outstanding request. No corpus buffering. */
export async function* rustBatch(
  inputs: AsyncIterable<Program>,
  table?: string,
  command?: string[],
): AsyncGenerator<{ program: Program; result: CheckResult }> {
  const argv = command ??
    [
      "cargo",
      "run",
      "-q",
      "-p",
      "agent_language",
      "--example",
      "check",
      "--",
      "--batch",
    ];
  const args = [...argv.slice(1)];
  if (table) args.push("--table", table);
  const child = new Deno.Command(argv[0], {
    args,
    stdin: "piped",
    stdout: "piped",
    stderr: "inherit",
  }).spawn();
  const writer = child.stdin.getWriter();
  const output = lines(child.stdout)[Symbol.asyncIterator]();
  const encoder = new TextEncoder();
  let finished = false;
  try {
    for await (const program of inputs) {
      await writer.write(
        encoder.encode(
          JSON.stringify({ id: program.id, src: program.src }) + "\n",
        ),
      );
      const next = await output.next();
      if (next.done) {
        throw new Error(`Rust CLI stopped before result for ${program.id}`);
      }
      const result: CheckResult = JSON.parse(next.value);
      if (
        result.id !== program.id || typeof result.accepted !== "boolean" ||
        !Array.isArray(result.codes)
      ) throw new Error(`Invalid/out-of-order Rust result for ${program.id}`);
      yield { program, result };
    }
    await writer.close();
    if (!(await output.next()).done) {
      throw new Error("Rust CLI returned extra results");
    }
    const status = await child.status;
    finished = true;
    if (!status.success) throw new Error(`Rust CLI failed: ${status.code}`);
  } finally {
    if (!finished) {
      try {
        child.kill("SIGKILL");
      } catch { /* Already exited. */ }
      await child.status;
    }
    writer.releaseLock();
    await output.return?.(undefined);
  }
}
