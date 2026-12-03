import { formatLocale, t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { toast } from '@core/component/Toast/Toast';
import { isMobile } from '@core/mobile/isMobile';
import ArrowSquareOutIcon from '@icon/system/regular/arrow-square-out.svg';
import {
  crmAccessAllowed,
  crmAccessAuthority,
} from '@service-storage/crm-access-authority';
import { createEffect, on, Show } from 'solid-js';
import { match } from 'ts-pattern';
import { CrmProvider } from './context/crm-context';
import {
  type MergeRecord,
  type MergeRecordType,
  mergeName,
} from './core/merge';
import { createAppCrmContext } from './crm-adapter';
import { recordMerge } from './crm-merge';
import { MergeDialog } from './views/merge-dialog';

function mergedNotice(
  recordType: MergeRecordType,
  survivor: MergeRecord,
  merged: MergeRecord[]
) {
  const names = new Intl.ListFormat(formatLocale(), {
    style: 'long',
    type: 'conjunction',
  }).format(merged.map(mergeName));
  const detail = { count: merged.length, names, name: mergeName(survivor) };
  return match(recordType)
    .with('company', () => ({
      title: t('crm.mergeDone'),
      subtext: t('crm.mergeDoneDetail', detail),
    }))
    .with('contact', () => ({
      title: t('crm.mergePeopleDone'),
      subtext: t('crm.mergePeopleDoneDetail', detail),
    }))
    .exhaustive();
}

/** The app's one merge dialog, opened by `openMerge`. */
export function CrmMergeModal() {
  const { openWithSplit } = useSplitLayout();
  createEffect(
    on(crmAccessAllowed, (allowed) => {
      if (!allowed) recordMerge.close();
    })
  );
  return (
    <CrmProvider value={createAppCrmContext()}>
      <Show when={recordMerge.request()} keyed>
        {(request) => {
          // A merge closed while it waits for the connection is done for the
          // person: its selection clears then, not again when the answer comes,
          // when they may have selected something else.
          let settled = false;
          const settle = () => {
            if (settled) return;
            settled = true;
            request.onMerged?.();
          };
          // An answer can come after the dialog closed and the person lost
          // CRM access or signed in to another account on the same page; it
          // names records only to the account that started the merge.
          const account = crmAccessAuthority.account();
          const mayName = () =>
            crmAccessAllowed() && crmAccessAuthority.account() === account;
          return (
            <MergeDialog
              open={recordMerge.open()}
              onOpenChange={(open) => {
                if (!open) recordMerge.close();
              }}
              recordType={request.recordType}
              records={request.records}
              onClosedWhileHeld={settle}
              returnFocus={request.returnFocus}
              onClosedMergeFailed={(message) => {
                if (mayName()) toast.failure(message);
              }}
              onMerged={({ survivor, merged }) => {
                settle();
                if (!mayName()) return;
                const { title, subtext } = mergedNotice(
                  request.recordType,
                  survivor,
                  merged
                );
                const notice = toast.success(title, {
                  subtext,
                  duration: isMobile() ? undefined : 8000,
                  dismissStyle: 'icon',
                  actions: [
                    {
                      label: t('crm.mergeOpen'),
                      icon: ArrowSquareOutIcon,
                      trailingIcon: true,
                      onClick: () => {
                        if (notice !== undefined) toast.dismiss(notice);
                        openWithSplit({
                          type: request.recordType,
                          id: survivor.id,
                        });
                      },
                    },
                  ],
                });
              }}
            />
          );
        }}
      </Show>
    </CrmProvider>
  );
}
