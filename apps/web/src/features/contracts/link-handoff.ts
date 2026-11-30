import { writeClipboardData } from '@core/util/dataTransfer';
import { fireAndForget } from '@core/util/fireAndForget';
import { getNativeMobilePlatform, isTauri } from '@core/util/platform';
import { openExternalUrl } from '@core/util/url';
import { ResultAsync } from 'neverthrow';

/** Raised inside a clipboard write whose text never came. */
class NothingToCopy extends Error {}

/** The text as the clipboard takes it, once it has arrived. */
async function textBlob(text: Promise<string | undefined>): Promise<Blob> {
  const ready = await text;
  // Rejecting drops the write, which is right for text that never came.
  if (ready === undefined) throw new NothingToCopy();
  return new Blob([ready], { type: 'text/plain' });
}

/** Start a clipboard write now for text that arrives later. */
async function writePending(
  clipboard: Clipboard,
  text: Promise<string | undefined>
): Promise<void> {
  const blob = textBlob(text);
  // A browser that refuses the write never reads the text. Text that then
  // never comes has still been accounted for, here.
  fireAndForget(
    ResultAsync.fromPromise(blob, () => undefined),
    'contracts.copy-link'
  );
  await clipboard.write([new ClipboardItem({ 'text/plain': blob })]);
}

/**
 * Put text that is still on its way on the clipboard. A browser lets only a
 * press write to the clipboard, and Safari stops counting a press once it
 * has waited on the network, so the write starts at once and is handed the
 * text as a promise. Where a browser has no such write, or refuses it, the
 * plain write is tried once the text is here. Resolves whether anything was
 * written. Call it inside the press, before awaiting anything.
 */
export async function copyWhenReady(
  text: Promise<string | undefined>
): Promise<boolean> {
  // Missing outside a secure context, whatever the types say.
  const clipboard: Clipboard | undefined = navigator.clipboard;
  if (clipboard && typeof ClipboardItem !== 'undefined') {
    const wrote = await ResultAsync.fromPromise(
      writePending(clipboard, text),
      () => undefined
    );
    if (wrote.isOk()) return true;
  }

  const ready = await text;
  if (ready === undefined) return false;
  return writeClipboardData({ 'text/plain': ready });
}

/**
 * Open a link that is still on its way. A browser lets only a press open a
 * window, so an empty one is opened at once and pointed at the link when it
 * arrives, or closed when it does not. If the browser gives no window, the
 * link is opened the ordinary way once it is here, which a popup blocker may
 * still stop without saying so. The desktop and mobile apps route links
 * themselves and need no window claimed. Resolves whether a link was handed
 * to something that opens it. Call it inside the press, before awaiting
 * anything.
 */
export async function openWhenReady(
  url: Promise<string | undefined>
): Promise<boolean> {
  const claimsWindow = !isTauri() && !getNativeMobilePlatform();
  const claimed = claimsWindow ? window.open('', '_blank') : null;
  // The page that opens must not be able to reach back into this one.
  if (claimed) claimed.opener = null;

  const ready = await url;
  if (ready === undefined) {
    claimed?.close();
    return false;
  }

  if (claimed) {
    claimed.location.href = ready;
  } else {
    openExternalUrl(ready);
  }
  return true;
}
