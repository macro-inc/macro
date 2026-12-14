/**
 * A browser subgoal on the Claude path: until the browser's fast loop
 * (`runSubgoal`, the Jev engine) lands, a skill's `s.subgoal` runs here.
 * It takes the same request and returns the same result as the fast loop,
 * so the engine swaps without a skill changing. Each step, a small model
 * sees the goal and the page's snapshot and picks one action on an element
 * that is there; the action is checked before it runs. It never types into
 * a password or code field: it hands back `secret_field`, and the skill
 * pastes from the vault.
 */
import { match } from 'ts-pattern';
import { z } from 'zod';
import type { Step, Stepped } from '../browser/browse.ts';
import { isDangerous } from '../browser/danger.ts';
import type { Ask } from '../people/appraise.ts';
import type { Subgoal, SubgoalReason, SubgoalResult } from './kit.ts';
import system from './subgoal.md' with { type: 'text' };

export type SubgoalPorts = {
  /** One guarded browser step, as every other step. */
  readonly step: (action: Step) => Promise<Stepped>;
  /** The model, one question at a time. */
  readonly ask: Ask;
};

export const defaultMaxSteps = 25;
/** Actions in a row that changed nothing before it gives up. */
export const noProgressAfter = 3;
/** Failed actions, or answers it couldn't use, in a row before it gives up. */
export const failuresAllowed = 2;
/** Recent actions the model sees. */
const recentShown = 8;
/** How long one choice may take. */
export const chooseTimeoutMs = 30_000;

/** Playwright's AI snapshot refs: `e12`, or frame-prefixed like `f16e36` / `f1f2e3`. */
export const refPattern = /^(?:f\d+)*e\d+$/;
const ref = z.string().regex(refPattern);

/** What the model may answer: one action on an element it was shown, or that it is done, or must hand back. */
const Choice = z.discriminatedUnion('act', [
  z.object({ act: z.literal('click'), ref }),
  z.object({ act: z.literal('fill'), ref, value: z.string() }),
  z.object({
    act: z.literal('select'),
    ref,
    values: z.array(z.string()).min(1),
  }),
  z.object({ act: z.literal('check'), ref, checked: z.boolean() }),
  z.object({ act: z.literal('press'), key: z.string().min(1) }),
  z.object({ act: z.literal('wait') }),
  z.object({ act: z.literal('done'), detail: z.string() }),
  z.object({
    act: z.literal('hand_back'),
    reason: z.enum(['blocked', 'unsure', 'captcha', 'secret_field', 'no_text']),
    detail: z.string(),
  }),
]);
export type Choice = z.infer<typeof Choice>;

/** The model's answer as a choice: the one JSON object in it, checked. */
export const parseChoice = (answer: string): Choice | undefined => {
  const start = answer.indexOf('{');
  const end = answer.lastIndexOf('}');
  if (start === -1 || end < start) return undefined;
  try {
    const parsed = Choice.safeParse(JSON.parse(answer.slice(start, end + 1)));
    return parsed.success ? parsed.data : undefined;
  } catch {
    return undefined;
  }
};

/** The snapshot's line for a ref, if the page has that element. */
export const lineOf = (snapshot: string, wanted: string): string | undefined =>
  snapshot.split('\n').find((line) => line.includes(`[ref=${wanted}]`));

/** A field a password or a one-time code goes in: those are pasted, never typed. */
export const secretField =
  /password|passcode|one-time|verification code|\bcode\b|\botp\b|\bpin\b/i;

type Handback = { readonly reason: SubgoalReason; readonly detail: string };

/**
 * Keys it may press: named ones (Enter, Tab, ArrowDown), alone or with
 * modifiers, never a printable character, so it can't type a password or a
 * code one key at a time.
 */
const namedKey =
  /^(?:(?:Control|Shift|Alt|Meta)\+)*(?:Enter|Tab|Escape|Backspace|Delete|Space|Home|End|PageUp|PageDown|Arrow(?:Up|Down|Left|Right))$/;

/** Why a choice can't run on this page, if it can't. */
export const refused = (
  choice: Choice,
  snapshot: string
): Handback | undefined => {
  if (choice.act === 'press' && !namedKey.test(choice.key))
    return {
      reason: 'unsure',
      detail: `it chose to press "${choice.key}"; only named keys are pressed, text goes in with fill`,
    };
  if (!('ref' in choice)) return undefined;
  const line = lineOf(snapshot, choice.ref);
  if (line === undefined)
    return {
      reason: 'unsure',
      detail: `it chose ${choice.ref}, which isn't on the page`,
    };
  if (choice.act === 'fill' && secretField.test(line))
    return {
      reason: 'secret_field',
      detail: `a password or code goes in ${choice.ref}: paste it`,
    };
  return undefined;
};

/** The browser step a choice takes, if it is an action. */
export const stepOf = (choice: Choice): Step | undefined =>
  match(choice)
    .returnType<Step | undefined>()
    .with({ act: 'click' }, ({ ref }) => ({ kind: 'click', target: { ref } }))
    .with({ act: 'fill' }, ({ ref, value }) => ({
      kind: 'fill',
      target: { ref },
      text: value,
    }))
    .with({ act: 'select' }, ({ ref, values }) => ({
      kind: 'select',
      target: { ref },
      values,
    }))
    .with({ act: 'check' }, ({ ref, checked }) => ({
      kind: 'check',
      target: { ref },
      checked,
    }))
    .with({ act: 'press' }, ({ key }) => ({ kind: 'press', key }))
    .with({ act: 'wait' }, () => ({ kind: 'wait', ms: 1_000 }))
    .with({ act: 'done' }, { act: 'hand_back' }, () => undefined)
    .exhaustive();

/** One line for the model's list of what it already did: never a value it typed. */
const recentLine = (choice: Choice): string =>
  match(choice)
    .with({ act: 'fill' }, ({ ref }) => `fill ${ref}`)
    .with(
      { act: 'click' },
      { act: 'select' },
      { act: 'check' },
      ({ act, ref }) => `${act} ${ref}`
    )
    .with({ act: 'press' }, ({ key }) => `press ${key}`)
    .otherwise(({ act }) => act);

/** The question for one step: the goal, what it did, and the page as data. */
export const question = (
  goal: string,
  page: Stepped,
  recent: readonly string[]
): string =>
  [
    `Goal: ${goal}`,
    `Done so far: ${recent.length === 0 ? 'nothing' : recent.slice(-recentShown).join(', ')}`,
    `Page: ${page.title} (${page.url})`,
    page.snapshot ?? '',
  ].join('\n\n');

const snapshotOf = (page: Stepped): string => page.snapshot ?? '';

/** Runs a subgoal on the current tab, one model choice per step. */
export const claudeSubgoal =
  (ports: SubgoalPorts) =>
  async ({
    goal,
    maxSteps = defaultMaxSteps,
  }: Subgoal): Promise<SubgoalResult> => {
    const recent: string[] = [];
    let page = await ports.step({ kind: 'snapshot' });
    let unchanged = 0;
    let failures = 0;
    const result = (
      status: SubgoalResult['status'],
      reason: SubgoalReason,
      detail: string
    ): SubgoalResult => ({ status, reason, detail, page });
    for (let taken = 0; taken < maxSteps; taken += 1) {
      if (page.dialog !== undefined)
        return result(
          'handed_back',
          'dialog',
          `the page asks: ${page.dialog.type}`
        );
      const choice = parseChoice(
        await ports.ask(question(goal, page, recent), {
          system,
          timeoutMs: chooseTimeoutMs,
        })
      );
      if (choice === undefined) {
        failures += 1;
        if (failures >= failuresAllowed)
          return result(
            'handed_back',
            'unanswered',
            'no usable answer from the model'
          );
        continue;
      }
      if (choice.act === 'done') return result('done', 'done', choice.detail);
      if (choice.act === 'hand_back')
        return result('handed_back', choice.reason, choice.detail);
      const stopped = refused(choice, snapshotOf(page));
      if (stopped !== undefined)
        return result('handed_back', stopped.reason, stopped.detail);
      const action = stepOf(choice);
      if (action === undefined) continue;
      const before = page;
      try {
        page = await ports.step(action);
        failures = 0;
      } catch (error) {
        if (isDangerous(error))
          return result(
            'handed_back',
            'dangerous',
            error instanceof Error ? error.message : String(error)
          );
        failures += 1;
        recent.push(`${recentLine(choice)} (failed)`);
        const why = error instanceof Error ? error.message : String(error);
        if (failures >= failuresAllowed)
          return result('handed_back', 'failing', why);
        // The action may have happened before the step failed: decide the
        // next one from the page as it is now, never the one before.
        try {
          page = await ports.step({ kind: 'snapshot' });
        } catch {
          return result('handed_back', 'failing', why);
        }
        continue;
      }
      recent.push(recentLine(choice));
      const same =
        before.url === page.url && snapshotOf(before) === snapshotOf(page);
      unchanged = same && choice.act !== 'wait' ? unchanged + 1 : 0;
      if (unchanged >= noProgressAfter)
        return result(
          'handed_back',
          'no_progress',
          `${noProgressAfter} actions changed nothing`
        );
    }
    return result(
      'handed_back',
      'step_limit',
      `${maxSteps} steps and not done`
    );
  };
