/**
 * A skill run as telemetry: one `skill.run` span with its outcome, a
 * `skill.subgoal` span per subgoal and a `skill.grant` span per other step,
 * and one work-log line with what the run touched. Spans and the log carry
 * names, counts, hosts and ids, never a value, page text or a full URL.
 */
import type { Trace } from '../../agent/trace.ts';
import { hostOf } from '../browser/browse.ts';
import type { Kit, Secret, Subgoal } from './kit.ts';
import type { SkillRun } from './library.ts';

/** What one step touched, for the work log: a host, a vault item's name and field, a mailbox. */
export type Touched = {
  readonly call: string;
  readonly host?: string;
  readonly item?: string;
  readonly field?: string;
};

/** A run's counts and what it touched, filled in as its kit is used. */
export type Tally = {
  subgoals: number;
  steps: number;
  readonly touched: Touched[];
};

export const tally = (): Tally => ({ subgoals: 0, steps: 0, touched: [] });

const secretTouched = (secret: Secret): Pick<Touched, 'item' | 'field'> => ({
  item: secret.item.name,
  field: 'code' in secret ? 'code' : secret.field,
});

/**
 * The kit with each step in a span under the run's, counted and noted in
 * `counts`. A subgoal's span records its status and reason.
 */
export const traced = (kit: Kit, trace: Trace, counts: Tally): Kit => {
  const grant =
    <Args extends readonly unknown[], Value>(
      call: string,
      run: (...args: Args) => Promise<Value>,
      touched: (...args: Args) => Omit<Touched, 'call'> = () => ({})
    ) =>
    (...args: Args): Promise<Value> =>
      trace('skill.grant', async (span) => {
        span.set('skill.call', call);
        counts.steps += 1;
        counts.touched.push({ call, ...touched(...args) });
        return run(...args);
      });
  return {
    subgoal: (request: Subgoal) =>
      trace('skill.subgoal', async (span) => {
        counts.subgoals += 1;
        const result = await kit.subgoal(request);
        span.set('skill.subgoal.status', result.status);
        span.set('skill.subgoal.reason', result.reason);
        span.set('skill.subgoal.goal_length', request.goal.length);
        counts.touched.push({ call: 'subgoal', host: hostOf(result.page.url) });
        return result;
      }),
    open: grant('open', kit.open, (url) => ({ host: hostOf(url) })),
    captcha: grant('captcha', kit.captcha),
    page: grant('page', kit.page),
    paste: grant('paste', kit.paste, secretTouched),
    enter: grant('enter', kit.enter),
    vault: {
      usable: grant('vault.usable', kit.vault.usable, (item) => ({
        item: item.name,
      })),
      newLogin: grant('vault.newLogin', kit.vault.newLogin, ({ name }) => ({
        item: name,
      })),
    },
    mailbox: {
      address: grant('mailbox.address', kit.mailbox.address),
      expect: grant('mailbox.expect', kit.mailbox.expect, ({ fromDomain }) => ({
        host: fromDomain,
      })),
      code: grant('mailbox.code', kit.mailbox.code),
      link: grant('mailbox.link', kit.mailbox.link),
    },
    chat: { ask: grant('chat.ask', kit.chat.ask) },
    self: {
      history: grant('self.history', kit.self.history),
      note: grant('self.note', kit.self.note, (name) => ({ item: name })),
      think: grant('self.think', kit.self.think),
      schedules: grant('self.schedules', kit.self.schedules),
      propose: grant('self.propose', kit.self.propose, ({ name }) => ({
        item: name,
      })),
      develop: grant('self.develop', kit.self.develop, (change) => ({
        item: [
          ...(change.principles === undefined ? [] : ['PRINCIPLES.md']),
          ...(change.persona === undefined ? [] : ['config/persona.json']),
        ].join(','),
      })),
      memory: {
        policy: grant('memory.policy', kit.self.memory.policy),
        catalog: grant('memory.catalog', kit.self.memory.catalog),
        recall: grant('memory.recall', kit.self.memory.recall),
        remember: grant('memory.remember', kit.self.memory.remember),
        forget: grant('memory.forget', kit.self.memory.forget),
        prune: grant('memory.prune', kit.self.memory.prune),
      },
    },
    verify: (claim, proof, output) =>
      trace('skill.grant', async (span) => {
        span.set('skill.call', 'verify');
        counts.steps += 1;
        counts.touched.push({ call: 'verify' });
        return kit.verify(claim, proof, output);
      }),
    profile: grant('profile', kit.profile),
    now: kit.now,
  };
};

/** The run's span attributes: names, numbers and the outcome's kind. */
export const runAttributes = (
  ran: SkillRun,
  counts: Tally,
  runtimeVersion: string
): Readonly<Record<string, string | number>> => ({
  'skill.name': ran.skill,
  'skill.version': ran.version,
  'skill.source': ran.source,
  'skill.outcome': ran.outcome.kind,
  'skill.subgoals': counts.subgoals,
  'skill.steps': counts.steps,
  'runtime.version': runtimeVersion,
});

/** The run's work-log line: which skill, how it ended, and what it touched. */
export const workLogLine = (ran: SkillRun, counts: Tally): object => ({
  skill: ran.skill,
  version: ran.version,
  source: ran.source,
  outcome: ran.outcome.kind,
  subgoals: counts.subgoals,
  steps: counts.steps,
  touched: counts.touched,
});
