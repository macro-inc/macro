import type { RoutineSubRoutine } from '@service-scheduled-action/generated/schemas';
import { describe, expect, it } from 'vitest';
import type { StepDraft } from './routine-steps';
import {
  inlineSubRoutines,
  placeSubRoutines,
  spawnedIds,
  subRoutineStart,
  withSubRoutine,
} from './sub-routines';

function codeStep(id: string, source: string): StepDraft {
  return {
    id,
    kind: 'code',
    title: id,
    summary: '',
    source,
    knobs: [],
  };
}

function definition(id: string): RoutineSubRoutine {
  return { id, name: id, trigger: { type: 'once' }, steps: [] };
}

describe('spawnedIds', () => {
  it('finds each definition a step names, once, in order', () => {
    const source = `
      await subRoutines.check_replies.spawn({ inputs: { thread } });
      await subRoutines['follow_up'].spawn({ at });
      await subRoutines?.check_replies.spawn({});
    `;
    expect(spawnedIds(source)).toEqual(['check_replies', 'follow_up']);
  });

  it('reads a sibling spawn, and skips names inside strings', () => {
    const source = `
      const note = "subRoutines.quoted.spawn() is text";
      await macro.routines.spawn('nudge', { inputs: {} });
      await subRoutines.check_replies.spawn({ name: \`about subRoutines.inner\` });
    `;
    expect(spawnedIds(source)).toEqual(['nudge', 'check_replies']);
  });

  it('finds none in code that spawns nothing', () => {
    expect(spawnedIds('export async function main() {}')).toEqual([]);
  });
});

describe('placeSubRoutines', () => {
  it('puts each definition under the first step that spawns it', () => {
    const steps = [
      codeStep('a', 'subRoutines.check_replies.spawn({})'),
      {
        id: 'b',
        kind: 'agent',
        target: { kind: 'model', model: '' },
        instructions: '',
      },
      codeStep(
        'c',
        'subRoutines.check_replies.spawn({}); subRoutines.nudge.spawn({})'
      ),
    ] as StepDraft[];
    const placed = placeSubRoutines(steps, [
      definition('nudge'),
      definition('check_replies'),
      definition('unused'),
    ]);
    expect([...placed.byStep]).toEqual([
      ['a', ['check_replies']],
      ['c', ['nudge']],
    ]);
    expect(placed.unplaced).toEqual(['unused']);
  });

  it('ignores a name no definition has', () => {
    const placed = placeSubRoutines(
      [codeStep('a', 'subRoutines.missing.spawn({})')],
      []
    );
    expect(placed.byStep.size).toBe(0);
  });
});

describe('withSubRoutine', () => {
  it('replaces only the definition with the id', () => {
    const next = { ...definition('b'), name: 'Renamed' };
    expect(
      withSubRoutine([definition('a'), definition('b')], 'b', next)
    ).toEqual([definition('a'), next]);
  });
});

describe('subRoutineStart', () => {
  it('reads once, once later, and a schedule', () => {
    expect(subRoutineStart({ trigger: { type: 'once' } })).toEqual({
      kind: 'once',
    });
    expect(
      subRoutineStart({ trigger: { type: 'once', after_minutes: 90 } })
    ).toEqual({ kind: 'once', afterMinutes: 90 });
    expect(
      subRoutineStart({
        trigger: { type: 'cron', schedule: '0 9 * * *', timezone: 'UTC' },
      })
    ).toEqual({ kind: 'cron', schedule: '0 9 * * *', timezone: 'UTC' });
  });
});

describe('inlineSubRoutines', () => {
  it('reads the name, trigger and prompt of each inline create', () => {
    const source = `
      export async function main({ macro }) {
        // macro.routines.create({ name: 'in a comment' }) is skipped
        for (const thread of threads) {
          await macro.routines.create({
            name: 'Check for replies',
            trigger: { type: 'once', at: later(thread) },
            userPrompt: "See whether \\"they\\" replied.\\nThen nudge.",
            steps: [{ code: \`if (x) { return '}'; }\` }],
          });
        }
        await macro.routines.create({ name: \`Weekly \${label}\`, trigger: { type: 'cron', schedule } });
      }
    `;
    expect(inlineSubRoutines(source)).toEqual([
      {
        name: 'Check for replies',
        trigger: 'once',
        instructions: 'See whether "they" replied.\nThen nudge.',
      },
      { trigger: 'cron' },
    ]);
  });

  it('reads only the create’s own fields, not its steps’ or knobs’', () => {
    const source = `
      await macro.routines.create({
        steps: [{ type: 'code', name: 'inner step', knobs: [{ name: 'k' }] }],
        trigger: { schedule: { type: 'nested' }, type: 'cron' },
        name: 'Outer',
      });
    `;
    expect(inlineSubRoutines(source)).toEqual([
      { name: 'Outer', trigger: 'cron' },
    ]);
  });

  it('reads the prompt of the create’s own Ask AI step', () => {
    const source = `
      await macro.routines.create({
        name: 'Nudge',
        trigger: { type: 'once', at },
        steps: [
          { type: 'code', title: 'Look', source: '{ instructions: "no" }' },
          { type: 'agent', instructions: 'Nudge the sender.' },
        ],
      });
    `;
    expect(inlineSubRoutines(source)).toEqual([
      { name: 'Nudge', trigger: 'once', instructions: 'Nudge the sender.' },
    ]);
  });

  it('reads no field out of another field’s string', () => {
    const source = `
      await macro.routines.create({
        description: "name: 'Wrong', userPrompt: 'Wrong'",
        name: 'Nudge',
        trigger: { type: 'once', at },
        steps: [
          { type: 'code', title: 'Look', source: "type: 'agent', instructions: 'Example only'" },
          { type: 'agent', instructions: 'Nudge the sender.' },
        ],
      });
    `;
    expect(inlineSubRoutines(source)).toEqual([
      { name: 'Nudge', trigger: 'once', instructions: 'Nudge the sender.' },
    ]);
  });

  it('reads no trigger or steps out of a string', () => {
    const source = `
      await macro.routines.create({
        name: "Nudge trigger: { type: 'cron' } steps: [{ type: 'agent', instructions: 'Wrong' }]",
        trigger: { type: 'once', at },
        steps: [{ type: 'agent', instructions: 'Nudge the sender.' }],
      });
    `;
    expect(inlineSubRoutines(source)).toEqual([
      {
        name: "Nudge trigger: { type: 'cron' } steps: [{ type: 'agent', instructions: 'Wrong' }]",
        trigger: 'once',
        instructions: 'Nudge the sender.',
      },
    ]);
  });

  it('skips a create whose argument never closes', () => {
    expect(inlineSubRoutines('macro.routines.create({ name: "x"')).toEqual([]);
  });
});
