import { ENABLE_PROXY_EMAIL_IMAGES } from '@core/constant/featureFlags';
import {
  EMAIL_SERVICE_EMBEDDED_HOSTS,
  SERVER_HOSTS,
} from '@core/constant/servers';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { interceptMailtoLinks } from '@core/util/interceptMailtoLinks';
import type { EmailRenderingContextValue } from './context/email-rendering-context';
import { readReceiptPixelPrefixes } from './core/read-receipt';
import { fetchImagesViaPlatform, resolveCidImages } from './image-adapter';
import { createEmailTheme } from './theme';

export function createEmailRenderingContext(): EmailRenderingContextValue {
  const theme = createEmailTheme();
  return {
    theme,
    // Sideways scrolling inside a message fights the page's vertical scroll
    // under a finger; a pointer and wheel scroll it fine at native size.
    reflowWideContent: isTouchDevice,
    images: {
      remote: 'allow',
      proxyUrl: ENABLE_PROXY_EMAIL_IMAGES
        ? `${SERVER_HOSTS['image-proxy-service']}/proxy`
        : undefined,
    },
    readReceiptPixels: readReceiptPixelPrefixes(EMAIL_SERVICE_EMBEDDED_HOSTS),
    prepareLinks: interceptMailtoLinks,
    async resolveImages(root, attachments, lifetime) {
      const blobUrls: string[] = [];
      const isDisposed = () => lifetime.signal.aborted;
      lifetime.onDispose(() => {
        for (const url of blobUrls) URL.revokeObjectURL(url);
      });
      if (isDisposed()) return;
      resolveCidImages(root, attachments);
      if (isDisposed()) return;
      await fetchImagesViaPlatform(root, blobUrls, isDisposed);
    },
  };
}
