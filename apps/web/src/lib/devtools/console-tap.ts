/**
 * Reports what the app writes to the console, and its uncaught errors, to the
 * devtools source `logs`.
 *
 * The startup entry imports this module, so it ships in the startup bundle.
 * Keep it free of JSX and imports from `features/`.
 */
import { CONSOLE_PREFIX } from '@macro-inc/observability';
import { untrack } from 'solid-js';
import { devtoolsActive, devtoolsEvent } from './registry';
import type { Json, Level } from './types';

export const LOGS_SOURCE = 'logs';

const MAX_STRING = 2000;
/** An object's own level, its children and its grandchildren are kept. */
const MAX_DEPTH = 3;
/** How many items of one array, or keys of one object, are kept. */
const MAX_ENTRIES = 50;

const LEVELS = {
  debug: 'debug',
  log: 'info',
  info: 'info',
  warn: 'warn',
  error: 'error',
} as const satisfies Record<string, Level>;
type Method = keyof typeof LEVELS;

const cut = (text: string) =>
  text.length > MAX_STRING ? `${text.slice(0, MAX_STRING)}…` : text;

/** Reading a logged value can throw: a getter, or a proxy's trap. */
function bounded(value: unknown): Json {
  try {
    return boundedJson(value, MAX_DEPTH);
  } catch {
    return '[unreadable]';
  }
}

/** A JSON copy of `value` that stays small whatever the app logged. */
function boundedJson(value: unknown, depth: number): Json {
  if (value === null || typeof value === 'boolean') return value;
  if (typeof value === 'string') return cut(value);
  if (typeof value === 'number')
    return Number.isFinite(value) ? value : String(value);
  if (typeof value === 'function') return `[Function ${value.name}]`;
  if (typeof value !== 'object') return cut(String(value));

  if (value instanceof Error) {
    return {
      name: cut(value.name),
      message: cut(value.message),
      stack: cut(value.stack ?? ''),
    };
  }
  if (Array.isArray(value)) {
    if (depth === 0) return `[Array(${value.length})]`;
    const items = value
      .slice(0, MAX_ENTRIES)
      .map((item) => boundedJson(item, depth - 1));
    if (value.length > MAX_ENTRIES)
      items.push(`… ${value.length - MAX_ENTRIES} more`);
    return items;
  }
  // A Date, a Map or a DOM node has no fields worth a walk.
  const tag = Object.prototype.toString.call(value);
  if (tag !== '[object Object]')
    return value instanceof Date ? String(value) : tag;
  if (depth === 0) return '[Object]';

  const keys = Object.keys(value);
  const copy: { [key: string]: Json } = {};
  for (const key of keys.slice(0, MAX_ENTRIES))
    copy[key] = boundedJson(Reflect.get(value, key), depth - 1);
  if (keys.length > MAX_ENTRIES)
    copy['…'] = `${keys.length - MAX_ENTRIES} more`;
  return copy;
}

/**
 * Reports one console call. `Telemetry.debug/info/warn/error` write to the
 * console as `(CONSOLE_PREFIX, message, attributes)`.
 */
function reportConsoleCall(level: Level, args: unknown[]): void {
  if (args[0] === CONSOLE_PREFIX) {
    const data = { message: bounded(args[1]), attributes: bounded(args[2]) };
    devtoolsEvent(LOGS_SOURCE, 'telemetry', data, level);
  } else {
    devtoolsEvent(LOGS_SOURCE, 'console', { args: args.map(bounded) }, level);
  }
}

function reportUncaught(message: string, error: unknown, at?: string): void {
  const data: Json = { message: cut(message), error: bounded(error) };
  if (at !== undefined) data.at = cut(at);
  devtoolsEvent(LOGS_SOURCE, 'uncaught', data, 'error');
}

function rejectionText(reason: unknown): string {
  if (reason instanceof Error) return `${reason.name}: ${reason.message}`;
  return typeof reason === 'string' ? reason : 'the reason is not an error';
}

/**
 * Runs `report` only while devtools records, so a visit with devtools off
 * builds no event data. It reads the logged values outside Solid's tracking:
 * an effect that logs a store must not come to depend on each field read here.
 */
function whileRecording(report: () => void): void {
  if (devtoolsActive()) untrack(report);
}

let removeInstalledTap: (() => void) | undefined;

/**
 * Starts reporting `console.debug/log/info/warn/error` calls and the window's
 * uncaught errors and unhandled rejections. Each console call reaches the
 * real console first. Returns the cleanup, which restores the console. A
 * second call while the tap is installed returns the same cleanup.
 */
export function installConsoleTap(): () => void {
  if (removeInstalledTap) return removeInstalledTap;

  // Code that wraps the console after the tap keeps a reference to the tap's
  // wrapper, so the cleanup cannot always take it out: it also turns it off.
  let live = true;
  const methods = Object.keys(LEVELS) as Method[];
  const restores = methods.map((method) => {
    const original = console[method];
    const wrapper = (...args: unknown[]) => {
      original.apply(console, args);
      if (live) whileRecording(() => reportConsoleCall(LEVELS[method], args));
    };
    console[method] = wrapper;
    return () => {
      if (console[method] === wrapper) console[method] = original;
    };
  });

  const onError = (event: ErrorEvent) =>
    whileRecording(() =>
      reportUncaught(
        event.message,
        event.error,
        `${event.filename}:${event.lineno}:${event.colno}`
      )
    );
  const onRejection = (event: PromiseRejectionEvent) =>
    whileRecording(() =>
      reportUncaught(
        `Unhandled rejection: ${rejectionText(event.reason)}`,
        event.reason
      )
    );
  window.addEventListener('error', onError);
  window.addEventListener('unhandledrejection', onRejection);

  const remove = () => {
    live = false;
    for (const restore of restores) restore();
    window.removeEventListener('error', onError);
    window.removeEventListener('unhandledrejection', onRejection);
    if (removeInstalledTap === remove) removeInstalledTap = undefined;
  };
  removeInstalledTap = remove;
  return remove;
}
