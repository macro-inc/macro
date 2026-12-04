import { createRoot, createSignal } from 'solid-js';
import { expect, it } from 'vitest';
import { createLastPipeline } from './last-pipeline';

function memoryStorage() {
  const values = new Map<string, string>();
  return {
    read: (userId: string) => values.get(userId) ?? null,
    write: (userId: string, value: string) => {
      values.set(userId, value);
    },
    remove: (userId: string) => {
      values.delete(userId);
    },
  };
}

it('remembers the last pipeline for each person, across sessions', () => {
  const storage = memoryStorage();
  createRoot((dispose) => {
    const [user, setUser] = createSignal<string | undefined>('viewer');
    const last = createLastPipeline(user, storage);
    expect(last.known()).toBe(true);
    expect(last.id()).toBeUndefined();
    last.remember('sales');
    expect(last.id()).toBe('sales');
    setUser('teammate');
    expect(last.id()).toBeUndefined();
    setUser('viewer');
    expect(last.id()).toBe('sales');
    dispose();
  });
  createRoot((dispose) => {
    expect(createLastPipeline(() => 'viewer', storage).id()).toBe('sales');
    dispose();
  });
});

it('remembers nothing before the person is known', () => {
  const storage = memoryStorage();
  createRoot((dispose) => {
    const last = createLastPipeline(() => undefined, storage);
    expect(last.known()).toBe(false);
    last.remember('sales');
    expect(storage.read('viewer')).toBeNull();
    dispose();
  });
});

it('forgets a pipeline for later sessions too', () => {
  const storage = memoryStorage();
  createRoot((dispose) => {
    const last = createLastPipeline(() => 'viewer', storage);
    last.remember('sales');
    last.forget();
    expect(last.id()).toBeUndefined();
    dispose();
  });
  createRoot((dispose) => {
    expect(createLastPipeline(() => 'viewer', storage).id()).toBeUndefined();
    dispose();
  });
});
