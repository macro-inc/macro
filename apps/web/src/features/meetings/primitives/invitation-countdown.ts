import { createLiveInterval } from '@components/app/split-layout/pane-activity';
import { type Accessor, createSignal } from 'solid-js';

/**
 * Milliseconds until a ring stops, clamped to its full duration. Wall-clock
 * time keeps the bar aligned with dismissal after a background tab resumes.
 */
export function createRingCountdown(
  expiresAt: Accessor<string>,
  durationMs: number
) {
  const [now, setNow] = createSignal(Date.now());
  createLiveInterval(() => setNow(Date.now()), 100);

  return () =>
    Math.max(0, Math.min(durationMs, Date.parse(expiresAt()) - now()));
}
