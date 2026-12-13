import { fireAndForget } from '@core/util/fireAndForget';
import PlusIcon from '@icon/system/regular/plus.svg';
import { Button } from '@ui/components/Button';
import { createSignal, Show } from 'solid-js';
import {
  type CreateDatabaseColumn,
  columnSchemaMessage,
} from '../core/column-schema';

/** Shared add-column control; the host owns schema persistence. */
export function AddColumnButton(props: {
  create: CreateDatabaseColumn;
  label?: string;
  /** A plus with the label in its tooltip, for a compact table's narrow slot. */
  iconOnly?: boolean;
  onCreated?: (columnId: string) => boolean;
}) {
  const [pending, setPending] = createSignal(false);
  const [error, setError] = createSignal('');
  async function add() {
    if (pending()) return;
    setPending(true);
    setError('');
    let announced = false;
    const created = await props.create((id) => {
      announced = true;
      props.onCreated?.(id);
    });
    setPending(false);
    created.match(
      (id) => {
        if (!announced) props.onCreated?.(id);
      },
      (error) => setError(columnSchemaMessage(error))
    );
  }
  return (
    <div class="relative">
      <Show
        when={props.iconOnly}
        fallback={
          <Button
            variant="ghost"
            size="sm"
            disabled={pending()}
            aria-label={props.label ?? 'Add column'}
            onClick={() => fireAndForget(add(), 'database')}
          >
            <PlusIcon class="size-3.5" />
            {props.label ?? 'Add column'}
          </Button>
        }
      >
        <Button
          variant="ghost"
          size="icon-sm"
          disabled={pending()}
          aria-label={props.label ?? 'Add column'}
          tooltip={props.label ?? 'Add column'}
          onClick={() => fireAndForget(add(), 'database')}
        >
          <PlusIcon class="size-3.5" />
        </Button>
      </Show>
      <Show when={error()}>
        <span
          role="alert"
          class="absolute top-full right-0 z-2 w-52 rounded-md border border-edge-muted bg-panel p-2 text-xs text-failure-ink shadow-md"
        >
          {error()}
        </span>
      </Show>
    </div>
  );
}
