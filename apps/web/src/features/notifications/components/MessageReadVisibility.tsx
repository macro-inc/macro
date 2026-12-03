import {
  type Accessor,
  createContext,
  createEffect,
  createSignal,
  on,
  onCleanup,
  type ParentProps,
  useContext,
} from 'solid-js';
import { createMessageReadVisibility } from '../primitives/create-message-read-visibility';

const MessageReadVisibilityContext =
  createContext<ReturnType<typeof createMessageReadVisibility>>();

/**
 * Thread lists supply their floating chrome insets; standalone threads use the
 * window. A surface that shows messages before the reader opened them (a card
 * of the Notifications feed) passes `held`: while it is true no message under
 * it counts as seen, and the threads and lists inside share that hold, a list
 * with its own scroll root too.
 */
export function MessageReadVisibilityProvider(
  props: ParentProps<{
    root?: Accessor<Element | null | undefined>;
    insets?: Accessor<{ start: number; end: number }>;
    held?: Accessor<boolean>;
  }>
) {
  const inherited = useContext(MessageReadVisibilityContext);
  // A list with its own scroll root inside a held surface stays held.
  const held = () => (inherited?.held() ?? false) || (props.held?.() ?? false);
  const visibility =
    !props.root && !props.held && inherited
      ? inherited
      : createMessageReadVisibility({
          root: props.root ?? (() => null),
          insets: props.insets ?? (() => ({ start: 0, end: 0 })),
          held,
        });
  return (
    <MessageReadVisibilityContext.Provider value={visibility}>
      {props.children}
    </MessageReadVisibilityContext.Provider>
  );
}

export function useMessageReadVisibility(
  element: Accessor<Element | undefined>,
  batch: Accessor<string>
) {
  const visibility = useContext(MessageReadVisibilityContext);
  if (!visibility) throw new Error('MessageReadVisibilityProvider is required');
  const [visibleBatch, setVisibleBatch] = createSignal<string>();
  createEffect(
    on([element, batch], ([target, key]) => {
      // Every newly unread batch needs a fresh browser observation. A live
      // notification may arrive in the same task that scrolls the row away.
      if (target && key)
        onCleanup(
          visibility.observe(target, (visible) =>
            setVisibleBatch(visible ? key : undefined)
          )
        );
    })
  );
  return () => !!batch() && visibleBatch() === batch();
}
