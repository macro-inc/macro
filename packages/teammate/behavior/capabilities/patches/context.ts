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
  PatchRecords,
} from './records.ts';

export const patchesContext = (base: Base) => {
  const { config, disk, join, state } = base;
  const directory = join(config.root, patchesDirectory);
  const records = join(directory, recordsFile);
  const status = join(state.run(owner), statusFile);
  return behavior<Base>().decorate({
    patches: {
      directory,
      /** The agent's patches as recorded, or none. */
      records: async () =>
        (await readJson(disk, records, PatchRecords))?.patches ?? [],
      /** What became of them on this boot; undefined before a launcher that lays patches. */
      booted: (): Promise<BootPatches | undefined> =>
        readJson(disk, status, Boot),
    },
  });
};

export type PatchesContext = ContextOf<ReturnType<typeof patchesContext>>;
