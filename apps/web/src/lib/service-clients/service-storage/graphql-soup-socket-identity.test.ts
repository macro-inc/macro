import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  createGraphqlSoupSocketIdentityGate,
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
