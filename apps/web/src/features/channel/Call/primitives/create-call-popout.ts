import { fireAndForget } from '@core/util/fireAndForget';
import { Result, ResultAsync } from 'neverthrow';
import {
  createSignal,
  getOwner,
  type JSX,
  onCleanup,
  runWithOwner,
} from 'solid-js';
import { DelegatedEvents, delegateEvents, render } from 'solid-js/web';

/** The Document Picture-in-Picture API, which the DOM types don't describe yet. */
type DocumentPictureInPicture = {
  requestWindow(options?: { width?: number; height?: number }): Promise<Window>;
};

const POPOUT_SIZE = { width: 320, height: 360 };
// Chromium's automatic picture-in-picture when the user leaves the tab.
const AUTO_POPOUT_ACTION = 'enterpictureinpicture' as MediaSessionAction;

function documentPictureInPicture() {
  return (
    window as Window & { documentPictureInPicture?: DocumentPictureInPicture }
  ).documentPictureInPicture;
}

/** Gives the popout the app's styles and theme, so components render as in the app. */
function adoptAppStyles(target: Document) {
  for (const node of document.head.querySelectorAll(
    'style, link[rel="stylesheet"]'
  )) {
    if (node instanceof HTMLLinkElement) {
      const link = target.createElement('link');
      link.rel = 'stylesheet';
      // Absolute, since the popout's document has no base of its own.
      link.href = node.href;
      target.head.appendChild(link);
    } else {
      target.head.appendChild(node.cloneNode(true));
    }
  }
  for (const attribute of document.documentElement.attributes) {
    target.documentElement.setAttribute(attribute.name, attribute.value);
  }
  target.body.className = document.body.className;
}

const setAutoPopout = Result.fromThrowable(
  (handler: (() => void) | null) =>
    navigator.mediaSession.setActionHandler(AUTO_POPOUT_ACTION, handler),
  () => 'unsupported' as const
);

/**
 * A small always-on-top window with call content, through Document
 * Picture-in-Picture. It keeps the call in view while the user presents
 * another app. Unsupported (no-op) where the API is missing, such as Safari.
 * Closes when the owner is disposed.
 */
export function createCallPopout(content: () => JSX.Element) {
  const owner = getOwner();
  const [popout, setPopout] = createSignal<Window>();
  let dispose: (() => void) | undefined;
  let pending: Promise<boolean> | undefined;

  const release = () => {
    dispose?.();
    dispose = undefined;
    setPopout(undefined);
  };

  const close = () => {
    const current = popout();
    release();
    current?.close();
  };

  const request = async (api: DocumentPictureInPicture) => {
    const opened = await ResultAsync.fromPromise(
      api.requestWindow(POPOUT_SIZE),
      () => 'refused' as const
    );
    if (opened.isErr()) return false;
    const target = opened.value;
    adoptAppStyles(target.document);
    // Solid listens for delegated events (onClick) on the main document only.
    delegateEvents([...DelegatedEvents], target.document);
    const ownDispose = runWithOwner(owner, () =>
      render(content, target.document.body)
    );
    dispose = ownDispose;
    setPopout(target);
    target.addEventListener(
      'pagehide',
      () => {
        if (dispose === ownDispose) release();
      },
      { once: true }
    );
    return true;
  };

  /** Opens the popout. Needs a user gesture; resolves whether it opened. */
  const open = async () => {
    const api = documentPictureInPicture();
    if (!api) return false;
    if (popout()) return true;
    pending ??= request(api);
    const opened = await pending;
    pending = undefined;
    return opened;
  };

  const supported = documentPictureInPicture() !== undefined;
  // Chromium opens it by itself when the user switches tabs mid-call.
  if (supported && 'mediaSession' in navigator) {
    const registered = setAutoPopout(() =>
      fireAndForget(open(), 'call-popout')
    );
    if (registered.isOk()) onCleanup(() => setAutoPopout(null));
  }

  onCleanup(close);

  return { open, close, isOpen: () => popout() !== undefined, supported };
}
