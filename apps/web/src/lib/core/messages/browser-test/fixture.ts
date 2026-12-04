import { createRoot, createSignal } from 'solid-js';
import {
  followMessageLink,
  type MessageLinkRequest,
} from '../follow-message-link';
import { scrollToRenderedTarget } from '../scroll-to-rendered-target';

const discussion = document.querySelector<HTMLElement>('#discussion')!;
let cancel: (() => void) | undefined;
document.querySelector('#navigate')!.addEventListener('click', () => {
  cancel?.();
  cancel = scrollToRenderedTarget(discussion, 'target');
});

// A link that opens before its host knows which message it names, as a
// document's Discussion does while it finds whether the comment is anchored.
const [link, setLink] = createSignal<string>();
const [request, setRequest] = createSignal<MessageLinkRequest>();
let navigations = 0;
createRoot(() =>
  followMessageLink({
    container: () => discussion,
    link,
    request,
    ready: () => true,
  })
);
Object.assign(window, {
  openLink: () => setLink(String(++navigations)),
  resolveLink: () =>
    setRequest({ messageId: 'target', key: String(navigations) }),
});
