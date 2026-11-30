import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { confirmDialog } from '@ui';
import type { ContractsContext } from '../../context/contracts-context';
import type { Packet, Recipient } from '../../core/packet';
import { downloadPacketPdf } from './download-packet-pdf';
import { documentFailureText, failureText } from './failure-text';

/**
 * The things a sender can do to a packet, by name. Each view lists the ones
 * it offers; every action reports its own outcome.
 */
export function createPacketActions(context: ContractsContext) {
  return {
    /** Ask for a signer's link and put it on the clipboard. */
    async copySigningLink(packet: Packet, recipient: Recipient) {
      const link = await context.signingLink(packet.id, recipient.id);
      if (link.isErr()) {
        toast.failure(failureText(link.error, t('contracts.linkFailed')));
        return;
      }
      if (await context.copyText(link.value)) {
        toast.success(t('contracts.linkCopied', { name: recipient.name }));
      } else {
        toast.failure(t('contracts.linkCopyFailed'));
      }
    },

    /** Ask for the viewer's own signing link and open it. */
    async openSigning(packet: Packet, recipient: Recipient) {
      const link = await context.signingLink(packet.id, recipient.id);
      if (link.isErr()) {
        toast.failure(failureText(link.error, t('contracts.linkFailed')));
        return;
      }
      context.openUrl(link.value);
    },

    async remind(packet: Packet) {
      const result = await context.remind(packet.id);
      if (result.isErr()) {
        toast.failure(failureText(result.error));
        return;
      }
      toast.success(t('contracts.reminderSent'));
    },

    async voidPacket(packet: Packet) {
      const confirmed = await confirmDialog({
        title: t('contracts.voidTitle', { title: packet.title }),
        body: t('contracts.voidBody'),
        confirmLabel: t('contracts.void'),
        tone: 'danger',
      });
      if (!confirmed) return;

      const result = await context.voidPacket(packet.id, '');
      if (result.isErr()) toast.failure(failureText(result.error));
    },

    async markSignedOffline(packet: Packet) {
      const confirmed = await confirmDialog({
        title: t('contracts.offlineTitle', { title: packet.title }),
        body: t('contracts.offlineBody'),
        confirmLabel: t('contracts.markSignedOffline'),
      });
      if (!confirmed) return;

      const result = await context.markSignedOffline(packet.id);
      if (result.isErr()) toast.failure(failureText(result.error));
    },

    async deleteDraft(packet: Packet) {
      const confirmed = await confirmDialog({
        title: t('contracts.deleteDraftTitle', { title: packet.title }),
        body: t('contracts.deleteDraftBody'),
        confirmLabel: t('contracts.deleteDraft'),
        tone: 'danger',
      });
      if (!confirmed) return false;

      const result = await context.deleteDraft(packet.id);
      if (result.isErr()) {
        toast.failure(failureText(result.error));
        return false;
      }
      return true;
    },

    /**
     * Save the packet as one PDF: its documents as signed so far, with the
     * Certificate of Completion as the last pages.
     */
    async downloadPdf(packet: Packet) {
      // The PDF prints every signature, so the packet is loaded whole first.
      const whole = await context.loadPacket(packet.id);
      if (whole.isErr()) {
        toast.failure(t('contracts.pdfFailed'));
        return;
      }
      await downloadPacketPdf(context, whole.value);
    },

    /** Swap one document for a revised PDF and tell signers to start over. */
    async replaceDocument(packet: Packet, documentId: string, file: File) {
      const imported = await context.importDocument(file);
      if (imported.isErr()) {
        toast.failure(documentFailureText(imported.error, file.name));
        return;
      }

      const result = await context.replaceDocument(
        packet.id,
        documentId,
        imported.value
      );
      if (result.isErr()) {
        // The revision was stored for a change that did not happen.
        await context.discardDocument(imported.value.id);
        toast.failure(
          result.error.kind === 'signature_field_lost'
            ? t('contracts.replaceLosesSignature')
            : failureText(result.error)
        );
        return;
      }
      toast.success(t('contracts.documentReplaced'));
    },
  };
}
