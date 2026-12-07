/**
 * The settings' ports: `config/behavior.json` in the agent's checkout
 * (`config.root`), read through `readBehavior` and written whole, and the
 * call voice: `config/voice.json` on the remote's main as last fetched,
 * where Macro commits it, read without a fetch by calls' reader
 * (`readVoiceFile`; changed through the profile's ports, never written
 * here). About reads the voice here too.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Trace } from '../../agent/trace.ts';
import type { Disk } from '../../context/disk.ts';
import type { Base } from '../../context/index.ts';
import { voiceFile } from '../calls/config.ts';
import { readVoiceFile, voiceGit } from '../calls/voice-file.ts';
import { voiceModel } from '../calls/voices.ts';
import type { Git } from '../heartbeat/repository.ts';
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

/** The voice as read: its model, and why the remote's main wasn't where it came from when it wasn't. */
export type VoiceSetting = {
  readonly model: string;
  /** Set when the remote's main as last fetched couldn't be read, so the checkout's copy was. */
  readonly problem?: string;
};

/**
 * The settings read on a span of its own, which says when `config/behavior.json`
 * wasn't wholly used and which values fell back to their defaults: a bad edit
 * changes what chat, mail, calls and the browser do, so each of their traces
 * shows it.
 */
export const tracedBehaviorSettings = (
  ports: BehaviorSettingsPorts,
  trace: Trace
): BehaviorSettingsPorts => ({
  ...ports,
  read: () =>
    trace('agent.settings.behavior_read', async (span) => {
      const read = await ports.read();
      span.set('agent.settings.problem', read.problem !== undefined);
      if (read.invalid !== undefined)
        span.set('agent.settings.invalid', read.invalid.join(','));
      if (read.problem !== undefined) span.fail?.('settings_invalid');
      return read;
    }),
});

/** The settings of the agent's own checkout, read on their span: every reader of `config/behavior.json` goes through here. */
export const checkoutBehaviorSettings = (base: {
  readonly disk: Pick<Disk, 'read' | 'write'>;
  readonly config: Pick<Base['config'], 'root'>;
  readonly join: Base['join'];
  readonly trace: Trace;
}): BehaviorSettingsPorts =>
  tracedBehaviorSettings(
    behaviorSettingsPorts({
      disk: base.disk,
      root: base.config.root,
      join: base.join,
    }),
    base.trace
  );

export type VoiceSettingPorts = {
  /**
   * The model in `config/voice.json` on the remote's main as last fetched,
   * where Macro commits it, the default when the file isn't there; throws
   * when it isn't a voice. Never fetches.
   */
  readonly current: () => Promise<VoiceSetting>;
};

export const voiceSettingPorts = ({
  git,
  disk,
  root,
  join,
  trace,
}: {
  /** Git in the checkout, to read the remote's main as last fetched. */
  readonly git: Git;
  readonly disk: Pick<Disk, 'read'>;
  readonly root: string;
  readonly join: Base['join'];
  readonly trace: Trace;
}): VoiceSettingPorts => ({
  current: async () => {
    const { text, problem } = await readVoiceFile({
      git,
      readLocal: () => disk.read(join(root, voiceFile)),
      trace,
      fetch: false,
    });
    return { model: voiceModel(text), problem };
  },
});

/** The voice setting of the agent's own checkout: what settings and About read. */
export const checkoutVoice = (base: Base): VoiceSettingPorts =>
  voiceSettingPorts({
    git: voiceGit(base),
    disk: base.disk,
    root: base.config.root,
    join: base.join,
    trace: base.trace,
  });

export const settingsContext = (base: Base) =>
  behavior<Base>().decorate({
    behaviorSettings: checkoutBehaviorSettings(base),
    voiceSetting: checkoutVoice(base),
  });

export type SettingsContext = ContextOf<ReturnType<typeof settingsContext>>;
