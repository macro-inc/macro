/**
 * Macro's model-facing interface at this checkout: built and printed by the
 * `genui_eval_interface` crate, never copied by hand.
 */
import { join } from 'node:path';
import type { Interface } from './types';

export const REPO_ROOT = join(import.meta.dir, '../../..');

function run(command: string[]): string {
  // The crate's dependencies hold sqlx queries; offline mode checks them against the committed cache.
  const env = { ...process.env, SQLX_OFFLINE: 'true' };
  const result = Bun.spawnSync(command, { cwd: REPO_ROOT, stderr: 'inherit', env });
  if (result.exitCode !== 0) throw new Error(`${command.join(' ')} failed (exit ${result.exitCode})`);
  return result.stdout.toString();
}

/** Builds the interface binary and returns its path. Needs cargo (`nix develop`). */
export function buildInterface(): string {
  run(['cargo', 'build', '-q', '-p', 'genui_eval_interface']);
  const metadata = JSON.parse(run(['cargo', 'metadata', '--format-version', '1', '--no-deps']));
  return join(metadata.target_directory, 'debug', 'genui_eval_interface');
}

/** What a person is offered: today's widgets, or generative UI's too (the `enable-generative-ui` flag). */
export type Offer = 'views' | 'generative-ui';

export function dumpInterface(binary: string, offer: Offer): Interface {
  return JSON.parse(run([binary, 'dump', offer]));
}

/** The checkout's commit, for the round's record. */
export function headCommit(): string {
  return run(['git', 'rev-parse', '--short', 'HEAD']).trim();
}

/** Decodes one view with the real decoder, naming the widgets `offer` tells the model about. */
export function decodeView(binary: string, view: unknown, offer: Offer): { ok?: unknown; error?: string } {
  const result = Bun.spawnSync([binary, 'decode', offer], { stdin: Buffer.from(`${JSON.stringify(view)}\n`) });
  return JSON.parse(result.stdout.toString().trim());
}
