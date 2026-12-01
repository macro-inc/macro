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

void serveChecker({
  make: async () => {
    const { config } = z.object({ config: z.string() }).parse(workerData);
    const { default: typescript } = await import('typescript');
    return checker({ typescript, config });
  },
  send: (message: CheckerMessage) => port.postMessage(message),
  receive: (handle) => void port.on('message', handle),
});
