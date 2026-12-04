import { sdkVerbs } from './verbs';

/**
 * A generated SDK operation lifecycle. Contains no arguments, URLs or response
 * data. A gated operation is `skipped` (answered without calling the API) or
 * `refused` (rejected), with no `started` before it.
 */
export type RequestActivity = {
  id: number;
  service: string;
  operation: string;
  status: 'started' | 'completed' | 'failed' | 'skipped' | 'refused';
};

type RequestFailure = { status?: number; code?: string; message?: string };
type RuntimeActivity = RequestActivity & { error?: RequestFailure };

/** What a gate decides for one operation; `undefined` lets it run. */
export type RequestVerdict =
  | undefined
  | { skip: { data: unknown } }
  | { refuse: string };

let nextId = 0;
let defaultObserver: ((event: RuntimeActivity) => void) | undefined;
let includeErrors = false;
let defaultGate:
  | ((operation: { service: string; operation: string }) => RequestVerdict)
  | undefined;
let sendVerbHeader = false;

/** @internal Enable per-operation verb headers in the trusted code-mode runtime. */
export function setDefaultRequestVerbHeader(enabled: boolean) {
  sendVerbHeader = enabled;
}

/** @internal Install runtime diagnostics before constructing SDK clients. */
export function setDefaultRequestObserver(
  observer: ((event: RuntimeActivity) => void) | undefined,
  options?: { includeErrors: boolean },
) {
  defaultObserver = observer;
  includeErrors = options?.includeErrors ?? false;
}

// Bound before crossing the child protocol. Iterate by code point, and make
// the value safe for JSON and Postgres even if the error was created in JS.
function errorText(value: unknown): string | undefined {
  if (typeof value !== 'string') return undefined;
  let text = '';
  let length = 0;
  for (const char of value) {
    if (length++ === 200) break;
    if (char === '\0') continue;
    const code = char.charCodeAt(0);
    text += char.length === 1 && code >= 0xd800 && code <= 0xdfff ? '�' : char;
  }
  return text || undefined;
}

function failureDetails(
  cause: unknown,
  response: unknown,
): RequestFailure | undefined {
  const fields =
    cause !== null && typeof cause === 'object'
      ? (cause as Record<string, unknown>)
      : {};
  const status = response instanceof Response ? response.status : fields.status;
  const error: RequestFailure = {};
  if (
    typeof status === 'number' &&
    Number.isInteger(status) &&
    status > 0 &&
    status <= 65535
  ) {
    error.status = status;
  }
  const code = errorText(fields.code);
  const message =
    errorText(cause) ?? errorText(fields.message) ?? errorText(fields.error);
  if (code !== undefined) error.code = code;
  if (message !== undefined) error.message = message;
  return Object.keys(error).length ? error : undefined;
}

/**
 * @internal Decide, before each generated API operation, whether it runs, is
 * answered with a stand-in result, or is refused. Install it before
 * constructing SDK clients.
 */
export function setDefaultRequestGate(
  gate: (operation: { service: string; operation: string }) => RequestVerdict,
) {
  defaultGate = gate;
}

/** @internal Observe generated API operations without changing arguments or results. */
export function observeSdk<T extends object>(
  sdk: T,
  service: string,
  observer?: (event: RequestActivity) => void,
): T {
  if (!observer && !defaultObserver && !defaultGate && !sendVerbHeader)
    return sdk;
  const notify = (
    event: RequestActivity,
    failure?: () => RequestFailure | undefined,
  ) => {
    let runtimeEvent: RuntimeActivity = event;
    if (includeErrors && failure) {
      try {
        const error = failure();
        if (error) runtimeEvent = { ...event, error };
      } catch {
        // An arbitrary thrown value can have getters that throw.
      }
    }
    for (const [callback, value] of [
      [defaultObserver, runtimeEvent],
      [observer, event],
    ] as const) {
      try {
        // Diagnostics must never fail the operation, including an async observer.
        void Promise.resolve(callback?.(value)).catch(() => {});
      } catch {
        // A consumer's diagnostics callback cannot change an API outcome.
      }
    }
  };
  return new Proxy(sdk, {
    get(target, key, receiver) {
      const method = Reflect.get(target, key, receiver);
      if (typeof key !== 'string' || typeof method !== 'function')
        return method;
      return async (...args: unknown[]) => {
        const event = { id: ++nextId, service, operation: key };
        const verdict = defaultGate?.({ service, operation: key });
        if (verdict && 'refuse' in verdict) {
          notify({ ...event, status: 'refused' });
          throw new Error(verdict.refuse);
        }
        if (verdict && 'skip' in verdict) {
          notify({ ...event, status: 'skipped' });
          return { data: verdict.skip.data, error: undefined };
        }
        if (sendVerbHeader) {
          const verb = sdkVerbs[`${service}.${key}`];
          if (!verb)
            throw new Error(`SDK operation ${service}.${key} has no verb`);
          // A generated call made without options passes `undefined`.
          const options = (args[0] ?? {}) as Record<string, unknown>;
          const headers = new Headers(
            options.headers as HeadersInit | undefined,
          );
          headers.set('x-macro-sdk-verb', verb);
          const requestHeaders: Record<string, string> = {};
          headers.forEach((value, name) => {
            requestHeaders[name] = value;
          });
          args[0] = { ...options, headers: requestHeaders };
        }
        notify({ ...event, status: 'started' });
        try {
          const result: unknown = await Reflect.apply(method, target, args);
          if (
            result !== null &&
            typeof result === 'object' &&
            'error' in result &&
            result.error != null
          ) {
            notify({ ...event, status: 'failed' }, () =>
              failureDetails(
                result.error,
                'response' in result ? result.response : undefined,
              ),
            );
          } else {
            notify({ ...event, status: 'completed' });
          }
          return result;
        } catch (error) {
          notify({ ...event, status: 'failed' }, () =>
            failureDetails(error, undefined),
          );
          throw error;
        }
      };
    },
  });
}
