/**
 * The tool host: the one process a Pi wake's `bash`, `read`, `write` and
 * `edit` run in. The teammate's process starts it under the sandbox
 * (`Startup.sandbox`), so it sees the computer the way Claude Code did:
 * without the enrollment's credentials. It does only what it is asked on
 * stdin (`protocol.ts`) and answers on stdout; it decides nothing. Each
 * command runs in a process group of its own, killed whole on cancel.
 */
import { type ChildProcess, spawn } from 'node:child_process';
import {
  access,
  constants,
  mkdir,
  readFile,
  writeFile,
} from 'node:fs/promises';
import { constants as osConstants } from 'node:os';
import { createInterface } from 'node:readline';
import { match } from 'ts-pattern';
import { type HostReply, HostRequest, line } from './protocol.ts';

const shell = 'bash';
const killGrace = 'SIGKILL';

const send = (reply: HostReply): void => {
  process.stdout.write(line(reply));
};

const running = new Map<number, ChildProcess>();

const killGroup = (child: ChildProcess): void => {
  if (child.pid === undefined) return;
  try {
    process.kill(-child.pid, killGrace);
  } catch {
    // Already gone.
  }
};

const exec = (
  id: number,
  command: string,
  cwd: string,
  timeoutSeconds: number | undefined
): void => {
  const child = spawn(shell, ['-c', command], {
    cwd,
    env: process.env,
    detached: true,
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  running.set(id, child);
  const timer =
    timeoutSeconds === undefined
      ? undefined
      : setTimeout(() => killGroup(child), timeoutSeconds * 1000);
  const data = (chunk: Buffer) =>
    send({ id, kind: 'data', base64: chunk.toString('base64') });
  child.stdout?.on('data', data);
  child.stderr?.on('data', data);
  child.on('error', (error) => {
    running.delete(id);
    send({ id, kind: 'error', message: error.message });
  });
  child.on('close', (code, signal) => {
    if (timer !== undefined) clearTimeout(timer);
    running.delete(id);
    const signalNumber =
      signal === null ? undefined : (osConstants.signals[signal] ?? undefined);
    send({
      id,
      kind: 'exit',
      code: code ?? (signalNumber === undefined ? null : 128 + signalNumber),
    });
  });
};

const answer = async (
  id: number,
  work: () => Promise<Buffer | undefined>
): Promise<void> => {
  try {
    const bytes = await work();
    send({
      id,
      kind: 'ok',
      ...(bytes === undefined ? {} : { base64: bytes.toString('base64') }),
    });
  } catch (error) {
    send({
      id,
      kind: 'error',
      message: error instanceof Error ? error.message : String(error),
    });
  }
};

const handle = (request: HostRequest): void | Promise<void> =>
  match(request)
    .with({ op: 'exec' }, ({ id, command, cwd, timeoutSeconds }) =>
      exec(id, command, cwd, timeoutSeconds)
    )
    .with({ op: 'cancel' }, ({ id, target }) => {
      const child = running.get(target);
      if (child !== undefined) killGroup(child);
      send({ id, kind: 'ok' });
    })
    .with({ op: 'read' }, ({ id, path }) => answer(id, () => readFile(path)))
    .with({ op: 'access' }, ({ id, path, write }) =>
      answer(id, async () => {
        await access(
          path,
          write ? constants.R_OK | constants.W_OK : constants.R_OK
        );
        return undefined;
      })
    )
    .with({ op: 'write' }, ({ id, path, content }) =>
      answer(id, async () => {
        await writeFile(path, content);
        return undefined;
      })
    )
    .with({ op: 'mkdir' }, ({ id, path }) =>
      answer(id, async () => {
        await mkdir(path, { recursive: true });
        return undefined;
      })
    )
    .exhaustive();

const lines = createInterface({ input: process.stdin });
lines.on('line', (text) => {
  const parsed = HostRequest.safeParse(JSON.parse(text));
  if (parsed.success) void handle(parsed.data);
});
// The teammate's process closing our stdin is the end of the wake: nothing we started outlives it.
lines.on('close', () => {
  for (const child of running.values()) killGroup(child);
  process.exit(0);
});
