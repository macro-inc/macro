import { t } from '@app/lib/i18n';
import DotsThreeIcon from '@icon/system/regular/dots-three.svg';
import { cn, Dropdown } from '@ui';
import { Index, Show } from 'solid-js';

/** Something the person can do with a suggestion, from its row's menu or its dialog. */
export type RowAction = {
  label: string;
  run(): void;
  /** Its button shows it is under way. */
  busy?: boolean;
  disabled?: boolean;
  /** It takes the suggestion away, so it is set apart. */
  destructive?: boolean;
};

/**
 * A suggestion's "…" menu: its actions in groups, split by lines. The chosen
 * action runs once the menu has closed and handed focus back to its trigger,
 * so focus the action moves (to the Undo that replaces the row's controls)
 * isn't taken back by the closing menu. Its items are kept by place, so a
 * feed read that rebuilds the actions keeps the one that has focus.
 */
export function SuggestionMenu(props: {
  title: string;
  groups: RowAction[][];
  size: 'icon-xs' | 'icon-sm';
  class?: string;
}) {
  let chosen: RowAction | undefined;
  const runChosen = () => {
    const action = chosen;
    chosen = undefined;
    action?.run();
  };

  return (
    <Dropdown placement="bottom-end">
      <Dropdown.Trigger
        variant="ghost"
        size={props.size}
        aria-label={t('suggestions.moreFor', { title: props.title })}
        tooltip={t('suggestions.moreActions')}
        class={props.class}
        data-suggestion-menu
      >
        <DotsThreeIcon class="size-4" />
      </Dropdown.Trigger>
      <Dropdown.Content
        class="max-w-[min(22rem,calc(100vw-1rem))] min-w-48"
        onCloseAutoFocus={runChosen}
      >
        <Dropdown.Group>
          <Index each={props.groups}>
            {(group, index) => (
              <>
                <Show when={index > 0}>
                  <Dropdown.Separator class="my-1.5 h-px border-0 bg-edge-muted" />
                </Show>
                <Index each={group()}>
                  {(action) => (
                    <Dropdown.Item
                      disabled={action().disabled || action().busy}
                      onSelect={() => {
                        chosen = action();
                      }}
                    >
                      <Dropdown.ItemLabel
                        class={cn(
                          'min-w-0 flex-1 truncate',
                          action().destructive && 'text-failure-ink'
                        )}
                      >
                        {action().label}
                      </Dropdown.ItemLabel>
                    </Dropdown.Item>
                  )}
                </Index>
              </>
            )}
          </Index>
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}
