import { behavior } from '@macro-inc/muppet/core/behavior';
import type { listeningSources } from '../sources/listening.ts';

/** A listening session's wake: the request it built, as is. */
export const listeningHandlers = (
  sources: ReturnType<typeof listeningSources>
) =>
  behavior()
    .use(sources)
    .on(
      (sources) => sources.listening,
      async (request, { wake }) => {
        // The session doesn't wait on the agent's work.
        void wake(request);
      }
    );
