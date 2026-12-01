/**
 * What the page's own submit got back after a solve. A solve that didn't
 * navigate leaves the agent to press the page's Continue itself, through its
 * own browser steps; a token the site rejects shows only there. So the
 * solved tab is watched for a while, over a DevTools connection of its own
 * (never the browser lease), for the first POST or PUT the page makes to its
 * own site, and one span says what came back: the method, path, status, and
 * a short error code from a JSON answer. Never the body, query or headers.
 */
import WebSocket from 'ws';
import type { Trace } from '../../agent/claude.ts';

/** The solve whose tab is watched. */
export type SubmitWatch = {
  /** The solved tab's DevTools target id. */
  readonly targetId: string;
  readonly runId: string;
  readonly solveId: string;
  /** When the token went in, in ms since the epoch. */
  readonly injectedAt: number;
};

/** What the watch saw. */
export type Submitted =
  | {
      readonly kind: 'seen';
      readonly method: string;
      readonly host: string;
      readonly path: string;
      /** Absent when the request failed, or had no answer by the end of the watch. */
      readonly status?: number;
      readonly errorCode?: string;
      readonly afterMs: number;
    }
  | {
      readonly kind: 'notSeen';
      /** Why the watch ended without one: its time was up, the tab closed, it was stopped, or the tab was never reached. */
      readonly why: 'timeout' | 'tabClosed' | 'stopped' | 'unreachable';
    };

/** Most of an answer's body read, for its error code. */
export const bodyCapBytes = 64 * 1024;

const errorCodePattern = /^[a-z0-9_.-]{1,64}$/;

/**
 * A JSON answer's top-level `error` or `code`, when it is a short code
 * (`captcha_failed`); nothing else of the body.
 */
export const errorCodeOf = (body: string): string | undefined => {
  let value: unknown;
  try {
    value = JSON.parse(body);
  } catch {
    return undefined;
  }
  if (typeof value !== 'object' || value === null || Array.isArray(value))
    return undefined;
  const fields = value as Record<string, unknown>;
  for (const key of ['error', 'code']) {
    const field = fields[key];
    if (typeof field === 'string' && errorCodePattern.test(field)) return field;
  }
  return undefined;
};

const submitMethods: ReadonlySet<string> = new Set(['POST', 'PUT']);
/** DevTools resource types of a submit: a form's navigation, an XHR or a fetch. */
const submitTypes: ReadonlySet<string> = new Set(['Document', 'XHR', 'Fetch']);

const isJson = (mimeType: string | undefined): boolean =>
  mimeType !== undefined && /[/+]json\b/i.test(mimeType);

/** The DevTools socket of one tab, from the browser's http(s) endpoint. */
export const tabSocketUrl = (endpoint: string, targetId: string): string => {
  const url = new URL(endpoint);
  url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:';
  url.pathname = `/devtools/page/${encodeURIComponent(targetId)}`;
  url.search = '';
  url.hash = '';
  return url.href;
};

/** The few DevTools event fields read below. */
type RequestWillBeSent = {
  readonly requestId: string;
  readonly type?: string;
  readonly wallTime: number;
  /** Whether the page made it right after a person's (or the agent's) click or key. */
  readonly hasUserGesture?: boolean;
  readonly request: {
    readonly url: string;
    readonly method: string;
    /** Whether Chrome counts it the same site as the tab's page. */
    readonly isSameSite?: boolean;
  };
  readonly redirectResponse?: { readonly status: number };
};
type ResponseReceived = {
  readonly requestId: string;
  readonly response: { readonly status: number; readonly mimeType?: string };
};
type DataReceived = { readonly requestId: string; readonly dataLength: number };
type RequestEvent = { readonly requestId: string };
type Message = {
  readonly id?: number;
  readonly method?: string;
  readonly params?: unknown;
  readonly result?: unknown;
  readonly error?: unknown;
};

type Candidate = {
  readonly requestId: string;
  readonly method: string;
  readonly host: string;
  readonly path: string;
  readonly afterMs: number;
  status?: number;
  json: boolean;
  bytes: number;
};

/**
 * Watches the tab `targetId` for up to `watchMs` for the first POST or PUT
 * document, XHR or fetch to the page's own site, and what came back.
 * Disconnects at its first answer, when the tab closes, at the end of the
 * watch, or when `signal` aborts. Never throws.
 */
export const watchTab = ({
  endpoint,
  targetId,
  injectedAt,
  watchMs,
  signal,
  onWatching,
}: {
  readonly endpoint: string;
  readonly targetId: string;
  readonly injectedAt: number;
  readonly watchMs: number;
  readonly signal?: AbortSignal;
  /** Called once requests are being watched, with when that was (ms since the epoch). */
  readonly onWatching?: (at: number) => void;
}): Promise<Submitted> =>
  new Promise<Submitted>((resolve) => {
    let socket: WebSocket;
    try {
      socket = new WebSocket(tabSocketUrl(endpoint, targetId));
    } catch {
      resolve({ kind: 'notSeen', why: 'unreachable' });
      return;
    }
    let opened = false;
    let done = false;
    let candidate: Candidate | undefined;
    let nextId = 0;
    const answers = new Map<number, (message: Message) => void>();

    const finish = (submitted: Submitted) => {
      if (done) return;
      done = true;
      clearTimeout(timer);
      signal?.removeEventListener('abort', stopped);
      socket.removeAllListeners();
      // A late error from the closing socket must not be unhandled.
      socket.on('error', () => undefined);
      socket.close();
      resolve(submitted);
    };
    const seen = (errorCode?: string): Submitted =>
      candidate === undefined
        ? { kind: 'notSeen', why: 'timeout' }
        : {
            kind: 'seen',
            method: candidate.method,
            host: candidate.host,
            path: candidate.path,
            afterMs: candidate.afterMs,
            ...(candidate.status === undefined
              ? {}
              : { status: candidate.status }),
            ...(errorCode === undefined ? {} : { errorCode }),
          };
    /** Ends with what has been seen so far, or `why` when nothing has. */
    const end = (why: 'timeout' | 'tabClosed' | 'stopped') =>
      finish(candidate === undefined ? { kind: 'notSeen', why } : seen());
    const stopped = () => end('stopped');

    const timer = setTimeout(() => end('timeout'), watchMs);
    if (signal?.aborted) {
      stopped();
      return;
    }
    signal?.addEventListener('abort', stopped, { once: true });

    const send = (method: string, params: object = {}): Promise<Message> =>
      new Promise((answered) => {
        nextId += 1;
        answers.set(nextId, answered);
        socket.send(JSON.stringify({ id: nextId, method, params }));
      });

    const readCode = async (requestId: string) => {
      const answer = await send('Network.getResponseBody', { requestId });
      const result = answer.result as
        | { readonly body?: string; readonly base64Encoded?: boolean }
        | undefined;
      if (result?.body === undefined) return finish(seen());
      const body = result.base64Encoded
        ? Buffer.from(result.body, 'base64').toString('utf8')
        : result.body;
      finish(
        seen(
          Buffer.byteLength(body) <= bodyCapBytes
            ? errorCodeOf(body)
            : undefined
        )
      );
    };

    const onEvent = (method: string, params: unknown) => {
      if (method === 'Network.requestWillBeSent') {
        const sent = params as RequestWillBeSent;
        if (
          candidate !== undefined &&
          sent.requestId === candidate.requestId &&
          sent.redirectResponse !== undefined
        ) {
          // The submit was answered with a redirect: that is its answer.
          candidate.status = sent.redirectResponse.status;
          return finish(seen());
        }
        if (
          candidate === undefined &&
          sent.redirectResponse === undefined &&
          submitMethods.has(sent.request.method) &&
          submitTypes.has(sent.type ?? '') &&
          sent.request.isSameSite === true &&
          // A form's own submit, or a request a press started: not the
          // page's analytics, autosave or polling.
          (sent.type === 'Document' || sent.hasUserGesture === true)
        ) {
          const url = new URL(sent.request.url);
          candidate = {
            requestId: sent.requestId,
            method: sent.request.method,
            host: url.hostname,
            path: url.pathname,
            afterMs: Math.max(0, Math.round(sent.wallTime * 1000 - injectedAt)),
            json: false,
            bytes: 0,
          };
        }
        return;
      }
      if (
        method === 'Inspector.detached' ||
        method === 'Inspector.targetCrashed'
      )
        return end('tabClosed');
      const { requestId } = params as RequestEvent;
      if (candidate === undefined || requestId !== candidate.requestId) return;
      if (method === 'Network.responseReceived') {
        const { response } = params as ResponseReceived;
        candidate.status = response.status;
        candidate.json = isJson(response.mimeType);
      } else if (method === 'Network.dataReceived')
        candidate.bytes += (params as DataReceived).dataLength;
      else if (method === 'Network.loadingFinished') {
        if (!candidate.json || candidate.bytes > bodyCapBytes)
          return finish(seen());
        readCode(requestId).catch(() => finish(seen()));
      } else if (method === 'Network.loadingFailed') finish(seen());
    };

    socket.on('message', (data) => {
      let message: Message;
      try {
        message = JSON.parse(String(data)) as Message;
      } catch {
        return;
      }
      if (message.id !== undefined) {
        answers.get(message.id)?.(message);
        answers.delete(message.id);
        return;
      }
      if (message.method === undefined) return;
      try {
        onEvent(message.method, message.params);
      } catch {
        // An event not shaped as expected: not the submit.
      }
    });
    socket.on('open', () => {
      opened = true;
      // Chrome keeps no body over the cap for this connection, so none is read.
      void send('Network.enable', {
        maxResourceBufferSize: bodyCapBytes,
        maxTotalBufferSize: bodyCapBytes * 4,
      }).then(() => {
        if (!done) onWatching?.(Date.now());
      });
      void send('Inspector.enable');
    });
    socket.on('error', () => {
      if (!opened) finish({ kind: 'notSeen', why: 'unreachable' });
    });
    socket.on('close', () =>
      opened
        ? end('tabClosed')
        : finish({ kind: 'notSeen', why: 'unreachable' })
    );
  });

/**
 * Watches the solved tab (`watchTab`) under one span,
 * `captcha.page_submit`, a child of `parent` (the solve's) when given.
 * Never throws.
 */
export const watchPageSubmit = async (
  needs: {
    readonly trace: Trace;
    readonly endpoint: string;
    readonly watchMs: number;
    readonly signal?: AbortSignal;
    readonly onWatching?: (at: number) => void;
  },
  watch: SubmitWatch,
  parent?: string
): Promise<Submitted> => {
  try {
    return await needs.trace(
      'captcha.page_submit',
      async (span) => {
        span.set('captcha.run_id', watch.runId);
        span.set('captcha.solve_id', watch.solveId);
        const submitted = await watchTab({
          endpoint: needs.endpoint,
          targetId: watch.targetId,
          injectedAt: watch.injectedAt,
          watchMs: needs.watchMs,
          ...(needs.signal === undefined ? {} : { signal: needs.signal }),
          // How late the watch started: a submit before then can't be seen.
          onWatching: (at) => {
            span.set(
              'captcha.submit.watch_started_after_ms',
              Math.max(0, at - watch.injectedAt)
            );
            needs.onWatching?.(at);
          },
        });
        if (submitted.kind === 'notSeen') {
          span.set('captcha.submit.seen', false);
          span.set('captcha.submit.unseen_why', submitted.why);
          return submitted;
        }
        span.set('captcha.submit.seen', true);
        span.set('http.request.method', submitted.method);
        span.set('server.address', submitted.host);
        span.set('url.path', submitted.path);
        span.set('captcha.submit.after_ms', submitted.afterMs);
        if (submitted.status !== undefined)
          span.set('http.response.status_code', submitted.status);
        if (submitted.errorCode !== undefined)
          span.set('captcha.submit.error_code', submitted.errorCode);
        return submitted;
      },
      parent
    );
  } catch {
    return { kind: 'notSeen', why: 'unreachable' };
  }
};
