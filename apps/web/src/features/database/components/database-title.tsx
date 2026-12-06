import { createSignal, onCleanup, onMount, Show } from 'solid-js';
import { InlineTitleEditor } from '../../../lib/core/component/InlineTitleEditor';

/** The split header's database name, edited in place by editors. */
export function DatabaseTitle(props: {
  name: string;
  canEdit: boolean;
  compact?: boolean;
  onEditReady?: (edit: (() => void) | undefined) => void;
  onRename: (name: string) => void;
}) {
  const [editing, setEditing] = createSignal(false);
  const startEditing = () => {
    if (props.canEdit) setEditing(true);
  };
  onMount(() => props.onEditReady?.(startEditing));
  onCleanup(() => props.onEditReady?.(undefined));
  return (
    <Show
      when={props.canEdit && editing()}
      fallback={
        <span
          class="inline-block truncate font-semibold"
          classList={{
            'text-sm': !props.compact,
            'text-[15px] leading-5 focus-visible:outline': props.compact,
          }}
          tabIndex={props.compact && props.canEdit ? 0 : undefined}
          role={props.compact && props.canEdit ? 'button' : undefined}
          onKeyDown={(event) => {
            if (!props.compact || !props.canEdit) return;
            if (event.key !== 'Enter' && event.key !== ' ') return;
            event.preventDefault();
            startEditing();
          }}
          onDblClick={(event) => {
            event.preventDefault();
            event.stopPropagation();
            startEditing();
          }}
        >
          {props.name}
        </span>
      }
    >
      <span
        class="flex min-w-0"
        onClick={(event) => event.stopPropagation()}
        onDblClick={(event) => event.stopPropagation()}
      >
        <InlineTitleEditor
          value={props.name}
          placeholder="Untitled database"
          ariaLabel="Database name"
          class={props.compact ? 'text-[15px] leading-5' : 'text-sm'}
          autofocus
          onExit={() => setEditing(false)}
          onRename={props.onRename}
        />
      </span>
    </Show>
  );
}
