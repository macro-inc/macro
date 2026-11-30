/**
 * What the agent does to its computer, as spans a reader can filter: which
 * family of tool acted (its own browser over DevTools, or the desktop MCP
 * server), what kind of action, who was driving the screen, and how it
 * ended. Never a URL, typed text, a selector, coordinates, a screenshot or
 * who took over the screen: only those classes.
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
  /** A guard refused the tool call. */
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
  parent,
}: {
  readonly trace: Trace;
  /** Who drives the screen now. */
  readonly driver: () => Promise<ScreenDriver>;
  /** The wake span's `traceparent`: hooks run from the SDK's stream reader, so the parent is explicit. */
  readonly parent: string | undefined;
}) => {
  const driverOrUnknown = async (): Promise<ScreenDriver | 'unknown'> => {
    try {
      return await driver();
    } catch {
      return 'unknown';
    }
  };
  const open = new Map<string, Started>();
  /** Every span this wake started, so `settle` waits for them all to end. */
  const spans: Promise<void>[] = [];

  const finish = (toolUseId: string, outcome: ComputerOutcome) => {
    const started = open.get(toolUseId);
    if (started === undefined) return;
    open.delete(toolUseId);
    started.finish(outcome);
  };

  return {
    /** Starts a span for a desktop tool call; any other tool is ignored. */
    start: (toolUseId: string, tool: string): void => {
      const action = desktopAction(tool);
      if (action === undefined || open.has(toolUseId)) return;
      const ended = Promise.withResolvers<ComputerOutcome>();
      const traced = trace(
        desktopSpan,
        async (span) => {
          span.set(computerAttributes.family, 'desktop');
          span.set(computerAttributes.action, action);
          span.set(computerAttributes.driver, await driverOrUnknown());
          const outcome = await ended.promise;
          span.set(computerAttributes.outcome, outcome);
          if (outcome === 'error') span.fail?.('desktop_action_failed');
        },
        parent
      );
      const done = (async () => {
        try {
          await traced;
        } catch {
          // Telemetry never fails the wake: a span's own failure is dropped.
        }
      })();
      spans.push(done);
      open.set(toolUseId, { finish: ended.resolve });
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
