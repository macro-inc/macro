import {
  TranslationProvider,
  type TranslationSource,
} from '@app/features/message-translation/message-translation';
import type { MessageActions, MessageData } from '@core/messages/types';
import { stickyGate } from '@core/util/debounce';
import { cn } from '@ui';
import { createSignal, type JSX, splitProps } from 'solid-js';
import { splitMessageContent } from './agent-session-link';
import {
  MessageActionMenuVisibilityProvider,
  MessageActionsProvider,
  MessagePointerReachedProvider,
  MessageProvider,
} from './context';

/**
 * How long the accent background fades once the message stops being
 * targeted. Mirrors the `targeted-message-accent-fade-out` animation
 * duration in index.css.
 */
const TARGETED_FADE_OUT_MS = 500;
const ACTION_MENU_POINTER_VISIBLE = 1;
const ACTION_MENU_FOCUS_VISIBLE = 2;
const ACTION_MENU_PERSISTENT = 4;

type RootProps = JSX.HTMLAttributes<HTMLDivElement> & {
  message: MessageData;
  actions?: MessageActions;
  /** This message is the selection cursor. Renders the background highlight. */
  selected?: boolean;
  /**
   * The unified-input mode's floating reply/edit input, or message
   * navigation, points at this message. Renders the accent bar.
   */
  targeted?: boolean;
  /**
   * False while the message is being edited: the row shows the original, and
   * a translation returns only when the reader asks again.
   */
  translatable?: boolean;
};

/** A live channel message translates as stored; its body is the prose. */
function translationSource(
  message: MessageData,
  translatable = true
): TranslationSource | undefined {
  if (!translatable || message.parent?.type !== 'channel') return;
  if (message.deleted_at) return;
  return {
    message: { type: 'channel', id: message.id },
    format: 'markdown',
    content: message.content,
    detectionText: () => splitMessageContent(message).body,
  };
}

function callEventHandler<E extends Event>(
  event: E & { currentTarget: HTMLDivElement; target: Element },
  handler: JSX.EventHandlerUnion<HTMLDivElement, E> | undefined
) {
  if (typeof handler === 'function') {
    handler(event);
  } else if (handler) {
    handler[0](handler[1], event);
  }
}

export function Root(props: RootProps) {
  const [local, rest] = splitProps(props, [
    'children',
    'class',
    'message',
    'actions',
    'selected',
    'targeted',
    'translatable',
    'onPointerEnter',
    'onPointerLeave',
    'onFocusIn',
    'onFocusOut',
    'onKeyDown',
  ]);

  const [actionMenuVisibilityFlags, setActionMenuVisibilityFlags] =
    createSignal(0);
  const setActionMenuVisibilityFlag = (flag: number, visible: boolean) => {
    setActionMenuVisibilityFlags((current) =>
      visible ? current | flag : current & ~flag
    );
  };
  const [pointerReached, setPointerReached] = createSignal(false);
  const actionMenuVisibility = {
    visible: () => actionMenuVisibilityFlags() !== 0,
    setPersistent: (persistent: boolean) =>
      setActionMenuVisibilityFlag(ACTION_MENU_PERSISTENT, persistent),
  };

  // When the message stops being targeted, the accent fades out instead of
  // cutting off: the sticky gate holds for the fade window after `targeted`
  // falls, so the fading flag is true exactly during that window.
  // Re-targeting mid-fade re-opens the gate, which cancels the fade.
  const targetedSticky = stickyGate(
    () => !!local.targeted,
    TARGETED_FADE_OUT_MS
  );
  const targetFading = () => targetedSticky() && !local.targeted;

  return (
    <div
      class={cn('group/message relative touch:no-select-children', local.class)}
      data-message
      data-message-id={local.message.id}
      data-selected={local.selected ? '' : undefined}
      data-targeted={local.targeted ? '' : undefined}
      data-targeted-fading={targetFading() ? '' : undefined}
      onPointerEnter={(event) => {
        setActionMenuVisibilityFlag(ACTION_MENU_POINTER_VISIBLE, true);
        if (event.pointerType !== 'touch' && event.buttons === 0) {
          setPointerReached(true);
        }
        callEventHandler(event, local.onPointerEnter);
      }}
      onPointerLeave={(event) => {
        setActionMenuVisibilityFlag(ACTION_MENU_POINTER_VISIBLE, false);
        callEventHandler(event, local.onPointerLeave);
      }}
      onFocusIn={(event) => {
        // Keyboard focus, or focus inside the toolbar itself (a menu handing
        // it back), shows the actions. A click on the row only focuses it, so
        // it leaves them to the pointer; otherwise a clicked row kept its
        // toolbar while another row's opened on hover.
        const target = event.target;
        setActionMenuVisibilityFlag(
          ACTION_MENU_FOCUS_VISIBLE,
          target instanceof Element &&
            (target.matches(':focus-visible') ||
              !!target.closest('[data-message-hover-actions]'))
        );
        callEventHandler(event, local.onFocusIn);
      }}
      onKeyDown={(event) => {
        // A row focused by a click hides its actions; Tab from there means the
        // reader switched to the keyboard, so mount them before focus moves
        // and they stay in the tab order.
        if (event.key === 'Tab')
          setActionMenuVisibilityFlag(ACTION_MENU_FOCUS_VISIBLE, true);
        callEventHandler(event, local.onKeyDown);
      }}
      onFocusOut={(event) => {
        const nextTarget = event.relatedTarget;
        if (
          !(
            nextTarget instanceof Node &&
            event.currentTarget.contains(nextTarget)
          )
        ) {
          setActionMenuVisibilityFlag(ACTION_MENU_FOCUS_VISIBLE, false);
        }
        callEventHandler(event, local.onFocusOut);
      }}
      {...rest}
    >
      <MessageProvider value={() => local.message}>
        <MessageActionsProvider value={local.actions}>
          <MessageActionMenuVisibilityProvider value={actionMenuVisibility}>
            <MessagePointerReachedProvider value={pointerReached}>
              <TranslationProvider
                source={() =>
                  translationSource(local.message, local.translatable)
                }
              >
                {props.children}
              </TranslationProvider>
            </MessagePointerReachedProvider>
          </MessageActionMenuVisibilityProvider>
        </MessageActionsProvider>
      </MessageProvider>
    </div>
  );
}
