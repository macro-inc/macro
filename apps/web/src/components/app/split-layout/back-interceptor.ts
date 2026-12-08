import { createSignal, onCleanup } from 'solid-js';

/** Returns true to consume the back press instead of navigating. */
type SplitBackInterceptor = () => boolean;

const [claims, setClaims] = createSignal<readonly SplitBackInterceptor[]>([]);

export const splitBackInterceptor = () => claims().at(-1) ?? null;
const interceptor = splitBackInterceptor;

/**
 * Lets the active view intercept the split header's back button (e.g. the
 * mobile composer confirming a draft before leaving). The latest claim decides;
 * when its owner is disposed, Back returns to the claim before it (a comment
 * thread opened over the Discussion sheet, then closed).
 */
export function useSplitBackInterceptor(fn: SplitBackInterceptor) {
  setClaims((current) => [...current, fn]);
  onCleanup(() =>
    setClaims((current) => current.filter((claim) => claim !== fn))
  );
}

/**
 * Resolves one committed Back press — the split header's button or Android's
 * system Back — so both route through the active view's interceptor instead of
 * navigating straight away. Returns false when nothing consumed the press,
 * which leaves Android's Back to the system.
 */
export function runSplitBack(navigation: {
  canGoBack: () => boolean;
  goBack: () => void;
}): boolean {
  if (!navigation.canGoBack()) return false;
  if (interceptor()?.()) return true;
  navigation.goBack();
  return true;
}
