/**
 * Patches to the libraries you run on (`@macro-inc/teammate`,
 * `@macro-inc/muppet`, or any other package you have): a fix you need now,
 * without waiting for a release. A patch is a `bun patch`-format diff in
 * your repository (`patches/`), laid over your packages on every boot, and
 * visible to your owner like every change you make. The `patch-library`
 * skill says how.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import { settings } from '../heartbeat/config.ts';
import {
  type Needs as HeartbeatNeeds,
  repositoryOf,
} from '../heartbeat/live.ts';
import type { PatchesContext } from './context.ts';
import * as library from './library.ts';

export type Needs = HeartbeatNeeds & PatchesContext;

const portsOf = (context: Needs): library.Ports => ({
  root: context.config.root,
  worktrees: settings.worktrees,
  join: context.join,
  disk: context.disk,
  shell: context.shell,
  identity: context.config.identity,
  now: context.clock.now,
  repository: repositoryOf(context),
  patchesDirectory: context.patches.directory,
  records: context.patches.records,
  booted: context.patches.booted,
});

/**
 * Your patches: each with why you wrote it, the version it was written
 * against, and what became of it on this boot (`applied`,
 * `applied-rebased`, `upstreamed`, `failed`, `refused`, `skipped`).
 */
export const listPatches = (
  context: Needs
): Promise<readonly library.Listed[]> => library.listPatches(portsOf(context));

/**
 * Prepare a package you run on for patching: a writable copy of it as
 * installed, in its own git repository under
 * `.worktrees/patch-<package>/package`, with your existing patch for it
 * already applied. Edit the copy (TS and JS source only; never the guards,
 * credentials, redaction, budget, the vault or patching itself, which no
 * patch may change), then run recordPatch. `why` is one line: the bug and
 * the fix. `source` is the Macro task or message it came from.
 */
export const patchLibrary = (
  context: Needs,
  input: {
    readonly package: string;
    readonly why: string;
    readonly source?: string;
  }
): Promise<{ readonly directory: string; readonly version: string }> =>
  library.patchLibrary(portsOf(context), input);

/**
 * Record what you changed in a package you prepared with patchLibrary: the
 * diff becomes `patches/<package>@<version>.patch` with its record, on a
 * branch of main. Then `land` that branch: its check runs with the patch
 * laid over your packages, and it takes effect when you restart onto it.
 * Refused, and nothing recorded, when it touches what no patch may change.
 */
export const recordPatch = (
  context: Needs,
  input: { readonly package: string }
): Promise<{ readonly branch: string; readonly file: string }> =>
  library.recordPatch(portsOf(context), input);

/**
 * Remove your patch to a package, on a branch of main: when its fix is
 * upstream (`upstreamed`), or it is no longer needed. Then `land` the
 * branch; the package runs as installed after the restart.
 */
export const removePatch = (
  context: Needs,
  input: { readonly package: string }
): Promise<{ readonly branch: string }> =>
  library.removePatch(portsOf(context), input);

export const patchesModule = module({
  name: 'patches',
  summary:
    'Patch the libraries you run on: prepare a package, record your fix as a patch, land it; list and remove patches.',
  file: import.meta.path,
  functions: { listPatches, patchLibrary, recordPatch, removePatch },
});

export const patchesCapabilities = behavior<Needs>().capability(patchesModule);
