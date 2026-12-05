import { simulate, step } from '@macro-inc/machine';
import { expect, it } from 'vitest';
import { type ImapSubmission, imapConnectDef } from './imap-connect-machine';

const def = imapConnectDef<string>();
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
  const run = simulate(def, { t: 'editing', requestId: 'first', servers }, [
    { t: 'submit', submission, operation: 'connect' },
    { t: 'timed-out' },
  ]);

  expect(run.state).toEqual({
    t: 'editing',
    requestId: 'first',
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
    servers,
    error: 'imap.tcpUnavailable',
  });
});

it('hands a payment refusal to the paywall without leaving passwords behind', () => {
  const run = simulate(def, { t: 'editing', requestId: 'first', servers }, [
    { t: 'submit', submission, operation: 'connect' },
    {
      t: 'refused',
      refusal: { message: 'imap.connectionUnavailable', requiresPayment: true },
      requestId: 'second',
    },
  ]);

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
      servers,
      error: 'imap.credentialsRejected',
    },
    { t: 'edit', requestId: 'second' }
  );

  expect(result).toEqual({
    state: { t: 'editing', requestId: 'second', servers },
    commands: [{ t: 'clear-passwords' }],
  });
});

it('opens blank server fields when a reconnect cannot read its saved settings', () => {
  const run = simulate(def, { t: 'discovering', requestId: 'first' }, [
    { t: 'discovery-failed', error: 'imap.timedOut', manual: true },
  ]);

  expect(run.state).toEqual({
    t: 'editing',
    requestId: 'first',
    servers: { oauthAvailable: false },
    error: 'imap.timedOut',
  });
  expect(run.commands).toEqual([{ t: 'fill' }]);
});

it('retries discovery only from the unavailable state', () => {
  const run = simulate(def, { t: 'discovering', requestId: 'first' }, [
    { t: 'discovery-failed', error: 'imap.dnsUnavailable', manual: false },
    { t: 'retry' },
  ]);

  expect(run.state).toEqual({ t: 'discovering', requestId: 'first' });
  expect(
    step(def, { t: 'editing', requestId: 'first', servers }, { t: 'retry' })
  ).toBeUndefined();
});

it('ignores a second submit while one verification is running', () => {
  expect(
    step(
      def,
      {
        t: 'verifying',
        requestId: 'first',
        servers,
        submission,
        operation: 'connect',
      },
      { t: 'submit', submission, operation: 'again' }
    )
  ).toBeUndefined();
});

it('cancelling a verification ends its operation and closes', () => {
  const run = simulate(def, { t: 'editing', requestId: 'first', servers }, [
    { t: 'submit', submission, operation: 'connect' },
    { t: 'cancel' },
    { t: 'connected', linkId: 'late' },
  ]);

  expect(run.state).toEqual({ t: 'finished', servers });
  expect(run.commands).toEqual([
    { t: 'settle', operation: 'connect', outcome: 'cancelled' },
    { t: 'clear-passwords' },
    { t: 'close' },
  ]);
});
