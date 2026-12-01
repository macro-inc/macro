import { openChatWithInput } from '@app/features/chat/ChatWithAgentButton';
import {
  appConnectorKey,
  connectConnector,
  useImportEligibility,
} from '@queries/connectors';
import type { JSX } from 'solid-js';
import { ConnectorImportProvider } from './context/connector-import-context';
import type { ConnectorImportContext } from './context/contracts';
import type { ImportCategoryConfig } from './core/providers';
import {
  ConnectorImportDialog,
  type ImportAlternative,
} from './views/import-dialog';

const PRODUCTION_CONTEXT: ConnectorImportContext = {
  // One answer per provider: the server's, read for exactly the offered
  // apps, and kept current by every connection write (see
  // useImportEligibility). It refetches on focus, so returning from a consent
  // tab shows the result.
  createConnections: (offered) => useImportEligibility(offered),
  connect: async (app, container) =>
    await connectConnector({ key: appConnectorKey(app.appSlug), container }),
  startAgentImport: (handoff) =>
    openChatWithInput(handoff.input, { instructions: handoff.instructions }),
};

/**
 * The import dialog wired to production: the user's connectors, and the
 * agent chat that runs each import. Loaded on demand by the sidebar card, so
 * the card itself renders with its view.
 */
export function ConnectorImportDialogHost(props: {
  config: ImportCategoryConfig;
  open: boolean;
  onOpenChange(open: boolean): void;
  opener?: HTMLElement;
  alternatives?: readonly ImportAlternative[];
}): JSX.Element {
  return (
    <ConnectorImportProvider context={PRODUCTION_CONTEXT}>
      <ConnectorImportDialog
        config={props.config}
        open={props.open}
        onOpenChange={props.onOpenChange}
        opener={props.opener}
        alternatives={props.alternatives}
      />
    </ConnectorImportProvider>
  );
}
