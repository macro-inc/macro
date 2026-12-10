import { t } from '@app/lib/i18n';
import { HeaderActionButton } from '@components/app/HeaderActionButton';
import { CrmRecordIcon } from '@core/component/CrmRecordIcon';
import { ForwardToChannel } from '@core/component/ForwardToChannel';
import {
  ShareCard,
  ShareDialogFrame,
  ShareDialogTitle,
} from '@core/component/TopBar/ShareDialogFrame';
import { createControlledOpenSignal } from '@core/util/createControlledOpenSignal';
import IconShared from '@icon/share.svg';
import { onCleanup, Show } from 'solid-js';
import type { CrmShareRecord } from './context/crm-context';

/**
 * The Share dialog's lower card: who already has the record, and that a send
 * attaches it without changing that.
 */
export function ShareAccessNote(props: { kind: CrmShareRecord['type'] }) {
  return (
    <ShareCard>
      <div class="flex flex-col gap-1 px-4 py-3 text-xs text-ink-muted">
        <div class="flex flex-wrap items-center gap-x-2 text-sm text-ink">
          <span class="font-medium">{t('crmRecord.sharedWith')}</span>
          <span class="text-ink-muted">{t('crmRecord.sharedWithTeam')}</span>
        </div>
        <p class="m-0">
          {props.kind === 'company'
            ? t('crmRecord.shareSendsCompany')
            : t('crmRecord.shareSendsContact')}
        </p>
      </div>
    </ShareCard>
  );
}

/**
 * A record's Share button: sends the company or person to a channel or a
 * direct message, with an optional note, as other entities' Share does.
 */
export function ShareCrmRecord(props: { record: CrmShareRecord }) {
  const [open, setOpen] = createControlledOpenSignal(false, {
    id: 'crm-share',
  });
  onCleanup(() => {
    if (open()) setOpen(false, false);
  });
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
                  <CrmRecordIcon
                    recordId={props.record.id}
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
          <ShareAccessNote kind={props.record.type} />
        </ShareDialogFrame>
      </Show>
    </>
  );
}
