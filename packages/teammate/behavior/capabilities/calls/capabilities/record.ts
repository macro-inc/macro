import type { CallsContext } from '../context.ts';
import {
  clipped,
  heardLines,
  type Line,
  type Source,
  summaryMostChars,
  summaryPrompt,
  transcriptPage,
} from '../record.ts';
import { CallEvent } from '../types.ts';

/** How long after a call Macro's summary and transcript have to arrive. */
export const recordWaitMs = 90_000;
const summaryTimeoutMs = 30_000;

/**
 * Keeps a finished call for your other runs: its transcript with names (Macro's,
 * when the call was recorded; otherwise what you heard and said on it) and a
 * short summary, as a page `readCallTranscript` reads, a note the next reply
 * in that conversation is shown, and a row in your work log. The call's
 * process starts it as it leaves; never from a wake. `callId` mustn't be
 * empty.
 */
export const recordCall = async (
  {
    calls: { api, notes, workNote, side, paths },
    disk,
    clock,
    config,
  }: {
    readonly calls: Pick<
      CallsContext['calls'],
      'notes' | 'workNote' | 'side' | 'paths'
    > & { readonly api: Pick<CallsContext['calls']['api'], 'record'> };
    readonly disk: Pick<CallsContext['disk'], 'write'>;
    readonly clock: Pick<CallsContext['clock'], 'now' | 'sleep'>;
    readonly config: { readonly identity: { readonly name: string } };
  },
  input: {
    readonly callId: string;
    readonly channelId?: string;
    // A log line carries more than is read here: the schema takes what it needs.
    readonly events: readonly Readonly<Record<string, unknown>>[];
  }
): Promise<{ readonly kept: boolean; readonly source?: Source }> => {
  const { callId, channelId } = input;
  if (callId === '') throw new Error('callId: empty');
  const name = config.identity.name;
  const heard = heardLines(
    input.events.flatMap((event) => {
      const parsed = CallEvent.safeParse(event);
      return parsed.success ? [parsed.data] : [];
    }),
    name
  );
  await clock.sleep(recordWaitMs);
  const macro = await api.record(callId).catch(() => undefined);
  const source: Source =
    macro !== undefined && macro.lines.length > 0 ? 'macro' : 'heard';
  const lines: readonly Line[] =
    source === 'macro' ? (macro?.lines ?? []) : heard;
  if (lines.length === 0) return { kept: false };
  const people = [...new Set(lines.map((line) => line.name))].filter(
    (person) => person !== name
  );
  const summary = clipped(
    macro?.summary ??
      (await side({
        prompt: summaryPrompt(name, lines),
        role: 'quick',
        timeoutMs: summaryTimeoutMs,
        purpose: 'calls.summary',
      }).catch(() => `A call with ${people.join(', ') || 'nobody else'}.`)),
    summaryMostChars
  );
  const at = clock.now();
  await disk.write(
    paths.transcript(callId),
    transcriptPage({ callId, at, source, people, summary, lines })
  );
  await notes.add({
    at,
    callId,
    ...(channelId === undefined ? {} : { channelId }),
    summary,
  });
  await workNote({
    summary: `Call with ${people.join(', ') || 'nobody else'}: ${summary}`,
    entities: [{ entityType: 'call', entityId: callId }],
  });
  return { kept: true, source };
};

/**
 * A finished call's page: who was on it, a summary, and the transcript with
 * names. For "what did we say on that call?". Throws when no page was kept
 * for it (nobody spoke, or it isn't one of your calls).
 */
export const readCallTranscript = async (
  {
    disk,
    calls: { paths },
  }: {
    readonly disk: Pick<CallsContext['disk'], 'read'>;
    readonly calls: Pick<CallsContext['calls'], 'paths'>;
  },
  { callId }: { readonly callId: string }
): Promise<string> => {
  if (callId === '') throw new Error('callId: empty');
  const page = await disk.read(paths.transcript(callId));
  if (page === undefined)
    throw new Error(`No transcript kept for call ${callId}.`);
  return page;
};
