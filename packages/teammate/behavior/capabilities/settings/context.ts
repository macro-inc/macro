/**
 * The settings' ports: `config/behavior.json` in the agent's checkout
 * (`config.root`), read through `readBehavior` and written whole, and the
 * call voice: `config/voice.json` on the remote's main, where Macro commits
 * it, read with calls' own `currentVoiceFile` (changed through the
 * profile's ports, never written here). About reads the voice here too.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Disk } from '../../context/disk.ts';
import type { Base } from '../../context/index.ts';
import { voiceFile } from '../calls/config.ts';
import { currentVoiceFile, voiceFetchMs } from '../calls/voice-file.ts';
import { voiceModel } from '../calls/voices.ts';
import { settings } from '../heartbeat/config.ts';
import {
  type Git,
  gitCommand,
  gitTrustOf,
  guardRemote,
} from '../heartbeat/repository.ts';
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
  /**
   * The model in `config/voice.json` as the next call reads it (the remote's
   * main, `currentVoiceFile`), the default when there is none; throws when
   * it isn't a voice.
   */
  readonly current: () => Promise<string>;
};

export const voiceSettingPorts = ({
  git,
  disk,
  root,
  join,
}: {
  /** Git in the checkout, to fetch the remote's main. */
  readonly git: Git;
  readonly disk: Pick<Disk, 'read'>;
  readonly root: string;
  readonly join: Base['join'];
}): VoiceSettingPorts => ({
  current: async () =>
    voiceModel(
      await currentVoiceFile({
        git,
        readLocal: () => disk.read(join(root, voiceFile)),
      })
    ),
});

/** Git in the live checkout for the voice file's fetch, bounded as a call's is. */
const voiceGit = (base: Base): Git => {
  const trust = gitTrustOf(base);
  const run: Git = async (args) => {
    const { argv, env } = gitCommand(
      settings.git,
      base.config.root,
      args,
      trust
    );
    return base.shell.run(argv, {
      env: { ...(await base.environment()), ...env },
      timeoutMs: voiceFetchMs,
    });
  };
  return trust === undefined ? run : guardRemote(run, trust);
};

/** The voice setting of the agent's own checkout: what settings and About read. */
export const checkoutVoice = (base: Base): VoiceSettingPorts =>
  voiceSettingPorts({
    git: voiceGit(base),
    disk: base.disk,
    root: base.config.root,
    join: base.join,
  });

export const settingsContext = (base: Base) =>
  behavior<Base>().decorate({
    behaviorSettings: behaviorSettingsPorts({
      disk: base.disk,
      root: base.config.root,
      join: base.join,
    }),
    voiceSetting: checkoutVoice(base),
  });

export type SettingsContext = ContextOf<ReturnType<typeof settingsContext>>;
