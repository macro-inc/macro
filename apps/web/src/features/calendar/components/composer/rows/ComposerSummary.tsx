import { beginInteraction } from '@app/observability/flow';
import type { JSX } from 'solid-js';

export function ComposerSummary(props: {
  name: 'date' | 'guests' | 'calendar';
  title: JSX.Element;
  detail?: string;
  empty?: boolean;
  onOpen: () => void;
}) {
  return (
    <button
      type="button"
      class="flex w-full flex-col items-start rounded-lg py-1 pr-2.5 pl-3 text-left not-touch:hover:bg-ink/6 keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-muted"
      onClick={() => {
        const interaction = beginInteraction(
          `calendar.composer.${props.name}.open`
        );
        try {
          props.onOpen();
        } finally {
          interaction.end();
        }
      }}
    >
      <span
        class="min-h-5 min-w-0 max-w-full text-sm"
        classList={{ 'text-ink-extra-muted': props.empty }}
      >
        {props.title}
      </span>
      {props.detail && (
        <span class="text-xs text-ink-muted">{props.detail}</span>
      )}
    </button>
  );
}
