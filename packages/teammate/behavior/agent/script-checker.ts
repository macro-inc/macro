/**
 * The type checker for the agent's scripts, on a thread of its own. Its
 * language service is synchronous: a check takes the agent's code into
 * account and could hold up chat and the heartbeat for seconds, so it never
 * runs on the agent's own thread. Kept for the process's life, so only the
 * first check reads TypeScript and the agent's code.
 */
import { Worker } from 'node:worker_threads';
import {
  type CheckerRequest,
  checkerClient,
  type RemoteChecker,
} from '@macro-inc/muppet/utilities/scripts';

/** What `script-checker-worker.ts` is started with. */
export type CheckerData = {
  /** The tsconfig.json whose compiler options scripts are checked with. */
  readonly config: string;
};

export type ScriptChecker = RemoteChecker & {
  /** Settles once the checker is made, or with why it couldn't be. */
  readonly ready: Promise<void>;
  readonly stop: () => Promise<void>;
};

const workerFile = './script-checker-worker.ts';

/** Starts the checker's thread; `died` hears it end, so the next check starts another. */
export const scriptChecker = ({
  config,
  died,
}: CheckerData & { readonly died: (error: Error) => void }): ScriptChecker => {
  // node:worker_threads's Worker, not the web one: sharp's WebAssembly build overwrites the global.
  const worker = new Worker(new URL(workerFile, import.meta.url), {
    workerData: { config } satisfies CheckerData,
  });
  // Bun keeps a process alive while it has a worker, unref'd or not: only
  // a process that lives long (the agent's) uses this, and `stop` ends it.
  // Whoever hears the thread end: the caller, and the client's waiting checks.
  const deaths: ((error: Error) => void)[] = [died];
  let ended = false;
  const end = (error: Error) => {
    if (ended) return;
    ended = true;
    for (const handle of deaths) handle(error);
  };
  // Typed `unknown` by the newer @types/node the computer's image installs.
  worker.on('error', (error: unknown) =>
    end(error instanceof Error ? error : new Error(String(error)))
  );
  worker.on('exit', (code: number) =>
    end(new Error(`the script checker exited (${code})`))
  );
  const client = checkerClient({
    send: (request: CheckerRequest) => worker.postMessage(request),
    receive: (handle) => {
      worker.on('message', handle);
    },
    died: (handle) => {
      deaths.push(handle);
    },
  });
  return {
    ...client,
    stop: async () => {
      await worker.terminate();
    },
  };
};
