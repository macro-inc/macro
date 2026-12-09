import { fireAndForget } from '@core/util/fireAndForget';
import {
  type HtmlTree,
  isHidden,
  isQuoteContainer,
  isSignature,
  outlookHistoryIndex,
  signatureDelimiterIndex,
} from '@macro-inc/email-renderer';
import { fromPromise } from 'neverthrow';
import { detectLanguage, type LanguageDetector } from '../core/detect-language';

export type Detection = { language: string | undefined };

const MAX_CACHED = 2_000;
const NON_TEXT =
  'script,style,template,svg,math,textarea,code,pre,kbd,samp,[aria-hidden="true"]';
const tree: HtmlTree<Node> = {
  children: (node) => node.childNodes,
  tag: (node) =>
    node instanceof Element ? node.tagName.toLowerCase() : undefined,
  text: (node) =>
    node.nodeType === Node.TEXT_NODE ? (node.textContent ?? '') : undefined,
  attr: (node, name) =>
    node instanceof Element ? node.getAttribute(name) : undefined,
};
const detections = new Map<string, Detection>();
let detector: Promise<LanguageDetector> | undefined;
let loadedDetector: LanguageDetector | undefined;

async function importDetector(): Promise<LanguageDetector> {
  const { eld } = await import('eld/extrasmall');
  return eld;
}

/** The detector loads once, on the first eligible message, in its own chunk. */
async function loadDetector() {
  detector ??= importDetector();
  const loaded = await fromPromise(detector, () => undefined);
  if (loaded.isErr()) detector = undefined;
  loadedDetector = loaded.unwrapOr(undefined);
  return loadedDetector;
}

/** FNV-1a, so an edit gets a new entry without keeping message text as a key. */
function contentHash(text: string) {
  let hash = 0x811c9dc5;
  for (let index = 0; index < text.length; index++)
    hash = Math.imul(hash ^ text.charCodeAt(index), 0x01000193);
  return (hash >>> 0).toString(36);
}

export function detectionKey(messageId: string, content: string) {
  return `${messageId}:${content.length}:${contentHash(content)}`;
}

export function cachedDetection(key: string) {
  return detections.get(key);
}

function remember(key: string, detection: Detection) {
  if (detections.size >= MAX_CACHED)
    detections.delete(detections.keys().next().value ?? '');
  detections.set(key, detection);
}

const whenIdle = (run: () => void): (() => void) => {
  if (typeof requestIdleCallback === 'undefined') {
    const timer = setTimeout(run, 50);
    return () => clearTimeout(timer);
  }
  const handle = requestIdleCallback(run, { timeout: 2_000 });
  return () => cancelIdleCallback(handle);
};

/**
 * Detect in idle time, after the message renders; never over the network.
 * Returns a cancel for when the message or its content changes first.
 */
export function scheduleDetection(
  key: string,
  text: () => string,
  onDetected: (detection: Detection) => void
): () => void {
  let current = true;
  let cancel: () => void;
  const detect = (loaded: LanguageDetector) => {
    const detection = { language: detectLanguage(loaded, text()) };
    remember(key, detection);
    onDetected(detection);
  };
  // Messages waiting on the first load each take a later idle slot, so the
  // chunk's arrival does not run every pending detection in one task.
  const load = async () => {
    const loaded = await loadDetector();
    if (current && loaded) cancel = whenIdle(() => detect(loaded));
  };
  cancel = whenIdle(() => {
    if (loadedDetector) detect(loadedDetector);
    else fireAndForget(load(), 'message-translation');
  });
  return () => {
    current = false;
    cancel();
  };
}

/**
 * Visible email prose: signatures, quoted history, hidden text and code
 * removed, by the same `@macro-inc/email-renderer` rules the server's
 * translation regions use.
 */
export function emailDetectionText(html: string): string {
  const body = new DOMParser().parseFromString(html, 'text/html').body;
  const prune = (parent: Node) => {
    const starts = [
      signatureDelimiterIndex(tree, parent),
      outlookHistoryIndex(tree, parent),
    ].filter((index) => index >= 0);
    const children = [...parent.childNodes];
    const end = starts.length ? Math.min(...starts) : children.length;
    for (const [index, child] of children.entries()) {
      if (
        index >= end ||
        (child instanceof Element &&
          (child.matches(NON_TEXT) ||
            isSignature(tree, child) ||
            isQuoteContainer(tree, child, false) ||
            isHidden(tree, child)))
      )
        child.remove();
      else prune(child);
    }
  };
  prune(body);
  return body.textContent ?? '';
}
