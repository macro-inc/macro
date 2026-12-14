import type { MessageActions, MessageData } from '@core/messages/types';
import { type Accessor, createContext, useContext } from 'solid-js';

const MessageContext = createContext<Accessor<MessageData>>();
const MessageActionsContext = createContext<MessageActions>();

type MessageActionMenuVisibility = {
  visible: Accessor<boolean>;
  setPersistent: (persistent: boolean) => void;
};

const MessageActionMenuVisibilityContext =
  createContext<MessageActionMenuVisibility>();

const MessagePointerReachedContext = createContext<Accessor<boolean>>(
  () => false
);

export type SearchHighlightTermsLookup = (
  messageId: string
) => readonly string[] | undefined;

const SearchHighlightTermsContext = createContext<SearchHighlightTermsLookup>();

/**
 * Hosts with narrow message cards (document margin comments) cap long message
 * bodies behind "Show more". Channels and other full-width timelines leave it off.
 */
const CollapseLongContentContext = createContext(false);

export const MessageProvider = MessageContext.Provider;
export const MessageActionsProvider = MessageActionsContext.Provider;
export const MessageActionMenuVisibilityProvider =
  MessageActionMenuVisibilityContext.Provider;
export const MessagePointerReachedProvider =
  MessagePointerReachedContext.Provider;
export const SearchHighlightTermsProvider =
  SearchHighlightTermsContext.Provider;
export const CollapseLongContentProvider = CollapseLongContentContext.Provider;

export function useCollapseLongContent(): boolean {
  return useContext(CollapseLongContentContext);
}

export function useSearchHighlightTermsLookup():
  | SearchHighlightTermsLookup
  | undefined {
  return useContext(SearchHighlightTermsContext);
}

export function useMessage(): Accessor<MessageData> {
  const ctx = useContext(MessageContext);
  if (!ctx) throw new Error('useMessage must be used within <Msg.Root>');
  return ctx;
}

export function useMessageActions(): MessageActions | undefined {
  return useContext(MessageActionsContext);
}

/**
 * Whether a hovering pointer (a mouse or a hovering pen, not a touch) has
 * entered the message. It stays true once it is.
 */
export function useMessagePointerReached(): Accessor<boolean> {
  return useContext(MessagePointerReachedContext);
}

export function useMessageActionMenuVisibility(): MessageActionMenuVisibility {
  const ctx = useContext(MessageActionMenuVisibilityContext);
  if (!ctx) {
    throw new Error(
      'useMessageActionMenuVisibility must be used within <Message.Root>'
    );
  }
  return ctx;
}

export type MessageActionDrawerState = {
  isOpen: Accessor<boolean>;
  message: Accessor<MessageData | undefined>;
  actions: Accessor<MessageActions | undefined>;
  open: (message: MessageData, actions: MessageActions | undefined) => void;
  close: () => void;
};

const MessageActionDrawerContext = createContext<MessageActionDrawerState>();
export const MessageActionDrawerContextProvider =
  MessageActionDrawerContext.Provider;

export function useMessageActionDrawer(): MessageActionDrawerState | undefined {
  return useContext(MessageActionDrawerContext);
}
