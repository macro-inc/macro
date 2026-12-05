import { t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { isMobile } from '@core/mobile/isMobile';
import DotsThree from '@icon/system/regular/dots-three.svg';
import { Button } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { type CardAction, CardActionsRow } from '../../components/kit/actions';

/**
 * A card's actions on touch. A phone keeps one row: the main action, and a
 * More button whose sheet holds the rest. A tablet has room for the row.
 */
export function MobileCardActions(props: {
  actions: readonly CardAction[];
  /** Names the sheet: the card's title. */
  title: string;
}) {
  const [open, setOpen] = createSignal(false);
  const main = () => props.actions[0];
  const rest = () => props.actions.slice(1);
  const select = (action: CardAction) => {
    setOpen(false);
    action.onSelect();
  };

  return (
    <Show
      when={isMobile() && rest().length > 0 && main()}
      fallback={<CardActionsRow actions={props.actions} />}
    >
      {(first) => (
        <div class="flex items-center gap-2 px-3 pb-3">
          <Button
            size="sm"
            variant="secondary"
            class="flex-1"
            disabled={first().disabled}
            data-card-action={first().id}
            onClick={() => first().onSelect()}
          >
            {first().label}
          </Button>
          <Button
            size="icon-sm"
            variant="ghost"
            aria-label={t('agentCards.moreActions')}
            aria-expanded={open()}
            data-card-action="more"
            onClick={() => setOpen(true)}
          >
            <DotsThree class="size-6" aria-hidden="true" />
          </Button>
          <MobileDrawer side="bottom" open={open()} onOpenChange={setOpen}>
            <MobileDrawer.Portal>
              <MobileDrawer.Overlay />
              <MobileDrawer.Content aria-label={props.title} maxHeight={60}>
                <MobileDrawer.Handle />
                <MobileDrawer.ScrollBody>
                  <MobileDrawer.Section>
                    <For each={rest()}>
                      {(action) => (
                        <MobileDrawer.Item
                          disabled={action.disabled}
                          data-card-action={action.id}
                          onClick={() => select(action)}
                        >
                          {action.label}
                        </MobileDrawer.Item>
                      )}
                    </For>
                  </MobileDrawer.Section>
                </MobileDrawer.ScrollBody>
              </MobileDrawer.Content>
            </MobileDrawer.Portal>
          </MobileDrawer>
        </div>
      )}
    </Show>
  );
}
