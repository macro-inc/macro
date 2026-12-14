import { macroMatesRevealRequest } from '@app/features/channels-view/primitives/macro-mates-reveal';
import { t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import ArrowRightIcon from '@icon/system/regular/arrow-right.svg';
import { useAgentTeammatesEnabled } from '@queries/team-agents/current-team-agents';
import { Button } from '@ui';
import { Show } from 'solid-js';

/**
 * Where the Agents sidebar listed the viewer's agent teammates: a pointer to
 * Chat's Macro mates section, which lists them now, and a link there.
 */
export function MacroMatesHint() {
  const enabled = useAgentTeammatesEnabled();
  const layout = useSplitLayout();
  const goToChat = () => {
    macroMatesRevealRequest.request();
    layout.openWithSplit(
      { type: 'component', id: 'channels' },
      {
        resume: true,
        mergeHistory: false,
        allowDuplicate: true,
        referredFrom: 'agents',
      }
    );
  };

  return (
    <Show when={enabled()}>
      <div
        class="flex shrink-0 flex-col gap-1.5 rounded-lg border border-edge-muted px-3 py-2.5"
        data-macro-mates-hint=""
      >
        <p class="text-[13.5px] leading-[18px] text-ink-muted">
          {t('teamAgents.macroMatesMoved')}
        </p>
        <Button
          variant="outline"
          size="sm"
          class="self-start"
          onClick={goToChat}
        >
          {t('teamAgents.goToMacroMates')}
          <ArrowRightIcon class="size-3.5" />
        </Button>
      </div>
    </Show>
  );
}
