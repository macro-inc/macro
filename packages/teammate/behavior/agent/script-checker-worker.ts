/** The thread behind script-checker.ts: reads TypeScript and the config, then answers checks. */
import { parentPort, workerData } from 'node:worker_threads';
import {
  type CheckerMessage,
  checker,
  serveChecker,
} from '@macro-inc/muppet/utilities/scripts';
import { z } from 'zod';

const port = parentPort;
if (port === null)
  throw new Error('script-checker-worker runs only as a worker');

// Runs for the thread's life; its failures are answers it sends.
await serveChecker({
  make: async () => {
    const { config } = z.object({ config: z.string() }).parse(workerData);
    const { default: typescript } = await import('typescript');
    return checker({ typescript, config });
  },
  send: (message: CheckerMessage) => port.postMessage(message),
  receive: (handle) => {
    port.on('message', handle);
  },
});
