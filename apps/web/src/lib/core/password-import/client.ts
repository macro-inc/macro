/**
 * Parses an export file in a dedicated worker (Rust compiled to wasm). The
 * worker is created on the call, never at module load (iOS deadlocks on eager
 * module workers), and terminated after it answers.
 */
import { wasmEngineCall, wasmEngineLoading } from '@app/lib/devtools/wasm';
import LIMITS from './limits.json';
import type { ParseReply } from './types';

export async function parseExportFile(file: File): Promise<ParseReply> {
  // Refused before reading: a multi-gigabyte file would be allocated first.
  if (file.size > LIMITS.maxInputBytes)
    return { outcome: 'failed', error: { code: 'too_large' } };
  const buffer = await file.arrayBuffer();
  const worker = new Worker(
    new URL('./password-import.worker.ts', import.meta.url),
    { type: 'module' }
  );
  const started = performance.now();
  wasmEngineLoading('password_import');
  try {
    const reply = await new Promise<ParseReply>((resolve) => {
      worker.onmessage = (event: MessageEvent<ParseReply>) =>
        resolve(event.data);
      worker.onerror = () => resolve({ outcome: 'unreadable' });
      worker.onmessageerror = () => resolve({ outcome: 'unreadable' });
      // Transferred: the main thread keeps no copy of the file's bytes.
      worker.postMessage(buffer, [buffer]);
    });
    // `unreadable` is the worker's only word for a load or a parse that threw.
    const answered = reply.outcome !== 'unreadable';
    const ms = performance.now() - started;
    wasmEngineCall('password_import', 'parse', ms, answered, reply.outcome);
    return reply;
  } finally {
    worker.terminate();
  }
}
