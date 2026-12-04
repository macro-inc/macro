import { t } from '@app/lib/i18n';
import Microphone from '@icon/system/regular/microphone.svg';
import { cn } from '@ui/utils/classname';

/**
 * The agent is listening to its computer's sound (a listening session):
 * shown over its screen and beside its status for as long as it listens.
 */
export function ListeningBadge(props: { class?: string }) {
  return (
    <span
      data-agent-listening
      class={cn(
        'inline-flex shrink-0 items-center gap-1 rounded-full border border-edge-muted bg-panel px-2 py-0.5 text-xs text-ink shadow',
        props.class
      )}
    >
      <Microphone aria-hidden="true" class="size-3.5 text-failure" />
      {t('agentScreen.listening')}
    </span>
  );
}
