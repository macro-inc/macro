/**
 * `computer-image.test.ts`'s agent process: starts the agent's telemetry as
 * `commands.ts` does, from this process's environment, then makes the
 * `agent.start` and `captcha.solve_captcha` spans and flushes them.
 */
import { Telemetry } from '@macro-inc/observability/core';
import {
  startTelemetryAs,
  trace,
  traceStart,
} from '../behavior/context/telemetry.ts';

await startTelemetryAs({ environment: process.env, agentId: 'agent-1' });
await traceStart(process.env, async () => undefined);
await trace('captcha.solve_captcha', async () => undefined);
await Telemetry.flush();
