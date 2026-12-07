import { behavior } from '@macro-inc/muppet/core/behavior';
import type { credentialsSources } from '../sources/credentials.ts';

/** A listener's wake: the request it built, masked, as is. */
export const credentialsHandlers = (
  sources: ReturnType<typeof credentialsSources>
) =>
  behavior()
    .use(sources)
    .on(
      (sources) => sources.listeners,
      async (request, { wake }) => {
        // The listener doesn't wait on the agent's work.
        void wake(request);
      }
    );
