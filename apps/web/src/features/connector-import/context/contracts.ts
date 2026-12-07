import type { Accessor } from 'solid-js';
import type { AgentImportHandoff } from '../core/agent-handoff';

/** `closed` means the user left the flow; nothing was connected. */
export type ConnectOutcome = 'connected' | 'closed';

/** The user's connected apps; `ready` is false until the answer is known. */
type ConnectionsSource = {
  connected: Accessor<ReadonlySet<string>>;
  /** Connected apps whose connection provides what Macro's import reads. */
  importable: Accessor<ReadonlySet<string>>;
  /**
   * Connected apps whose connection lacks the API the import reads, which
   * connecting again for the import adds.
   */
  importConnectable: Accessor<ReadonlySet<string>>;
  ready: Accessor<boolean>;
};

export type ConnectorImportContext = {
  /** Called inside an open dialog so its queries live only that long. */
  createConnections(): ConnectionsSource;
  /** Connect the app for its import, however the server says. */
  connect(app: { appSlug: string; name: string }): Promise<ConnectOutcome>;
  /** Hand the import to an agent chat in a split beside the current view. */
  startAgentImport(handoff: AgentImportHandoff): Promise<void>;
};
