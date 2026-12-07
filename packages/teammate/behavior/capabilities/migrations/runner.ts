/**
 * Runs one migration's `apply` in a process of its own: `bun runner.ts
 * <main.ts> <repository>`. It prints `{"changed": <boolean>}` and exits 0, or
 * prints the error's message to stderr and exits 1. This is an entry point,
 * like `cli.ts`, so it is where `process` is touched.
 */

const [main, repository] = process.argv.slice(2);

const run = async (): Promise<boolean> => {
  if (main === undefined || repository === undefined)
    throw new Error('usage: runner.ts <main.ts> <repository>');
  const loaded: unknown = await import(main);
  const apply =
    typeof loaded === 'object' && loaded !== null
      ? Reflect.get(loaded, 'apply')
      : undefined;
  if (typeof apply !== 'function')
    throw new Error(`${main} exports no apply function`);
  const changed: unknown = await apply(repository);
  if (typeof changed !== 'boolean')
    throw new Error(`apply returned ${typeof changed}, not a boolean`);
  return changed;
};

try {
  console.log(JSON.stringify({ changed: await run() }));
} catch (error) {
  console.error(error instanceof Error ? error.message : String(error));
  process.exit(1);
}
