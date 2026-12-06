/**
 * Listening: the agent hears what plays on its computer, for a while, in
 * its running process between wakes. Speech is transcribed as it streams;
 * music, animals and other sounds are described; it is woken only for what
 * it listens for, its name, and the end.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import { fill } from '../../prompt/fill.ts';
import { limits } from './config.ts';
import type { ListeningContext } from './context.ts';
import docs from './prompt.md' with { type: 'text' };
import type { Now, Result, Start } from './wire.ts';

export type { Now, Result, Start } from './wire.ts';

type Needs = Pick<ListeningContext, 'listening'>;

/**
 * Starts listening to your computer's sound (its desktop and browser) for
 * `purpose`, until you stop or its time limit is up (or `until`, if sooner). You
 * are woken when `listenFor` is heard, when your name is said, and at the
 * end. Refused while a session runs. Returns the session.
 */
export const startListening = (needs: Needs, start: Start): Promise<Now> =>
  needs.listening.start(start);

/**
 * Stops the session listening now and returns what it heard: the
 * transcript, sounds, music, what you listened for (times in seconds from
 * its start), and the recording's path to attach. Nothing if none was listening.
 */
export const stopListening = async (
  needs: Needs
): Promise<Result | 'Not listening'> =>
  (await needs.listening.stop()) ?? 'Not listening';

/** The session listening now, if any. */
export const listeningNow = async (
  needs: Needs
): Promise<Now | 'Not listening'> =>
  (await needs.listening.now()) ?? 'Not listening';

export const listeningModule = module({
  name: 'listening',
  summary: `Hear your computer's sound for up to ${limits.mostMinutes} minutes: speech transcribed, music and other sounds described, woken when what you listen for is heard.`,
  docs: fill(docs, {
    mostMinutes: String(limits.mostMinutes),
    wakesPerSession: String(limits.wakesPerSession),
  }),
  file: import.meta.path,
  functions: { startListening, stopListening, listeningNow },
});

export const listeningCapabilities =
  behavior<Needs>().capability(listeningModule);
