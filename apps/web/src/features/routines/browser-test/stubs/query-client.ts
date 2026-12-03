import { QueryClient } from '@tanstack/solid-query';

/** The fixture's query cache, without the app's persistence and cache host. */
export const queryClient = new QueryClient({
  defaultOptions: { queries: { retry: false } },
});
