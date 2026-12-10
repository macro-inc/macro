/** Normalize upstream parser inputs without executing their code or test harnesses. */

export function splitTypeScript(
  source: string,
  originalName: string,
): { name: string; src: string }[] {
  const parts: { name: string; src: string }[] = [];
  let name = originalName;
  let lines: string[] = [];
  let hasFileDirective = false;
  for (const line of source.split(/\r?\n/)) {
    const filename = /^\s*\/\/\s*@filename\s*:\s*(.+?)\s*$/i.exec(line);
    if (filename) {
      if (lines.some((item) => item.trim())) {
        parts.push({ name, src: lines.join("\n") });
      }
      name = filename[1];
      lines = [];
      hasFileDirective = true;
    } else if (!/^\s*\/\/\s*@/.test(line)) {
      lines.push(line);
    }
  }
  if (lines.some((item) => item.trim()) || !hasFileDirective) {
    parts.push({ name, src: lines.join("\n") });
  }
  return parts;
}

async function* files(directory: string): AsyncGenerator<string> {
  const entries = [];
  for await (const entry of Deno.readDir(directory)) entries.push(entry);
  entries.sort((a, b) => a.name < b.name ? -1 : a.name > b.name ? 1 : 0);
  for (const entry of entries) {
    const path = `${directory}/${entry.name}`;
    if (entry.isDirectory) yield* files(path);
    else if (entry.isFile && /\.(?:[cm]?[jt]sx?)$/.test(entry.name)) yield path;
  }
}

if (import.meta.main) {
  const root =
    (Deno.args[0] ?? new URL("../.corpora", import.meta.url).pathname).replace(
      /\/$/,
      "",
    );
  const output = await Deno.open(`${root}/full.jsonl`, {
    create: true,
    truncate: true,
    write: true,
  });
  const writer = output.writable.getWriter();
  const encoder = new TextEncoder();
  const counts = {
    typescriptFiles: 0,
    typescriptPrograms: 0,
    test262Files: 0,
    programs: 0,
  };
  try {
    for (
      const subtree of [
        "typescript/tests/cases/conformance",
        "typescript/tests/cases/compiler",
        "test262/test",
      ]
    ) {
      for await (const path of files(`${root}/${subtree}`)) {
        const src = await Deno.readTextFile(path);
        const upstream = path.slice(root.length + 1);
        const isTs = subtree.startsWith("typescript/");
        if (isTs) counts.typescriptFiles++;
        else counts.test262Files++;
        const parts = isTs
          ? splitTypeScript(src, upstream)
          : [{ name: upstream, src }];
        for (const [index, part] of parts.entries()) {
          const id = `${upstream}#${index}:${part.name}`;
          await writer.write(
            encoder.encode(
              JSON.stringify({
                id,
                src: part.src,
                origin: upstream,
                filename: part.name,
              }) + "\n",
            ),
          );
          counts.programs++;
          if (isTs) counts.typescriptPrograms++;
        }
      }
    }
  } finally {
    await writer.close();
  }
  await Deno.writeTextFile(
    `${root}/counts.json`,
    JSON.stringify(counts, null, 2) + "\n",
  );
  console.log(JSON.stringify({ ...counts, output: `${root}/full.jsonl` }));
}
