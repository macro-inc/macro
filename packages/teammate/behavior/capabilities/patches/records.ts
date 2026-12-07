/**
 * A teammate's patches to the libraries it runs on: one `bun patch`-format
 * file per package in its repository (`patches/<package>@<version>.patch`)
 * and a record of each in `patches/patches.json`. Every boot lays them over
 * the image's packages (`overlay.ts`); what became of each is a boot's
 * patch status (`state/run/patches/status.json`).
 */
import { z } from 'zod';

/** A package name as npm spells it: `zod`, `@macro-inc/teammate`. */
export const packageName = z
  .string()
  .regex(
    /^(@[a-z0-9][a-z0-9._-]*\/)?[a-z0-9][a-z0-9._-]*$/,
    'a package name, e.g. zod or @macro-inc/teammate'
  );

/** One patch, as the teammate recorded it when it wrote it. */
export const PatchRecord = z.object({
  package: packageName,
  /** The version the patch was written against: it is pinned to that release. */
  version: z
    .string()
    .regex(/^[0-9A-Za-z][0-9A-Za-z.+-]*$/, 'a version, e.g. 2.0.0'),
  /** Why, in one line. */
  why: z.string().min(1).max(300),
  /** The Macro task or message it came from. */
  source: z.string().min(1).optional(),
  /** When it was written, ISO 8601. */
  created: z.iso.datetime({ offset: true }),
});
export type PatchRecord = z.infer<typeof PatchRecord>;

/** `patches/patches.json`: at most one patch per package. */
export const PatchRecords = z
  .object({ patches: z.array(PatchRecord) })
  .refine(
    ({ patches }) =>
      new Set(patches.map((patch) => patch.package)).size === patches.length,
    'one patch per package'
  );
export type PatchRecords = z.infer<typeof PatchRecords>;

/**
 * What became of a patch on a boot:
 * - `applied`: on the version it was written against;
 * - `applied-rebased`: on another version, where it still applies;
 * - `upstreamed`: it no longer applies, and the installed version already
 *   contains it (it applies in reverse): remove it;
 * - `failed`: it doesn't apply either way; the package runs unpatched;
 * - `refused`: it touches what no patch may change (guards, credentials,
 *   redaction, budget enforcement, patches themselves), isn't TS/JS
 *   source, or is too large;
 * - `skipped`: a boot that runs with every patch off, after one that came
 *   up unhealthy with them.
 */
export const patchStatuses = [
  'applied',
  'applied-rebased',
  'upstreamed',
  'failed',
  'refused',
  'skipped',
] as const;
export type PatchStatus = (typeof patchStatuses)[number];

export const PatchOutcome = z.object({
  package: packageName,
  /** The version the patch was written against. */
  version: z.string(),
  /** The version this boot runs, when the package is installed. */
  installed: z.string().optional(),
  status: z.enum(patchStatuses),
  /** Why it isn't applied, in a few words of our own: never the patch's text. */
  reason: z.string().optional(),
});
export type PatchOutcome = z.infer<typeof PatchOutcome>;

/** A boot's patches: what the launcher laid over the image's packages. */
export const BootPatches = z.object({
  /** When the overlay was built, ISO 8601. */
  at: z.iso.datetime({ offset: true }),
  /** `off`: every patch skipped, after a boot that came up unhealthy with them. */
  mode: z.enum(['on', 'off']),
  /** The image's packages the overlay was laid over: a land's check lays the candidate's over the same. */
  modules: z.string().min(1),
  patches: z.array(PatchOutcome),
  /** Why no patch was tried at all, e.g. `patches/patches.json` isn't valid. */
  problem: z.string().optional(),
});
export type BootPatches = z.infer<typeof BootPatches>;

/** The patch file for a package's version, as `bun patch` names it. */
export const patchFile = (name: string, version: string): string =>
  `${name.replace('/', '%2F')}@${version}.patch`;
