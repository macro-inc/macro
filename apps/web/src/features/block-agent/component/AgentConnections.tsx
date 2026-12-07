import { toast } from '@core/component/Toast/Toast';
import { AppConnectionContext } from '@core/connectors/connection-context';
import { reportAgentSessionAppConnected } from '@queries/agent-session/app-connections';
import { appConnectorKey, connectConnector } from '@queries/connectors';
import { isSessionArchived } from '@service-agent-harness/session-archive';
import type { ParentProps } from 'solid-js';
import { useAgentSession } from '../context/AgentSessionContext';
import { createConnectorContinuation } from '../primitives/create-connector-continuation';

/** Authorization belongs to the session transcript, independently of its draft. */
export function AgentConnections(props: ParentProps) {
  const state = useAgentSession();
  const continuation = createConnectorContinuation({
    // Only the owner connects their own account, in a session that loaded.
    disabled: () =>
      !state.sessionId() ||
      state.pending() ||
      state.loadFailed() ||
      state.session()?.canEdit !== true ||
      state.session()?.ownerId !== state.userId() ||
      isSessionArchived(state.session()),
    // The agent is mid-turn or has queued work: connecting is fine, but the
    // turn that asked can't be continued in place.
    busy: () =>
      !['idle', 'disconnected'].includes(state.turn()) ||
      state.queue.entries().length > 0,
    revision: () =>
      `${state.sessionId()}:${state
        .messages()
        .map((message) => message.key)
        .join(',')}`,
    connect: async (app) =>
      await connectConnector({
        key: appConnectorKey(app.appSlug),
        surface: app.surface,
      }),
    resume: async (app) => {
      const sessionId = state.sessionId();
      if (!sessionId) throw new Error('No agent session to continue');
      const result = await reportAgentSessionAppConnected(
        sessionId,
        app.appSlug
      );
      if (result.isErr())
        throw new Error('Could not continue the agent session');
    },
    notify: (message) => toast.alert(message),
  });
  return (
    <AppConnectionContext.Provider value={continuation}>
      {props.children}
    </AppConnectionContext.Provider>
  );
}
