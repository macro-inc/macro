/**
 * What the agent does to its computer, as spans a reader can filter: which
 * family of tool acted (its own browser over DevTools, or the desktop MCP
 * server), what kind of action, who was driving the screen, and how it
 * ended. Never a URL, typed text, a selector, coordinates, a screenshot or
 * who took over the screen: only those classes.
 *
 * Desktop calls are also held here: one doesn't run while someone else
 * drives the screen, as a browser step doesn't.
 */
import type { Trace } from './claude.ts';

/** The tools that act on the computer: the browser capability, or the desktop MCP server. */
export type ComputerFamily = 'browser' | 'desktop';

/** Who drives the screen when an action starts (the browser area's `Driver`, without its ids). */
export type ScreenDriver = 'agent' | 'owner' | 'solver';

/** How an action ended. */
export type ComputerOutcome =
  /** It ran. */
  | 'ok'
  /** The owner had taken over the screen, so it didn't run. */
  | 'blocked_owner_control'
  /** The CAPTCHA solver held the browser, so it didn't run. */
  | 'blocked_solver'
  /**
   * The browser never handed over a tab (it didn't answer, or had no page).
   * A desktop server that isn't connected offers no tools to call, so its
   * absence is the wake's `computer.desktop_status` instead.
   */
  | 'unavailable'
  /** A guard refused the tool call, or who drives the screen couldn't be read. */
  | 'refused'
  /** It was stopped before it finished. */
  | 'interrupted'
  /** It ran and failed. */
  | 'error'
  /** The wake ended before the tool reported back. */
  | 'abandoned';

/** The span attributes every computer action carries. */
export const computerAttributes = {
  family: 'computer.family',
  action: 'computer.action',
  outcome: 'computer.outcome',
  driver: 'computer.driver',
  /** Who drives when a call that ran ends: it differs from `driver` when a take-over began or ended meanwhile. */
  driverEnd: 'computer.driver_end',
  /** The agent's process was stopped while the call ran (its event loop stood still), so the screen may have changed under it. */
  paused: 'computer.paused',
} as const;

/** The wake span's attribute for the desktop server's state at the session's start. */
export const desktopStatusAttribute = 'computer.desktop_status';

/** The image's desktop MCP server (`nix/macro-box/_agent.nix`), by its configured name. */
export const desktopServer = 'computer-use-linux';

const desktopSpan = 'desktop.action';
const toolPrefix = `mcp__${desktopServer}__`;

/** The desktop action a tool call is (its tool's name on the desktop server), or undefined for any other tool. */
export const desktopAction = (tool: string): string | undefined =>
  tool.startsWith(toolPrefix) && tool.length > toolPrefix.length
    ? tool.slice(toolPrefix.length)
    : undefined;

/**
 * The desktop server's state as the session reports it at the start: its MCP
 * status (`connected`, `failed`, or `pending` while it is still starting:
 * Claude Code connects stdio servers in the background), or `absent` when the
 * computer didn't configure it.
 */
export const desktopStatus = (
  servers: readonly { readonly name: string; readonly status: string }[]
): string =>
  servers.find(({ name }) => name === desktopServer)?.status ?? 'absent';

/** A tool result that says it failed (an MCP `isError`), though the call returned. */
export const failedResult = (response: unknown): boolean =>
  typeof response === 'object' &&
  response !== null &&
  'isError' in response &&
  response.isError === true;

/** Who drives the screen, or `unknown` when that couldn't be read. */
type Driving = ScreenDriver | 'unknown';

/** Why a desktop call may not run while someone else drives, with the outcome it records. */
const blocked: Readonly<
  Record<
    Exclude<Driving, 'agent'>,
    { readonly outcome: ComputerOutcome; readonly reason: string }
  >
> = {
  owner: {
    outcome: 'blocked_owner_control',
    reason:
      'your owner is driving your screen: do not retry or reach it another way until they hand it back, then look before acting',
  },
  solver: {
    outcome: 'blocked_solver',
    reason:
      'the CAPTCHA solver is using your screen: wait for solveCaptcha to finish, then look before acting',
  },
  unknown: {
    outcome: 'refused',
    reason:
      "who drives your screen can't be read right now: try again in a moment",
  },
};

/** Why a desktop call whose wake ended before it could start doesn't run. */
const wakeEnded = 'this wake ended before the call could start';

/** Why a desktop call may not run now, and what it records, or undefined when the agent drives. */
export const desktopRefusal = (
  driving: Driving
):
  | { readonly outcome: ComputerOutcome; readonly reason: string }
  | undefined => (driving === 'agent' ? undefined : blocked[driving]);

/** The longest a read of who drives may take (two small local files) before it counts as unknown. */
export const driverReadTimeoutMs = 2_000;

/** How long the event loop must have stood still to count as the process being stopped. */
export const stopThresholdMs = 5_000;

/**
 * Counts the times this process was stopped (suspended, or its event loop
 * blocked), from a timer that ticks about every second: a tick that comes
 * over `thresholdMs` late followed a stop. A stop not yet ticked over (the
 * call that ends right after it) already counts.
 */
export const processStops = ({
  now,
  thresholdMs = stopThresholdMs,
}: {
  /** A monotonic clock in milliseconds: it runs on while the process is frozen. */
  readonly now: () => number;
  readonly thresholdMs?: number;
}) => {
  let last = now();
  let stops = 0;
  const late = () => now() - last > thresholdMs;
  return {
    /** Call about every second. */
    tick: (): void => {
      if (late()) stops += 1;
      last = now();
    },
    /** How many stops so far. */
    stopped: (): number => stops + (late() ? 1 : 0),
  };
};

type Started = {
  readonly finish: (outcome: ComputerOutcome) => void;
};

/**
 * Desktop tool calls as `desktop.action` spans, from the session's tool
 * hooks: each starts at its `PreToolUse` and ends at its `PostToolUse` or
 * `PostToolUseFailure`, matched by tool-use id. `settle` ends whatever is
 * still open when the wake ends.
 */
export const desktopActions = ({
  trace,
  driver,
  stopped = () => 0,
  ownerRefused = async () => undefined,
  parent,
  driverTimeoutMs = driverReadTimeoutMs,
}: {
  readonly trace: Trace;
  /** Who drives the screen now. */
  readonly driver: () => Promise<ScreenDriver>;
  /** A desktop call was refused because the owner drives: the hand-back wakes the agent to carry on. */
  readonly ownerRefused?: () => Promise<void>;
  /** How long a read of who drives may take before it counts as unknown. */
  readonly driverTimeoutMs?: number;
  /** How many times the agent's process was stopped so far (`processStops`). */
  readonly stopped?: () => number;
  /** The wake span's `traceparent`: hooks run from the SDK's stream reader, so the parent is explicit. */
  readonly parent: string | undefined;
}) => {
  /** Who drives, or unknown when the read fails or hangs: a hung read never holds a call, a span or the wake. */
  const driverOrUnknown = async (): Promise<Driving> => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
      return await Promise.race([
        driver(),
        new Promise<'unknown'>((resolve) => {
          timer = setTimeout(() => resolve('unknown'), driverTimeoutMs);
        }),
      ]);
    } catch {
      return 'unknown';
    } finally {
      clearTimeout(timer);
    }
  };
  const open = new Map<string, Started>();
  /** Each desktop call's verdict, by tool-use id. */
  const holds = new Map<string, Promise<string | undefined>>();
  /** Every span this wake started, so `settle` waits for them all to end. */
  const spans: Promise<void>[] = [];

  const finish = (toolUseId: string, outcome: ComputerOutcome) => {
    const started = open.get(toolUseId);
    if (started === undefined) return;
    open.delete(toolUseId);
    started.finish(outcome);
  };

  /** Records a desktop call's span once who drives is known: it ends at `finish`, or at once for a call that never runs. */
  const record = async (
    action: string,
    driving: Driving,
    ended: Promise<ComputerOutcome>,
    ran: boolean
  ): Promise<void> => {
    const stopsBefore = stopped();
    try {
      await trace(
        desktopSpan,
        async (span) => {
          span.set(computerAttributes.family, 'desktop');
          span.set(computerAttributes.action, action);
          span.set(computerAttributes.driver, driving);
          const outcome = await ended;
          // Whether a stop came during the call, as it ends: not after the read below.
          const paused = stopped() !== stopsBefore;
          span.set(computerAttributes.outcome, outcome);
          if (ran) {
            span.set(computerAttributes.paused, paused);
            span.set(computerAttributes.driverEnd, await driverOrUnknown());
          }
          if (outcome === 'error') span.fail?.('desktop_action_failed');
        },
        parent
      );
    } catch {
      // Telemetry never fails the wake: a span's own failure is dropped.
    }
  };

  return {
    /**
     * Holds a tool call before it runs: why it is refused (`guarded`, a
     * guard's reason, or for a desktop call, someone else driving the
     * screen), or undefined to let it run. A desktop call is tracked from
     * here, before who drives is read, so `settle` always ends and waits
     * for its span; any other tool only passes `guarded` through.
     */
    start: async (
      toolUseId: string,
      tool: string,
      guarded: string | undefined
    ): Promise<string | undefined> => {
      const action = desktopAction(tool);
      if (action === undefined) return guarded;
      // The same call held twice gets the first verdict, never a pass.
      const held = holds.get(toolUseId);
      if (held !== undefined) return await held;
      const ended = Promise.withResolvers<ComputerOutcome>();
      open.set(toolUseId, { finish: ended.resolve });
      const decided = Promise.withResolvers<string | undefined>();
      holds.set(toolUseId, decided.promise);
      spans.push(
        (async () => {
          const driving = await driverOrUnknown();
          const refusal =
            guarded === undefined
              ? desktopRefusal(driving)
              : { outcome: 'refused' as const, reason: guarded };
          // The wake ended (settle) while who drives was read: it never runs.
          const reason = open.has(toolUseId) ? refusal?.reason : wakeEnded;
          if (refusal !== undefined) finish(toolUseId, refusal.outcome);
          if (guarded === undefined && driving === 'owner')
            await ownerRefused().catch(() => undefined);
          decided.resolve(reason);
          await record(action, driving, ended.promise, reason === undefined);
        })()
      );
      return await decided.promise;
    },
    /** Ends a started call's span with how it went. */
    finish,
    /** Ends every span still open, as abandoned, and waits for them. */
    settle: async (): Promise<void> => {
      for (const started of open.values()) started.finish('abandoned');
      open.clear();
      await Promise.all(spans);
    },
  };
};
