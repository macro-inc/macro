/**
 * The desktop server's own readiness report (`computer-use-linux doctor`),
 * read once when the agent starts, as span attributes: whether its desktop
 * tools can see windows and accessibility trees and send input, and how many
 * blockers it reports. A computer whose desktop is broken shows at boot,
 * before any wake calls a tool. Only booleans, a status and a count: never
 * the report's text, which names paths and programs.
 */
import { z } from 'zod';
import { type Shell, timedOut } from '../context/shell.ts';
import { desktopServer } from './computer.ts';

/** The doctor's longest run before it counts as hung. */
export const doctorTimeoutMs = 20_000;

const Report = z.object({
  readiness: z.object({
    can_build_accessibility_tree: z.boolean(),
    can_query_windows: z.boolean(),
    can_send_development_input: z.boolean(),
    screenshot_capture_status: z.enum([
      'unavailable',
      'unverified',
      'verified',
    ]),
    blockers: z.array(z.string()),
  }),
});

type Attributes = Readonly<Record<string, string | number | boolean>>;

const unreadable: Attributes = { 'computer.desktop_doctor': 'unreadable' };

/** The span attributes of a doctor's report (its stdout). */
export const doctorAttributes = (stdout: string): Attributes => {
  let json: unknown;
  try {
    json = JSON.parse(stdout);
  } catch {
    return unreadable;
  }
  const report = Report.safeParse(json);
  if (!report.success) return unreadable;
  const { readiness } = report.data;
  return {
    'computer.desktop_doctor': 'ok',
    'computer.desktop_tree': readiness.can_build_accessibility_tree,
    'computer.desktop_windows': readiness.can_query_windows,
    'computer.desktop_input': readiness.can_send_development_input,
    'computer.desktop_screenshots': readiness.screenshot_capture_status,
    'computer.desktop_blockers': readiness.blockers.length,
  };
};

/** The stdio MCP servers, as the agent's startup configured them. */
type Servers = Readonly<
  Record<
    string,
    {
      readonly command: string;
      readonly env?: Readonly<Record<string, string>>;
    }
  >
>;

/** How long to wait before asking a doctor that found the desktop not ready yet once more: the agent can start before its display and bus are up. */
export const doctorRetryMs = 10_000;

const ready = (attributes: Attributes): boolean =>
  attributes['computer.desktop_doctor'] === 'ok' &&
  attributes['computer.desktop_blockers'] === 0;

/**
 * Runs the desktop server's doctor as the server runs (its command and
 * environment, under the sandbox prefix every child gets) and says what it
 * found. A desktop that isn't ready yet is asked once more after
 * `doctorRetryMs`; `computer.desktop_doctor_runs` says how many it took.
 */
export const checkDesktop = async ({
  servers,
  sandbox,
  shell,
  sleep,
}: {
  readonly servers: Servers;
  /** The argv prefix children run under (`Startup.sandbox`). */
  readonly sandbox: readonly string[];
  readonly shell: Pick<Shell, 'run'>;
  readonly sleep: (milliseconds: number) => Promise<void>;
}): Promise<Attributes> => {
  const server = servers[desktopServer];
  if (server === undefined) return { 'computer.desktop_doctor': 'absent' };
  const once = async (): Promise<Attributes> => {
    try {
      const ran = await shell.run([...sandbox, server.command, 'doctor'], {
        env: server.env ?? {},
        timeoutMs: doctorTimeoutMs,
      });
      if (ran.code === timedOut)
        return { 'computer.desktop_doctor': 'timed_out' };
      return ran.code === 0
        ? doctorAttributes(ran.stdout)
        : {
            'computer.desktop_doctor': 'failed',
            'computer.desktop_doctor_exit': ran.code,
          };
    } catch {
      return { 'computer.desktop_doctor': 'unrunnable' };
    }
  };
  const first = await once();
  if (ready(first)) return { ...first, 'computer.desktop_doctor_runs': 1 };
  await sleep(doctorRetryMs);
  return { ...(await once()), 'computer.desktop_doctor_runs': 2 };
};
