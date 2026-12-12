const IGNORABLE_MESSAGES = [
  // Browsers report this benign layout warning as an uncaught error.
  'ResizeObserver loop completed with undelivered notifications',
  'ResizeObserver loop limit exceeded',
];

const EXTENSION_SCRIPT = /^(?:chrome|moz|safari(?:-web)?)-extension:\/\//;
const STACK_FRAME_URL = /[a-z][\w+.-]*:\/\/[^\s)]+/gi;

/** True when a stack names script URLs and every one is a browser extension. */
function isExtensionStack(stack: string): boolean {
  const urls = stack.match(STACK_FRAME_URL);
  return !!urls && urls.every((url) => EXTENSION_SCRIPT.test(url));
}

/**
 * Browser noise that is not a Macro bug, dropped before it reaches PostHog or
 * Datadog. `source` is the URL of the script that threw; `stack` is the
 * error's stack, ignorable when all its frames are extension scripts.
 */
export function isIgnorableError(error: {
  message?: string;
  source?: string;
  stack?: string;
}): boolean {
  const { message, source, stack } = error;
  return (
    (source !== undefined && EXTENSION_SCRIPT.test(source)) ||
    (stack !== undefined && isExtensionStack(stack)) ||
    (message !== undefined &&
      IGNORABLE_MESSAGES.some((ignored) => message.includes(ignored)))
  );
}
