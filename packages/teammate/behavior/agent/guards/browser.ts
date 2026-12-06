import { resolve } from 'node:path';
import { editedFile, type Guard, scriptTool, type ToolCall } from '../guard.ts';

/**
 * Denies any tool call that would drive the agent's browser over DevTools
 * itself (a script, a shell command, or a file that connects to it) instead
 * of through the browser capability. Its steps and its `withPage` check who
 * is driving the screen (the owner's take-over, the CAPTCHA solver's lease)
 * and are spans; a connection of the agent's own would skip all of it. Like
 * the shell guards, this stops a reflex, not someone determined: the
 * browser's DevTools are on loopback, which a script's process can reach.
 * While a person drives, the guest's DevTools gate refuses such a
 * connection's input calls (`nix/macro-box/files/macro-agent-cdpgate.py`).
 */
export const browserReason =
  "Drive your browser with the browser capability (withPage for what its functions don't do), never over its DevTools yourself: that skips your owner's take-over of your screen, the CAPTCHA solver and your browser's telemetry.";

/** The browser's DevTools endpoint, as startup names it (`MUPPET_BROWSER_CDP_URL`). */
const endpointVariable = 'MUPPET_BROWSER_CDP_URL';
const defaultPort = '9223';

/**
 * What only a script that drives a browser over DevTools says. Scripts
 * (RunCapabilityScript) are the agent's own capability code, never a project
 * it works on, so any of these there is a connection of its own.
 */
const inScripts: readonly RegExp[] = [
  /\bconnectOverCDP\b/,
  // Playwright's own server protocol, which can attach to a running browser too.
  /\bchromium\.connect\s*\(/,
  /\bpuppeteer(-core)?\b/i,
  /\bchrome-remote-interface\b/,
  /\bnewCDPSession\b/,
  /\bwebSocketDebuggerUrl\b/,
  /\bdevtools\/(browser|page)\//,
  /\bagent-browser\b/,
  // The capability's own ports, which withPage and a call's share use behind their checks.
  /\bbrowser\s*\.\s*(attach|withTab|config\s*\.\s*endpoint)\b/,
  // A destructuring of them: `{ attach } = context.browser`, over lines too.
  /\{[^{};]*\b(attach|withTab)\b[^{};]*\}\s*=\s*\w+\s*\.\s*browser\b/,
  // The CAPTCHA solver's tabs, which are its own while it holds the browser.
  /\bcaptcha\s*\.\s*(withTab|currentTab)\b/,
  /\bbrowserEndpoint\b/,
  /@macro-inc\/muppet\/utilities\/browser\b/,
];

/**
 * What names this agent's browser in a command or a script: its DevTools
 * address or the variable that holds it. A project the agent works on may use
 * its own browser over DevTools, and reading or editing a file that mentions
 * this one runs nothing; only reaching this browser is refused.
 */
const anywhere: readonly RegExp[] = [/\bMUPPET_BROWSER_CDP_URL\b/];

/** Tools that run something: where naming the browser's address or variable means reaching it. */
const runs = new Set(['bash', scriptTool]);

const escaped = (text: string): string =>
  text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** The endpoint's port, wherever startup put it. */
const portOf = (endpoint: string | undefined): string => {
  if (endpoint === undefined) return defaultPort;
  try {
    return new URL(endpoint).port || defaultPort;
  } catch {
    return defaultPort;
  }
};

/**
 * Whether a call writes code the agent runs as its own capability: its
 * repository's `capabilities/`. Its runs work in its repository and nowhere
 * else (`agent/profile.ts`), so that is under where the call runs.
 */
const ownCapability = (call: ToolCall): boolean => {
  const file = editedFile(call);
  return (
    file !== undefined &&
    resolve(call.cwd, file).startsWith(`${resolve(call.cwd, 'capabilities')}/`)
  );
};

/**
 * The text a call would run or write, one value per line as it is written:
 * never what an edit replaces, which goes away.
 */
const textOf = (value: unknown): string => {
  if (typeof value === 'string') return value;
  if (Array.isArray(value)) return value.map(textOf).join('\n');
  if (typeof value !== 'object' || value === null) return '';
  return Object.entries(value)
    .filter(([key]) => key !== 'oldText')
    .map(([, each]) => textOf(each))
    .join('\n');
};

/** Why this call is refused, or undefined if it doesn't reach the browser's DevTools. */
export const drivesBrowserDirectly = (call: ToolCall): string | undefined => {
  const { tool, input, environment } = call;
  const text = textOf(input);
  const port = escaped(portOf(environment[endpointVariable]));
  const atPort = new RegExp(
    `(127\\.0\\.0\\.1|localhost|\\[::1\\]|0\\.0\\.0\\.0):${port}\\b`
  );
  const code = tool === scriptTool || ownCapability(call);
  const running = code || runs.has(tool);
  const writing = editedFile(call) !== undefined;
  if (!running && !writing) return undefined;
  const patterns = [
    ...(code ? inScripts : []),
    ...(running ? anywhere : []),
    atPort,
  ];
  return patterns.some((pattern) => pattern.test(text))
    ? browserReason
    : undefined;
};

export const browserDevtools: Guard = {
  name: 'browser-devtools',
  check: drivesBrowserDirectly,
};
