import { fetchBinaryDocumentData } from '@app/lib/queries/storage/binary-document';
import { storageServiceClient } from '@service-storage/client';
import { fetchBinary } from '@service-storage/util/fetchBinary';
import { err, ok, type Result } from 'neverthrow';

/** Why a Drive document could not be handed over as a PDF file. */
export type DriveFileError = 'not_pdf' | 'unavailable';

/** A Drive document as a PDF, and the format it was converted from, if any. */
export type DrivePdf = { file: File; convertedFrom?: 'docx' };

const PDF_MAGIC = '%PDF-';

/** Whether bytes start as a PDF does. */
function looksLikePdf(bytes: ArrayBuffer): boolean {
  const header = new TextDecoder().decode(bytes.slice(0, PDF_MAGIC.length));
  return header === PDF_MAGIC;
}

/**
 * A Drive document as a PDF file named after it. A PDF is taken as it is. A
 * Word document is taken as the PDF Drive converted it to when it was
 * uploaded: its location is that PDF's, and it is unavailable until the
 * conversion exists. The document's type is read first, so a note or a
 * spreadsheet is refused at once instead of waiting for a file location it
 * will never have.
 */
export async function fetchDrivePdf(
  documentId: string
): Promise<Result<DrivePdf, DriveFileError>> {
  const metadata = await storageServiceClient.getDocumentMetadata({
    documentId,
  });
  if (metadata.isErr()) return err('unavailable');
  const { documentName, fileType } = metadata.value.documentMetadata;
  if (fileType !== 'pdf' && fileType !== 'docx') return err('not_pdf');

  const location = await fetchBinaryDocumentData(documentId);
  if (location.isErr()) return err('unavailable');
  const bytes = await fetchBinary(location.value.blobUrl, 'arraybuffer');
  if (bytes.isErr()) return err('unavailable');

  const file = new File([bytes.value], `${documentName}.pdf`);
  if (fileType === 'pdf') return ok({ file });

  // Without a finished conversion the location answers with something else.
  if (!looksLikePdf(bytes.value)) return err('unavailable');
  return ok({ file, convertedFrom: 'docx' });
}
