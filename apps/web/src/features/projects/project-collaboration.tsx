import {
  EntityConversation,
  type EntityConversationProps,
} from '@core/messages/EntityConversation';
import {
  createTargetNavigation,
  followMessageLink,
} from '@core/messages/follow-message-link';
import { buildSimpleEntityUrl } from '@core/util/url';
import { createMemo, createSignal } from 'solid-js';
import { projectRouteId } from './core/route';

/** Projects use the same unanchored discussion and composer as task detail. */
export function ProjectDiscussion(props: {
  projectId: string;
  canWrite: boolean;
  targetId?: string;
  targetRequestKey?: string | number;
  /** False while the host still lays out content above the discussion. */
  scrollReady?: boolean;
  children?: EntityConversationProps['children'];
}) {
  const targetId = createMemo(() => props.targetId);
  const targetRequest = createMemo(() => ({
    id: targetId(),
    key: props.targetRequestKey,
  }));
  const [clearedTarget, setClearedTarget] =
    createSignal<ReturnType<typeof targetRequest>>();
  let container: HTMLDivElement | undefined;
  // The inline conversation highlights the linked message but leaves bringing
  // it into view to its owner, as a document's discussion does: once per link
  // or re-aim, after the description above it has laid out, however long that
  // takes. A reader who scrolls first keeps their place. A composed sheet
  // scrolls its own thread.
  const link = createTargetNavigation(targetRequest);
  followMessageLink({
    container: () => container,
    link,
    request: () => {
      const key = link();
      const messageId = targetId();
      return key && messageId ? { messageId, key } : undefined;
    },
    ready: () => props.scrollReady !== false,
    enabled: () => !props.children,
  });

  return (
    <div ref={container} class="contents">
      <EntityConversation
        parent={{ type: 'initiative', id: props.projectId }}
        canWrite={props.canWrite}
        targetId={props.targetId}
        targetRequestKey={props.targetRequestKey}
        targetCleared={clearedTarget() === targetRequest()}
        onClearTarget={() => setClearedTarget(targetRequest())}
        children={props.children}
        buildLink={(message) =>
          buildSimpleEntityUrl({
            type: 'component',
            id: projectRouteId({
              id: props.projectId,
              section: 'overview',
              discussionId: message.id,
            }),
          })
        }
      />
    </div>
  );
}
