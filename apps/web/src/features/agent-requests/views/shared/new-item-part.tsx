import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button } from '@ui';
import { Show } from 'solid-js';
import { ItemForm } from '../../../passwords/components/item-form';
import { useAgentRequestsContext } from '../../context/agent-requests-context';
import type { CredentialRequestEvent } from '../../core/request';
import { createNewItem } from '../../primitives/new-item';
import type { RequestCard } from '../../primitives/request-card';

/**
 * The vault's own item form for a new item that answers the request,
 * prefilled with its kind and site, and its Save and Cancel. The typed values
 * go to the vault and nowhere else; `onDone` closes the sheet once the
 * request is answered.
 */
export function NewItemPart(props: {
  request: CredentialRequestEvent;
  card: RequestCard;
  onDone: () => void;
  onCancel: () => void;
}) {
  const context = useAgentRequestsContext();
  const item = createNewItem(context, props.request, props.card.answer);
  async function save() {
    const outcome = await item.save();
    if (outcome === 'shared' || outcome === 'sent_for_review') props.onDone();
  }
  return (
    <form
      class="flex min-h-0 flex-1 flex-col"
      onSubmit={(event) => {
        event.preventDefault();
        fireAndForget(save(), 'agent-request-new-item');
      }}
    >
      {/* The fields scroll; Save and Cancel stay pinned under them. */}
      <div class="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-4 py-3">
        <p class="text-xs text-ink-muted">{t('agentRequests.newItemHint')}</p>
        <ItemForm
          idPrefix={`agent-request-${props.request.requestId}`}
          draft={item.draft()}
          totpKey={item.totpKey()}
          hasTotp={false}
          validation={item.validation()}
          folders={[]}
          isNew
          onChange={item.update}
          onTotpKey={item.updateTotpKey}
        />
        <Show when={item.failed()}>
          <p role="alert" class="text-xs text-failure-ink">
            {t('agentRequests.saveFailed')}
          </p>
        </Show>
      </div>
      <div
        data-new-item-footer
        class="flex shrink-0 items-center justify-end gap-2 border-t border-edge-muted px-4 py-3"
      >
        <Button
          type="button"
          size="sm"
          variant="ghost"
          onClick={props.onCancel}
        >
          {t('agentRequests.cancel')}
        </Button>
        <Button
          type="submit"
          size="sm"
          variant="primary"
          disabled={item.busy()}
        >
          {t('agentRequests.saveAndShare')}
        </Button>
      </div>
    </form>
  );
}
