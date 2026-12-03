import { type QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { render } from 'solid-js/web';
import { onTestFinished } from 'vitest';

/** Run query hooks under a real provider for `client`, until the test ends. */
export function mountQueryHooks<T>(client: QueryClient, factory: () => T): T {
  let result!: T;
  function Probe() {
    result = factory();
    return null;
  }
  const dispose = render(
    () => (
      <QueryClientProvider client={client}>
        <Probe />
      </QueryClientProvider>
    ),
    document.createElement('div')
  );
  onTestFinished(() => {
    dispose();
    client.clear();
  });
  return result;
}
