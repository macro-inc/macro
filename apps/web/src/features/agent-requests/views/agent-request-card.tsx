import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import XIcon from '@icon/system/regular/x.svg';
import { Button, Dialog, Panel } from '@ui';
import { createSignal, type ParentProps, Show } from 'solid-js';
import { RequestCard } from '../components/request-card';
import { useAgentRequestsContext } from '../context/agent-requests-context';
import type { CredentialRequestEvent } from '../core/request';
import { createRequestCard } from '../primitives/request-card';
import { NewItemPart } from './shared/new-item-part';
import { VaultPickerPart } from './shared/vault-picker-part';

type Sheet = 'picker' | 'new';

function SheetFrame(
  props: ParentProps<{
    title: string;
    /** The content scrolls itself (a form with a pinned footer). */
    ownsScroll?: boolean;
  }>
) {
  return (
    <Panel
      depth={2}
      class="flex max-h-[min(40rem,calc(var(--dvh,1dvh)*100-6rem))] flex-col rounded-xl text-ink"
    >
      <Panel.Header class="gap-1 px-2">
        <Dialog.CloseButton
          as={Button}
          variant="ghost"
          size="icon-sm"
          aria-label={t('agentRequests.cancel')}
        >
          <XIcon class="pointer-events-none size-3.5 shrink-0" />
        </Dialog.CloseButton>
        <Dialog.Title
          as="span"
          class="m-0 min-w-0 truncate p-0 text-sm font-medium"
        >
          {props.title}
        </Dialog.Title>
      </Panel.Header>
      <Show
        when={props.ownsScroll}
        fallback={
          <Panel.Body scroll class="py-3 font-sans">
            {props.children}
          </Panel.Body>
        }
      >
        <div class="flex min-h-0 flex-1 flex-col font-sans">
          {props.children}
        </div>
      </Show>
    </Panel>
  );
}

/**
 * An agent's request on desktop: every answer inline on the card, the vault
 * picker and the new-item form in dialogs.
 */
export function AgentRequestCard(props: {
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
              disabled={card.busy()}
              onClick={() => setSheet('picker')}
            >
              {t('agentRequests.chooseFromVault')}
            </Button>
            <Button
              size="sm"
              variant="secondary"
              disabled={card.busy()}
              onClick={() => setSheet('new')}
            >
              {t('agentRequests.addNew')}
            </Button>
            <Button
              size="sm"
              variant="ghost"
              disabled={card.busy()}
              onClick={() =>
                fireAndForget(card.decline(), 'agent-request-decline')
              }
            >
              {t('agentRequests.decline')}
            </Button>
          </>
        }
      />
      <Dialog
        open={sheet() === 'picker'}
        onOpenChange={(open) => !open && close()}
        position="center"
        class="w-[30rem] max-w-[calc(100vw-2rem)]"
      >
        <SheetFrame title={t('agentRequests.pickerTitle')}>
          <VaultPickerPart
            request={props.request}
            card={card}
            onDone={close}
            onAddNew={() => setSheet('new')}
          />
        </SheetFrame>
      </Dialog>
      <Dialog
        open={sheet() === 'new'}
        onOpenChange={(open) => !open && close()}
        position="center"
        class="w-[30rem] max-w-[calc(100vw-2rem)]"
      >
        <SheetFrame title={t('agentRequests.newItemTitle')} ownsScroll>
          <NewItemPart
            request={props.request}
            card={card}
            onDone={close}
            onCancel={close}
          />
        </SheetFrame>
      </Dialog>
    </div>
  );
}
