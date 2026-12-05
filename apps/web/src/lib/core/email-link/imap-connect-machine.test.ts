import { simulate, step } from '@macro-inc/machine';
import { expect, it } from 'vitest';
import {
  defaultImapAddress,
  type ImapSubmission,
  imapConnectDef,
} from './imap-connect-machine';

const def = imapConnectDef<string>({ reconnect: false });
const reconnectDef = imapConnectDef<string>({ reconnect: true });
const email = 'person@example.com';
const servers = { oauthAvailable: false };
const submission: ImapSubmission = {
  imap: {
    endpoint: {
      host: 'imap.example.com',
      port: 993,
      tls: 'implicit',
      username: 'person@example.com',
    },
    password: 'app-password',
  },
  smtp: {
    endpoint: {
      host: 'smtp.example.com',
      port: 465,
      tls: 'implicit',
      username: 'person@example.com',
    },
    password: 'app-password',
  },
  confirmedHosts: ['imap.example.com', 'smtp.example.com'],
};

it('keeps the request id after a timeout so the retry can recover a completed connect', () => {
  const run = simulate(
    def,
    { t: 'editing', requestId: 'first', email, servers },
    [{ t: 'submit', submission, operation: 'connect' }, { t: 'timed-out' }]
  );

  expect(run.state).toEqual({
    t: 'editing',
    requestId: 'first',
    email,
    servers,
    error: 'imap.timedOut',
  });
  expect(run.commands).toEqual([
    { t: 'clear-passwords' },
    { t: 'settle', operation: 'connect', outcome: 'error' },
  ]);
});

it('starts a new verification after a definitive refusal and keeps it after an ambiguous one', () => {
  const verifying = {
    t: 'verifying' as const,
    requestId: 'first',
    email,
    servers,
    submission,
    operation: 'connect',
  };

  expect(
    step(def, verifying, {
      t: 'refused',
      refusal: { message: 'imap.credentialsRejected' },
      requestId: 'second',
    })?.state
  ).toEqual({
    t: 'editing',
    requestId: 'second',
    email,
    servers,
    error: 'imap.credentialsRejected',
  });
  expect(
    step(def, verifying, {
      t: 'refused',
      refusal: { message: 'imap.tcpUnavailable', retrySameRequest: true },
      requestId: 'second',
    })?.state
  ).toEqual({
    t: 'editing',
    requestId: 'first',
    email,
    servers,
    error: 'imap.tcpUnavailable',
  });
});

it('hands a payment refusal to the paywall without leaving passwords behind', () => {
  const run = simulate(
    def,
    { t: 'editing', requestId: 'first', email, servers },
    [
      { t: 'submit', submission, operation: 'connect' },
      {
        t: 'refused',
        refusal: {
          message: 'imap.connectionUnavailable',
          requiresPayment: true,
        },
        requestId: 'second',
      },
    ]
  );

  expect(run.state).toEqual({ t: 'finished', servers });
  expect(run.commands).toEqual([
    { t: 'clear-passwords' },
    { t: 'settle', operation: 'connect', outcome: 'error' },
    { t: 'result', outcome: { type: 'payment_required' } },
  ]);
});

it('changing a server setting clears the error, the passwords and the request id', () => {
  const result = step(
    def,
    {
      t: 'editing',
      requestId: 'first',
      email,
      servers,
      error: 'imap.credentialsRejected',
    },
    { t: 'edit', requestId: 'second' }
  );

  expect(result).toEqual({
    state: { t: 'editing', requestId: 'second', email, servers },
    commands: [{ t: 'clear-passwords' }],
  });
});

it('opens blank server fields when a reconnect cannot read its saved settings', () => {
  const run = simulate(def, { t: 'discovering', requestId: 'first', email }, [
    { t: 'discovery-failed', error: 'imap.timedOut', manual: true },
  ]);

  expect(run.state).toEqual({
    t: 'editing',
    requestId: 'first',
    email,
    servers: { oauthAvailable: false },
    error: 'imap.timedOut',
  });
  expect(run.commands).toEqual([{ t: 'fill', email }]);
});

it('retries discovery only from the unavailable state', () => {
  const run = simulate(def, { t: 'discovering', requestId: 'first', email }, [
    { t: 'discovery-failed', error: 'imap.dnsUnavailable', manual: false },
    { t: 'retry' },
  ]);

  expect(run.state).toEqual({ t: 'discovering', requestId: 'first', email });
  expect(
    step(
      def,
      { t: 'editing', requestId: 'first', email, servers },
      { t: 'retry' }
    )
  ).toBeUndefined();
});

it('ignores a second submit while one verification is running', () => {
  expect(
    step(
      def,
      {
        t: 'verifying',
        requestId: 'first',
        email,
        servers,
        submission,
        operation: 'connect',
      },
      { t: 'submit', submission, operation: 'again' }
    )
  ).toBeUndefined();
});

it('cancelling a verification ends its operation and closes', () => {
  const run = simulate(
    def,
    { t: 'editing', requestId: 'first', email, servers },
    [
      { t: 'submit', submission, operation: 'connect' },
      { t: 'cancel' },
      { t: 'connected', linkId: 'late' },
    ]
  );

  expect(run.state).toEqual({ t: 'finished', servers });
  expect(run.commands).toEqual([
    { t: 'settle', operation: 'connect', outcome: 'cancelled' },
    { t: 'clear-passwords' },
    { t: 'close' },
  ]);
});

it('discovers the typed address, and discovers again when it changes', () => {
  const run = simulate(def, { t: 'addressing', requestId: 'first' }, [
    { t: 'discover', email: 'first@example.org' },
    { t: 'discovered', servers },
    { t: 'readdress', requestId: 'second' },
    { t: 'discover', email: 'second@example.net' },
  ]);

  expect(run.state).toEqual({
    t: 'discovering',
    requestId: 'second',
    email: 'second@example.net',
  });
  expect(run.commands).toEqual([
    { t: 'fill', email: 'first@example.org', discovery: undefined },
    { t: 'clear-passwords' },
  ]);
});

it('submits for the address discovery ran for', () => {
  const run = simulate(def, { t: 'addressing', requestId: 'first' }, [
    { t: 'discover', email: 'typed@example.org' },
    { t: 'discovered', servers },
    { t: 'submit', submission, operation: 'connect' },
  ]);

  expect(run.state).toMatchObject({
    t: 'verifying',
    email: 'typed@example.org',
  });
});

it('lets a new connection change its address after discovery fails', () => {
  expect(
    step(
      def,
      {
        t: 'unavailable',
        requestId: 'first',
        email,
        error: 'imap.dnsUnavailable',
      },
      { t: 'readdress', requestId: 'second' }
    )?.state
  ).toEqual({ t: 'addressing', requestId: 'second' });
});

it('keeps a reconnect on its link address', () => {
  expect(
    step(
      reconnectDef,
      { t: 'editing', requestId: 'first', email, servers },
      { t: 'readdress', requestId: 'second' }
    )
  ).toBeUndefined();
  expect(
    step(
      reconnectDef,
      { t: 'unavailable', requestId: 'first', email, error: 'imap.timedOut' },
      { t: 'readdress', requestId: 'second' }
    )
  ).toBeUndefined();
  expect(
    step(
      reconnectDef,
      { t: 'addressing', requestId: 'first' },
      { t: 'discover', email: 'other@example.org' }
    )
  ).toBeUndefined();
});

it('offers the sign-in address only once the connected inboxes are known not to include it', () => {
  const login = 'Owner@Example.com';
  expect(defaultImapAddress({ login })).toBe('');
  expect(defaultImapAddress({ login, connected: [] })).toBe(login);
  expect(defaultImapAddress({ login, connected: ['owner@example.com'] })).toBe(
    ''
  );
  expect(defaultImapAddress({ login, connected: ['other@example.org'] })).toBe(
    login
  );
  expect(
    defaultImapAddress({ given: 'stored@example.org', login, connected: [] })
  ).toBe('stored@example.org');
  expect(defaultImapAddress({ connected: [] })).toBe('');
});
