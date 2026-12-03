import { useSettingsState } from '@core/constant/SettingsState';
import { useAiBillingSummaryQuery } from '@queries/auth/ai-billing';
import { queryReadyGate } from '@queries/gate';
import { Show } from 'solid-js';
import { useAiUsagePreview } from '../paywall/ai-usage-preview';
import { ChatUsageMeter } from './components/chat-usage-meter';
import { ChatUsageNotice } from './components/chat-usage-notice';
import { chatUsage } from './core/chat-usage';

/**
 * AI usage for an AI composer: a meter for its controls and a notice for
 * above it, both opening Settings › Usage. Each renders nothing until the
 * usage summary has loaded, and nothing on unmetered plans. The summary stays
 * current without reading it again: the server pushes each change
 * (`aiUsageUpdates`, a reply's usage included) into it.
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
  return {
    meter: () => (
      <Show when={usage()}>
        {(value) => <ChatUsageMeter usage={value()} onOpen={open} />}
      </Show>
    ),
    notice: () => (
      <Show when={usage()}>
        {(value) => <ChatUsageNotice usage={value()} onOpen={open} />}
      </Show>
    ),
  };
}
