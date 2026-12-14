/**
 * The agent's own capabilities: what it wrote for itself, in its repository,
 * beside the teammate package's. Each is `capabilities/<name>/index.ts`,
 * exporting `capability`, a muppet `module(...)` whose functions take the
 * agent's context (`Context` from the package's `behavior/index.ts`).
 */
import type { Catalog, Module } from '@macro-inc/muppet/core/capability';
import type { Disk } from './disk.ts';

export const capabilitiesDirectory = 'capabilities';
const entryFile = 'index.ts';
const exportName = 'capability';

/** A module as `module(...)` makes it, checked field by field: it comes from code the agent wrote. */
const isModule = (value: unknown): value is Module => {
  if (typeof value !== 'object' || value === null) return false;
  const functions: unknown = Reflect.get(value, 'functions');
  return (
    Reflect.get(value, 'kind') === 'module' &&
    typeof Reflect.get(value, 'name') === 'string' &&
    typeof Reflect.get(value, 'summary') === 'string' &&
    typeof Reflect.get(value, 'docs') === 'string' &&
    typeof Reflect.get(value, 'file') === 'string' &&
    typeof functions === 'object' &&
    functions !== null &&
    Object.values(functions).every((item) => typeof item === 'function')
  );
};

/**
 * Every own capability, by directory name. One that doesn't export a module
 * throws, naming it: `land` runs the repository's check first, so a broken
 * one only reaches a boot that then fails and is rolled back.
 */
export const ownCapabilities = async ({
  root,
  join,
  disk,
  load,
}: {
  readonly root: string;
  readonly join: (...parts: readonly string[]) => string;
  readonly disk: Pick<Disk, 'list' | 'exists'>;
  /** Imports a module by path. */
  readonly load: (path: string) => Promise<unknown>;
}): Promise<readonly Module[]> => {
  const directory = join(root, capabilitiesDirectory);
  const found: Module[] = [];
  for (const name of await disk.list(directory)) {
    const entry = join(directory, name, entryFile);
    if (!(await disk.exists(entry))) continue;
    const loaded = await load(entry);
    const exported =
      typeof loaded === 'object' && loaded !== null
        ? Reflect.get(loaded, exportName)
        : undefined;
    if (!isModule(exported))
      throw new Error(`${entry} exports no \`${exportName}\` module`);
    found.push(exported);
  }
  return found;
};

/**
 * The agent's own capabilities, if none takes a name the catalog already
 * has: a taken capability name would replace the package's module, and a
 * taken function name would hide one, so either refuses to start instead.
 */
export const unclaimed = (
  catalog: Catalog,
  own: readonly Module[]
): readonly Module[] => {
  const names = new Set(Object.keys(catalog));
  const functions = new Set(
    Object.values(catalog).flatMap((capability) =>
      capability.kind === 'module' ? Object.keys(capability.functions) : []
    )
  );
  for (const capability of own) {
    if (names.has(capability.name))
      throw new Error(`capability ${capability.name}: the name is taken`);
    names.add(capability.name);
    for (const name of Object.keys(capability.functions)) {
      if (functions.has(name))
        throw new Error(
          `capability ${capability.name}: function ${name} is taken`
        );
      functions.add(name);
    }
  }
  return own;
};
