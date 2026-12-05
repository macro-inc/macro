import { Skeleton } from '@ui/components/Skeleton';

/**
 * A view's frame while its code or data loads, visible immediately even when
 * the surrounding mobile chrome is hidden.
 * @deprecated Use `Skeleton.Pane` from `@ui`.
 */
export function ContentLoading() {
  return <Skeleton.Pane label="Loading" delay={0} />;
}
