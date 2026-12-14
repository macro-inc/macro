/**
 * The fast inner loop: Claude hands it a subgoal, and it runs observe →
 * one Jev decision cycle → execute on the observed node → observe, until
 * the subgoal looks done or it needs Claude. It hands back on DONE (Claude
 * checks; never while a visible password field is empty), BLOCKED, an unsure decision, no progress, a human check, a
 * password field, a code or a value it can't get, or too many steps.
 * Model output only picks among observed operations and refs, and becomes a
 * typed field value; never a selector, a coordinate or code.
 */
import type { Trace } from '../../../agent/trace.ts';
import { maskSecrets } from '../../../redaction/index.ts';
import { type Step, type Stepped, staleMark, untrusted } from '../browse.ts';
import { isDangerous } from '../danger.ts';
import {
  type Control,
  describe,
  headsOf,
  type Operation,
  type Target,
  type Targeted,
} from './candidates.ts';
import {
  type Confidence,
  type DecisionInput,
  decide,
  defaultConfidence,
  questionsOf,
  rules,
  sure,
} from './decision.ts';
import type { SubgoalMail } from './mailbox.ts';
import type { Observed } from './observe.ts';
import { mostPageText, parseText, type TextContext } from './text.ts';

/** Answers to one cycle's questions: probabilities by key, and keys that got none in time. */
export type Answers = {
  readonly probabilities: Readonly<Record<string, number>>;
  readonly unanswered: readonly string[];
};

export type LoopPorts = {
  /** One guarded browser step (driver check, span), as every other step. */
  readonly step: (action: Step) => Promise<Stepped>;
  /** Jev, through the platform: every question of a cycle in one batched decision. */
  readonly decide: (request: {
    readonly input: DecisionInput;
    readonly questions: Readonly<Record<string, string>>;
  }) => Promise<Answers>;
  /** The small text model's raw structured answer for TYPE_TEXT. */
  readonly write: (context: TextContext) => Promise<unknown>;
  /**
   * The agent's own mailbox for this subgoal: its address goes into email
   * fields, and a code field waits for the code's email. Opened as the
   * subgoal starts, so older mail doesn't count, and awaited only when a
   * field needs it.
   */
  readonly mail: () => Promise<SubgoalMail>;
  /**
   * The CAPTCHA solver (`solveCaptcha`): the loop calls it once when a human
   * check shows, rather than hand back for it.
   */
  readonly solve: (reason: string) => Promise<{ readonly outcome: string }>;
  readonly trace: Trace;
  /** Milliseconds, for latencies. */
  readonly now: () => number;
};

/** What Claude asks the loop for. */
export type Subgoal = {
  /** One concrete subgoal, with when to stop: "sign up with ada@example.com; stop at the code". */
  readonly goal: string;
  /** Browser actions at most, a whole number from 1; 25 by default. */
  readonly maxSteps?: number;
};

/** Why the loop handed back. */
export type Reason =
  | 'done'
  | 'blocked'
  | 'unsure'
  | 'no_progress'
  | 'captcha'
  | 'secret_field'
  | 'no_text'
  | 'text_failed'
  | 'no_code'
  | 'no_mailbox'
  | 'step_limit'
  | 'unanswered'
  | 'dialog'
  | 'failing'
  /** A step was refused as dangerous: ask people (`confirmWithPeople`), then do it with the approval. */
  | 'dangerous';

/** One step the loop took, for Claude and the bake-off. */
export type Taken = {
  readonly operation: Operation | 'SOLVE_CAPTCHA';
  /** For SOLVE_CAPTCHA: what the solver came to. */
  readonly solved?: string;
  readonly target?: string;
  readonly text?: string;
  readonly probability: number;
  readonly decideMs: number;
  readonly textMs?: number;
  readonly actMs?: number;
  readonly changed?: boolean;
  readonly stale?: boolean;
};

export type Outcome = {
  /** `done` means the loop thinks the subgoal is met: check the page before you rely on it. */
  readonly status: 'done' | 'handed_back';
  readonly reason: Reason;
  /** What it needs, in plain words. */
  readonly detail: string;
  readonly steps: readonly Taken[];
  readonly decisions: number;
  readonly questions: number;
  readonly textCalls: number;
  readonly elapsedMs: number;
  /**
   * The page as it is now, with refs to carry on from; or why it couldn't
   * be read (the owner took the screen): look at it before acting again.
   */
  readonly page: Stepped | { readonly unavailable: string };
};

export const defaultMaxSteps = 25;
/** Actions in a row that changed nothing (WAIT aside) before the loop gives up. */
export const noProgressAfter = 3;
/** Failed actions in a row before the loop gives up. */
const failuresAllowed = 2;
/** Recent actions the models see. */
const recentShown = 8;

/** The most control lines one decision sees: the heads' candidates first, so every request fits its 64 KiB. */
const mostControlLines = 120;
/** The most of a URL the models see. */
const mostUrl = 300;
/** The most of a page-given name a hand-back's detail quotes. */
const mostNamed = 80;

/** The controls the decision model sees: every head's candidates first, then the rest, capped. */
const shownControls = (
  controls: readonly Control[],
  heads: Readonly<Record<Targeted, readonly Target[]>>
): readonly string[] => {
  const candidates = new Set(
    Object.values(heads).flatMap((head) => head.map((target) => target.ref))
  );
  return [
    ...controls.filter((control) => candidates.has(control.ref)),
    ...controls.filter((control) => !candidates.has(control.ref)),
  ]
    .slice(0, mostControlLines)
    .map(line);
};

/** A page-given name quoted in a hand-back, as untrusted page data. */
const quoted = (name: string): string =>
  untrusted(JSON.stringify(name.slice(0, mostNamed)));

const line = (control: Control): string =>
  `[${control.ref}] ${describe(control)}`;

/** The most of a goal the CAPTCHA solver's reason gets. */
const mostShortGoal = 120;

/**
 * A subgoal's goal as the CAPTCHA solver's reason, which is recorded: no URLs
 * or email addresses, one line, cut short.
 */
export const shortGoal = (goal: string): string =>
  goal
    .replace(/\bhttps?:\/\/\S+/gi, 'a page')
    .replace(/[^\s@]+@[^\s@]+\.[A-Za-z]{2,}/g, 'an email address')
    .replace(/\s+/g, ' ')
    .trim()
    .slice(0, mostShortGoal);

/** An email address written in the goal: then the goal, not the agent's own address, says what to type. */
const namesAnAddress = /[^\s@]+@[^\s@]+\.[A-Za-z]{2,}/;

/** What the solver can come to that lets the loop carry on. */
const carriesOn = new Set(['solved', 'injected', 'noChallenge']);

/** Whether a step's error says the page changed since its decision. */
export const isStale = (error: unknown): boolean =>
  error instanceof Error && error.message.startsWith(staleMark);

/** An error's first line, cut short: what a hand-back's detail says of it. */
const firstLine = (error: unknown): string =>
  (error instanceof Error
    ? (error.message.split('\n')[0] ?? '')
    : String(error)
  ).slice(0, 200);

type MailOpened =
  | { readonly kind: 'ready'; readonly mail: SubgoalMail }
  | { readonly kind: 'unavailable'; readonly why: string };

const opened = async (
  open: () => Promise<SubgoalMail>
): Promise<MailOpened> => {
  try {
    return { kind: 'ready', mail: await open() };
  } catch (error) {
    return { kind: 'unavailable', why: firstLine(error) };
  }
};

const observedOf = (stepped: Stepped): Observed => {
  if (stepped.observed === undefined)
    throw new Error("your browser didn't return what it saw");
  return stepped.observed;
};

/** Runs a subgoal on the current tab, in one `browser.subgoal` span with a `browser.fast_step` span per cycle. */
export const runSubgoal = (
  ports: LoopPorts,
  { goal, maxSteps = defaultMaxSteps }: Subgoal,
  confidence: Confidence = defaultConfidence
): Promise<Outcome> =>
  ports.trace('browser.subgoal', async (subgoal) => {
    if (!Number.isInteger(maxSteps) || maxSteps < 1)
      throw new Error(
        `maxSteps must be a whole number from 1, not ${String(maxSteps)}`
      );
    const started = ports.now();
    const steps: Taken[] = [];
    const recent: string[] = [];
    let decisions = 0;
    let questionsAsked = 0;
    let textCalls = 0;
    let unchanged = 0;
    let failures = 0;
    let staleInRow = 0;
    let unansweredInRow = 0;
    let solveTried = false;
    const typedCodes: string[] = [];
    const mailing = opened(ports.mail);
    let observed = observedOf(await ports.step({ kind: 'observe' }));

    const finish = async (reason: Reason, detail: string): Promise<Outcome> => {
      subgoal.set('browser.subgoal.reason', reason);
      subgoal.set('browser.subgoal.steps', steps.length);
      subgoal.set('browser.subgoal.decisions', decisions);
      subgoal.set('browser.subgoal.questions', questionsAsked);
      subgoal.set('browser.subgoal.text_calls', textCalls);
      let page: Outcome['page'];
      try {
        page = await ports.step({ kind: 'snapshot', hidden: typedCodes });
      } catch (error) {
        page = { unavailable: firstLine(error) };
      }
      return {
        status: reason === 'done' ? 'done' : 'handed_back',
        reason,
        detail,
        steps,
        decisions,
        questions: questionsAsked,
        textCalls,
        elapsedMs: ports.now() - started,
        page,
      };
    };

    for (let cycle = 0; ; cycle++) {
      if (steps.length >= maxSteps)
        return finish('step_limit', `took ${maxSteps} steps without finishing`);
      if (observed.challenge && !solveTried) {
        solveTried = true;
        const solving = ports.now();
        const { outcome } = await ports.solve(
          `A human check stopped this subgoal: ${shortGoal(goal)}`
        );
        steps.push({
          operation: 'SOLVE_CAPTCHA',
          probability: 1,
          decideMs: 0,
          actMs: ports.now() - solving,
          solved: outcome,
        });
        recent.push(`SOLVE_CAPTCHA -> ${outcome}`);
        subgoal.set('browser.subgoal.captcha', outcome);
        // Solved, or the token is in and its callback ran (`injected`): the page's own
        // Continue or Submit is Jev's next pick. `noChallenge`: nothing to solve after all.
        if (!carriesOn.has(outcome))
          return finish(
            'captcha',
            `the human check wasn't cleared (solveCaptcha: ${outcome}); ask your owner to take over the screen for it`
          );
        observed = observedOf(await ports.step({ kind: 'observe' }));
        continue;
      }
      const next = await ports.trace(
        'browser.fast_step',
        async (
          span
        ): Promise<
          | { readonly end: Reason; readonly detail: string }
          | { readonly observed: Observed }
        > => {
          span.set('browser.fast.cycle', cycle);
          const { controls } = observed;
          const heads = headsOf(controls);
          const questions = questionsOf(heads, controls);
          const count = Object.keys(questions).length;
          span.set('browser.fast.controls', controls.length);
          span.set('browser.fast.questions', count);
          const input: DecisionInput = {
            goal,
            rules,
            page: {
              url: maskSecrets(observed.url).value.slice(0, mostUrl),
              title: observed.title,
              text: observed.text,
            },
            controls: shownControls(controls, heads),
            recent: recent.slice(-recentShown),
          };
          const asked = ports.now();
          // The SDK call carries the active span's trace: this step's.
          let answers: Answers;
          try {
            answers = await ports.decide({ input, questions });
          } catch (error) {
            span.set('browser.fast.outcome', 'decision_failed');
            span.fail?.('browser_fast_decision_failed');
            return {
              end: 'unanswered',
              detail: `the decision model didn't answer: ${firstLine(error)}`,
            };
          }
          const decideMs = ports.now() - asked;
          decisions++;
          questionsAsked += count;
          span.set('browser.fast.decide_ms', decideMs);
          span.set('browser.fast.unanswered', answers.unanswered.length);
          const decision = decide(heads, answers.probabilities);
          if (decision.kind === 'unanswered') {
            unansweredInRow++;
            span.set('browser.fast.outcome', 'unanswered');
            span.set('browser.fast.unanswered_why', decision.why);
            if (unansweredInRow >= failuresAllowed)
              return { end: 'unanswered', detail: decision.why };
            return { observed };
          }
          unansweredInRow = 0;
          const { operation, operationPick, target, targetPick } = decision;
          span.set('browser.fast.operation', operation);
          span.set('browser.fast.operation_p', operationPick.probability);
          span.set('browser.fast.operation_margin', operationPick.margin);
          if (target !== undefined && targetPick !== undefined) {
            span.set('browser.fast.target', target.ref);
            const role = observed.controls.find(
              (each) => each.ref === target.ref
            )?.role;
            if (role !== undefined) span.set('browser.fast.target_role', role);
            span.set('browser.fast.target_p', targetPick.probability);
            span.set('browser.fast.target_margin', targetPick.margin);
          }
          if (!sure(decision, confidence)) {
            span.set('browser.fast.outcome', 'unsure');
            const targetSays =
              target === undefined || targetPick === undefined
                ? ''
                : `, ${target.ref} at ${targetPick.probability.toFixed(2)}`;
            return {
              end: 'unsure',
              detail: `unsure what to do next (${operation} at ${operationPick.probability.toFixed(2)}${targetSays})`,
            };
          }
          // The decision model can call a form done with its password still
          // empty (it typed the name and email, then stopped): a visible,
          // empty password field is never done, it is the caller's to paste.
          const emptySecret = controls.find(
            (control) =>
              observed.secrets.includes(control.ref) &&
              control.states.includes('empty')
          );
          if (operation === 'DONE' && emptySecret !== undefined) {
            span.set('browser.fast.outcome', 'secret_field');
            span.set('browser.fast.done_refused', 'empty_secret');
            return {
              end: 'secret_field',
              detail: `a password field is still empty (ref ${emptySecret.ref}, ${quoted(emptySecret.name)}): copySecret and pasteInto it, then run the subgoal again`,
            };
          }
          if (operation === 'DONE') {
            span.set('browser.fast.outcome', 'done');
            return {
              end: 'done',
              detail: 'the page looks like the subgoal is met',
            };
          }
          if (operation === 'BLOCKED') {
            span.set('browser.fast.outcome', 'blocked');
            return {
              end: 'blocked',
              detail: 'nothing on the page can make progress',
            };
          }
          const control = controls.find((each) => each.ref === target?.ref);
          const typing =
            operation === 'TYPE_TEXT' && target !== undefined
              ? target.ref
              : undefined;
          const named =
            control === undefined ? '' : `, ${quoted(control.name)}`;
          if (typing !== undefined && observed.secrets.includes(typing)) {
            span.set('browser.fast.outcome', 'secret_field');
            return {
              end: 'secret_field',
              detail: `the next field takes a password (ref ${typing}${named}): copySecret and pasteInto it, then run the subgoal again`,
            };
          }
          const codeField =
            typing !== undefined && observed.codes.includes(typing);
          let text: string | undefined;
          let textMs: number | undefined;
          let keys = false;
          const needsMail =
            codeField ||
            (typing !== undefined &&
              observed.emails.includes(typing) &&
              !namesAnAddress.test(goal));
          const mail = needsMail ? await mailing : undefined;
          if (mail?.kind === 'unavailable') {
            span.set('browser.fast.outcome', 'no_mailbox');
            return {
              end: 'no_mailbox',
              detail: `your mailbox couldn't be read for the field (ref ${typing}${named}): ${mail.why}`,
            };
          }
          if (codeField && mail !== undefined) {
            const waiting = ports.now();
            const code = await mail.mail.code();
            textMs = ports.now() - waiting;
            span.set('browser.fast.code_ms', textMs);
            span.set('browser.fast.typed_from', 'mailbox_code');
            if (code === undefined) {
              span.set('browser.fast.outcome', 'no_code');
              return {
                end: 'no_code',
                detail: `no code reached your mailbox for the code field (ref ${typing}); check listMyEmail, or ask for a new code`,
              };
            }
            text = code;
            keys = true;
          } else if (mail !== undefined) {
            text = await mail.mail.address();
            span.set('browser.fast.typed_from', 'own_address');
          } else if (operation === 'TYPE_TEXT' && control !== undefined) {
            const writing = ports.now();
            let written:
              | { readonly text: string | undefined }
              | { readonly failed: string };
            try {
              written = {
                text: parseText(
                  await ports.write({
                    goal,
                    field: {
                      role: control.role,
                      name: control.name,
                      value: control.value,
                    },
                    page: {
                      title: observed.title,
                      text: observed.text.slice(0, mostPageText),
                    },
                    recent: recent.slice(-recentShown),
                  })
                ),
              };
            } catch (error) {
              written = { failed: firstLine(error) };
            }
            textMs = ports.now() - writing;
            textCalls++;
            span.set('browser.fast.text_ms', textMs);
            if ('failed' in written) {
              span.set('browser.fast.outcome', 'text_failed');
              span.fail?.('browser_fast_text_failed');
              return {
                end: 'text_failed',
                detail: `the text model gave no value for ${quoted(control.name)} (ref ${control.ref}): ${written.failed}`,
              };
            }
            if (written.text === undefined) {
              span.set('browser.fast.outcome', 'no_text');
              return {
                end: 'no_text',
                detail: `the goal doesn't say what to type into ${quoted(control.name)} (ref ${control.ref})`,
              };
            }
            text = written.text;
          }
          // A code is never repeated to a model or back to Claude.
          const shown =
            text === undefined
              ? undefined
              : keys
                ? '(the code from your mailbox)'
                : JSON.stringify(text);
          const acting = ports.now();
          if (keys && text !== undefined) typedCodes.push(text);
          try {
            const stepped = await ports.step({
              kind: 'act',
              act: {
                operation,
                ...(target === undefined ? {} : { ref: target.ref }),
                ...(target?.option === undefined
                  ? {}
                  : { option: target.option }),
                ...(text === undefined ? {} : { text }),
                ...(keys ? { keys } : {}),
                ...(control === undefined
                  ? {}
                  : {
                      expect: {
                        url: observed.url,
                        role: control.role,
                        name: control.name,
                      },
                    }),
              },
            });
            if (keys && mail?.kind === 'ready') mail.mail.entered();
            if (
              stepped.observed === undefined &&
              stepped.dialog !== undefined
            ) {
              span.set('browser.fast.outcome', 'dialog');
              return {
                end: 'dialog',
                detail: 'the page opened a dialog: answer it (answerDialog)',
              };
            }
            const after = observedOf(stepped);
            const actMs = ports.now() - acting;
            const changed = after.fingerprint !== observed.fingerprint;
            span.set('browser.fast.act_ms', actMs);
            span.set('browser.fast.changed', changed);
            span.set('browser.fast.outcome', 'ok');
            failures = 0;
            staleInRow = 0;
            unchanged = changed || operation === 'WAIT' ? 0 : unchanged + 1;
            steps.push({
              operation,
              probability: targetPick?.probability ?? operationPick.probability,
              decideMs,
              actMs,
              changed,
              ...(target === undefined ? {} : { target: target.ref }),
              ...(shown === undefined ? {} : { text: shown }),
              ...(textMs === undefined ? {} : { textMs }),
            });
            recent.push(
              `${operation}${control === undefined ? '' : ` ${line(control)}`}${target?.option === undefined ? '' : ` -> ${JSON.stringify(target.option)}`}${shown === undefined ? '' : ` <- ${shown}`}${changed ? '' : ' (nothing changed)'}`
            );
            if (unchanged >= noProgressAfter)
              return {
                end: 'no_progress',
                detail: `${noProgressAfter} actions in a row changed nothing`,
              };
            return { observed: after };
          } catch (error) {
            if (isDangerous(error)) {
              span.set('browser.fast.outcome', 'dangerous');
              return { end: 'dangerous', detail: firstLine(error) };
            }
            const stale = isStale(error);
            span.set('browser.fast.outcome', stale ? 'stale' : 'failed');
            if (stale) staleInRow++;
            else failures++;
            steps.push({
              operation,
              probability: targetPick?.probability ?? operationPick.probability,
              decideMs,
              stale,
              ...(target === undefined ? {} : { target: target.ref }),
            });
            if (failures >= failuresAllowed || staleInRow >= failuresAllowed)
              return {
                end: 'failing',
                detail: stale
                  ? `the page or element changed ${failuresAllowed} times in a row: ${firstLine(error)}`
                  : `the browser refused ${failuresAllowed} actions in a row: ${firstLine(error)}`,
              };
            return {
              observed: observedOf(await ports.step({ kind: 'observe' })),
            };
          }
        }
      );
      if ('end' in next) return finish(next.end, next.detail);
      observed = next.observed;
    }
  });
