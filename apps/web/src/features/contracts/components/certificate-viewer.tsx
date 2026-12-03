import { t } from '@app/lib/i18n';
import CheckIcon from '@icon/system/regular/check.svg';
import WarningIcon from '@icon/system/regular/warning.svg';
import { Dialog } from '@ui';
import { Match, Switch } from 'solid-js';
import { buildCertificate } from '../core/certificate';
import type { Packet } from '../core/packet';
import { CertificatePage } from './certificate-page';

/**
 * A packet's Certificate of Completion in a dialog, as the page appended to
 * the downloaded PDF. `packet` must be whole: the page draws each signature.
 */
export function CertificateViewer(props: {
  packet: Packet;
  /**
   * Whether the audit log's hash chain holds. Left out where it was not
   * checked, and then nothing is said about it.
   */
  intact?: boolean;
  onClose: () => void;
}) {
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && props.onClose()}
      position="center"
      class="flex max-h-[92dvh] w-[calc(816px+2.5rem)] max-w-[calc(100vw-2rem)] flex-col"
      visibleScrim
    >
      <div class="flex shrink-0 items-center gap-3 px-5 pt-4 pb-3">
        <Dialog.Title class="min-w-0 flex-1 truncate text-sm font-medium">
          {t('contracts.auditCertificate')}
        </Dialog.Title>
        <Dialog.CloseButton />
      </div>
      <div class="flex min-h-6 shrink-0 items-center gap-2 px-5 pb-3 text-sm">
        <Switch>
          <Match when={props.intact === true}>
            <CheckIcon class="size-4 shrink-0 text-success" />
            <span role="status" class="text-ink-muted">
              {t('contracts.logVerified')}
            </span>
          </Match>
          <Match when={props.intact === false}>
            <WarningIcon class="size-4 shrink-0 text-failure" />
            <span role="alert" class="text-failure-ink">
              {t('contracts.logBroken')}
            </span>
          </Match>
        </Switch>
      </div>
      <div class="min-h-0 flex-1 overflow-auto px-5 pb-5">
        <div class="mx-auto w-fit max-w-full overflow-x-auto rounded-xl">
          <CertificatePage certificate={buildCertificate(props.packet)} />
        </div>
      </div>
    </Dialog>
  );
}
