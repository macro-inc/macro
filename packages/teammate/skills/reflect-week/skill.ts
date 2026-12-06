/**
 * The teammate's weekly look back: its record of the week (skill outcomes,
 * its changes to itself and any reverts, its schedules) goes to a model,
 * which writes a short reflection to its memory and proposes at most three
 * changes. The skill makes none of them: the agent carries each out through
 * the skill or the owner it belongs to.
 */
import { z } from 'zod';
import { failed, stop } from '../../behavior/capabilities/skills/outcome.ts';
import { skill } from '../../behavior/capabilities/skills/skill.ts';
import guidance from './guidance.md' with { type: 'text' };
import task from './reflect.md' with { type: 'text' };

/** How far back a reflection looks when not told. */
const weekHours = 7 * 24;
/** The most changes one reflection proposes. */
export const mostProposals = 3;

const Proposal = z.discriminatedUnion('kind', [
  z.strictObject({
    kind: z.literal('schedule'),
    schedule: z.string().min(1),
    change: z.union([
      z.strictObject({ every: z.string().min(1) }),
      z.strictObject({ rule: z.string().min(1), tz: z.string().optional() }),
    ]),
    why: z.string().min(1),
  }),
  z.strictObject({
    kind: z.literal('principles'),
    change: z.string().min(1),
    why: z.string().min(1),
  }),
  z.strictObject({
    kind: z.literal('ask_owner'),
    question: z.string().min(1),
  }),
]);

/** The model's answer, checked: it is data from another program. */
const Answer = z.strictObject({
  reflection: z.string().min(1),
  proposals: z.array(Proposal).max(mostProposals),
});

/** The one JSON object in a model's answer, if it is a usable reflection. */
export const parseAnswer = (
  text: string
): z.infer<typeof Answer> | undefined => {
  const start = text.indexOf('{');
  const end = text.lastIndexOf('}');
  if (start === -1 || end < start) return undefined;
  try {
    const parsed = Answer.safeParse(JSON.parse(text.slice(start, end + 1)));
    return parsed.success ? parsed.data : undefined;
  } catch {
    return undefined;
  }
};

export const reflectWeek = skill({
  name: 'reflect-week',
  version: 1,
  useWhen:
    'Use when it is time for your weekly reflection: look back on how your skills and your changes to yourself went, note it, and propose what to change.',
  input: z.object({
    /** Look back to this instant (ISO); a week before now when left out. */
    since: z.iso.datetime({ offset: true }).optional(),
  }),
  output: z.object({
    /** The note's name in your memory (`self/reflections/<note>.md`). */
    note: z.string(),
    proposals: z.array(Proposal),
  }),
  needs: { self: ['read', 'note', 'think'] },
  guidance,
  run: async (s, { since }) => {
    const now = Temporal.Instant.from(s.now());
    const from = since ?? now.subtract({ hours: weekHours }).toString();
    const facts = {
      ...(await s.self.history(from)),
      schedules: (await s.self.schedules()).map(({ name, when, paused }) => ({
        name,
        when,
        paused,
      })),
    };
    const answer = parseAnswer(await s.self.think(task, facts));
    if (answer === undefined)
      throw stop(
        failed(
          "the model's reflection wasn't one JSON object of the asked shape"
        )
      );
    const note = `week-${now.toZonedDateTimeISO('UTC').toPlainDate().toString()}`;
    await s.self.note(note, answer.reflection);
    return { note, proposals: answer.proposals };
  },
});
