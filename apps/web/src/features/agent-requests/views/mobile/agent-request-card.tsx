import { t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { fireAndForget } from '@core/util/fireAndForget';
import MoreIcon from '@icon/system/regular/dots-three.svg';
import { Button } from '@ui';
import { createSignal, type ParentProps, Show } from 'solid-js';
import { RequestCard } from '../../components/request-card';
import { useAgentRequestsContext } from '../../context/agent-requests-context';
import type { CredentialRequestEvent } from '../../core/request';
import { createRequestCard } from '../../primitives/request-card';
import { NewItemPart } from '../shared/new-item-part';
import { VaultPickerPart } from '../shared/vault-picker-part';

type Sheet = 'more' | 'picker' | 'new';

/** A sheet that takes the whole screen, for the picker and the form. */
function FullSheet(
  props: ParentProps<{ open: boolean; title: string; onClose: () => void }>
) {
  return (
    <MobileDrawer
      side="bottom"
      open={props.open}
      onOpenChange={(open) => !open && props.onClose()}
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Overlay />
        <MobileDrawer.Content targetHeight={100} aria-label={props.title}>
          <MobileDrawer.Handle />
          <MobileDrawer.Title class="px-4 pt-2 pb-3 text-lg font-semibold">
            {props.title}
          </MobileDrawer.Title>
          <MobileDrawer.ScrollBody>
            <Show when={props.open}>{props.children}</Show>
          </MobileDrawer.ScrollBody>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}

/**
 * An agent's request on touch: the card spans the width with one main answer,
 * the others in a sheet, and the vault picker and new-item form take the
 * whole screen.
 */
export function MobileAgentRequestCard(props: {
  eventId: string;
  request: CredentialRequestEvent;
}) {
  const context = useAgentRequestsContext();
  const card = createRequestCard(context, () => props.request);
  const [sheet, setSheet] = createSignal<Sheet>();
  const close = () => setSheet(undefined);
  return (
    <div
      class="py-1.5 pl-(--message-padding-x) pr-2"
      data-system-activity={props.eventId}
      data-agent-request={props.request.requestId}
    >
      <RequestCard
        request={props.request}
        agentName={card.agentName()}
        face={context.agentFace(props.request.agentUserId)}
        state={card.state()}
        waitingFor={card.waitingFor()}
        itemName={card.itemName()}
        answeredByName={card.answeredByName()}
        actions={
          <>
            <Button
              size="sm"
              variant="primary"
              class="min-w-0 flex-1"
              disabled={card.busy()}
              onClick={() => setSheet('picker')}
            >
              {t('agentRequests.chooseFromVault')}
            </Button>
            <Button
              size="icon-sm"
              variant="secondary"
              aria-label={t('agentRequests.moreActions')}
              disabled={card.busy()}
              onClick={() => setSheet('more')}
            >
              <MoreIcon class="size-4" />
            </Button>
          </>
        }
      />
      <MobileDrawer
        side="bottom"
        open={sheet() === 'more'}
        onOpenChange={(open) => !open && close()}
      >
        <MobileDrawer.Portal>
          <MobileDrawer.Overlay />
          <MobileDrawer.Content aria-label={t('agentRequests.moreActions')}>
            <MobileDrawer.Handle />
            <MobileDrawer.ScrollBody>
              <MobileDrawer.Section class="flex flex-col">
                <MobileDrawer.Item onClick={() => setSheet('new')}>
                  {t('agentRequests.addNew')}
                </MobileDrawer.Item>
                <MobileDrawer.Item
                  onClick={() => {
                    close();
                    fireAndForget(card.decline(), 'agent-request-decline');
                  }}
                >
                  {t('agentRequests.decline')}
                </MobileDrawer.Item>
              </MobileDrawer.Section>
            </MobileDrawer.ScrollBody>
          </MobileDrawer.Content>
        </MobileDrawer.Portal>
      </MobileDrawer>
      <FullSheet
        open={sheet() === 'picker'}
        title={t('agentRequests.pickerTitle')}
        onClose={close}
      >
        <VaultPickerPart
          request={props.request}
          card={card}
          onDone={close}
          onAddNew={() => setSheet('new')}
        />
      </FullSheet>
      <FullSheet
        open={sheet() === 'new'}
        title={t('agentRequests.newItemTitle')}
        onClose={close}
      >
        <div class="flex min-h-0 flex-1 flex-col pb-(--safe-bottom,0px)">
          <NewItemPart
            request={props.request}
            card={card}
            onDone={close}
            onCancel={close}
          />
        </div>
      </FullSheet>
    </div>
  );
}
