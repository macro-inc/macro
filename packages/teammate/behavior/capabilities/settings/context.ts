/**
 * The behavior settings' ports: `config/behavior.json` in the agent's
 * checkout (`config.root`), read through `readBehavior` and written whole.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Disk } from '../../context/disk.ts';
import type { Base } from '../../context/index.ts';
import { type BehaviorRead, behaviorFile, readBehavior } from './registry.ts';

export type BehaviorSettingsPorts = {
  /** The settings in force; never throws. */
  readonly read: () => Promise<BehaviorRead>;
  /** Replaces `config/behavior.json` with this text. */
  readonly write: (text: string) => Promise<void>;
};

export const behaviorSettingsPorts = ({
  disk,
  root,
  join,
}: {
  readonly disk: Pick<Disk, 'read' | 'write'>;
  /** The agent's checkout. */
  readonly root: string;
  readonly join: Base['join'];
}): BehaviorSettingsPorts => ({
  read: () => readBehavior({ read: disk.read, root }),
  write: (text) => disk.write(join(root, behaviorFile), text),
});

export const settingsContext = (base: Base) =>
  behavior<Base>().decorate({
    behaviorSettings: behaviorSettingsPorts({
      disk: base.disk,
      root: base.config.root,
      join: base.join,
    }),
  });

export type SettingsContext = ContextOf<ReturnType<typeof settingsContext>>;
