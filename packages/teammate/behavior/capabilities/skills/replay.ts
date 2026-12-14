/**
 * Replay tests: a recording of a run (what each step returned: pages,
 * subgoal results, mail) goes in, and the skill's decisions come out (which
 * step it took next, with what). The kit answers from the recording, and
 * the first step that differs from it ends the replay with a divergence. So
 * a skill's tests run in CI with no browser, vault, mailbox or model.
 */
import type { Stepped } from '../browser/browse.ts';
import type { Scope } from '../memory/config.ts';
import type { Entry } from '../memory/entry.ts';
import type { Line } from '../memory/index.ts';
import type { SecretItem } from '../secrets/index.ts';
import type { LayerChange } from '../self/gates.ts';
import type {
  Developed,
  Kit,
  MailExpected,
  MailQuery,
  MemoryPolicy,
  Proof,
  Secret,
  Subgoal,
  SubgoalResult,
} from './kit.ts';
import { type Listed, run, type SkillRun } from './library.ts';
import { failed, needsOwner, stop } from './outcome.ts';
import { evidenceOf, unproven } from './proof.ts';
import type { Applied, History, Proposal, ScheduleView } from './self.ts';

/** One step of a recorded run: what the skill asked for, and what it got. */
export type Recorded =
  | {
      readonly call: 'subgoal';
      readonly request: Subgoal;
      readonly result: SubgoalResult;
    }
  | { readonly call: 'open'; readonly url: string; readonly result: Stepped }
  | { readonly call: 'page'; readonly result: Stepped }
  | {
      readonly call: 'captcha';
      readonly reason: string;
      readonly result: boolean;
    }
  | {
      readonly call: 'paste';
      readonly secret: Secret;
      readonly where: string;
      readonly result: Stepped;
    }
  | {
      readonly call: 'enter';
      readonly value: string;
      readonly where: string;
      readonly result: Stepped;
    }
  | {
      readonly call: 'vault.usable';
      readonly item: SecretItem;
      readonly result: boolean;
    }
  | {
      readonly call: 'vault.newLogin';
      readonly login: {
        readonly name: string;
        readonly url: string;
        readonly username: string;
      };
      readonly result: SecretItem;
    }
  | { readonly call: 'mailbox.address'; readonly result: string }
  | {
      readonly call: 'profile';
      readonly result: Readonly<Record<string, string>>;
    }
  | { readonly call: 'mailbox.expect'; readonly expected: MailExpected }
  | {
      readonly call: 'mailbox.code';
      readonly query: MailQuery;
      readonly result: string | undefined;
    }
  | {
      readonly call: 'mailbox.link';
      readonly query: MailQuery;
      readonly result: string | undefined;
    }
  /** The page the proof is checked on: the real check runs on it. */
  | {
      readonly call: 'verify';
      readonly claim: string;
      readonly proof: Proof;
      readonly page: Stepped;
    }
  | { readonly call: 'chat.ask'; readonly question: string }
  | {
      readonly call: 'self.history';
      readonly since: string;
      readonly result: History;
    }
  | {
      readonly call: 'self.note';
      readonly name: string;
      readonly markdown: string;
    }
  | {
      readonly call: 'self.think';
      readonly task: string;
      readonly facts: unknown;
      readonly result: string;
    }
  | {
      readonly call: 'self.schedules';
      readonly result: readonly ScheduleView[];
    }
  | {
      readonly call: 'self.propose';
      readonly proposal: Proposal;
      readonly result: Applied;
    }
  | {
      readonly call: 'self.develop';
      readonly change: LayerChange;
      readonly result: Developed;
    }
  | {
      readonly call: 'memory.policy';
      readonly result: Readonly<Record<Scope, MemoryPolicy>>;
    }
  | {
      readonly call: 'memory.catalog';
      readonly scope: Scope;
      readonly result: readonly Line[];
    }
  | {
      readonly call: 'memory.recall';
      readonly scope: Scope;
      readonly id: string;
      readonly result: Entry | undefined;
    }
  | {
      readonly call: 'memory.remember';
      readonly scope: Scope;
      readonly entry: {
        readonly title: string;
        readonly body: string;
        readonly tags?: readonly string[];
        readonly id?: string;
      };
      readonly result: string;
    }
  | {
      readonly call: 'memory.forget';
      readonly scope: Scope;
      readonly id: string;
      readonly result: boolean;
    }
  | {
      readonly call: 'memory.prune';
      readonly result: readonly {
        readonly scope: Scope;
        readonly id: string;
      }[];
    };

export type Recording = {
  /** The skill's name, as runSkill takes it. */
  readonly skill: string;
  readonly input: unknown;
  /** The instant the run started at, as ISO: `now()` answers it. */
  readonly at: string;
  readonly steps: readonly Recorded[];
};

export type Replayed = {
  readonly ran: SkillRun;
  /** Each step the skill took, as `call` with its arguments. */
  readonly decisions: readonly Recorded[];
  /** The first step that differed from the recording, if one did. */
  readonly divergence?: string;
  /** Recorded steps the skill never took. */
  readonly unused: number;
};

type Call = Recorded['call'];

/** Structural equality of JSON-like values: what a recorded argument is. */
export const same = (a: unknown, b: unknown): boolean => {
  if (a === b) return true;
  if (
    typeof a !== 'object' ||
    typeof b !== 'object' ||
    a === null ||
    b === null
  )
    return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const keys = (value: object) =>
    Object.entries(value)
      .filter(([, entry]) => entry !== undefined)
      .map(([key]) => key)
      .sort();
  const aKeys = keys(a);
  const bKeys = keys(b);
  return (
    same(aKeys.length, bKeys.length) &&
    aKeys.every(
      (key, index) =>
        key === bKeys[index] && same(Reflect.get(a, key), Reflect.get(b, key))
    )
  );
};

/** What a step is without its result: the decision a skill made. */
const decisionOf = (step: Recorded): Readonly<Record<string, unknown>> =>
  Object.fromEntries(
    Object.entries(step).filter(([key]) => key !== 'result' && key !== 'page')
  );

type Step<Kind extends Call> = Extract<Recorded, { readonly call: Kind }>;

const isCall = <Kind extends Call>(
  step: Recorded,
  call: Kind
): step is Step<Kind> => step.call === call;

/** Replays `recording` against the skills, with the run's kit answering from it. */
export const replay = async (
  skills: readonly Listed[],
  recording: Recording
): Promise<Replayed> => {
  const decisions: Recorded[] = [];
  let next = 0;
  let divergence: string | undefined;

  /** The recorded step, if the skill's step is the one recorded; ends the run otherwise. */
  const take = <Kind extends Call>(taken: Step<Kind>): Step<Kind> => {
    decisions.push(taken);
    const recorded = recording.steps[next];
    if (
      recorded !== undefined &&
      isCall(recorded, taken.call) &&
      same(decisionOf(recorded), decisionOf(taken))
    ) {
      next += 1;
      return recorded;
    }
    divergence = `step ${next + 1}: the skill did ${JSON.stringify(decisionOf(taken))}, the recording has ${recorded === undefined ? 'nothing more' : JSON.stringify(decisionOf(recorded))}`;
    throw stop(failed(`replay diverged at ${divergence}`));
  };

  // The recorded result stands in for the real one; placeholders below are what the skill passed.
  const empty: Stepped = { url: '', title: '' };
  const kit: Kit = {
    subgoal: async (request) =>
      take({
        call: 'subgoal',
        request,
        result: { status: 'done', reason: 'done', detail: '', page: empty },
      }).result,
    open: async (url) => take({ call: 'open', url, result: empty }).result,
    page: async () => take({ call: 'page', result: empty }).result,
    captcha: async (reason) =>
      take({ call: 'captcha', reason, result: false }).result,
    paste: async (secret, where) =>
      take({ call: 'paste', secret, where, result: empty }).result,
    enter: async (value, where) =>
      take({ call: 'enter', value, where, result: empty }).result,
    vault: {
      usable: async (item) =>
        take({ call: 'vault.usable', item, result: false }).result,
      newLogin: async (login) =>
        take({
          call: 'vault.newLogin',
          login,
          result: { teamId: '', itemId: '', name: '', kind: 'login' },
        }).result,
    },
    mailbox: {
      address: async () => take({ call: 'mailbox.address', result: '' }).result,
      expect: async (expected) => {
        take({ call: 'mailbox.expect', expected });
      },
      code: async (query) =>
        take({ call: 'mailbox.code', query, result: undefined }).result,
      link: async (query) =>
        take({ call: 'mailbox.link', query, result: undefined }).result,
    },
    chat: {
      ask: async (question) => {
        take({ call: 'chat.ask', question });
        throw stop(needsOwner(question));
      },
    },
    verify: async (claim, proof, output) => {
      const { page } = take({ call: 'verify', claim, proof, page: empty });
      const missing = unproven(proof, page);
      if (missing.length > 0)
        throw stop(
          failed(`not ${claim}: ${missing.join('; ')}`, evidenceOf(page))
        );
      return output;
    },
    self: {
      history: async (since) =>
        take({
          call: 'self.history',
          since,
          result: { since, skills: [], changes: [] },
        }).result,
      note: async (name, markdown) => {
        take({ call: 'self.note', name, markdown });
      },
      think: async (task, facts) =>
        take({ call: 'self.think', task, facts, result: '' }).result,
      schedules: async () =>
        take({ call: 'self.schedules', result: [] }).result,
      propose: async (proposal) =>
        take({
          call: 'self.propose',
          proposal,
          result: { kind: 'refused', reason: '' },
        }).result,
      develop: async (change) =>
        take({
          call: 'self.develop',
          change,
          result: { kind: 'refused', reason: '' },
        }).result,
      memory: {
        policy: async () =>
          take({
            call: 'memory.policy',
            result: { identity: {}, people: {}, notes: {}, projects: {} },
          }).result,
        catalog: async (scope) =>
          take({ call: 'memory.catalog', scope, result: [] }).result,
        recall: async (scope, id) =>
          take({ call: 'memory.recall', scope, id, result: undefined }).result,
        remember: async (scope, entry) =>
          take({ call: 'memory.remember', scope, entry, result: '' }).result,
        forget: async (scope, id) =>
          take({ call: 'memory.forget', scope, id, result: false }).result,
        prune: async () => take({ call: 'memory.prune', result: [] }).result,
      },
    },
    profile: async () => take({ call: 'profile', result: {} }).result,
    now: () => recording.at,
  };

  const ran = await run(skills, kit, {
    name: recording.skill,
    input: recording.input,
  });
  return {
    ran,
    decisions,
    ...(divergence === undefined ? {} : { divergence }),
    unused: recording.steps.length - next,
  };
};
