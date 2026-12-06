import { createRoot } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { createDriveAskAi } from './drive-ask-ai';

function setup() {
  const opens: Array<PromiseWithResolvers<void>> = [];
  const askAi = () => {
    const open = Promise.withResolvers<void>();
    opens.push(open);
    return open.promise;
  };
  return createRoot((dispose) => ({
    button: createDriveAskAi(askAi, 'drive-ask-ai-test'),
    opens,
    dispose,
  }));
}

describe('createDriveAskAi', () => {
  it('opens one request at a time and is pending until it opens', async () => {
    const { button, opens, dispose } = setup();

    button.ask({ searchQuery: 'plans' });
    button.ask({ searchQuery: 'plans' });
    expect(opens).toHaveLength(1);
    expect(button.pending()).toBe(true);

    opens[0].resolve();
    await vi.waitFor(() => expect(button.pending()).toBe(false));
    button.ask({});
    expect(opens).toHaveLength(2);
    dispose();
  });

  it('can be asked again after a request fails', async () => {
    const { button, opens, dispose } = setup();

    button.ask({});
    opens[0].reject(new Error('offline'));

    await vi.waitFor(() => expect(button.pending()).toBe(false));
    button.ask({});
    expect(opens).toHaveLength(2);
    dispose();
  });
});
