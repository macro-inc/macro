/**
 * What the agent is doing, as structured signals: free, instant, and never
 * page content, typed text, a URL (a host at most), a secret or a raw id.
 * The board keeps the signals of each running wake; a wake's end clears
 * its own. Everything here is pure: the board is state the agent's process
 * keeps, told by its wakes and by its scripts over the relay.
 */
import { match } from 'ts-pattern';
import { z } from 'zod';

/** One thing the agent is doing now (the contract between the status line's three parts). */
export type StatusSignal =
  /** A wake started; `request` is the wake's request text. */
  | {
      readonly kind: 'wake';
      readonly event: string;
      readonly request: string;
    }
  /** The running job's digest label. */
  | { readonly kind: 'job'; readonly label: string }
  /** A capability function a script calls (from its imports), e.g. `solveCaptcha`. */
  | { readonly kind: 'capability'; readonly name: string }
  /** A desktop (computer use) tool call, e.g. `left_click`. */
  | { readonly kind: 'desktop'; readonly action: string }
  | {
      readonly kind: 'captcha';
      readonly phase: 'start' | 'end';
      readonly host?: string;
    }
  /** A browser subgoal's goal text. */
  | { readonly kind: 'subgoal'; readonly goal: string };

export const StatusSignalSchema: z.ZodType<StatusSignal> = z.discriminatedUnion(
  'kind',
  [
    z.object({
      kind: z.literal('wake'),
      event: z.string(),
      request: z.string(),
    }),
    z.object({ kind: z.literal('job'), label: z.string() }),
    z.object({ kind: z.literal('capability'), name: z.string() }),
    z.object({ kind: z.literal('desktop'), action: z.string() }),
    z.object({
      kind: z.literal('captcha'),
      phase: z.enum(['start', 'end']),
      host: z.string().optional(),
    }),
    z.object({ kind: z.literal('subgoal'), goal: z.string() }),
  ]
);

/**
 * What a script's process sends the agent's: a signal of what its script
 * does, and the wake it runs in. A wake's start and the running job are
 * the agent's own to say, so a script can't send them.
 */
export const RelayedSignal = z.object({
  signal: StatusSignalSchema.refine(
    (signal) => signal.kind !== 'wake' && signal.kind !== 'job',
    'only the agent says which wake or job runs'
  ),
  wake: z.string().min(1),
});

/** One running wake, as the line is composed from it. */
export type WakeView = {
  readonly id: string;
  readonly event: string;
  readonly request: string;
  /** The waking conversation's last messages, oldest first: their text only. */
  readonly messages: readonly string[];
  readonly startedAt: Temporal.Instant;
  /** The capabilities its scripts called, latest last. */
  readonly capabilities: readonly string[];
  readonly desktop?: string;
  readonly captcha?: { readonly host?: string };
  readonly subgoal?: string;
};

export type View = {
  /** Oldest first. */
  readonly wakes: readonly WakeView[];
  /** The running job's label: one job runs at a time. */
  readonly job?: string;
  /** Bumps whenever what the line would say changes: a wake starts or ends, or a signal of a new kind or subject arrives. */
  readonly revision: number;
};

/** How many capability names a wake keeps. */
const keptCapabilities = 3;

export type Board = {
  readonly started: (
    id: string,
    wake: {
      readonly event: string;
      readonly request: string;
      readonly messages: readonly string[];
    }
  ) => void;
  readonly ended: (id: string) => void;
  /**
   * Adds a signal to the wake it names, or, when it names none, to the
   * newest running wake. Returns false when that wake isn't running (it
   * ended, or none runs): the signal is dropped, since a wake's signals
   * end with it and with no wake the line is idle.
   */
  readonly signal: (signal: StatusSignal, wake?: string) => boolean;
  /** The running job ended. */
  readonly jobEnded: () => void;
  readonly view: () => View;
};

/**
 * What the line depends on, coarsely: which wakes run, on which events,
 * what job, which capabilities, whether the desktop is in use, the CAPTCHA
 * and the subgoal. A new desktop action alone isn't a change, or a busy
 * desktop would recompose the line every few seconds.
 */
const keyOf = (
  wakes: ReadonlyMap<string, WakeView>,
  job: string | undefined
): string =>
  JSON.stringify({
    job: job ?? null,
    wakes: [...wakes.values()].map((wake) => [
      wake.id,
      wake.event,
      [...wake.capabilities].sort(),
      wake.desktop !== undefined,
      wake.captcha?.host ?? (wake.captcha === undefined ? null : ''),
      wake.subgoal ?? null,
    ]),
  });

/** The board, told of every change; `changed` hears each one that bumps the revision. */
export const board = ({
  now,
  changed,
}: {
  readonly now: () => Temporal.Instant;
  readonly changed: () => void;
}): Board => {
  const wakes = new Map<string, WakeView>();
  let job: string | undefined;
  let revision = 0;
  let key = keyOf(wakes, job);
  const settle = (): void => {
    const next = keyOf(wakes, job);
    if (next === key) return;
    key = next;
    revision += 1;
    changed();
  };
  const newest = (): WakeView | undefined => [...wakes.values()].at(-1);
  return {
    started: (id, { event, request, messages }) => {
      wakes.set(id, {
        id,
        event,
        request,
        messages,
        startedAt: now(),
        capabilities: [],
      });
      settle();
    },
    ended: (id) => {
      wakes.delete(id);
      settle();
    },
    signal: (signal, id) => {
      if (signal.kind === 'job') {
        job = signal.label;
        settle();
        return true;
      }
      const wake = id === undefined ? newest() : wakes.get(id);
      if (wake === undefined) return false;
      const next = match(signal)
        // A wake is started by the agent, never by a script's signal.
        .with({ kind: 'wake' }, () => wake)
        .with(
          { kind: 'capability' },
          ({ name }): WakeView => ({
            ...wake,
            capabilities: [
              ...wake.capabilities.filter((known) => known !== name),
              name,
            ].slice(-keptCapabilities),
          })
        )
        .with(
          { kind: 'desktop' },
          ({ action }): WakeView => ({ ...wake, desktop: action })
        )
        .with(
          { kind: 'captcha', phase: 'start' },
          ({ host }): WakeView => ({
            ...wake,
            captcha: host === undefined ? {} : { host },
          })
        )
        .with({ kind: 'captcha', phase: 'end' }, (): WakeView => {
          const { captcha: _, ...rest } = wake;
          return rest;
        })
        .with(
          { kind: 'subgoal' },
          ({ goal }): WakeView => ({ ...wake, subgoal: goal })
        )
        .exhaustive();
      wakes.set(wake.id, next);
      settle();
      return true;
    },
    jobEnded: () => {
      job = undefined;
      settle();
    },
    view: () => ({
      wakes: [...wakes.values()],
      ...(job === undefined ? {} : { job }),
      revision,
    }),
  };
};

/** The names a script imports, `a` for `import { a as b }`; type-only imports aren't calls. */
export const importedNames = (source: string): readonly string[] =>
  [...source.matchAll(/\bimport\s+(?!type\b)\{([^}]*)\}\s*from\b/g)].flatMap(
    ([, list = '']) =>
      list
        .split(',')
        .map((part) => part.trim())
        .filter((part) => part !== '' && !part.startsWith('type '))
        .map((part) => part.split(/\s+as\s+/)[0]?.trim() ?? '')
        .filter((name) => /^[A-Za-z_$][\w$]*$/.test(name))
  );

/**
 * The signals one tool call gives: a desktop action by its name, and a
 * capability script by the catalog functions it imports. Never its
 * arguments: only names the catalog or the desktop server already has.
 */
export const toolSignals = ({
  tool,
  input,
  catalog,
  desktopAction,
  scriptTool,
}: {
  readonly tool: string;
  readonly input: unknown;
  readonly catalog: Iterable<string>;
  /** The desktop action a tool is, or undefined (`agent/computer.ts`). */
  readonly desktopAction: (tool: string) => string | undefined;
  /** The tool that runs a capability script, as the session names it. */
  readonly scriptTool: string;
}): readonly StatusSignal[] => {
  const action = desktopAction(tool);
  if (action !== undefined) return [{ kind: 'desktop', action }];
  if (tool !== scriptTool) return [];
  const source = z.object({ source: z.string() }).safeParse(input);
  if (!source.success) return [];
  const known = new Set(catalog);
  return [...new Set(importedNames(source.data.source))]
    .filter((name) => known.has(name))
    .map((name) => ({ kind: 'capability', name }));
};
