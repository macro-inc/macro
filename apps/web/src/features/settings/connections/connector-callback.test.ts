import {
  type ConnectorCallback,
  captureConnectorCallback,
  holdForSignIn,
  takeCapturedCallback,
  takeHeldCallback,
} from '@core/connectors/callback-params';
import { describe, expect, it, vi } from 'vitest';
import {
  type CallbackDeps,
  finishConnectorCallback,
} from './connector-callback';

const LINEAR = { key: 'app/linear' };
const CALLBACK: ConnectorCallback = {
  key: 'app/linear',
  session: 'sess_1',
  confirm: 'code_1',
};

function memoryStorage() {
  const items = new Map<string, string>();
  return {
    getItem: (key: string) => items.get(key) ?? null,
    setItem: (key: string, value: string) => {
      items.set(key, value);
    },
    removeItem: (key: string) => {
      items.delete(key);
    },
  };
}

/** A callback page's collaborators, with the address bar's values given. */
function page(
  overrides: Partial<CallbackDeps> & { captured?: ConnectorCallback }
) {
  const storage = memoryStorage();
  let captured = overrides.captured;
  const deps: CallbackDeps = {
    target: LINEAR,
    signedIn: true,
    takeCaptured: () => {
      const value = captured;
      captured = undefined;
      return value;
    },
    takeHeld: (target) => takeHeldCallback(target, () => storage),
    holdForSignIn: (callback) => holdForSignIn(callback, () => storage),
    confirm: vi.fn(async () => 'connected' as const),
    announce: vi.fn(async () => undefined),
    ...overrides,
  };
  return { deps, storage };
}

describe('finishing a hosted connect flow on the callback page', () => {
  it('posts nothing while signed out, and confirms after the sign-in', async () => {
    const signedOut = page({ captured: CALLBACK, signedIn: false });
    expect(await finishConnectorCallback(signedOut.deps)).toEqual({
      kind: 'sign-in',
    });
    expect(signedOut.deps.confirm).not.toHaveBeenCalled();
    expect(signedOut.deps.announce).not.toHaveBeenCalled();

    // Back from sign-in: the address bar has nothing; the held callback is used.
    const back = page({
      signedIn: true,
      takeHeld: signedOut.deps.takeHeld,
    });
    expect(await finishConnectorCallback(back.deps)).toEqual({
      kind: 'done',
      outcome: 'connected',
      handedBack: false,
    });
    expect(back.deps.confirm).toHaveBeenCalledExactlyOnceWith(CALLBACK);
  });

  it('takes the values out of the address bar before any request', async () => {
    const bar = {
      location: {
        href: 'https://app.example.com/app/connectors/callback/app/linear?session=sess_1&confirm=code_1',
      },
      history: {
        state: null,
        replaceState: (_state: unknown, _unused: string, url: string) => {
          bar.location.href = url;
        },
      },
    };
    captureConnectorCallback(bar);
    const addressAtConfirm: string[] = [];
    const { deps } = page({
      takeCaptured: takeCapturedCallback,
      confirm: async () => {
        addressAtConfirm.push(bar.location.href);
        return 'connected';
      },
    });
    await finishConnectorCallback(deps);
    expect(addressAtConfirm).toEqual([
      'https://app.example.com/app/connectors/callback/app/linear',
    ]);
  });

  it('uses a callback once: a second run of the page posts nothing', async () => {
    const { deps } = page({ captured: CALLBACK });
    await finishConnectorCallback(deps);
    expect(await finishConnectorCallback(deps)).toEqual({
      kind: 'done',
      outcome: 'failed',
      handedBack: false,
    });
    expect(deps.confirm).toHaveBeenCalledOnce();
  });

  it("shows another user's refusal as a failure instead of signing in again", async () => {
    const { deps } = page({
      captured: CALLBACK,
      confirm: vi.fn(async () => 'failed' as const),
    });
    expect(await finishConnectorCallback(deps)).toEqual({
      kind: 'done',
      outcome: 'failed',
      handedBack: false,
    });
  });

  it('hands the result to the tab that began the connect', async () => {
    const { deps } = page({
      captured: CALLBACK,
      announce: vi.fn(async () => ({ traceparent: '00-connect' })),
    });
    expect(await finishConnectorCallback(deps)).toEqual({
      kind: 'done',
      outcome: 'connected',
      handedBack: true,
    });
    expect(deps.announce).toHaveBeenCalledWith(
      expect.objectContaining({ key: 'app/linear', outcome: 'connected' })
    );
  });

  it('fails without a callback, or when it cannot be held across a sign-in', async () => {
    const nothing = page({});
    expect(await finishConnectorCallback(nothing.deps)).toMatchObject({
      kind: 'done',
      outcome: 'failed',
    });
    const unheld = page({
      captured: CALLBACK,
      signedIn: false,
      holdForSignIn: () => false,
    });
    expect(await finishConnectorCallback(unheld.deps)).toMatchObject({
      kind: 'done',
      outcome: 'failed',
    });
    expect(nothing.deps.confirm).not.toHaveBeenCalled();
    expect(unheld.deps.confirm).not.toHaveBeenCalled();
  });
});
