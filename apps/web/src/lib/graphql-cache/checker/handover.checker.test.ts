/**
 * The handover checker's scripts: fixed fault sequences for defects that need
 * more faults than exploration reaches. They must find exactly the known
 * violations (`known-violations.ts`). Exploration runs in
 * `handover-explore-<n>.checker.test.ts`. See `README.md`.
 */
import { vi } from 'vitest';
import { checkScripts } from './checks';

vi.mock('../app-build', async () => {
  const { currentBuildTime } = await import('./world');
  return {
    get APP_BUILD_TIME() {
      return currentBuildTime();
    },
  };
});

checkScripts();
