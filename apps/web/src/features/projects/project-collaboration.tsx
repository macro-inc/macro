import {
  EntityConversation,
  type EntityConversationProps,
} from '@core/messages/EntityConversation';
import {
  scrollToRenderedTarget,
  USER_SCROLL_EVENTS,
} from '@core/messages/scroll-to-rendered-target';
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
  const scrollReady = createMemo(() => props.scrollReady !== false);
  let container: HTMLDivElement | undefined;
  let scrolled: ReturnType<typeof targetRequest> | undefined;
  // The inline conversation highlights the linked message but leaves bringing
  // it into view to its owner, as a document's discussion does: once per link
  // or re-aim, after the description above it has laid out, waiting at most
  // ten seconds for it. A reader who scrolls first keeps their place. A
  // composed sheet scrolls its own thread.
  createEffect(
    on([targetRequest, scrollReady], ([request, ready]) => {
      if (props.children || !container || !request.id) return;
      if (request === scrolled) return;
      const settle = () => {
        scrolled = request;
      };
      if (ready) {
        onCleanup(
          scrollToRenderedTarget(container, request.id, { onSettled: settle })
        );
        return;
      }
      const stopWaiting = () => {
        clearTimeout(timer);
        for (const type of USER_SCROLL_EVENTS)
          window.removeEventListener(type, settleWaiting, true);
      };
      const settleWaiting = () => {
        settle();
        stopWaiting();
      };
      const timer = setTimeout(settleWaiting, 10_000);
      for (const type of USER_SCROLL_EVENTS)
        window.addEventListener(type, settleWaiting, {
          capture: true,
          passive: true,
        });
      onCleanup(stopWaiting);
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
