import { useSplitBackInterceptor } from '@components/app/split-layout/back-interceptor';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { toast } from '@core/component/Toast/Toast';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import MacroLogo from '@icon/macro-logo.svg';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import { useUpdateMacroAgentMutation } from '@queries/agents/macro-agent';
import { Avatar, Button } from '@ui';
import { createSignal, Show } from 'solid-js';
import { AgentInstructionsEditor } from './components/instructions-editor';
import { SettingsPage, SettingsSection } from './primitives';

/**
 * The longest instructions the server stores, in characters (Unicode code
 * points, as Postgres counts them): bots' `MAX_MACRO_AGENT_INSTRUCTIONS_CHARS`.
 */
const MAX_INSTRUCTIONS_CHARS = 20_000;

/**
 * Edits the default instructions the viewer's team gives the built-in Macro
 * agent. Macro's name, handle, model and reach are fixed, and it can never be
 * deleted, so only its instructions are editable here.
 */
export function MacroAgentEditor(props: {
  /** The team's saved instructions, empty when it set none. */
  instructions: string;
  /** "In Macro · Sonnet 5.5 · All channels", as the agent list shows it. */
  summary: string;
  onClose: () => void;
}) {
  const [instructions, setInstructions] = createSignal(props.instructions);
  const update = useUpdateMacroAgentMutation();
  const pending = () => update.isPending;
  const length = () => [...instructions().trim()].length;
  const tooLong = () => length() > MAX_INSTRUCTIONS_CHARS;

  const save = async () => {
    if (tooLong()) return;
    try {
      await update.mutateAsync(instructions().trim());
      toast.success('Macro updated');
      props.onClose();
    } catch {
      toast.failure('Failed to update Macro');
    }
  };

  const panel = useSplitPanel();
  if (isTouchDevice()) {
    useSplitBackInterceptor(() => {
      if (panel && !panel.isPanelActive()) return false;
      if (!pending()) props.onClose();
      return true;
    });
  }

  return (
    <SettingsPage
      title="Edit Macro"
      showTitleInSheet
      description="Macro is built in. Its name, model and channels stay as they are; you choose how it works for your team."
      actions={
        <Button
          variant="ghost"
          size="sm"
          onClick={() => props.onClose()}
          disabled={pending()}
        >
          <ArrowLeftIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />{' '}
          Back
        </Button>
      }
    >
      <section aria-label="Edit Macro">
        <form
          id="macro-agent-form"
          class="flex flex-col gap-6"
          onSubmit={(event) => {
            event.preventDefault();
            fireAndForget(save(), 'agent-settings');
          }}
        >
          <SettingsSection title="Profile">
            <div class="flex items-center gap-3 pt-2">
              <Avatar
                size="lg"
                class="bg-surface text-accent ring ring-edge-muted"
              >
                <Avatar.Fallback>
                  <MacroLogo class="size-5" />
                </Avatar.Fallback>
              </Avatar>
              <div class="min-w-0 flex-1">
                <div class="flex min-w-0 flex-wrap items-center gap-x-2">
                  <span class="text-sm font-medium text-ink">Macro</span>
                  <span class="text-xs text-ink-extra-muted">@macro</span>
                </div>
                <p class="mt-0.5 text-xs text-ink-extra-muted">
                  {props.summary}
                </p>
              </div>
            </div>
          </SettingsSection>

          <SettingsSection
            title="Instructions"
            description="Applies to Macro for everyone on your team, in every conversation with it."
          >
            <div class="pt-2">
              <AgentInstructionsEditor
                markdown={instructions()}
                onChange={setInstructions}
                disabled={pending()}
                class="rounded-lg border border-edge-muted bg-input px-3 py-2.5 focus-within:border-accent"
                placeholder="How Macro should work for your team: tone, conventions, what to always or never do…"
              />
              <Show when={tooLong()}>
                <p class="mt-2 text-xs text-negative">
                  {length().toLocaleString()} of{' '}
                  {MAX_INSTRUCTIONS_CHARS.toLocaleString()} characters. Shorten
                  the instructions to save them.
                </p>
              </Show>
            </div>
          </SettingsSection>
        </form>
        <div class="mt-6 flex items-center justify-end gap-2 border-t border-edge-muted pt-4">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={() => props.onClose()}
            disabled={pending()}
          >
            Cancel
          </Button>
          <Button
            type="submit"
            form="macro-agent-form"
            variant="secondary"
            size="sm"
            disabled={pending() || tooLong()}
          >
            {pending() ? 'Saving…' : 'Save changes'}
          </Button>
        </div>
      </section>
    </SettingsPage>
  );
}
