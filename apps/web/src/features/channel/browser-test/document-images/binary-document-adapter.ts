// Stands in for `@queries/storage/binary-document` in the image-document
// fixture. A document's signed URL is `/signed/<id>`, which the test serves
// and can hold back, as storage's CloudFront URLs arrive after the message.
// With `?holdUrls`, the URLs themselves wait for `window.releaseUrls()`, as
// they do while storage signs them.
import { type Accessor, createSignal } from 'solid-js';

export * from '../../../../lib/queries/storage/binary-document';

declare global {
  interface Window {
    releaseUrls?: () => void;
  }
}

const [urlsReady, setUrlsReady] = createSignal(
  !new URLSearchParams(location.search).has('holdUrls')
);
window.releaseUrls = () => setUrlsReady(true);

export async function fetchBinaryDocumentBlob(): Promise<Blob | undefined> {
  return undefined;
}

export function useBinaryDocumentQuery(documentId: Accessor<string>) {
  return {
    get isSuccess() {
      return documentId() !== '' && urlsReady();
    },
    get isError() {
      return false;
    },
    get data() {
      return `/signed/${documentId()}`;
    },
    refetch: async () => undefined,
  };
}
