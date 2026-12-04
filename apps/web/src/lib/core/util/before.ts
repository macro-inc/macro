import { type Accessor, createEffect, createSignal, onCleanup } from 'solid-js';

/**
 * Whether now is before `instant` (RFC 3339), flipping to false when it
 * passes, with one timer per instant. No instant, or one that doesn't
 * parse, is never.
 */
export function createBefore(
  instant: Accessor<string | null | undefined>
): Accessor<boolean> {
  const [now, setNow] = createSignal(Date.now());
  const end = () => {
    const given = instant();
    if (!given) return undefined;
    const parsed = Date.parse(given);
    return Number.isNaN(parsed) ? undefined : parsed;
  };
  // The clock is the external system: one timer, set for the instant.
  createEffect(() => {
    const at = end();
    setNow(Date.now());
    if (at === undefined || at <= Date.now()) return;
    const timer = setTimeout(() => setNow(Date.now()), at - Date.now());
    onCleanup(() => clearTimeout(timer));
  });
  return () => {
    const at = end();
    return at !== undefined && now() < at;
  };
}
