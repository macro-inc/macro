import { expect, test } from 'bun:test';
import { state as makeState } from '../../../context/state.ts';
import { readCallTranscript, recordCall } from '../capabilities/record.ts';
import { callsPaths } from '../config.ts';
import { ledger } from '../ledger.ts';
import {
  CallNote,
  heardLines,
  noteLine,
  notesFor,
  transcriptText,
} from '../record.ts';

const join = (...parts: readonly string[]) => parts.join('/');
const paths = callsPaths({
  state: makeState({ root: '/agent', join }),
  join,
});
const now = Temporal.Instant.from('2026-12-04T10:00:00Z');

/** recordCall over files in memory, Macro's record as given, and a side model that answers `summary`. */
const rig = (macro: {
  readonly summary?: string;
  readonly lines: readonly { readonly name: string; readonly text: string }[];
}) => {
  const files = new Map<string, string>();
  const disk = {
    read: async (path: string) => files.get(path),
    write: async (path: string, text: string) => {
      files.set(path, text);
    },
    append: async (path: string, text: string) => {
      files.set(path, `${files.get(path) ?? ''}${text}`);
    },
  };
  const clock = { now: () => now, sleep: async () => undefined };
  const notes = ledger<
    CallNote,
    Omit<CallNote, 'at'> & { readonly at?: Temporal.Instant }
  >({
    file: paths.notes,
    schema: CallNote,
    disk,
    clock,
  });
  const logged: unknown[] = [];
  const asked: string[] = [];
  const context = {
    calls: {
      api: { record: async () => macro },
      notes,
      workNote: async (row: unknown) => {
        logged.push(row);
      },
      side: async ({ prompt }: { readonly prompt: string }) => {
        asked.push(prompt);
        return 'Tod will post the password; Timmy rotates it Friday.';
      },
      paths,
    },
    disk,
    clock,
    config: { identity: { name: 'Timmy' } },
  };
  return { context, files, notes, logged, asked };
};

const events = [
  {
    t: 1,
    type: 'turn.heard',
    who: 'macro|tod@example.com',
    name: 'Tod',
    text: 'Hi Timmy.',
  },
  { t: 2, type: 'brain.text', turn: 1, text: 'Hi Tod, what is up?' },
  { t: 3, type: 'stt.final', text: 'ignored' },
];

test('an unrecorded call is kept from what the agent heard and said, by name, summarized by the model', async () => {
  const { context, files, notes, logged, asked } = rig({ lines: [] });
  expect(
    await recordCall(context, { callId: 'call-1', channelId: 'dm-1', events })
  ).toEqual({ kept: true, source: 'heard' });

  const page = files.get(paths.transcript('call-1')) ?? '';
  expect(page).toContain('With Tod.');
  expect(page).toContain('what you heard and said');
  expect(page).toContain('Tod: Hi Timmy.\nTimmy: Hi Tod, what is up?');
  expect(page).not.toContain('macro|');
  expect(asked[0]).toContain('<transcript>\nTod: Hi Timmy.');
  expect(await notes.read()).toEqual([
    {
      at: now,
      callId: 'call-1',
      channelId: 'dm-1',
      summary: 'Tod will post the password; Timmy rotates it Friday.',
    },
  ]);
  expect(logged).toEqual([
    {
      summary:
        'Call with Tod: Tod will post the password; Timmy rotates it Friday.',
      entities: [{ entityType: 'call', entityId: 'call-1' }],
    },
  ]);
  expect(await readCallTranscript(context, { callId: 'call-1' })).toBe(page);
  expect(readCallTranscript(context, { callId: 'call-2' })).rejects.toThrow(
    'No transcript kept for call call-2.'
  );
});

test("a recorded call is kept from Macro's transcript and summary, and no model is asked", async () => {
  const { context, files, asked } = rig({
    summary: 'Ann and Timmy planned the launch.',
    lines: [
      { name: 'Ann', text: 'Launch Tuesday?' },
      { name: 'Timmy', text: 'Tuesday works.' },
    ],
  });
  expect(await recordCall(context, { callId: 'call-1', events })).toEqual({
    kept: true,
    source: 'macro',
  });
  const page = files.get(paths.transcript('call-1')) ?? '';
  expect(page).toContain("Macro's recording");
  expect(page).toContain('Ann: Launch Tuesday?\nTimmy: Tuesday works.');
  expect(page).toContain('Ann and Timmy planned the launch.');
  expect(asked).toEqual([]);
});

test('a call where nobody said anything keeps nothing', async () => {
  const { context, files, logged } = rig({ lines: [] });
  expect(await recordCall(context, { callId: 'call-1', events: [] })).toEqual({
    kept: false,
  });
  expect(files.size).toBe(0);
  expect(logged).toEqual([]);
});

test('a long transcript keeps its end, and says its start was cut', () => {
  const lines = Array.from({ length: 100 }, (_, index) => ({
    name: 'Ann',
    text: `line ${index}`,
  }));
  const text = transcriptText(lines, 200);
  expect(text.length).toBeLessThanOrEqual(240);
  expect(text.startsWith('(earlier lines cut)')).toBe(true);
  expect(text.endsWith('Ann: line 99')).toBe(true);
});

test("a reply is shown the day's last three call summaries of its own conversation", () => {
  const note = (callId: string, channelId: string, hoursAgo: number) => ({
    at: now.subtract({ hours: hoursAgo }),
    callId,
    channelId,
    summary: `summary ${callId}`,
  });
  const notes = [
    note('old', 'dm-1', 30),
    note('a', 'dm-1', 5),
    note('b', 'dm-1', 4),
    note('other', 'dm-2', 1),
    note('c', 'dm-1', 3),
    note('d', 'dm-1', 2),
  ];
  expect(notesFor(notes, 'dm-1', now).map(({ callId }) => callId)).toEqual([
    'b',
    'c',
    'd',
  ]);
  expect(noteLine(note('d', 'dm-1', 2))).toBe(
    '2026-12-04T08:00:00.000Z (callId d, `readCallTranscript` for all of it): summary d'
  );
});

test('heard lines read the speaker by name and the agent by its own', () => {
  expect(heardLines(events, 'Timmy')).toEqual([
    { name: 'Tod', text: 'Hi Timmy.' },
    { name: 'Timmy', text: 'Hi Tod, what is up?' },
  ]);
});
