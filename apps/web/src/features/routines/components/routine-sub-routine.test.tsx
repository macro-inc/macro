import type {
  RoutineStep,
  RoutineSubRoutine,
  StepProblem,
} from '@service-scheduled-action/generated/schemas';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@solidjs/testing-library';
import { createSignal, type JSX } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { type StepDraft, stepsFromWire } from '../core/routine-steps';
import { RoutineSteps } from './routine-step-editor';
import type { RoutineStepSlots } from './routine-steps';

vi.mock('@core/mobile/isMobile', () => ({ isMobile: () => false }));
vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => false }));

const slots: RoutineStepSlots = {
  PromptEditor: (props): JSX.Element => (
    <textarea
      aria-label="Instructions"
      value={props.initialValue}
      onInput={(event) => props.onChange(event.currentTarget.value)}
    />
  ),
  ExecutionPicker: () => <span>Model</span>,
};

const spawnStep: RoutineStep = {
  type: 'code',
  id: 'watch_threads',
  title: 'Watch each thread',
  summary: 'Starts a check for each thread.',
  source:
    'export async function main({ subRoutines }) { await subRoutines.check_replies.spawn({ inputs: { thread: "t" } }); }',
};

const checkReplies: RoutineSubRoutine = {
  id: 'check_replies',
  name: 'Check for replies',
  trigger: { type: 'once' },
  inputs: [{ name: 'thread', type: 'text', description: 'The thread' }],
  steps: [
    {
      type: 'code',
      id: 'look',
      title: 'Look for replies',
      summary: 'Looks at the thread.',
      source: 'export async function main() {}',
      sentence: 'Wait {days} days for a reply.',
      knobs: [{ type: 'number', name: 'days', label: 'Days', value: 3 }],
    },
    { type: 'agent', model: 'm', instructions: 'Nudge them politely.' },
  ],
};

const nightly: RoutineSubRoutine = {
  id: 'nightly',
  name: 'Nightly sweep',
  trigger: { type: 'cron', schedule: '0 2 * * *', timezone: 'UTC' },
  steps: [{ type: 'agent', model: 'm', instructions: 'Sweep.' }],
};

function renderRoutine(options: {
  steps: RoutineStep[];
  subRoutines?: RoutineSubRoutine[];
  subRoutineProblems?: StepProblem[];
}) {
  const [steps, setSteps] = createSignal<StepDraft[]>(
    stepsFromWire(options.steps)!
  );
  const [subRoutines, setSubRoutines] = createSignal(options.subRoutines);
  const [problems, setProblems] = createSignal(options.subRoutineProblems);
  render(() => (
    <RoutineSteps
      steps={steps()}
      onChange={setSteps}
      triggers={[]}
      defaultTarget={{ kind: 'model', model: 'm' }}
      slots={slots}
      subRoutines={subRoutines()}
      subRoutineProblems={problems()}
      onSubRoutineProblemsChange={setProblems}
      onSubRoutinesChange={setSubRoutines}
    />
  ));
  return Object.assign(subRoutines, { problems });
}

function openStepMenu(name: string, index: number) {
  const trigger = definition(name).getAllByRole('button', {
    name: 'Step actions',
    hidden: true,
  })[index]!;
  trigger.focus();
  fireEvent.keyDown(trigger, { key: 'Enter' });
}

function menuItem(name: string) {
  return screen.getByRole('menuitem', { name, hidden: true });
}

function definition(name: string) {
  return within(screen.getByRole('group', { name: `Sub-routine ${name}` }));
}

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe('a routine’s sub-routines', () => {
  it('shows each under the step that starts it, with what starts it and its own steps', () => {
    renderRoutine({
      steps: [spawnStep],
      subRoutines: [checkReplies, nightly],
    });
    const group = screen.getByRole('group', {
      name: 'Sub-routine Check for replies',
    });
    // After the step that spawns it, before the definitions no step starts.
    const spawner = screen.getByText('Watch each thread');
    expect(
      spawner.compareDocumentPosition(group) & Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
    const check = definition('Check for replies');
    expect(check.getByText('Once · dynamic time')).toBeTruthy();
    expect(check.getByText('thread')).toBeTruthy();
    expect(check.getByText('Look for replies')).toBeTruthy();
    fireEvent.click(check.getByRole('button', { name: /^2.*Ask AI/ }));
    expect(
      (
        check.getByRole('textbox', {
          name: 'Instructions',
        }) as HTMLTextAreaElement
      ).value
    ).toBe('Nudge them politely.');
    // A sub-routine's steps can be changed but not added to.
    expect(check.queryByRole('button', { name: 'Add step' })).toBeNull();

    expect(screen.getByText('Sub-routines no step starts yet')).toBeTruthy();
    expect(definition('Nightly sweep').getByText(/^Repeats · /)).toBeTruthy();
  });

  it('saves a new name, knob value and Ask AI prompt into its definition', async () => {
    const subRoutines = renderRoutine({
      steps: [spawnStep],
      subRoutines: [checkReplies],
    });
    const check = definition('Check for replies');

    const name = check.getByRole('textbox', { name: 'Sub-routine name' });
    name.focus();
    fireEvent.input(name, { target: { value: 'Chase replies' } });
    fireEvent.keyDown(name, { key: 'Enter' });
    expect(subRoutines()?.[0]?.name).toBe('Chase replies');

    const chase = definition('Chase replies');
    fireEvent.click(chase.getByRole('button', { name: 'Days: 3. Change it' }));
    const days = await screen.findByRole('spinbutton', { name: 'Days' });
    fireEvent.input(days, { target: { value: '5' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(subRoutines()?.[0]?.steps[0]).toMatchObject({
      type: 'code',
      id: 'look',
      knobs: [{ name: 'days', value: 5 }],
    });

    fireEvent.click(chase.getByRole('button', { name: /^2.*Ask AI/ }));
    fireEvent.input(chase.getByRole('textbox', { name: 'Instructions' }), {
      target: { value: 'Nudge them once.' },
    });
    expect(subRoutines()?.[0]).toMatchObject({
      id: 'check_replies',
      name: 'Chase replies',
      steps: [
        { type: 'code', knobs: [{ value: 5 }] },
        { type: 'agent', instructions: 'Nudge them once.' },
      ],
    });
  });

  it('shows drafting’s problems on the sub-routine step they belong to, and drops them with it', () => {
    const rendered = renderRoutine({
      steps: [spawnStep],
      subRoutines: [checkReplies],
      subRoutineProblems: [
        { index: 0, sub_routine: 'check_replies', problems: ['TS2339 here'] },
      ],
    });
    const check = definition('Check for replies');
    expect(check.getByRole('alert').textContent).toContain('TS2339 here');

    // Deleting the step that failed takes its problems, which held the
    // save back, with it.
    openStepMenu('Check for replies', 0);
    fireEvent.keyDown(menuItem('Delete step'), { key: 'Enter' });
    expect(rendered()?.[0]?.steps).toHaveLength(1);
    expect(rendered.problems()).toEqual([]);
    expect(check.queryByRole('alert')).toBeNull();
  });

  it('keeps a sub-routine’s last step and its one Ask AI step', () => {
    const subRoutines = renderRoutine({
      steps: [spawnStep],
      subRoutines: [checkReplies],
    });
    openStepMenu('Check for replies', 1);
    expect(menuItem('Duplicate').getAttribute('aria-disabled')).toBe('true');
    fireEvent.keyDown(menuItem('Delete step'), { key: 'Enter' });
    expect(subRoutines()?.[0]?.steps).toHaveLength(1);

    openStepMenu('Check for replies', 0);
    expect(menuItem('Delete step').getAttribute('aria-disabled')).toBe('true');
  });

  it('reads a routine a step creates inline, to read only', () => {
    renderRoutine({
      steps: [
        {
          type: 'code',
          title: 'Follow up',
          source:
            'export async function main({ macro }) { await macro.routines.create({ name: "Follow up later", trigger: { type: "once", at }, userPrompt: "Ask whether they replied." }); }',
        },
      ],
    });
    const inline = within(
      screen.getByRole('group', { name: 'Follow up later' })
    );
    expect(inline.getByText('Once')).toBeTruthy();
    expect(inline.getByText('Ask whether they replied.')).toBeTruthy();
    expect(inline.queryByRole('textbox')).toBeNull();
  });
});
