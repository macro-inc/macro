import { useSettingsState } from '@core/constant/SettingsState';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { useAiBillingSummaryQuery } from '@queries/auth/ai-billing';
import { queryReadyGate } from '@queries/gate';
import { useAiUsagePreview } from '../paywall/ai-usage-preview';
import { chatUsage } from './core/chat-usage';
import { desktopChatUsage } from './views/chat-usage';
import { mobileChatUsage } from './views/mobile/chat-usage';

/**
 * AI usage for an AI composer: a meter for its controls and a notice for
 * above it, as the desktop or touch view composes them; `open` says whether
 * the touch usage dialog is up, for a composer's `controlsOpen`. Each renders nothing
 * until the usage summary has loaded, and nothing on unmetered plans. The
 * summary stays current without reading it again: the server pushes each
 * change (`aiUsageUpdates`, a reply's usage included) into it.
 */
export function createChatUsage() {
  const summary = useAiBillingSummaryQuery();
  const preview = useAiUsagePreview();
  const { openSettings } = useSettingsState();
  const usage = () => {
    const snapshot = preview.withPreview(
      queryReadyGate(summary) ? summary.data : undefined
    );
    return snapshot ? chatUsage(snapshot) : undefined;
  };
  const open = () => openSettings('Usage');
  const desktop = desktopChatUsage(usage, open);
  const mobile = mobileChatUsage(usage, open);
  return {
    meter: () => (isTouchDevice() ? mobile.meter() : desktop.meter()),
    notice: () => (isTouchDevice() ? mobile.notice() : desktop.notice()),
    open: () => (isTouchDevice() ? mobile.open() : desktop.open()),
  };
}
