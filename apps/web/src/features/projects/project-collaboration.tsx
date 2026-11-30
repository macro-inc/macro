import {
  EntityConversation,
  type EntityConversationProps,
} from '@core/messages/EntityConversation';
import { scrollToRenderedTarget } from '@core/messages/scroll-to-rendered-target';
import { buildSimpleEntityUrl } from '@core/util/url';
import {
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import { projectRouteId } from './core/route';

/** Projects use the same unanchored discussion and composer as task detail. */
export function ProjectDiscussion(props: {
  projectId: string;
  canWrite: boolean;
  targetId?: string;
  targetRequestKey?: string | number;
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
  // it into view to its owner, as a document's discussion does: once per
  // link or re-aim. A composed sheet scrolls its own thread.
  createEffect(
    on(targetRequest, ({ id }) => {
      if (container && id && !props.children)
        onCleanup(scrollToRenderedTarget(container, id));
    })
  );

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
