/**
 * The settings' ports: `config/behavior.json` in the agent's checkout
 * (`config.root`), read through `readBehavior` and written whole, and the
 * call voice in its `config/voice.json`, read as calls read it (changed
 * through the profile's ports, never written here).
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Disk } from '../../context/disk.ts';
import type { Base } from '../../context/index.ts';
import { voiceFile } from '../calls/config.ts';
import { voiceModel } from '../calls/voices.ts';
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

export type VoiceSettingPorts = {
  /** The model in the checkout's `config/voice.json`, the default when there is none; throws when it isn't a voice. */
  readonly current: () => Promise<string>;
};

export const voiceSettingPorts = ({
  disk,
  root,
  join,
}: {
  readonly disk: Pick<Disk, 'read'>;
  readonly root: string;
  readonly join: Base['join'];
}): VoiceSettingPorts => ({
  current: async () => voiceModel(await disk.read(join(root, voiceFile))),
});

export const settingsContext = (base: Base) => {
  const files = { disk: base.disk, root: base.config.root, join: base.join };
  return behavior<Base>().decorate({
    behaviorSettings: behaviorSettingsPorts(files),
    voiceSetting: voiceSettingPorts(files),
  });
};

export type SettingsContext = ContextOf<ReturnType<typeof settingsContext>>;
