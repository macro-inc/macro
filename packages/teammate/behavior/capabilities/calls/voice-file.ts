/**
 * The voice file, as Macro last committed it: the one reader calls, settings
 * and About share. Macro's agent settings commit `config/voice.json` to the
 * agent's repository; the live checkout only gets it at its next pull. So
 * the file is read on the remote's main: a call fetches it first, so a voice
 * changed just before the call is the one it speaks with; settings and
 * About read it as last fetched, with no network on every wake. When the
 * remote's main can't be read, the checkout's copy is, on a failed span and
 * with a `problem` saying so.
 */
import type { Trace } from '../../agent/trace.ts';
import type { Base } from '../../context/index.ts';
import { errorClass } from '../../context/log.ts';
import { keyHeader } from '../../context/relay.ts';
import { settings } from '../heartbeat/config.ts';
import { scriptGit } from '../heartbeat/remote.ts';
import {
  type Git,
  gitCommand,
  gitTrustOf,
  guardRemote,
  upstreamRef,
} from '../heartbeat/repository.ts';
import { voiceFile } from './config.ts';

/** How long each git command of the read (the fetch, the show) may take. */
export const voiceGitMs = 5000;

/** The remote's main as last fetched. */
const fetchedMain = upstreamRef(settings);

/** `config/voice.json` as read: its text (none when there is no file), and why it isn't the remote main's when it isn't. */
export type VoiceFileRead = {
  readonly text: string | undefined;
  /** Set when the remote's main couldn't be fetched or read. */
  readonly problem?: string;
};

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

/** Why fetching the remote's main failed, or nothing when it didn't. */
export const fetchVoiceMain = async (git: Git): Promise<string | undefined> => {
  try {
    const { code } = await git([
      'fetch',
      '--quiet',
      settings.remote,
      settings.main,
    ]);
    return code === 0 ? undefined : `the fetch exited ${code}`;
  } catch (error) {
    return `the fetch failed: ${errorClass(error)}`;
  }
};

export const readVoiceFile = ({
  git,
  readLocal,
  trace,
  fetch,
}: {
  /** Git in the checkout. */
  readonly git: Git;
  /** The checkout's copy. */
  readonly readLocal: () => Promise<string | undefined>;
  readonly trace: Trace;
  /** Fetch the remote's main first, as a call does. */
  readonly fetch: boolean;
}): Promise<VoiceFileRead> =>
  trace('agent.voice_read', async (span) => {
    const unfetched = fetch ? await fetchVoiceMain(git) : undefined;
    span.set(
      'agent.voice.fetch',
      fetch ? (unfetched === undefined ? 'done' : 'failed') : 'skipped'
    );
    const remote = await remoteVoice(git).catch(
      (error: unknown): RemoteVoice => ({
        kind: 'unread',
        why: `git show failed: ${errorClass(error)}`,
      })
    );
    span.set(
      'agent.voice.source',
      remote.kind === 'read' ? 'remote' : 'checkout'
    );
    if (remote.kind === 'unread') {
      span.fail?.('remote_unread');
      const why =
        unfetched === undefined ? remote.why : `${unfetched}, ${remote.why}`;
      return {
        text: await readLocal(),
        problem: `${voiceFile}: ${why}, read the checkout's copy, which a voice change reaches only at the next pull`,
      };
    }
    if (unfetched === undefined) return { text: remote.text };
    span.fail?.('fetch_failed');
    return {
      text: remote.text,
      problem: `${voiceFile}: ${unfetched}, read ${fetchedMain} as last fetched, which may miss a voice change since`,
    };
  });

export type VoiceGitBase = Pick<
  Base,
  'environment' | 'relay' | 'trace' | 'gitRemote'
> & {
  readonly config: Pick<Base['config'], 'root'>;
  readonly shell: Pick<Base['shell'], 'run'>;
  readonly side: { readonly kind: Base['side']['kind'] };
};

/**
 * Git in the live checkout for the voice file's read, as the heartbeat runs it
 * (`gitCommand`): bounded, and relayed through the agent's process when running
 * in a sandboxed script or call child (`side.kind === 'script'`), which has no
 * remote credentials of its own.
 */
export const voiceGit = (
  base: VoiceGitBase,
  send: (request: Request) => Promise<Response> = (request) =>
    fetch(request, { signal: AbortSignal.timeout(voiceGitMs) })
): Git => {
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
      timeoutMs: voiceGitMs,
    });
  };
  const local = trust === undefined ? run : guardRemote(run, trust);
  if (base.side.kind !== 'script') return local;
  return scriptGit({
    local,
    relay: base.relay,
    keyHeader,
    send,
    trace: base.trace,
  });
};
