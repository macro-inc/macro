import { Telemetry } from '@macro-inc/observability';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  createGraphqlSoupSocketIdentityGate,
  SOCKET_IDENTITY_MAX_HELD,
  SOCKET_IDENTITY_MAX_RECONNECTS,
  SOCKET_IDENTITY_TIMEOUT_MS,
} from './graphql-soup-socket-identity';

type ViewerAnswer = {
  resolve: (viewer: string | undefined) => void;
  reject: (error: unknown) => void;
  signal: AbortSignal;
};

function createHarness(
  signedIn: (signal: AbortSignal) => Promise<string> = async () =>
    'macro|new@example.com',
  reportedAccount?: string
) {
  const answers: ViewerAnswer[] = [];
  const terminate = vi.fn();
  const shown: string[] = [];
  const gate = createGraphqlSoupSocketIdentityGate({
    signedInUserId: signedIn,
    queryViewer: (signal) =>
      new Promise((resolve, reject) => {
        answers.push({ resolve, reject, signal });
      }),
    terminate,
    reportedAccount,
  });
  const notify = (id: string) => gate.deliver(() => shown.push(id));
  return { gate, answers, terminate, shown, notify };
}

/**
 * A gate whose signed-in account comes from a session the test reports to, as
 * `setGraphqlSoupSessionAccount` does: it sets the account, then tells the
 * gate.
 */
function createSessionHarness() {
  let account: string | undefined;
  let waiting: ((account: string) => void)[] = [];
  const harness = createHarness(async () => {
    if (account) return account;
    return new Promise<string>((resolve) => waiting.push(resolve));
  });
  const report = (next: string | undefined) => {
    account = next;
    if (next) {
      for (const resolve of waiting) resolve(next);
      waiting = [];
    }
    harness.gate.accountChanged(next);
  };
  return { ...harness, report };
}

describe('GraphQL websocket identity gate', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('holds notifications until the socket is verified as the signed-in account', async () => {
    const { gate, answers, shown, notify, terminate } = createHarness();
    gate.connected();

    expect(notify('n1')).toBe('held');
    expect(shown).toEqual([]);

    answers[0]?.resolve('macro|new@example.com');
    await vi.advanceTimersByTimeAsync(0);

    expect(shown).toEqual(['n1']);
    expect(notify('n2')).toBe('delivered');
    expect(shown).toEqual(['n1', 'n2']);
    expect(terminate).not.toHaveBeenCalled();
  });

  it('drops the previous account’s notifications and reconnects on a mismatch', async () => {
    const { gate, answers, shown, notify, terminate } = createHarness();
    gate.connected();
    notify('for-old-account');

    answers[0]?.resolve('macro|old@example.com');
    await vi.advanceTimersByTimeAsync(0);

    expect(shown).toEqual([]);
    expect(terminate).toHaveBeenCalledTimes(1);
    expect(notify('still-old-socket')).toBe('dropped');

    // The reconnected socket is checked again and, once verified, delivers.
    gate.connected();
    expect(notify('n1')).toBe('held');
    answers[1]?.resolve('macro|new@example.com');
    await vi.advanceTimersByTimeAsync(0);
    expect(shown).toEqual(['n1']);
  });

  it('stops reconnecting a socket that keeps naming another account, still dropping its notifications', async () => {
    const { gate, answers, shown, notify, terminate } = createHarness();
    for (let socket = 0; socket <= SOCKET_IDENTITY_MAX_RECONNECTS; socket++) {
      gate.connected();
      answers[socket]?.resolve('macro|old@example.com');
      await vi.advanceTimersByTimeAsync(0);
    }

    expect(terminate).toHaveBeenCalledTimes(SOCKET_IDENTITY_MAX_RECONNECTS);
    expect(notify('n1')).toBe('dropped');
    expect(shown).toEqual([]);
  });

  it('shows held notifications when the check fails', async () => {
    const { gate, answers, shown, notify, terminate } = createHarness();
    gate.connected();
    notify('n1');

    answers[0]?.reject(new Error('socket closed'));
    await vi.advanceTimersByTimeAsync(0);

    expect(shown).toEqual(['n1']);
    expect(notify('n2')).toBe('delivered');
    expect(terminate).not.toHaveBeenCalled();
  });

  it('shows held notifications when the check times out, and ignores its late answer', async () => {
    const { gate, answers, shown, notify, terminate } = createHarness();
    gate.connected();
    notify('n1');

    await vi.advanceTimersByTimeAsync(SOCKET_IDENTITY_TIMEOUT_MS);

    expect(shown).toEqual(['n1']);
    expect(answers[0]?.signal.aborted).toBe(true);

    answers[0]?.resolve('macro|old@example.com');
    await vi.advanceTimersByTimeAsync(0);
    expect(terminate).not.toHaveBeenCalled();
    expect(notify('n2')).toBe('delivered');
  });

  it('shows notifications when the server answers without a viewer', async () => {
    const { gate, answers, shown, notify } = createHarness();
    gate.connected();
    notify('n1');

    answers[0]?.resolve(undefined);
    await vi.advanceTimersByTimeAsync(0);

    expect(shown).toEqual(['n1']);
  });

  it('waits for the app to read who signed in before comparing', async () => {
    let signIn: (account: string) => void = () => {};
    const { gate, answers, shown, notify, terminate } = createHarness(
      () =>
        new Promise((resolve) => {
          signIn = resolve;
        })
    );
    gate.connected();
    notify('n1');

    answers[0]?.resolve('macro|old@example.com');
    await vi.advanceTimersByTimeAsync(0);
    expect(shown).toEqual([]);

    signIn('macro|new@example.com');
    await vi.advanceTimersByTimeAsync(0);
    expect(shown).toEqual([]);
    expect(terminate).toHaveBeenCalledTimes(1);
  });

  it('shows held notifications when who signed in is never known', async () => {
    const { gate, answers, shown, notify } = createHarness(
      () => new Promise(() => {})
    );
    gate.connected();
    notify('n1');
    answers[0]?.resolve('macro|new@example.com');

    await vi.advanceTimersByTimeAsync(SOCKET_IDENTITY_TIMEOUT_MS);

    expect(shown).toEqual(['n1']);
  });

  it('checks each reconnect, ignoring the answer for the socket it replaced', async () => {
    const { gate, answers, shown, notify, terminate } = createHarness();
    gate.connected();
    notify('first-socket');

    gate.connected();
    expect(answers[0]?.signal.aborted).toBe(true);

    notify('second-socket');
    answers[0]?.resolve('macro|old@example.com');
    await vi.advanceTimersByTimeAsync(0);
    expect(terminate).not.toHaveBeenCalled();
    expect(shown).toEqual([]);

    answers[1]?.resolve('macro|old@example.com');
    await vi.advanceTimersByTimeAsync(0);
    expect(terminate).toHaveBeenCalledTimes(1);
    expect(shown).toEqual([]);
  });

  it('drops what a replaced socket held, even when the new socket verifies', async () => {
    const { gate, answers, shown, notify } = createHarness();
    gate.connected();
    notify('maybe-old-account');

    // The socket closes and reconnects before its check has a verdict.
    gate.connected();
    notify('new-socket');
    answers[1]?.resolve('macro|new@example.com');
    await vi.advanceTimersByTimeAsync(0);

    expect(shown).toEqual(['new-socket']);
  });

  it('drops held notifications when the session ends, and checks nothing after', async () => {
    const { gate, answers, shown, notify } = createHarness();
    gate.connected();
    notify('n1');

    gate.dispose();
    expect(answers[0]?.signal.aborted).toBe(true);
    answers[0]?.resolve('macro|new@example.com');
    await vi.advanceTimersByTimeAsync(0);
    expect(shown).toEqual([]);

    // graphql-ws reports a socket that finished opening after dispose.
    gate.connected();
    gate.accountChanged('macro|new@example.com');
    expect(answers).toHaveLength(1);
    expect(notify('n2')).toBe('dropped');
  });

  it('checks an open, verified socket again when the signed-in account changes', async () => {
    let account = 'macro|old@example.com';
    const { gate, answers, shown, notify, terminate } = createHarness(
      async () => account
    );
    gate.connected();
    answers[0]?.resolve('macro|old@example.com');
    await vi.advanceTimersByTimeAsync(0);
    expect(notify('n1')).toBe('delivered');

    // Signing in again without signing out keeps the socket.
    gate.accountChanged('macro|old@example.com');
    expect(answers).toHaveLength(1);
    account = 'macro|new@example.com';
    gate.accountChanged(account);
    expect(notify('for-old-account')).toBe('held');

    answers[1]?.resolve('macro|old@example.com');
    await vi.advanceTimersByTimeAsync(0);
    expect(shown).toEqual(['n1']);
    expect(terminate).toHaveBeenCalledTimes(1);
  });

  it('checks a socket released unchecked once the signed-in account is known', async () => {
    let account: string | undefined;
    const { gate, answers, shown, notify, terminate } = createHarness(
      async () => account ?? new Promise(() => {})
    );
    gate.connected();
    answers[0]?.resolve('macro|old@example.com');
    await vi.advanceTimersByTimeAsync(SOCKET_IDENTITY_TIMEOUT_MS);
    expect(notify('unchecked')).toBe('delivered');

    account = 'macro|new@example.com';
    gate.accountChanged(account);
    answers[1]?.resolve('macro|old@example.com');
    await vi.advanceTimersByTimeAsync(0);

    expect(terminate).toHaveBeenCalledTimes(1);
    expect(notify('n2')).toBe('dropped');
    expect(shown).toEqual(['unchecked']);
  });

  it('starts over when the account changes after reconnects ran out', async () => {
    let account = 'macro|old@example.com';
    const { gate, answers, shown, notify, terminate } = createHarness(
      async () => account
    );
    for (let socket = 0; socket <= SOCKET_IDENTITY_MAX_RECONNECTS; socket++) {
      gate.connected();
      answers[socket]?.resolve('macro|new@example.com');
      await vi.advanceTimersByTimeAsync(0);
    }
    expect(notify('n1')).toBe('dropped');

    account = 'macro|new@example.com';
    gate.accountChanged(account);
    answers.at(-1)?.resolve('macro|new@example.com');
    await vi.advanceTimersByTimeAsync(0);

    expect(notify('n2')).toBe('delivered');
    expect(shown).toEqual(['n2']);
    expect(terminate).toHaveBeenCalledTimes(SOCKET_IDENTITY_MAX_RECONNECTS);
  });

  it('keeps the reconnect count when the same account is reported again', async () => {
    const account = 'macro|new@example.com';
    // The session reported the account before this socket's gate existed.
    const { gate, answers, notify, terminate } = createHarness(
      async () => account,
      account
    );
    for (let socket = 0; socket <= SOCKET_IDENTITY_MAX_RECONNECTS; socket++) {
      gate.connected();
      answers[socket]?.resolve('macro|old@example.com');
      await vi.advanceTimersByTimeAsync(0);
    }
    expect(terminate).toHaveBeenCalledTimes(SOCKET_IDENTITY_MAX_RECONNECTS);

    gate.accountChanged(account);

    expect(answers).toHaveLength(SOCKET_IDENTITY_MAX_RECONNECTS + 1);
    expect(notify('n1')).toBe('dropped');
    expect(terminate).toHaveBeenCalledTimes(SOCKET_IDENTITY_MAX_RECONNECTS);
  });

  it('gives a new account its own reconnects even while no socket is open', async () => {
    let account = 'macro|old@example.com';
    const { gate, answers, terminate } = createHarness(async () => account);
    for (let socket = 0; socket < SOCKET_IDENTITY_MAX_RECONNECTS; socket++) {
      gate.connected();
      answers[socket]?.resolve('macro|third@example.com');
      await vi.advanceTimersByTimeAsync(0);
      gate.closed();
    }
    expect(terminate).toHaveBeenCalledTimes(SOCKET_IDENTITY_MAX_RECONNECTS);

    account = 'macro|new@example.com';
    gate.accountChanged(account);
    gate.connected();
    answers.at(-1)?.resolve('macro|third@example.com');
    await vi.advanceTimersByTimeAsync(0);

    expect(terminate).toHaveBeenCalledTimes(SOCKET_IDENTITY_MAX_RECONNECTS + 1);
  });

  it('leaves a closed socket to the next connect when the account changes', () => {
    const { gate, answers } = createHarness();
    gate.connected();
    gate.closed();
    gate.accountChanged('macro|other@example.com');
    expect(answers).toHaveLength(1);
  });

  it('drops what a socket held when it closes before its verdict', async () => {
    const { gate, answers, shown, notify, terminate } = createHarness();
    gate.connected();
    notify('maybe-old-account');

    gate.closed();
    expect(answers[0]?.signal.aborted).toBe(true);
    answers[0]?.reject(new Error('socket closed'));
    await vi.advanceTimersByTimeAsync(SOCKET_IDENTITY_TIMEOUT_MS);
    expect(shown).toEqual([]);
    expect(notify('while-closed')).toBe('dropped');

    gate.connected();
    notify('next-socket');
    answers[1]?.resolve('macro|new@example.com');
    await vi.advanceTimersByTimeAsync(0);
    expect(shown).toEqual(['next-socket']);
    expect(terminate).not.toHaveBeenCalled();
  });

  it('drops a notification that arrives before any socket connected', () => {
    const { notify } = createHarness();
    expect(notify('n1')).toBe('dropped');
  });

  it('lets a check waiting for the account use it when it arrives, without asking the socket again', async () => {
    const { gate, answers, shown, notify, terminate, report } =
      createSessionHarness();
    gate.connected();
    notify('n1');
    answers[0]?.resolve('macro|new@example.com');
    await vi.advanceTimersByTimeAsync(SOCKET_IDENTITY_TIMEOUT_MS - 1_000);

    report('macro|new@example.com');
    await vi.advanceTimersByTimeAsync(0);

    expect(answers).toHaveLength(1);
    expect(shown).toEqual(['n1']);
    expect(terminate).not.toHaveBeenCalled();
  });

  it('holds until the new account is known while a login replaces the session', async () => {
    const { gate, answers, shown, notify, terminate, report } =
      createSessionHarness();
    report('macro|old@example.com');
    gate.connected();
    answers[0]?.resolve('macro|old@example.com');
    await vi.advanceTimersByTimeAsync(0);
    expect(notify('before-login')).toBe('delivered');

    report(undefined);
    expect(notify('during-login')).toBe('held');
    answers[1]?.resolve('macro|old@example.com');
    // However long the login takes: the socket may be the previous account's.
    await vi.advanceTimersByTimeAsync(SOCKET_IDENTITY_TIMEOUT_MS * 3);
    expect(shown).toEqual(['before-login']);
    expect(notify('still-during-login')).toBe('held');

    report('macro|new@example.com');
    await vi.advanceTimersByTimeAsync(0);

    // The socket is still the previous account's.
    expect(answers).toHaveLength(2);
    expect(shown).toEqual(['before-login']);
    expect(terminate).toHaveBeenCalledTimes(1);
  });

  it.each<[string, (answer: ViewerAnswer | undefined) => void]>([
    ['fails', (answer) => answer?.reject(new Error('server error'))],
    ['names no viewer', (answer) => answer?.resolve(undefined)],
  ])(
    'asks again once the new account is known when the socket %s during a login',
    async (_name, answerDuringLogin) => {
      const { gate, answers, shown, notify, terminate, report } =
        createSessionHarness();
      report('macro|old@example.com');
      gate.connected();
      answers[0]?.resolve('macro|old@example.com');
      await vi.advanceTimersByTimeAsync(0);

      report(undefined);
      notify('during-login');
      answerDuringLogin(answers[1]);
      await vi.advanceTimersByTimeAsync(0);
      expect(shown).toEqual([]);
      expect(notify('still-during-login')).toBe('held');

      report('macro|new@example.com');
      expect(answers).toHaveLength(3);
      answers[2]?.resolve('macro|old@example.com');
      await vi.advanceTimersByTimeAsync(0);

      expect(shown).toEqual([]);
      expect(terminate).toHaveBeenCalledTimes(1);
    }
  );

  it('holds without a timeout on a gate created while a login replaces the session', async () => {
    const answers: ViewerAnswer[] = [];
    const shown: string[] = [];
    const gate = createGraphqlSoupSocketIdentityGate({
      signedInUserId: () => new Promise(() => {}),
      queryViewer: (signal) =>
        new Promise((resolve, reject) => {
          answers.push({ resolve, reject, signal });
        }),
      terminate: vi.fn(),
      replacing: true,
    });
    gate.connected();
    gate.deliver(() => shown.push('n1'));
    answers[0]?.resolve('macro|old@example.com');
    await vi.advanceTimersByTimeAsync(SOCKET_IDENTITY_TIMEOUT_MS * 3);
    expect(shown).toEqual([]);
  });

  it('verifies a socket reopened for the new account before the session reads it', async () => {
    const { gate, answers, shown, notify, terminate, report } =
      createSessionHarness();
    report('macro|old@example.com');
    gate.connected();
    answers[0]?.resolve('macro|old@example.com');
    await vi.advanceTimersByTimeAsync(0);

    report(undefined);
    gate.closed();
    gate.connected();
    notify('for-new-account');
    answers[2]?.resolve('macro|new@example.com');
    await vi.advanceTimersByTimeAsync(0);
    expect(shown).toEqual([]);

    report('macro|new@example.com');
    await vi.advanceTimersByTimeAsync(0);

    expect(shown).toEqual(['for-new-account']);
    expect(terminate).not.toHaveBeenCalled();
  });

  it.each([
    ['fails', (answer?: ViewerAnswer) => answer?.reject(new Error('closed'))],
    [
      'times out',
      () => vi.advanceTimersByTimeAsync(SOCKET_IDENTITY_TIMEOUT_MS),
    ],
  ])(
    'keeps dropping, and reconnects, when a check after a mismatch %s',
    async (_, end) => {
      const { gate, answers, shown, notify, terminate } = createHarness();
      gate.connected();
      answers[0]?.resolve('macro|old@example.com');
      await vi.advanceTimersByTimeAsync(0);
      expect(terminate).toHaveBeenCalledTimes(1);

      gate.connected();
      notify('maybe-old-account');
      await end(answers[1]);
      await vi.advanceTimersByTimeAsync(0);

      expect(shown).toEqual([]);
      expect(notify('n2')).toBe('dropped');
      expect(terminate).toHaveBeenCalledTimes(2);

      // The next socket answers for the signed-in account.
      gate.connected();
      notify('n3');
      answers[2]?.resolve('macro|new@example.com');
      await vi.advanceTimersByTimeAsync(0);
      expect(shown).toEqual(['n3']);
    }
  );

  it('keeps dropping when a login hides the account and reports it again', async () => {
    const { gate, answers, shown, notify, terminate, report } =
      createSessionHarness();
    report('macro|new@example.com');
    for (let socket = 0; socket <= SOCKET_IDENTITY_MAX_RECONNECTS; socket++) {
      gate.connected();
      answers[socket]?.resolve('macro|old@example.com');
      await vi.advanceTimersByTimeAsync(0);
    }
    expect(terminate).toHaveBeenCalledTimes(SOCKET_IDENTITY_MAX_RECONNECTS);

    // The same account signs in again over the socket that ran out.
    report(undefined);
    notify('maybe-old-account');
    report('macro|new@example.com');
    answers.at(-1)?.reject(new Error('server error'));
    await vi.advanceTimersByTimeAsync(0);

    expect(shown).toEqual([]);
    expect(notify('n2')).toBe('dropped');
    // The login gave the account its reconnects back.
    expect(terminate).toHaveBeenCalledTimes(SOCKET_IDENTITY_MAX_RECONNECTS + 1);

    // A verified socket delivers again.
    gate.connected();
    notify('n3');
    answers.at(-1)?.resolve('macro|new@example.com');
    await vi.advanceTimersByTimeAsync(0);
    expect(shown).toEqual(['n3']);
  });

  it('holds a bounded number of notifications while a login replaces the session', async () => {
    const { gate, answers, shown, notify, report } = createSessionHarness();
    report('macro|old@example.com');
    gate.connected();
    answers[0]?.resolve('macro|old@example.com');
    await vi.advanceTimersByTimeAsync(0);

    report(undefined);
    for (let n = 0; n < SOCKET_IDENTITY_MAX_HELD; n++)
      expect(notify(`n${n}`)).toBe('held');
    expect(notify('overflow')).toBe('dropped');

    report('macro|old@example.com');
    answers.at(-1)?.resolve('macro|old@example.com');
    await vi.advanceTimersByTimeAsync(0);
    expect(shown).toHaveLength(SOCKET_IDENTITY_MAX_HELD);
    expect(shown).not.toContain('overflow');
  });

  it('stops reconnecting unanswered sockets after a mismatch at the same limit', async () => {
    const { gate, answers, terminate } = createHarness();
    gate.connected();
    answers[0]?.resolve('macro|old@example.com');
    await vi.advanceTimersByTimeAsync(0);
    for (let socket = 1; socket <= SOCKET_IDENTITY_MAX_RECONNECTS; socket++) {
      gate.connected();
      answers[socket]?.reject(new Error('closed'));
      await vi.advanceTimersByTimeAsync(0);
    }
    expect(terminate).toHaveBeenCalledTimes(SOCKET_IDENTITY_MAX_RECONNECTS);
  });

  it('hands held notifications the check’s span, and live ones none', async () => {
    const { gate, answers } = createHarness();
    const releases: unknown[] = [];
    gate.connected();
    gate.deliver((release) => releases.push(release));

    answers[0]?.resolve('macro|new@example.com');
    await vi.advanceTimersByTimeAsync(0);
    gate.deliver((release) => releases.push(release));

    expect(releases).toHaveLength(2);
    expect(releases[0]).toEqual(
      expect.objectContaining({ error: expect.any(Function) })
    );
    expect(releases[1]).toBeUndefined();
  });

  it('records an opaque stand-in for the signed-in account', async () => {
    const hashAccount = vi.fn(async () => 'hash');
    const answers: ViewerAnswer[] = [];
    const gate = createGraphqlSoupSocketIdentityGate({
      signedInUserId: async () => 'macro|new@example.com',
      queryViewer: (signal) =>
        new Promise((resolve, reject) => {
          answers.push({ resolve, reject, signal });
        }),
      terminate: vi.fn(),
      hashAccount,
    });
    gate.connected();
    answers[0]?.resolve('macro|new@example.com');
    await vi.advanceTimersByTimeAsync(0);

    expect(hashAccount).toHaveBeenCalledWith('macro|new@example.com');
    expect(gate.deliver(() => {})).toBe('delivered');
  });

  it('checks under an anonymous span, which carries no user id', () => {
    const anonymous = vi.spyOn(Telemetry, 'anonymousSpan');
    const attributed = vi.spyOn(Telemetry, 'span');
    try {
      const { gate } = createHarness();
      gate.connected();
      expect(anonymous).toHaveBeenCalledWith(
        'graphql.websocket.identity_check'
      );
      expect(attributed).not.toHaveBeenCalledWith(
        'graphql.websocket.identity_check',
        expect.anything()
      );
    } finally {
      anonymous.mockRestore();
      attributed.mockRestore();
    }
  });

  it('stops waiting for the account once the socket failed to answer during a login', async () => {
    const { gate, answers, report } = createSessionHarness();
    report('macro|old@example.com');
    gate.connected();
    answers[0]?.resolve('macro|old@example.com');
    await vi.advanceTimersByTimeAsync(0);

    report(undefined);
    answers[1]?.reject(new Error('server error'));
    await vi.advanceTimersByTimeAsync(0);

    expect(answers[1]?.signal.aborted).toBe(true);
  });

  it('keeps delivering the rest when one held notification throws', async () => {
    const { gate, answers, shown } = createHarness();
    gate.connected();
    gate.deliver(() => {
      throw new Error('listener failed');
    });
    gate.deliver(() => shown.push('n2'));

    answers[0]?.resolve('macro|new@example.com');
    await vi.advanceTimersByTimeAsync(0);

    expect(shown).toEqual(['n2']);
  });
});
