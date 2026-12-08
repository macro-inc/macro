/**
 * Part 5 of the handover checker's exploration (`EXPLORED_PARTS` in
 * `checks.ts`): runs the real coordinator, engine runtime and cache host
 * over a simulated browser through every schedule within each scenario's
 * bound. See `README.md`.
 */
import { vi } from 'vitest';
import { checkExplored } from './checks';

vi.mock('../app-build', async () => {
  const { currentBuildTime } = await import('./world');
  return {
    get APP_BUILD_TIME() {
      return currentBuildTime();
    },
  };
});

checkExplored(4);
