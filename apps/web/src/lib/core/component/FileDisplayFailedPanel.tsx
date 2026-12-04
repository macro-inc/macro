import { Button } from '@ui';

/** A file whose viewer couldn't show it, with one way to try again. */
export function FileDisplayFailedPanel(props: {
  label: string;
  onRetry?: () => void;
}) {
  return (
    <div class="grid size-full place-items-center text-ink-muted">
      <div
        class="flex max-w-xl flex-col items-center gap-3 px-6 text-center"
        role="alert"
      >
        <span>This {props.label} couldn’t be displayed.</span>
        <Button variant="secondary" size="sm" onClick={props.onRetry}>
          Try again
        </Button>
      </div>
    </div>
  );
}
