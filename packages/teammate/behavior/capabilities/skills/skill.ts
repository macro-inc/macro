/**
 * A skill: a capability with a contract. A name, a version, a "use when"
 * line, typed input and output, what it needs, cheap preconditions, guidance
 * read on demand, and a run that composes the step kit. `skill(...)` checks
 * the contract once, when the module loads, and packs the typed definition
 * into a `Skill` the runner can hold beside others of other types.
 *
 * Input and output are zod schemas, unlike a capability function's plain
 * types: a skill's input comes from a script as data, and the runner (soon
 * in another process) is the boundary where data is checked.
 */
import { z } from 'zod';
import type { Mandate } from '../browser/danger.ts';
import { underMandate } from '../browser/mandate.ts';
import type { Kit, Subgoal, SubgoalResult } from './kit.ts';
import {
  blocked,
  failed,
  type Outcome,
  ok,
  stop,
  stoppedBy,
} from './outcome.ts';

/** What the run may use. Anything not listed is refused. */
export type Needs = {
  readonly browser?: true;
  readonly secrets?: readonly ('copy' | 'write')[];
  readonly mailbox?: readonly ('read' | 'send')[];
  readonly chat?: readonly 'post'[];
  /** The teammate itself: `read` its record and schedules, `note` to memory, `think` with a model, `propose` changes. */
  readonly self?: readonly ('read' | 'note' | 'think' | 'propose' | 'memory')[];
};

/**
 * A check before any step. It returns why the skill can't run (the run is
 * then `blocked`, never `failed`), or nothing when it can.
 */
export type Precondition<Input> = {
  /** What it checks, in a few words: "the vault item is usable". */
  readonly name: string;
  readonly check: (kit: Kit, input: Input) => Promise<string | undefined>;
};

export type Definition<Input extends z.ZodType, Output extends z.ZodType> = {
  /** Kebab case: `log-in`. */
  readonly name: string;
  /** A whole number from 1, raised on any change to what the skill does. */
  readonly version: number;
  /** "Use when …", at most `mostUseWhen` characters: the only text routing reads. */
  readonly useWhen: string;
  readonly input: Input;
  readonly output: Output;
  readonly needs: Needs;
  readonly preconditions?: readonly Precondition<z.output<Input>>[];
  /** When not to use it and known quirks of sites: shown only by describeSkill. */
  readonly guidance?: string;
  /**
   * The work its input asks for, which the browser lets by without a
   * person's approval where it covers a danger (`browser/danger.ts`).
   */
  readonly mandate?: (input: z.output<Input>) => Mandate;
  /**
   * Does the job. It returns the output (usually through `s.verify`), or
   * throws: `stop(...)` for a set outcome, anything else is `failed`.
   */
  readonly run: (s: Kit, input: z.output<Input>) => Promise<z.input<Output>>;
};

/** Where a skill comes from: the package, the agent's own repository, or (later) its team. */
export type Source = 'macro' | 'own' | 'team';

/** A run that is ready to start, or input that doesn't fit the skill. */
export type Started =
  | { readonly kind: 'invalid'; readonly issues: string }
  | {
      readonly kind: 'ready';
      readonly run: (kit: Kit) => Promise<Outcome<unknown>>;
    };

/** A skill packed for the runner: its contract as data, and a way to start it on input from outside. */
export type Skill = {
  readonly name: string;
  readonly version: number;
  readonly useWhen: string;
  readonly needs: Needs;
  readonly preconditions: readonly string[];
  readonly guidance: string;
  /** The input and output as JSON Schema, for describeSkill. */
  readonly inputSchema: unknown;
  readonly outputSchema: unknown;
  readonly start: (input: unknown) => Started;
};

export const mostUseWhen = 300;
const kebab = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/;
const useWhenStart = /^Use when /;

const issuesOf = (error: z.ZodError): string =>
  error.issues
    .map(
      (issue) =>
        `${issue.path.length === 0 ? 'input' : issue.path.join('.')}: ${issue.message}`
    )
    .join('; ');

/** The contract's own rules, checked once when the skill's module loads. */
const checked = (name: string, version: number, useWhen: string): void => {
  if (!kebab.test(name))
    throw new Error(`skill ${name}: name is not kebab case`);
  if (!Number.isInteger(version) || version < 1)
    throw new Error(`skill ${name}: version is not a whole number from 1`);
  if (!useWhenStart.test(useWhen))
    throw new Error(`skill ${name}: useWhen must start "Use when "`);
  if (useWhen.length > mostUseWhen)
    throw new Error(
      `skill ${name}: useWhen is ${useWhen.length} characters, at most ${mostUseWhen}`
    );
};

export const skill = <Input extends z.ZodType, Output extends z.ZodType>(
  definition: Definition<Input, Output>
): Skill => {
  const { name, version, useWhen, input, output, needs } = definition;
  checked(name, version, useWhen);
  const preconditions = definition.preconditions ?? [];
  return {
    name,
    version,
    useWhen,
    needs,
    preconditions: preconditions.map((precondition) => precondition.name),
    guidance: definition.guidance ?? '',
    inputSchema: z.toJSONSchema(input, { io: 'input' }),
    outputSchema: z.toJSONSchema(output, { io: 'output' }),
    start: (raw) => {
      const parsed = input.safeParse(raw);
      if (!parsed.success)
        return { kind: 'invalid', issues: issuesOf(parsed.error) };
      const value = parsed.data;
      return {
        kind: 'ready',
        run: async (kit) => {
          try {
            for (const precondition of preconditions) {
              const unmet = await precondition.check(kit, value);
              if (unmet !== undefined)
                return blocked(`${precondition.name}: ${unmet}`);
            }
            const mandate = definition.mandate?.(value);
            const work = () => definition.run(kit, value);
            const produced = output.safeParse(
              await (mandate === undefined
                ? work()
                : underMandate(mandate, work))
            );
            return produced.success
              ? ok(produced.data)
              : failed(
                  `its output doesn't fit its contract: ${issuesOf(produced.error)}`
                );
          } catch (thrown) {
            return stoppedBy(thrown);
          }
        },
      };
    },
  };
};

/** The full name a skill runs, logs and shows under: `macro/log-in`. */
export const fullName = (source: Source, name: string): string =>
  `${source}/${name}`;

const refused = (what: string): Error =>
  stop(failed(`the skill doesn't declare ${what} in its needs`));

const has = <Grant extends string>(
  granted: readonly Grant[] | undefined,
  grant: Grant
): boolean => granted?.includes(grant) ?? false;

/**
 * The kit cut down to what `needs` grants: every other part refuses, and
 * the run fails, since a skill that reaches past its needs is wrong. Asking
 * the owner and the clock are always there.
 */
export const granted = (kit: Kit, needs: Needs): Kit => {
  const browser = needs.browser === true;
  const copy = has(needs.secrets, 'copy');
  const write = has(needs.secrets, 'write');
  const read = has(needs.mailbox, 'read');
  const guard =
    <Args extends readonly unknown[], Value>(
      allowed: boolean,
      what: string,
      call: (...args: Args) => Promise<Value>
    ) =>
    (...args: Args): Promise<Value> =>
      allowed ? call(...args) : Promise.reject(refused(what));
  return {
    subgoal: guard<[Subgoal], SubgoalResult>(browser, 'browser', kit.subgoal),
    open: guard(browser, 'browser', kit.open),
    page: guard(browser, 'browser', kit.page),
    captcha: guard(browser, 'browser', kit.captcha),
    paste: guard(browser && copy, 'browser and secrets copy', kit.paste),
    enter: guard(browser, 'browser', kit.enter),
    vault: {
      usable: guard(copy || write, 'secrets', kit.vault.usable),
      newLogin: guard(write, 'secrets write', kit.vault.newLogin),
    },
    mailbox: {
      address: guard(read, 'mailbox read', kit.mailbox.address),
      expect: guard(read, 'mailbox read', kit.mailbox.expect),
      code: guard(read, 'mailbox read', kit.mailbox.code),
      link: guard(read, 'mailbox read', kit.mailbox.link),
    },
    chat: kit.chat,
    self: {
      history: guard(has(needs.self, 'read'), 'self read', kit.self.history),
      note: guard(has(needs.self, 'note'), 'self note', kit.self.note),
      think: guard(has(needs.self, 'think'), 'self think', kit.self.think),
      schedules: guard(
        has(needs.self, 'read'),
        'self read',
        kit.self.schedules
      ),
      propose: guard(
        has(needs.self, 'propose'),
        'self propose',
        kit.self.propose
      ),
      develop: guard(
        has(needs.self, 'propose'),
        'self propose',
        kit.self.develop
      ),
      memory: (() => {
        const allowed = has(needs.self, 'memory');
        const m = kit.self.memory;
        return {
          policy: guard(allowed, 'self memory', m.policy),
          catalog: guard(allowed, 'self memory', m.catalog),
          recall: guard(allowed, 'self memory', m.recall),
          remember: guard(allowed, 'self memory', m.remember),
          forget: guard(allowed, 'self memory', m.forget),
          prune: guard(allowed, 'self memory', m.prune),
        };
      })(),
    },
    verify: (claim, proof, output) =>
      browser
        ? kit.verify(claim, proof, output)
        : Promise.reject(refused('browser')),
    profile: kit.profile,
    now: kit.now,
  };
};
