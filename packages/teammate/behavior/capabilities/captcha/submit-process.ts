/**
 * The page-submit watch (`submit.ts`) as a process of its own:
 * `bun submit-process.ts '<json>'`, started detached by the solve, so the
 * watch outlives the script that solved (it exits as soon as it returns).
 * It records its one span and exits; SIGTERM or SIGINT end the watch early,
 * span recorded.
 */
import { Telemetry } from '@macro-inc/observability/core';
import { z } from 'zod';
import { startTelemetryAs, trace } from '../../context/telemetry.ts';
import { watchPageSubmit } from './submit.ts';

/** What the process is started with. */
export const SubmitProcessInput = z.object({
  endpoint: z.string(),
  watchMs: z.number().int().positive(),
  /** The agent's opaque telemetry id (`agentTelemetryId`). */
  agentId: z.string(),
  /** The solve span's, when there is one. */
  traceparent: z.string().optional(),
  watch: z.object({
    targetId: z.string(),
    runId: z.string(),
    solveId: z.string(),
    injectedAt: z.number(),
  }),
});
export type SubmitProcessInput = z.infer<typeof SubmitProcessInput>;

if (import.meta.main) {
  const input = SubmitProcessInput.parse(JSON.parse(process.argv[2] ?? ''));
  await startTelemetryAs({ environment: process.env, agentId: input.agentId });
  const stop = new AbortController();
  process.once('SIGTERM', () => stop.abort());
  process.once('SIGINT', () => stop.abort());
  await watchPageSubmit(
    {
      trace,
      endpoint: input.endpoint,
      watchMs: input.watchMs,
      signal: stop.signal,
    },
    input.watch,
    input.traceparent
  );
  await Telemetry.flush();
  process.exit(0);
}
