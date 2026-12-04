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

/**
 * Paths no patch may change, by package, relative to the package's root: a
 * directory ends with `/`. The guards, credentials and the relay, redaction,
 * budget enforcement, the vault, and patching itself, so a patch can't
 * switch off what keeps the teammate within its limits or turn off these
 * refusals. A package's `package.json` and TS configs are refused in every
 * package, so a patch can't route an import around these paths. These are
 * paths, not packages: a library these files import
 * (zod, say) can still be patched, which is visible like every patch.
 */
export const refused: Readonly<Record<string, readonly string[]>> = {
  '@macro-inc/teammate': [
    'behavior/agent/guard.ts',
    'behavior/agent/guards/',
    'behavior/agent/budget.ts',
    'behavior/redaction/',
    'behavior/context/credentials.ts',
    'behavior/context/relay.ts',
    'behavior/capabilities/secrets/',
    'behavior/capabilities/patches/',
    'patches.ts',
  ],
  '@macro-inc/muppet': ['utilities/credentials/'],
};
