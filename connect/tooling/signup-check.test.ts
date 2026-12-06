import { expect, test } from 'bun:test';
import {
  failLine, parseArgs, parseMcpResponse, passLine, pickMessage, verifyLink,
} from './signup-check.ts';

const env = { CONNECT_SIGNUP_PROBE_INBOX: 'probe@example.com' };
const parse = (argv: string[]) => parseArgs(argv, env);
const args = ['--base-url', 'http://localhost:8080/', '--app', 'linear',
  '--redirect-origin', 'http://localhost:3000'];

test('arguments take a tool, JSON object, and timeout', () => {
  expect(parse([...args, '--tool', 'list_teams', '--arguments', '{}',
    '--timeout-seconds', '30'])).toEqual({
    baseUrl: 'http://localhost:8080',
    app: 'linear',
    redirectOrigin: 'http://localhost:3000',
    email: 'probe@example.com',
    inbox: 'probe@example.com',
    tool: 'list_teams',
    arguments: {},
    timeoutSeconds: 30,
  });
  expect(() => parse([...args, '--arguments', '{}'])).toThrow();
  expect(() => parse([...args, '--tool', 'x', '--arguments', '[]'])).toThrow();
  expect(() => parse([...args, '--timeout-seconds', '0'])).toThrow();
  expect(() => parse([...args, '--unexpected', 'x'])).toThrow();
});

test('a redirect origin is optional and the email defaults', () => {
  const options = parse(['--base-url', 'https://connect.dev.macro.com', '--app', 'linear',
    '--email', 'someone@example.com']);
  expect(options.redirectOrigin).toBeUndefined();
  expect(options.email).toBe('someone@example.com');
  expect(parse(args.slice(0, 4)).email).toBe('probe@example.com');
  expect(() => parse(['--app', 'linear'])).toThrow();
  expect(() => parseArgs(args, {})).toThrow('CONNECT_SIGNUP_PROBE_INBOX');
  expect(parseArgs([...args, '--email', 'a@example.com', '--inbox', 'b@example.com'], {}).inbox)
    .toBe('b@example.com');
  expect(() => parse([...args, '--email', 'not-an-address'])).toThrow();
  expect(() => parse(['--base-url', 'http://localhost:8080', '--app', 'linear',
    '--redirect-origin', 'http://localhost:3000/path'])).toThrow();
});

test('--inbox names the inbox', () => {
  const options = parse([...args, '--inbox', 'other@example.com',
    '--email', 'Other@example.com']);
  expect(options.inbox).toBe('other@example.com');
  expect(options.email).toBe('Other@example.com');
  expect(parse(args).inbox).toBe('probe@example.com');
  expect(() => parse([...args, '--inbox', 'nobody'])).toThrow();
  expect(() => parse([...args, '--inbox'])).toThrow();
});

test('the verification mail is picked by subject, recipient, and time', () => {
  const since = Date.parse('2026-11-13T22:00:00Z');
  const mail = (id: string, overrides: Record<string, unknown> = {}) => ({
    message_id: id, to: ['Probe <PROBE@example.com>'],
    subject: 'Confirm your email for Macro Connect', timestamp: '2026-11-13T22:00:30Z',
    ...overrides,
  });
  expect(pickMessage({ messages: [
    mail('<other-subject>', { subject: 'Welcome' }),
    mail('<other-recipient>', { to: ['someone@example.com'] }),
    mail('<too-old>', { timestamp: '2026-11-13T21:58:59Z' }),
    mail('<no-time>', { timestamp: undefined }),
    mail('<skewed>', { timestamp: '2026-11-13T21:59:55Z' }),
    mail('<newest>', { to: ['probe@example.com'], timestamp: '2026-11-13T22:01:00Z' }),
  ] }, 'probe@example.com', since)).toBe('<newest>');
  expect(pickMessage({ messages: [mail('<skewed>', { timestamp: '2026-11-13T21:59:55Z' })] },
    'probe@example.com', since)).toBe('<skewed>');
  expect(pickMessage({ messages: [mail('<a>')] }, 'else@example.com', since)).toBeUndefined();
  expect(pickMessage({ messages: [mail('<a>'), mail('<b>', { timestamp: '2026-11-13T22:00:40Z' })] },
    'probe@example.com', since, new Set(['<b>']))).toBe('<a>');
  expect(pickMessage({ messages: [mail('<too-old>', { timestamp: '2026-11-13T21:59:40Z' })] },
    'probe@example.com', since)).toBeUndefined();
  expect(pickMessage({}, 'probe@example.com', since)).toBeUndefined();
  expect(pickMessage(null, 'probe@example.com', since)).toBeUndefined();
});

test('the verification link comes from text, or from HTML without text', () => {
  const base = 'https://connect.dev.macro.com';
  const link = `${base}/verify?token=abc_DEF-123`;
  expect(verifyLink({ text: `Confirm:\n\n${link}\n\nIt works once.`, html: '<p>x</p>' }, base))
    .toBe(link);
  expect(verifyLink({ html: `<p><a href="${link}">${link}</a></p>` }, base)).toBe(link);
  expect(verifyLink({ text: '', html: `<a href="${link}">Confirm</a>` }, base)).toBe(link);
  expect(() => verifyLink({ text: 'no link here' }, base)).toThrow();
  expect(() => verifyLink({ text: `${link} ${link}x` }, base)).toThrow();
  expect(() => verifyLink({ text: 'https://elsewhere.example/verify?token=abc' }, base)).toThrow();
  expect(() => verifyLink({}, base)).toThrow();
});

test('MCP responses may be JSON or SSE', () => {
  const value = { jsonrpc: '2.0', id: 2, result: { tools: [] } };
  expect(parseMcpResponse('application/json', JSON.stringify(value))).toEqual(value);
  expect(parseMcpResponse('text/event-stream',
    `event: message\ndata: ${JSON.stringify(value)}\n\n`)).toEqual(value);
  expect(() => parseMcpResponse('text/event-stream', ': heartbeat\n\n')).toThrow();
});

test('result lines carry counts and key prefix only', () => {
  expect(passLine('customer-id', 'ck_12345', 'linear', 4, 'list_teams'))
    .toBe('PASS signup: customer customer-id, key ck_12345..., email verified, ' +
      'linear connected, 4 tools, list_teams ok');
  expect(passLine('customer-id', 'ck_12345', 'linear', 4))
    .toBe('PASS signup: customer customer-id, key ck_12345..., email verified, ' +
      'linear connected, 4 tools, tools/list ok');
  expect(failLine('connect session', 'HTTP 409 own_client_required'))
    .toBe('FAIL signup: connect session: HTTP 409 own_client_required');
});
