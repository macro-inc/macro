/**
 * The patches area's settings: where patches live, what a patch may touch,
 * and how large one may be.
 */
import { join } from 'node:path';

/** The boot's patches tool (`patches.ts` at this package's root), which a land's check runs too. */
export const patchesTool = join(
  import.meta.dir,
  '..',
  '..',
  '..',
  'patches.ts'
);

/** The patches, at the top of the agent's repository. */
export const patchesDirectory = 'patches';
/** Their records, beside them. */
export const recordsFile = 'patches.json';
/** The owner of the boot's patch status in `state/run`. */
export const owner = 'patches';
/** The boot's patch status, in `state/run/patches`. */
export const statusFile = 'status.json';

/** The most a patch may be. */
export const maxPatchBytes = 200_000;

/** What a patch may change: TS and JS source, and the JSON and Markdown beside it. Never native code or binaries. */
export const sourceExtensions = [
  '.ts',
  '.tsx',
  '.mts',
  '.cts',
  '.js',
  '.jsx',
  '.mjs',
  '.cjs',
  '.json',
  '.md',
] as const;
