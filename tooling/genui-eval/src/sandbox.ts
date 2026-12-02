/** Runs an ExecuteCode program in a child bun process against the case's stubs. */
import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { Read } from './types';

const SANDBOX = join(import.meta.dir, 'sandbox');
const TIMEOUT_MS = 30_000;

export interface ProgramOutcome {
  status: 'succeeded' | 'failed';
  result: unknown;
  error: string | null;
  presented: { raw: unknown; decoded: unknown | null; error: string | null }[];
  activity: { id: number; label: string; status: string }[];
  unmatched: string[];
}

/** Points the SDK and handlebars imports at the stubs. */
function withStubs(source: string): string {
  return source
    .replace(/(['"])@macro-inc\/sdk\1/g, JSON.stringify(join(SANDBOX, 'stub-sdk.ts')))
    .replace(/(['"])handlebars\1/g, JSON.stringify(join(SANDBOX, 'stub-handlebars.ts')));
}

export async function runProgram(
  source: string,
  reads: Read[],
  decoder: string,
  executionId: string,
  offer = 'views',
): Promise<ProgramOutcome> {
  const dir = mkdtempSync(join(tmpdir(), 'genui-eval-'));
  const programPath = join(dir, 'program.ts');
  writeFileSync(programPath, withStubs(source));
  const jobPath = join(dir, 'job.json');
  writeFileSync(jobPath, JSON.stringify({ programPath, reads, decoder, offer, executionId }));
  const child = Bun.spawn(['bun', join(SANDBOX, 'runner.ts'), jobPath], { stdout: 'pipe', stderr: 'pipe' });
  const timer = setTimeout(() => child.kill(), TIMEOUT_MS);
  const [stdout, stderr] = await Promise.all([new Response(child.stdout).text(), new Response(child.stderr).text()]);
  await child.exited;
  clearTimeout(timer);
  const line = stdout.trim().split('\n').pop() ?? '';
  try {
    return JSON.parse(line);
  } catch {
    // The program did not load (a syntax error) or ran out of time.
    const error = child.signalCode
      ? `The execution exceeded its ${TIMEOUT_MS} ms deadline.`
      : stderr.trim().split('\n').slice(-6).join('\n') || 'The program exited without a result.';
    return { status: 'failed', result: null, error, presented: [], activity: [], unmatched: [] };
  }
}
