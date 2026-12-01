import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import {
  enablePrivateLinks,
  isFeatureEnabled,
} from '@core/constant/featureFlags';
import { getWebOrigin } from '@core/util/webOrigin';
import { createPrivateLink } from '@queries/private-links/private-links';
import {
  type PrivateLinkTarget,
  privateLinkTarget,
  privateLinkUrl,
} from './core/private-link';

/**
 * Whether Copy private link shows. Read it where the menu renders, so a flag
 * that loads late still adds the action (FE-52).
 */
export function privateLinksEnabled(): boolean {
  return isFeatureEnabled(enablePrivateLinks);
}

/**
 * The private link for an item where Copy private link can show: the flag is
 * on and a private link can be made for it. Every menu asks this, so they
 * offer the action for the same items.
 */
export function copyablePrivateLinkTarget(
  itemType: string,
  entityId: string,
  appUrl: string
): PrivateLinkTarget | undefined {
  if (!privateLinksEnabled()) return undefined;
  return privateLinkTarget(itemType, entityId, appUrl);
}

async function pendingLinkBlob(link: Promise<string>): Promise<Blob> {
  return new Blob([await link], { type: 'text/plain' });
}

/**
 * Writes a link that is still being made. The clipboard write starts in the
 * click, before the token arrives, so it keeps the click's user activation,
 * which Safari and the iOS app need; a browser without promise-valued
 * `ClipboardItem`s writes the text once it is known.
 */
async function writePendingLink(link: Promise<string>): Promise<void> {
  const clipboard = navigator.clipboard;
  if (typeof ClipboardItem !== 'undefined' && clipboard.write) {
    const blob = pendingLinkBlob(link);
    // Settling the blob too keeps its rejection handled when the write gives
    // up before reading it.
    const [write] = await Promise.allSettled([
      clipboard.write([new ClipboardItem({ 'text/plain': blob })]),
      blob,
    ]);
    if (write.status === 'fulfilled') return;
  }
  await clipboard.writeText(await link);
}

async function makeLink(target: PrivateLinkTarget): Promise<string> {
  return privateLinkUrl(getWebOrigin(), await createPrivateLink(target));
}

async function settledLink(link: Promise<string>): Promise<boolean> {
  try {
    await link;
    return true;
  } catch {
    return false;
  }
}

/**
 * Makes the item's private link and copies it, with the same toast an
 * ordinary Copy link shows. Resolves whether it was copied.
 */
export async function copyPrivateLink(
  target: PrivateLinkTarget,
  options: { silent?: boolean } = {}
): Promise<boolean> {
  const link = makeLink(target);
  try {
    await writePendingLink(link);
  } catch {
    const made = await settledLink(link);
    toast.failure(
      made
        ? t('entityActions.toastCopyFailed', { count: 1 })
        : t('privateLinks.createFailed')
    );
    return false;
  }

  if (!options.silent) {
    toast.success(t('entityActions.toastLinkCopied'), {
      subtext: t('privateLinks.copiedSubtext'),
    });
  }
  return true;
}
