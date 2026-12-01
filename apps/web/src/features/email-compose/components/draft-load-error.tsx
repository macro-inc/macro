import { Button } from '@ui';

/** A saved draft that could not be read, in the look of the composer's draft sync banner. */
export function DraftLoadError(props: { onRetry: () => void }) {
  return (
    <div role="alert" class="flex flex-wrap items-center gap-2 p-3 text-sm">
      <p class="min-w-0 flex-1">Unable to load this draft</p>
      <Button size="sm" variant="secondary" onClick={props.onRetry}>
        Retry
      </Button>
    </div>
  );
}
