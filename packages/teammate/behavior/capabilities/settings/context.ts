/**
 * The settings' ports: `config/behavior.json` in the agent's checkout
 * (`config.root`), read through `readBehavior` and written whole, and the
 * call voice: `config/voice.json` on the remote's main as last fetched,
 * where Macro commits it, read without a fetch (changed through the
 * profile's ports, never written here). About reads the voice here too.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Trace } from '../../agent/trace.ts';
import type { Disk } from '../../context/disk.ts';
import type { Base } from '../../context/index.ts';
import { errorClass } from '../../context/log.ts';
import { voiceFile } from '../calls/config.ts';
import { voiceModel } from '../calls/voices.ts';
import { settings } from '../heartbeat/config.ts';
import {
  type Git,
  gitCommand,
  gitTrustOf,
  guardRemote,
  upstreamRef,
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

/** The voice as read: its model, and why the remote's main wasn't where it came from when it wasn't. */
export type VoiceSetting = {
  readonly model: string;
  /** Set when the remote's main as last fetched couldn't be read, so the checkout's copy was. */
  readonly problem?: string;
};

/**
 * The settings read on a span of its own, which says when `config/behavior.json`
 * wasn't wholly used and which values fell back to their defaults: a bad edit
 * changes what chat, mail and calls do, so each of their traces shows it.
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

export type VoiceSettingPorts = {
  /**
   * The model in `config/voice.json` on the remote's main as last fetched,
   * where Macro commits it, the default when the file isn't there; throws
   * when it isn't a voice. Never fetches.
   */
  readonly current: () => Promise<VoiceSetting>;
};

/** How long the `git show` of the remote's main may take. */
const voiceShowMs = 5000;

/** The remote's main as last fetched: what the next call's fetch starts from. */
const fetchedMain = upstreamRef(settings);

/** `config/voice.json` on the remote's main as last fetched: its text, or none when the ref has no such file. */
type RemoteVoice =
  | { readonly kind: 'read'; readonly text: string | undefined }
  | { readonly kind: 'unread'; readonly why: string };

const remoteVoice = async (git: Git): Promise<RemoteVoice> => {
  const shown = await git(['show', `${fetchedMain}:${voiceFile}`]);
  if (shown.code === 0) return { kind: 'read', text: shown.stdout };
  const ref = await git(['rev-parse', '--verify', '--quiet', fetchedMain]);
  return ref.code === 0
    ? { kind: 'read', text: undefined }
    : { kind: 'unread', why: `${fetchedMain} hasn't been fetched` };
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
  current: () =>
    trace('agent.settings.voice_read', async (span) => {
      const remote = await remoteVoice(git).catch(
        (error: unknown): RemoteVoice => ({
          kind: 'unread',
          why: `git show failed: ${errorClass(error)}`,
        })
      );
      span.set(
        'agent.settings.voice_source',
        remote.kind === 'read' ? 'remote' : 'checkout'
      );
      if (remote.kind === 'read') return { model: voiceModel(remote.text) };
      span.fail?.('remote_unread');
      return {
        model: voiceModel(await disk.read(join(root, voiceFile))),
        problem: `${voiceFile}: ${remote.why}, read the checkout's copy, which a voice change reaches only at the next pull`,
      };
    }),
});

/** Git in the live checkout for the voice file's read: local, bounded. */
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
      timeoutMs: voiceShowMs,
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
    trace: base.trace,
  });

export const settingsContext = (base: Base) =>
  behavior<Base>().decorate({
    behaviorSettings: tracedBehaviorSettings(
      behaviorSettingsPorts({
        disk: base.disk,
        root: base.config.root,
        join: base.join,
      }),
      base.trace
    ),
    voiceSetting: checkoutVoice(base),
  });

export type SettingsContext = ContextOf<ReturnType<typeof settingsContext>>;
