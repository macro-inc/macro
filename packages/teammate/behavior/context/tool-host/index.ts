/**
 * The teammate's side of the tool host (`child.ts`): starts it under the
 * sandbox for one wake, and gives Pi's `bash`, `read`, `write` and `edit`
 * their operations over its stdio, so none of them runs in this process,
 * which holds the credentials. Closing it ends every command it started.
 */
import { type ChildProcess, spawn } from 'node:child_process';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import type {
  BashOperations,
  EditOperations,
  ReadOperations,
  WriteOperations,
} from '@earendil-works/pi-coding-agent';
import { HostReply, type HostRequest, line } from './protocol.ts';

/** How long the host has to end its commands after its stdin closes, before its process group is killed. */
const closeGraceMs = 5_000;

/** The host's program, beside this file. */
export const hostProgram = join(import.meta.dir, 'child.ts');

export type ToolHost = {
  readonly bash: BashOperations;
  readonly read: ReadOperations;
  readonly write: WriteOperations;
  readonly edit: EditOperations;
  /** Ends the host and everything it started. */
  readonly close: () => Promise<void>;
};

const lineJson = (text: string): unknown => {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
};

type Waiting = {
  readonly data?: (bytes: Buffer) => void;
  readonly settle: (reply: HostReply) => void;
};

/** Starts a tool host: `[...sandbox, bun, child.ts]`, with only `environment`. */
export const startToolHost = ({
  sandbox,
  environment,
  program = hostProgram,
}: {
  /** The argv prefix it runs under (`Startup.toolSandbox`: the sandbox with every coding-agent program masked); empty off a computer. */
  readonly sandbox: readonly string[];
  /** The whole environment its commands get. */
  readonly environment: Readonly<Record<string, string>>;
  readonly program?: string;
}): ToolHost => {
  const [command = process.execPath, ...args] = [
    ...sandbox,
    process.execPath,
    program,
  ];
  const child: ChildProcess = spawn(command, args, {
    env: { ...environment },
    // A group of its own, so closing kills whatever it left behind.
    detached: true,
    stdio: ['pipe', 'pipe', 'inherit'],
  });
  const exited = new Promise<void>((resolve) =>
    child.once('exit', () => resolve())
  );
  const waiting = new Map<number, Waiting>();
  let next = 0;
  let gone: string | undefined;

  const failAll = (why: string) => {
    gone = why;
    for (const [id, wait] of waiting)
      wait.settle({ id, kind: 'error', message: why });
    waiting.clear();
  };
  child.once('exit', () => failAll('the tool host exited'));
  child.once('error', (error) => failAll(error.message));
  // A host that died mid-write is reported by its exit, not thrown here.
  child.stdin?.on('error', () => undefined);
  if (child.stdout !== null)
    createInterface({ input: child.stdout }).on('line', (text) => {
      const parsed = HostReply.safeParse(lineJson(text));
      if (!parsed.success) return;
      const reply = parsed.data;
      const wait = waiting.get(reply.id);
      if (wait === undefined) return;
      if (reply.kind === 'data') {
        wait.data?.(Buffer.from(reply.base64, 'base64'));
        return;
      }
      waiting.delete(reply.id);
      wait.settle(reply);
    });

  const ask = (
    request: (id: number) => HostRequest,
    data?: (bytes: Buffer) => void
  ): { readonly id: number; readonly reply: Promise<HostReply> } => {
    const id = next++;
    if (gone !== undefined)
      return {
        id,
        reply: Promise.resolve({ id, kind: 'error', message: gone }),
      };
    const reply = new Promise<HostReply>((settle) =>
      waiting.set(id, { settle, ...(data === undefined ? {} : { data }) })
    );
    child.stdin?.write(line(request(id)));
    return { id, reply };
  };

  /** The bytes of an `ok`, or throws an `error`'s message. */
  const done = async (
    request: (id: number) => HostRequest
  ): Promise<Buffer> => {
    const reply = await ask(request).reply;
    if (reply.kind === 'error') throw new Error(reply.message);
    return reply.kind === 'ok' && reply.base64 !== undefined
      ? Buffer.from(reply.base64, 'base64')
      : Buffer.alloc(0);
  };

  const readFile = (path: string) => done((id) => ({ id, op: 'read', path }));
  const writeFile = async (path: string, content: string) => {
    await done((id) => ({ id, op: 'write', path, content }));
  };

  return {
    bash: {
      exec: async (command, cwd, { onData, signal, timeout }) => {
        // As Pi's own runner: no timeout means none, and a bad one is refused.
        if (
          timeout !== undefined &&
          (!Number.isFinite(timeout) || timeout <= 0)
        )
          throw new Error(
            'Invalid timeout: must be a finite number of seconds'
          );
        const aborted = (): boolean => signal?.aborted === true;
        if (aborted()) throw new Error('aborted');
        const asked = ask(
          (id) => ({
            id,
            op: 'exec',
            command,
            cwd,
            ...(timeout === undefined ? {} : { timeoutSeconds: timeout }),
          }),
          onData
        );
        const cancel = () => {
          void ask((id) => ({ id, op: 'cancel', target: asked.id })).reply;
        };
        signal?.addEventListener('abort', cancel, { once: true });
        try {
          const reply = await asked.reply;
          if (reply.kind === 'error') throw new Error(reply.message);
          // The messages Pi's bash tool reads as an abort or a timeout.
          if (aborted()) throw new Error('aborted');
          if (reply.kind === 'exit' && reply.timedOut)
            throw new Error(`timeout:${timeout}`);
          return { exitCode: reply.kind === 'exit' ? reply.code : null };
        } finally {
          signal?.removeEventListener('abort', cancel);
        }
      },
    },
    read: {
      readFile,
      access: async (path) => {
        await done((id) => ({ id, op: 'access', path, write: false }));
      },
    },
    write: {
      writeFile,
      mkdir: async (path) => {
        await done((id) => ({ id, op: 'mkdir', path }));
      },
    },
    edit: {
      readFile,
      writeFile,
      access: async (path) => {
        await done((id) => ({ id, op: 'access', path, write: true }));
      },
    },
    close: async () => {
      child.stdin?.end();
      const grace = new Promise<'late'>((resolve) =>
        setTimeout(() => resolve('late'), closeGraceMs).unref()
      );
      if (
        (await Promise.race([exited, grace])) === 'late' &&
        child.pid !== undefined
      ) {
        try {
          process.kill(-child.pid, 'SIGKILL');
        } catch {
          // Already gone.
        }
        await exited;
      }
    },
  };
};
