import { Button } from '@ui';
import { For, Show } from 'solid-js';

/** One thing a card lets the viewer do. */
export type CardAction = {
  /** Stable across languages, for tests and analytics: `open`, `reply`. */
  id: string;
  label: string;
  onSelect: () => void;
  disabled?: boolean;
};

/**
 * A card's actions in one row: the first is the main action
 * (`secondary`), the rest are `ghost`, as on every card in the app.
 */
export function CardActionsRow(props: { actions: readonly CardAction[] }) {
  const main = () => props.actions[0];
  return (
    <Show when={main()}>
      {(first) => (
        <div class="flex flex-wrap items-center gap-2 px-3 pb-3">
          <Button
            size="sm"
            variant="secondary"
            disabled={first().disabled}
            data-card-action={first().id}
            onClick={() => first().onSelect()}
          >
            {first().label}
          </Button>
          <For each={props.actions.slice(1)}>
            {(action) => (
              <Button
                size="sm"
                variant="ghost"
                disabled={action.disabled}
                data-card-action={action.id}
                onClick={() => action.onSelect()}
              >
                {action.label}
              </Button>
            )}
          </For>
        </div>
      )}
    </Show>
  );
}
