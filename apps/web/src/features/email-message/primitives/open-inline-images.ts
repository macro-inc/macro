import { fireAndForget } from '@core/util/fireAndForget';
import type { ResourceLifetime } from '@macro-inc/email-renderer/browser';
import type { EmailAttachment } from '../core/email-message';
import { attachmentForCidSource } from '../core/inline-images';

/** Settles once the attachment's viewer has opened, or failed to; returns
 *  nothing when no open starts. */
export type OpenInlineImage = (
  attachment: EmailAttachment,
  image: HTMLElement
) => Promise<void> | undefined;

/**
 * Lets the reader open each image the body shows from one of the message's
 * attachments the way its attachment chip opens: on click, or on Enter or
 * Space once focused. An image inside a link or an image map keeps following
 * the link. Reads the `cid:` sources, so it runs before they are resolved.
 */
export function openInlineImages(
  root: ShadowRoot,
  attachments: readonly EmailAttachment[],
  open: OpenInlineImage,
  lifetime: ResourceLifetime
): void {
  const attachmentByImage = new Map<HTMLImageElement, EmailAttachment>();
  for (const image of root.querySelectorAll<HTMLImageElement>(
    'img[src^="cid:"]'
  )) {
    if (image.closest('a[href]') || image.hasAttribute('usemap')) continue;
    const attachment = attachmentForCidSource(
      image.getAttribute('src') ?? '',
      attachments
    );
    if (!attachment?.db_id) continue;
    image.setAttribute('role', 'button');
    image.tabIndex = 0;
    image.setAttribute(
      'aria-label',
      `Open ${attachment.filename || image.alt || 'image'}`
    );
    attachmentByImage.set(image, attachment);
  }
  if (attachmentByImage.size === 0) return;

  const openImage = async (image: HTMLImageElement) => {
    const attachment = attachmentByImage.get(image);
    if (!attachment) return;
    const opening = open(attachment, image);
    if (!opening) return;
    const opacity = image.style.opacity;
    image.setAttribute('aria-busy', 'true');
    image.style.opacity = '0.5';
    try {
      await opening;
    } finally {
      image.removeAttribute('aria-busy');
      image.style.opacity = opacity;
    }
  };
  const openableImage = (event: Event) =>
    event.target instanceof HTMLImageElement &&
    attachmentByImage.has(event.target)
      ? event.target
      : undefined;
  const onClick = (event: Event) => {
    const image = openableImage(event);
    if (image) fireAndForget(openImage(image), 'email-inline-image');
  };
  const onKeyDown = (event: Event) => {
    if (!(event instanceof KeyboardEvent)) return;
    if (event.key !== 'Enter' && event.key !== ' ') return;
    const image = openableImage(event);
    if (!image) return;
    event.preventDefault();
    event.stopPropagation();
    if (!event.repeat) fireAndForget(openImage(image), 'email-inline-image');
  };
  root.addEventListener('click', onClick);
  root.addEventListener('keydown', onKeyDown);
  lifetime.onDispose(() => {
    root.removeEventListener('click', onClick);
    root.removeEventListener('keydown', onKeyDown);
  });
}
