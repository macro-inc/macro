/**
 * A cold wake on Pi reads no Pi configuration and opens no network socket:
 * no `~/.pi`, no project `.pi`, no catalog fetch. It runs `cold-wake.ts`
 * with no network (a fresh network namespace) under strace, with a home
 * that has a `.pi` directory to be ignored.
 */
import { expect, test } from 'bun:test';
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const tools = ['unshare', 'strace'].map((name) => Bun.which(name));
const missing = tools.some((path) => path === null);

test.skipIf(missing)(
  'a cold wake touches no Pi configuration and no network',
  async () => {
    const root = mkdtempSync(join(tmpdir(), 'pi-offline-'));
    try {
      const home = join(root, 'home');
      const project = join(root, 'project');
      mkdirSync(join(home, '.pi', 'agent'), { recursive: true });
      mkdirSync(join(project, '.pi'), { recursive: true });
      const trace = join(root, 'trace');
      const ran = Bun.spawnSync(
        [
          'unshare',
          '-Urn',
          'strace',
          '-f',
          '-qq',
          '-e',
          'trace=%file,%network',
          '-o',
          trace,
          process.execPath,
          '--no-env-file',
          join(import.meta.dir, 'cold-wake.ts'),
          project,
        ],
        {
          cwd: project,
          env: { PATH: process.env.PATH ?? '', HOME: home },
          stdout: 'pipe',
          stderr: 'pipe',
        }
      );
      expect(ran.stderr.toString()).toBe('');
      expect(JSON.parse(ran.stdout.toString())).toEqual({
        kind: 'done',
        reply: 'cold hello',
      });
      const calls = readFileSync(trace, 'utf8').split('\n');
      const piConfig = calls.filter(
        (call) =>
          (call.includes(`${home}/.pi`) || call.includes(`${project}/.pi`)) &&
          !call.includes(join(project, 'pi'))
      );
      expect(piConfig).toEqual([]);
      const sockets = calls.filter((call) => /\bconnect\(/.test(call));
      expect(sockets).toEqual([]);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  },
  60_000
);
