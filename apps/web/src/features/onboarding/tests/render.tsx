import { render } from '@solidjs/testing-library';
import type { JSX } from 'solid-js';
import { vi } from 'vitest';
import { OnboardingProvider } from '../context/onboarding-context';
import {
  createFakeOnboarding,
  type FakeOnboardingWorld,
} from './fake-onboarding-context';

/** Reduced motion skips the WAAPI handoffs jsdom can't run. */
export function stubOnboardingBrowser() {
  vi.stubGlobal('matchMedia', () => ({ matches: true }));
  HTMLElement.prototype.scrollTo = vi.fn();
  // The routines step's rows expand with CollapseTransition, which measures.
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
}

/** Render `ui` under a fake onboarding backend seeded with `world`. */
export function renderWithFakeOnboarding(
  ui: () => JSX.Element,
  world: Partial<FakeOnboardingWorld> = {},
  options: Parameters<typeof createFakeOnboarding>[1] = {}
) {
  const fake = createFakeOnboarding(world, options);
  const result = render(() => (
    <OnboardingProvider value={fake.context}>{ui()}</OnboardingProvider>
  ));
  return { ...result, fake };
}
