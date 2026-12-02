import type { Accessor } from 'solid-js';
import type { EmailRenderingContextValue } from '../../email-message/context/email-rendering-context';
import type { EmailThreadViewContext } from '../context/email-thread-view-context';

/**
 * A thread's contexts for a host that shows it before the reader opened it.
 * Rendering a message tells its sender it was opened: Macro's read-receipt
 * pixel loads, and so does every remote image the mail carries, tracking
 * pixels among them. While `held` is true neither loads: the pixel stays
 * hidden and remote images are blocked, leaving the mail's text and its own
 * attached images. When the hold lifts, the bodies prepare again with both.
 */
export function holdOpenSignals(
  held: Accessor<boolean>,
  context: EmailThreadViewContext,
  rendering: EmailRenderingContextValue
): { context: EmailThreadViewContext; rendering: EmailRenderingContextValue } {
  const showPixel = context.rendering.showReadReceiptPixel;

  return {
    context: {
      ...context,
      rendering: {
        ...context.rendering,
        showReadReceiptPixel:
          showPixel && ((message) => !held() && showPixel(message)),
      },
    },
    rendering: {
      ...rendering,
      // Read where a body prepares, so a body follows the hold.
      get images() {
        const images = rendering.images;
        if (!images || !held()) return images;
        return { ...images, remote: 'block' as const };
      },
    },
  };
}
