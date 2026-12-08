import { useUserId } from '@core/context/user';
import { useStalledAgentSessionsQuery } from '@queries/agent-session/updates';
import { NotificationStack } from '@ui';
import { Show } from 'solid-js';
import { AgentUpdateCard } from '../components/AgentUpdateCard';
import {
  type AgentUpdate,
  chatAboutPrompt,
  stalledSinceOf,
  type UpdateSession,
} from '../core/agent-update';
import { createAgentUpdates } from '../primitives/create-agent-updates';

/**
 * Live updates for the given sessions as a notification stack. Hosts supply
 * the sessions (the Agents list, or an AI tool result) and navigation.
 */
export function AgentUpdatesStack(props: {
  sessions: readonly UpdateSession[];
  onOpenSession: (sessionId: string) => void;
  /** Omitted where there is no composer to attach an update to. */
  onChatAbout?: (
    sessionId: string,
    sessionName: string,
    prompt: string
  ) => void;
  /** Leave room for the floating composer on the touch home page. */
  home?: boolean;
}) {
  const ownerId = useUserId();
  // Ask the server only while some session could be stalled.
  const serverUpdates = useStalledAgentSessionsQuery(ownerId, () =>
    props.sessions.some((session) => session.turnState === 'running')
  );
  const stalledSince = () =>
    serverUpdates.data
      ? stalledSinceOf(serverUpdates.data)
      : new Map<string, number>();
  const model = createAgentUpdates(() => props.sessions, ownerId, stalledSince);
  return (
    <Show when={model.updates().length > 0}>
      <div
        class="w-full"
        classList={{
          'touch:pb-[calc(var(--mobile-content-inset-bottom,0px)+1rem)]':
            props.home,
        }}
      >
        <NotificationStack
          label="Updates from coding agents"
          title={
            <>
              <span class="size-2 rounded-full bg-warning" aria-hidden="true" />
              <strong>
                {model.updates().length === 1
                  ? '1 update from a coding agent'
                  : `${model.updates().length} updates from coding agents`}
              </strong>
            </>
          }
          items={model.updates()}
          itemKey={(update) => update.id}
        >
          {(update: AgentUpdate) => (
            <AgentUpdateCard
              update={update}
              answering={model.answering(update)}
              onAnswer={(answer) => model.answer(update, answer)}
              onChatAbout={
                props.onChatAbout
                  ? () =>
                      props.onChatAbout?.(
                        update.sessionId,
                        update.sessionName,
                        // The stack renders a card once; read the live update.
                        chatAboutPrompt(
                          model
                            .updates()
                            .find((current) => current.id === update.id) ??
                            update
                        )
                      )
                  : undefined
              }
              onDismiss={() => model.dismiss(update)}
              onOpenSession={() => props.onOpenSession(update.sessionId)}
            />
          )}
        </NotificationStack>
      </div>
    </Show>
  );
}
