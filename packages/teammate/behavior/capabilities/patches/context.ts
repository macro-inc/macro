/**
 * The patches area's context: where the agent's patches and this boot's
 * patch status are, read through the agent's disk. `patches.ts` (the
 * launcher's) writes the status; this only reads it.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { readJson } from '../../context/disk.ts';
import type { Base } from '../../context/index.ts';
import { owner, patchesDirectory, recordsFile, statusFile } from './config.ts';
import {
  BootPatches as Boot,
  type BootPatches,
  type PatchRecord,
  PatchRecords,
} from './records.ts';

export type PatchesPorts = {
  readonly directory: string;
  /** The agent's patches as recorded, or none. */
  readonly records: () => Promise<PatchRecord[]>;
  /** What became of them on this boot; undefined before a launcher that lays patches. */
  readonly booted: () => Promise<BootPatches | undefined>;
};

export const patchesContext = (base: Base) => {
  const { config, disk, join, state } = base;
  const directory = join(config.root, patchesDirectory);
  const records = join(directory, recordsFile);
  const status = join(state.run(owner), statusFile);
  const patches: PatchesPorts = {
    directory,
    records: async () =>
      (await readJson(disk, records, PatchRecords))?.patches ?? [],
    booted: (): Promise<BootPatches | undefined> =>
      readJson(disk, status, Boot),
  };
  return behavior<Base>().decorate({ patches });
};

export type PatchesContext = ContextOf<ReturnType<typeof patchesContext>>;
