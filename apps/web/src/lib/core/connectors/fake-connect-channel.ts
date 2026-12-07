import type { ConnectChannel } from './connect-channel';

/**
 * Same-origin tabs for tests: every channel the hub opens hears what the
 * others post, at once and in order, like BroadcastChannel without its
 * asynchrony. `posted` lists everything sent, for assertions.
 */
export function fakeConnectChannelHub() {
  const open = new Set<FakeChannel>();
  const posted: unknown[] = [];

  class FakeChannel implements ConnectChannel {
    #listeners = new Set<(event: MessageEvent) => void>();
    closed = false;

    constructor() {
      open.add(this);
    }

    postMessage(message: unknown) {
      posted.push(message);
      for (const other of [...open]) if (other !== this) other.deliver(message);
    }

    deliver(message: unknown) {
      const event = new MessageEvent('message', { data: message });
      for (const listener of [...this.#listeners]) listener(event);
    }

    addEventListener(
      _type: 'message',
      listener: (event: MessageEvent) => void
    ) {
      this.#listeners.add(listener);
    }

    removeEventListener(
      _type: 'message',
      listener: (event: MessageEvent) => void
    ) {
      this.#listeners.delete(listener);
    }

    close() {
      this.closed = true;
      open.delete(this);
    }
  }

  return {
    open: (): FakeChannel => new FakeChannel(),
    posted,
    /** How many channels are still listening. */
    listening: () => open.size,
  };
}
