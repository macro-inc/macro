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
    'macro|new@example.com'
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
    // The replaced socket's notification is released rather than stranded.
    expect(shown).toEqual(['first-socket']);

    notify('second-socket');
    answers[0]?.resolve('macro|old@example.com');
    await vi.advanceTimersByTimeAsync(0);
    expect(terminate).not.toHaveBeenCalled();
    expect(shown).toEqual(['first-socket']);

    answers[1]?.resolve('macro|old@example.com');
    await vi.advanceTimersByTimeAsync(0);
    expect(terminate).toHaveBeenCalledTimes(1);
    expect(shown).toEqual(['first-socket']);
  });

  it('drops held notifications when the session ends', async () => {
    const { gate, answers, shown, notify } = createHarness();
    gate.connected();
    notify('n1');

    gate.dispose();
    expect(answers[0]?.signal.aborted).toBe(true);
    answers[0]?.resolve('macro|new@example.com');
    await vi.advanceTimersByTimeAsync(0);

    expect(shown).toEqual([]);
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
