// The repository's declared flags (`feature-flags.json` at the root): every
// PostHog key the code reads, its description and its local default.
// `just check` validates the file's shape, so this only parses it.

import { readFileSync } from 'node:fs';

export type Declaration = { description: string; default: boolean; dev?: boolean };

export type Declarations = Record<string, Declaration>;

/** The file next to the repository root, as `tooling/flagpig/src` sees it. */
export const DEFAULT_PATH = new URL('../../../feature-flags.json', import.meta.url).pathname;

export function readDeclarations(path: string): Declarations {
  try {
    return JSON.parse(readFileSync(path, 'utf8')) as Declarations;
  } catch (error) {
    throw new Error(`cannot read the declared flags at ${path}: ${(error as Error).message}`);
  }
}
