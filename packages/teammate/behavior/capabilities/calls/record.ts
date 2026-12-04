/**
 * What a call leaves behind for the agent's other runs: the transcript, with
 * display names, as a page under `state/memory/calls/transcripts/`, its
 * summary in the notes ledger the next reply in that conversation reads, and
 * a work-log row. Macro's own transcript and summary when the call was
 * recorded; otherwise what the agent heard and said on it, which its call
 * already transcribed. Never a raw id in the page or the notes.
 */
import { z } from 'zod';
import { fill } from '../../prompt/fill.ts';
import summarizeText from './summarize.md' with { type: 'text' };
import { At, atText, type CallEvent } from './types.ts';

/** The most of a transcript a page keeps; past it, its start is cut. */
export const transcriptMostChars = 40_000;
/** The most of a summary a note keeps. */
export const summaryMostChars = 1_500;
/** How long a call's summary is shown to the next replies in its conversation. */
export const noteShownMs = 24 * 60 * 60_000;
/** The most call notes one reply is shown. */
export const notesShown = 3;

/** One line of a transcript: who said it, by name, and what. */
export type Line = { readonly name: string; readonly text: string };

const Heard = z.object({
  type: z.literal('turn.heard'),
  name: z.string(),
  text: z.string(),
});
const Said = z.object({ type: z.literal('brain.text'), text: z.string() });

/** What the agent heard (by the speaker's name) and said on a call, from its event log, in order. */
export const heardLines = (
  events: readonly CallEvent[],
  agentName: string
): readonly Line[] =>
  events.flatMap((event): Line[] => {
    const heard = Heard.safeParse(event);
    if (heard.success)
      return [{ name: heard.data.name, text: heard.data.text }];
    const said = Said.safeParse(event);
    return said.success ? [{ name: agentName, text: said.data.text }] : [];
  });

/** The transcript as text, its start cut when it is longer than `most`. */
export const transcriptText = (
  lines: readonly Line[],
  most = transcriptMostChars
): string => {
  const all = lines.map(({ name, text }) => `${name}: ${text.trim()}`);
  const kept: string[] = [];
  let size = 0;
  for (const line of all.toReversed()) {
    if (size + line.length + 1 > most) {
      kept.push('(earlier lines cut)');
      break;
    }
    kept.push(line);
    size += line.length + 1;
  }
  return kept.toReversed().join('\n');
};

/** Cut to `most` characters at a word, with an ellipsis. */
export const clipped = (text: string, most: number): string => {
  const clean = text.trim().replace(/\s+/g, ' ');
  if (clean.length <= most) return clean;
  const cut = clean.slice(0, most - 1);
  return `${cut.slice(0, cut.lastIndexOf(' ') > 0 ? cut.lastIndexOf(' ') : cut.length)}…`;
};

/** Where a transcript came from. */
export type Source = 'macro' | 'heard';

/** The page kept for a call. */
export const transcriptPage = ({
  callId,
  at,
  source,
  people,
  summary,
  lines,
}: {
  readonly callId: string;
  readonly at: Temporal.Instant;
  readonly source: Source;
  readonly people: readonly string[];
  readonly summary: string;
  readonly lines: readonly Line[];
}): string =>
  [
    `# Call ${callId}`,
    '',
    `Ended ${atText(at)}. With ${people.join(', ') || 'nobody else'}.`,
    source === 'macro'
      ? "Transcript: Macro's recording of the call."
      : 'Transcript: what you heard and said on the call (it was not recorded).',
    '',
    '## Summary',
    '',
    summary,
    '',
    '## Transcript',
    '',
    transcriptText(lines),
    '',
  ].join('\n');

/** A call's summary, kept for the conversation it was in. */
export const CallNote = z.object({
  at: At,
  callId: z.string(),
  channelId: z.string().optional(),
  summary: z.string(),
});
export type CallNote = z.infer<typeof CallNote>;

/** The newest summaries of calls in this conversation that ended within the day, newest last. */
export const notesFor = (
  notes: readonly CallNote[],
  channelId: string,
  now: Temporal.Instant
): readonly CallNote[] =>
  notes
    .filter(
      (note) =>
        note.channelId === channelId &&
        now.epochMilliseconds - note.at.epochMilliseconds < noteShownMs
    )
    .slice(-notesShown);

/** A note as the reply's prompt shows it. */
export const noteLine = (note: CallNote): string =>
  `${atText(note.at)} (callId ${note.callId}, \`readCallTranscript\` for all of it): ${note.summary}`;

/** The side question that summarizes a call Macro didn't record. */
export const summaryPrompt = (name: string, lines: readonly Line[]): string =>
  fill(summarizeText, { name, transcript: transcriptText(lines) });
