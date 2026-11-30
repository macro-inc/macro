import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { certificateSheet } from '../../components/certificate-sheet';
import { formatDayWithYear } from '../../components/format';
import type { ContractsContext } from '../../context/contracts-context';
import { buildCertificate } from '../../core/certificate';
import type { Packet } from '../../core/packet';

/**
 * Save a packet as one PDF: its documents as signed so far, with the
 * Certificate of Completion as the last pages. `packet` must be whole: the
 * PDF prints every signature it carries.
 */
export async function downloadPacketPdf(
  host: Pick<ContractsContext, 'executedPdf' | 'saveFile'>,
  packet: Packet
): Promise<void> {
  const pdf = await host.executedPdf({
    packet,
    sheet: certificateSheet(buildCertificate(packet)),
    formatDate: formatDayWithYear,
  });
  if (pdf.isErr()) {
    toast.failure(t('contracts.pdfFailed'));
    return;
  }
  // A file name cannot hold path separators or the characters Windows
  // reserves; the title is otherwise kept as written.
  const name = `${packet.title.replace(/[\\/:*?"<>|]+/g, '-').trim()}.pdf`;
  if (await host.saveFile(pdf.value, name)) {
    toast.success(t('contracts.pdfDownloaded'));
  }
}
