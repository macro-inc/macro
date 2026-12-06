// A dev proof of signup, email verification, consent, and one MCP call. The key
// and the verification link stay in memory.

const AGENTMAIL = 'https://api.agentmail.to/v0';
// The inbox the check signs up with and reads the verification mail from,
// unless --email/--inbox name others.
const PROBE_INBOX_ENV = 'CONNECT_SIGNUP_PROBE_INBOX';
const VERIFY_SUBJECT = 'Confirm your email for Macro Connect';
const MAIL_SKEW_MS = 10_000;

export type Options = {
  baseUrl: string;
  app: string;
  redirectOrigin?: string;
  email: string;
  inbox: string;
  tool?: string;
  arguments: Record<string, unknown>;
  timeoutSeconds: number;
};

export function parseArgs(
  args: string[],
  env: Record<string, string | undefined> = process.env,
): Options {
  const fields = new Map<string, string>();
  const allowed = new Set([
    '--base-url', '--app', '--redirect-origin', '--email', '--inbox', '--tool',
    '--arguments', '--timeout-seconds',
  ]);
  for (let i = 0; i < args.length; i += 2) {
    const flag = args[i];
    const value = args[i + 1];
    if (!allowed.has(flag) || !value || fields.has(flag))
      throw new Error(`invalid argument ${flag ?? ''}`);
    fields.set(flag, value);
  }
  const baseUrl = fields.get('--base-url');
  const app = fields.get('--app');
  const redirectOrigin = fields.get('--redirect-origin');
  if (!baseUrl || !app) throw new Error('--base-url and --app are required');
  const base = new URL(baseUrl);
  const origin = redirectOrigin === undefined ? undefined : new URL(redirectOrigin);
  if (!['http:', 'https:'].includes(base.protocol) ||
      (origin && (!['http:', 'https:'].includes(origin.protocol) ||
        origin.origin !== redirectOrigin?.replace(/\/$/, ''))))
    throw new Error('base URL and redirect origin must be HTTP URLs; origin has no path');
  const probeInbox = env[PROBE_INBOX_ENV] || undefined;
  const email = fields.get('--email') ?? probeInbox;
  const inbox = fields.get('--inbox') ?? probeInbox;
  if (!email || !inbox) throw new Error(`--email and --inbox are required without ${PROBE_INBOX_ENV}`);
  if (!/^[^@\s]+@[^@\s]+$/.test(email)) throw new Error('--email must be an email address');
  if (!/^[^@\s]+@[^@\s]+$/.test(inbox)) throw new Error('--inbox must be an email address');
  const timeoutSeconds = Number(fields.get('--timeout-seconds') ?? '600');
  if (!Number.isFinite(timeoutSeconds) || timeoutSeconds <= 0)
    throw new Error('--timeout-seconds must be positive');
  if (fields.has('--arguments') && !fields.has('--tool'))
    throw new Error('--arguments requires --tool');
  const parsed: unknown = JSON.parse(fields.get('--arguments') ?? '{}');
  if (!parsed || Array.isArray(parsed) || typeof parsed !== 'object')
    throw new Error('--arguments must be a JSON object');
  return {
    baseUrl: baseUrl.replace(/\/$/, ''),
    app, redirectOrigin: origin?.origin, email, inbox,
    tool: fields.get('--tool'),
    arguments: parsed as Record<string, unknown>,
    timeoutSeconds,
  };
}

export function parseMcpResponse(contentType: string | null, body: string): unknown {
  if (contentType?.includes('text/event-stream')) {
    const data = body.split(/\r?\n/).filter((line) => line.startsWith('data:'))
      .map((line) => line.slice(5).trim()).filter((line) => line && line !== '[DONE]');
    if (!data.length) throw new Error('empty SSE response');
    return JSON.parse(data.at(-1) ?? '');
  }
  return JSON.parse(body);
}

// The bare address of a recipient written as `Name <address>` or `address`.
function address(recipient: string): string {
  return (recipient.match(/<([^<>]+)>/)?.[1] ?? recipient).trim().toLowerCase();
}

// The id of the newest verification mail to `email` sent at or after `since`
// (milliseconds, less the allowed skew), from an AgentMail message listing,
// leaving out the ones in `skip`.
export function pickMessage(
  listing: unknown, email: string, since: number, skip: ReadonlySet<string> = new Set(),
): string | undefined {
  const messages = (listing as { messages?: unknown } | null)?.messages;
  if (!Array.isArray(messages)) return undefined;
  let picked: { id: string; at: number } | undefined;
  for (const value of messages) {
    if (!value || typeof value !== 'object') continue;
    const message = value as Record<string, unknown>;
    const at = typeof message.timestamp === 'string' ? Date.parse(message.timestamp) : NaN;
    if (typeof message.message_id !== 'string' || skip.has(message.message_id) ||
        message.subject !== VERIFY_SUBJECT ||
        !Array.isArray(message.to) || Number.isNaN(at) || at < since - MAIL_SKEW_MS ||
        !message.to.some((to) => typeof to === 'string' && address(to) === email.toLowerCase()))
      continue;
    if (!picked || at > picked.at) picked = { id: message.message_id, at };
  }
  return picked?.id;
}

// The one `{baseUrl}/verify?token=...` link in a mail's plain text, or in its
// HTML when it has no text. The link stops at a tag or quote, so it is found
// in an anchor's href as well as in its words.
export function verifyLink(message: { text?: unknown; html?: unknown }, baseUrl: string): string {
  const body = typeof message.text === 'string' && message.text ? message.text
    : typeof message.html === 'string' ? message.html.replaceAll('&amp;', '&') : '';
  const prefix = `${baseUrl}/verify?token=`.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const links = new Set(body.match(new RegExp(`${prefix}[A-Za-z0-9._~%-]+`, 'g')) ?? []);
  if (links.size !== 1) throw new Error(links.size ? 'several verification links' : 'no verification link');
  return [...links][0];
}

export function passLine(
  id: string, prefix: string, app: string, tools: number, tool?: string,
): string {
  return `PASS signup: customer ${id}, key ${prefix}..., email verified, ` +
    `${app} connected, ${tools} tools, ${tool ?? 'tools/list'} ok`;
}

export function failLine(step: string, what: string): string {
  return `FAIL signup: ${step}: ${what}`;
}

class StepError extends Error {
  constructor(readonly step: string, message: string) { super(message); }
}

function object(value: unknown, step: string): Record<string, unknown> {
  if (!value || typeof value !== 'object' || Array.isArray(value))
    throw new StepError(step, 'unexpected response');
  return value as Record<string, unknown>;
}

async function request(
  base: string, path: string, method: string, key?: string, body?: unknown,
): Promise<Response> {
  return fetch(base + path, {
    method,
    headers: {
      ...(key ? { Authorization: `Bearer ${key}` } : {}),
      ...(body === undefined ? {} : { 'Content-Type': 'application/json' }),
    },
    body: body === undefined ? undefined : JSON.stringify(body),
    signal: AbortSignal.timeout(60_000),
  });
}

// A request whose URL or headers may carry a secret: a failure names the step only.
async function send(url: string, step: string, init: RequestInit = {}): Promise<Response> {
  try {
    return await fetch(url, { ...init, signal: AbortSignal.timeout(60_000) });
  } catch {
    throw new StepError(step, 'request failed');
  }
}

async function jsonStep(response: Response, step: string, expected: number): Promise<Record<string, unknown>> {
  let value: unknown;
  try { value = await response.json(); } catch { throw new StepError(step, `HTTP ${response.status}`); }
  if (response.status !== expected) {
    const code = object(value, step).error;
    throw new StepError(step, `HTTP ${response.status}${typeof code === 'string' ? ` ${code}` : ''}`);
  }
  return object(value, step);
}

async function mcpCall(
  options: Options, key: string, sessionId: string | undefined,
  method: string, params?: unknown, id?: number,
): Promise<{ result: Record<string, unknown>; sessionId?: string }> {
  const response = await fetch(
    `${options.baseUrl}/v1/users/signup-check-user/mcp/${encodeURIComponent(options.app)}`,
    {
      method: 'POST',
      headers: {
        Authorization: `Bearer ${key}`,
        'Content-Type': 'application/json',
        Accept: 'application/json, text/event-stream',
        ...(sessionId ? { 'Mcp-Session-Id': sessionId } : {}),
      },
      body: JSON.stringify({
        jsonrpc: '2.0', method,
        ...(id === undefined ? {} : { id }),
        ...(params === undefined ? {} : { params }),
      }),
      signal: AbortSignal.timeout(60_000),
    },
  );
  const nextSession = response.headers.get('Mcp-Session-Id') ?? sessionId;
  if (method === 'notifications/initialized' && response.ok && response.status === 202)
    return { result: {}, sessionId: nextSession };
  if (!response.ok) throw new StepError(method, `HTTP ${response.status}`);
  const raw = await response.text();
  if (method === 'notifications/initialized' && !raw.trim())
    return { result: {}, sessionId: nextSession };
  const message = object(parseMcpResponse(response.headers.get('Content-Type'), raw), method);
  if (message.error) throw new StepError(method, 'JSON-RPC error');
  return { result: object(message.result, method), sessionId: nextSession };
}

// Proves the email with the newest matching mail. Another run's mail can land
// in the same inbox moments earlier, and its link is used or names another
// account; a link that doesn't prove this account is skipped for the next.
async function proveEmail(options: Options, since: number, key: string): Promise<void> {
  const tried = new Set<string>();
  const mailKey = process.env.AGENTMAIL_API_KEY ?? '';
  const inbox = `${AGENTMAIL}/inboxes/${encodeURIComponent(options.inbox)}/messages`;
  const headers = { Authorization: `Bearer ${mailKey}` };
  const deadline = Date.now() + options.timeoutSeconds * 1000;
  while (Date.now() < deadline) {
    const listed = await send(`${inbox}?limit=20`, 'mail', { headers });
    if (listed.status !== 200) throw new StepError('mail', `HTTP ${listed.status}`);
    const id = pickMessage(await listed.json().catch(() => null), options.email, since, tried);
    if (id) {
      tried.add(id);
      const response = await send(`${inbox}/${encodeURIComponent(id)}`, 'mail', { headers });
      if (response.status !== 200) throw new StepError('mail', `HTTP ${response.status}`);
      const message = object(await response.json().catch(() => null), 'mail');
      let link: string;
      try { link = verifyLink(message, options.baseUrl); } catch (error) {
        throw new StepError('mail', error instanceof Error ? error.message : 'no verification link');
      }
      const verified = await send(link, 'verify');
      if (![200, 400].includes(verified.status)) throw new StepError('verify', `HTTP ${verified.status}`);
      const account = await jsonStep(
        await request(options.baseUrl, '/v1/account', 'GET', key), 'verify', 200);
      if (account.email_verified === true) return;
      continue;
    }
    await Bun.sleep(Math.min(5000, Math.max(0, deadline - Date.now())));
  }
  throw new StepError('mail', tried.size
    ? 'no mail proved this account before the timeout'
    : 'timed out waiting for the verification mail');
}

export async function run(options: Options): Promise<string> {
  if (!process.env.AGENTMAIL_API_KEY) throw new StepError('mail', 'AGENTMAIL_API_KEY is required');
  const llms = await fetch(`${options.baseUrl}/llms.txt`, { signal: AbortSignal.timeout(60_000) });
  if (llms.status !== 200) throw new StepError('llms', `HTTP ${llms.status}`);
  if (!(await llms.text()).includes(`${options.baseUrl}/v1/signup`))
    throw new StepError('llms', 'no signup call');

  const signupStarted = Date.now();
  const signup = await jsonStep(await request(options.baseUrl, '/v1/signup', 'POST', undefined, {
    name: `Signup check ${new Date().toISOString()}`,
    email: options.email,
    ...(options.redirectOrigin ? { redirect_origins: [options.redirectOrigin] } : {}),
  }), 'signup', 201);
  const key = signup.secret;
  if (typeof key !== 'string' || !key) throw new StepError('signup', 'missing key');
  const account = object(signup.account, 'signup');
  if (typeof account.id !== 'string') throw new StepError('signup', 'missing customer id');
  if (account.self_serve !== true) throw new StepError('signup', 'self_serve is not true');
  if (!options.redirectOrigin &&
      (!Array.isArray(account.redirect_origins) || account.redirect_origins.length))
    throw new StepError('signup', 'redirect_origins is not empty');
  const current = await jsonStep(await request(options.baseUrl, '/v1/account', 'GET', key), 'account', 200);
  if (current.self_serve !== true) throw new StepError('account', 'self_serve is not true');
  if (account.email_verified !== false || current.email_verified !== false)
    throw new StepError('account', 'email_verified is not false');

  const sessionBody = {
    external_user_id: 'signup-check-user',
    app_id: options.app,
    ...(options.redirectOrigin ? { redirect_url: options.redirectOrigin + '/' } : {}),
  };
  const gate = await jsonStep(
    await request(options.baseUrl, '/v1/connect-sessions', 'POST', key, sessionBody), 'gate', 403);
  if (gate.error !== 'email_unverified') throw new StepError('gate', 'HTTP 403 without email_unverified');

  await proveEmail(options, signupStarted, key);

  const session = await jsonStep(
    await request(options.baseUrl, '/v1/connect-sessions', 'POST', key, sessionBody),
    'connect session', 200);
  if (typeof session.connect_url !== 'string') throw new StepError('connect session', 'missing connect_url');
  console.log(`CONNECT_URL ${session.connect_url}`);

  const deadline = Date.now() + options.timeoutSeconds * 1000;
  let active = false;
  while (Date.now() < deadline) {
    const response = await request(options.baseUrl, '/v1/users/signup-check-user/connections', 'GET', key);
    if (!response.ok) throw new StepError('connection', `HTTP ${response.status}`);
    const connections: unknown = await response.json();
    if (!Array.isArray(connections)) throw new StepError('connection', 'unexpected response');
    active = connections.some((row) => {
      const connection = object(row, 'connection');
      return (connection.appId === options.app || connection.app_id === options.app) &&
        connection.status === 'active';
    });
    if (active) break;
    await Bun.sleep(Math.min(5000, Math.max(0, deadline - Date.now())));
  }
  if (!active) throw new StepError('connection', 'timed out waiting for consent');

  let mcpSession: string | undefined;
  ({ sessionId: mcpSession } = await mcpCall(options, key, mcpSession, 'initialize', {
    protocolVersion: '2025-11-25',
    capabilities: {},
    clientInfo: { name: 'signup-check', version: '1.0.0' },
  }, 1));
  ({ sessionId: mcpSession } = await mcpCall(options, key, mcpSession, 'notifications/initialized'));
  const listed = await mcpCall(options, key, mcpSession, 'tools/list', {}, 2);
  mcpSession = listed.sessionId;
  const tools = listed.result.tools;
  if (!Array.isArray(tools)) throw new StepError('tools/list', 'missing tools');
  if (options.tool) {
    const called = await mcpCall(options, key, mcpSession, 'tools/call', {
      name: options.tool, arguments: options.arguments,
    }, 3);
    if (called.result.isError === true) throw new StepError('tools/call', 'tool returned isError');
  }
  return passLine(account.id, key.slice(0, 8), options.app, tools.length, options.tool);
}

if (import.meta.main) {
  let step = 'arguments';
  try {
    const options = parseArgs(process.argv.slice(2));
    step = 'request';
    console.log(await run(options));
  } catch (error) {
    const failure = error instanceof StepError ? error : new StepError(step, error instanceof Error ? error.message : 'unknown error');
    console.error(failLine(failure.step, failure.message));
    process.exitCode = 1;
  }
}
