import { t } from '@app/lib/i18n';
import { HeaderActionButton } from '@components/app/HeaderActionButton';
import { EntityIcon } from '@core/component/EntityIcon';
import { ForwardToChannel } from '@core/component/ForwardToChannel';
import {
  ShareCard,
  ShareDialogFrame,
  ShareDialogTitle,
} from '@core/component/TopBar/ShareDialogFrame';
import IconShared from '@icon/share.svg';
import { createSignal, Show } from 'solid-js';
import type { CrmShareRecord } from './context/crm-context';

/**
 * A record's Share button: sends the company or person to a channel or a
 * direct message, with an optional note, as other entities' Share does.
 */
export function ShareCrmRecord(props: { record: CrmShareRecord }) {
  const [open, setOpen] = createSignal(false);
  const iconType = () =>
    props.record.type === 'company' ? 'crm_company' : 'crm_contact';
  return (
    <>
      <HeaderActionButton
        grouped
        label={t('crmRecord.share')}
        tooltip={t('crmRecord.shareTooltip')}
        icon={
          <IconShared class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
        }
        onClick={() => setOpen(true)}
      />
      <Show when={open()}>
        <ShareDialogFrame open={open()} onOpenChange={setOpen}>
          <ShareCard
            header={
              <ShareDialogTitle
                icon={
                  <EntityIcon
                    targetType={iconType()}
                    size="sm"
                    class="shrink-0"
                  />
                }
                name={props.record.name}
              />
            }
          >
            <ForwardToChannel
              name={props.record.name}
              blockId={props.record.id}
              blockName={props.record.type}
              onSubmit={() => setOpen(false)}
              onCancel={() => setOpen(false)}
            />
          </ShareCard>
        </ShareDialogFrame>
      </Show>
    </>
  );
}
