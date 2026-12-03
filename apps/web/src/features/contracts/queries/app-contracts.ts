import { getWebOrigin } from '@core/util/webOrigin';
import { queryClient } from '@queries/client';
import { storageServiceClient } from '@service-storage/client';
import type { Accessor } from 'solid-js';
import type {
  ContractsData,
  SigningData,
  Viewer,
} from '../context/contracts-context';
import { buildExecutedPdf } from './executed-pdf';
import { openPdfDocument } from './pdf-document';
import { createServerContracts } from './server-contracts';
import { createServerSigning } from './server-signing';

/**
 * The signed-in account's contracts, kept by the contracts service and read
 * through the app's query client. Create it under a Solid owner.
 */
export function createAppContracts(viewer: Accessor<Viewer>): ContractsData {
  return createServerContracts(
    {
      client: storageServiceClient.contracts,
      queryClient,
      openPdf: openPdfDocument,
      buildExecutedPdf,
      clock: () => new Date().toISOString(),
      // The secret is the fragment, which reaches no server and no log.
      signingUrl: (token) => `${getWebOrigin()}/app/sign#${token}`,
    },
    viewer
  );
}

/**
 * What one signing link opens. `link` is the secret the link ends in; no
 * account is involved. Create it under a Solid owner.
 */
export function createAppSigning(link: string): SigningData {
  return createServerSigning(
    {
      client: storageServiceClient.contractSigning,
      queryClient,
      openPdf: openPdfDocument,
      buildExecutedPdf,
    },
    link
  );
}
