import { t } from '@app/lib/i18n';
import XIcon from '@icon/system/regular/x.svg';
import { Button } from '@ui';
import { type JSX, onCleanup, onMount, Show } from 'solid-js';
import { CreatorSteps } from '../components/creator-steps';
import { canDismissAgentCreator } from '../core/add-state';
import { type AgentCreatorModel, CreatorForm } from './shared/creator-form';

const OPEN_OVERLAY_SELECTOR =
  '[role="dialog"][data-expanded], [role="alertdialog"][data-expanded], [role="menu"][data-expanded], [role="listbox"][data-expanded]';
const OVERLAY_ANCESTOR_SELECTOR =
  '[role="dialog"], [role="alertdialog"], [role="menu"], [role="listbox"]';

function hasBlockingOverlay(target: EventTarget | null): boolean {
  if (target instanceof Element && target.closest(OVERLAY_ANCESTOR_SELECTOR)) {
    return true;
  }
  return document.querySelector(OPEN_OVERLAY_SELECTOR) !== null;
}

/**
 * The creator as a DM with the agent being invited: where its conversation
 * will be, its face and name over the current step, together and compact.
 * Add turns it into the agent's DM.
 */
export function AgentCreatorConversation(props: {
  model: AgentCreatorModel;
  name: string;
  face: JSX.Element;
  /** Dismisses the creator without adding the agent. */
  onDismiss?: () => void;
  /** Whether this creator's split is active for Escape dismissal. */
  isActive?: () => boolean;
}) {
  const canDismiss = () =>
    canDismissAgentCreator(props.model.creator.state.add);
  let backdropPointerDown = false;

  const dismiss = () => {
    if (!props.onDismiss || !canDismiss()) return;
    props.onDismiss();
  };

  onMount(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (
        event.key !== 'Escape' ||
        event.defaultPrevented ||
        event.isComposing ||
        event.metaKey ||
        event.ctrlKey ||
        event.altKey
      ) {
        return;
      }
      if (!props.onDismiss || !canDismiss()) return;
      if (props.isActive && !props.isActive()) return;
      if (hasBlockingOverlay(event.target)) return;
      event.preventDefault();
      props.onDismiss();
    };
    document.addEventListener('keydown', onKeyDown);
    onCleanup(() => document.removeEventListener('keydown', onKeyDown));
  });

  return (
    <div
      data-agent-creator
      class="relative flex size-full min-h-0 flex-col panel"
    >
      <div
        data-agent-creator-backdrop
        class="flex min-h-0 grow flex-col overflow-y-auto px-3 py-6 touch:pt-[calc(var(--mobile-content-inset-top,0px)+1rem)] touch:pb-[calc(var(--mobile-content-inset-bottom,var(--safe-bottom,0px))+0.75rem)]"
        onPointerDown={(event) => {
          backdropPointerDown = event.target === event.currentTarget;
        }}
        onClick={(event) => {
          if (backdropPointerDown && event.target === event.currentTarget) {
            dismiss();
          }
          backdropPointerDown = false;
        }}
      >
        <div
          data-agent-creator-surface
          class="m-auto flex w-full max-w-xl flex-col gap-5"
        >
          <div class="flex flex-col items-center gap-1.5 text-center">
            <div class="mb-1 size-14 shrink-0">{props.face}</div>
            <h2 class="max-w-full truncate text-lg font-semibold text-ink">
              {props.name}
            </h2>
            <p class="max-w-sm text-sm text-pretty text-ink-muted">
              {t('agentCreator.description')}
            </p>
          </div>
          <CreatorForm
            model={props.model}
            footerShowsStep
            onCancel={props.onDismiss ? dismiss : undefined}
            canDismiss={canDismiss()}
            layout={({ body, footer }) => (
              <div class="flex flex-col gap-4 rounded-2xl border border-edge-muted bg-panel p-4 shadow-sm">
                <div class="flex items-start justify-between gap-2">
                  <CreatorSteps step={props.model.creator.state.step} />
                  <Show when={props.onDismiss}>
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-sm"
                      class="-mt-1 -mr-1 shrink-0 text-ink-muted hover:text-ink"
                      aria-label={t('agentCreator.close')}
                      tooltip={t('agentCreator.close')}
                      disabled={!canDismiss()}
                      data-agent-creator-close
                      onClick={dismiss}
                    >
                      <XIcon
                        aria-hidden="true"
                        class="pointer-events-none size-4 shrink-0"
                      />
                    </Button>
                  </Show>
                </div>
                {body}
                {footer}
              </div>
            )}
          />
        </div>
      </div>
    </div>
  );
}
