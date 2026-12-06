import { t } from '@app/lib/i18n';
import CheckIcon from '@icon/system/regular/check.svg';
import CheckCircle from '@icon/system/regular/check-circle.svg';
import Info from '@icon/system/regular/info.svg';
import Warning from '@icon/system/regular/warning.svg';
import { CALLOUT_TONES, type CalloutTone } from '@macro-inc/lexical-core';
import { cn, Dropdown } from '@ui';
import { stopLexicalPropagation } from 'lexical';
import { For, type JSX, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { match } from 'ts-pattern';

const toneLabel = (tone: CalloutTone) =>
  match(tone)
    .with('info', () => t('markdownEditor.calloutToneInfo'))
    .with('warning', () => t('markdownEditor.calloutToneWarning'))
    .with('success', () => t('markdownEditor.calloutToneSuccess'))
    .exhaustive();

const toneIcon = (tone: CalloutTone) =>
  match(tone)
    .with('info', () => Info)
    .with('warning', () => Warning)
    .with('success', () => CheckCircle)
    .exhaustive();

/** A callout's leading icon, in its tone's color. */
export function CalloutToneIcon(props: { tone: CalloutTone; class?: string }) {
  return (
    <Dynamic
      component={toneIcon(props.tone)}
      aria-hidden="true"
      class={cn(
        'size-[18px] shrink-0',
        props.tone === 'info' && 'text-accent-ink',
        props.tone === 'warning' && 'text-warning-ink',
        props.tone === 'success' && 'text-success-ink',
        props.class
      )}
    />
  );
}

// Pressing the icon must not move the caret or focus out of the editor; iOS
// needs both pointerdown and mousedown cancelled.
const keepEditorFocus = (event: Event) => event.preventDefault();

/**
 * The callout's icon. Editable callouts make it a button that opens the
 * three-tone menu; read-only ones show the icon alone, in the same box.
 */
export function CalloutToneMenu(props: {
  tone: CalloutTone;
  editable: boolean;
  onChange: (tone: CalloutTone) => void;
  /** Returns focus to the editor once the menu closes. */
  onClose: () => void;
}): JSX.Element {
  const label = () =>
    t('markdownEditor.calloutToneLabel', { tone: toneLabel(props.tone) });
  return (
    <Show
      when={props.editable}
      fallback={
        <span class="flex size-6 items-center justify-center">
          <CalloutToneIcon tone={props.tone} />
        </span>
      }
    >
      <Dropdown placement="bottom-start">
        <Dropdown.Trigger
          variant="ghost"
          size="icon-xs"
          aria-label={label()}
          // Composer shells pass events only to marked controls.
          data-lexical-interactive
          data-block-control
          tooltip={label()}
          // The button sits inside the editable root: its keys open the menu
          // and must not edit the callout.
          on:keydown={stopLexicalPropagation}
          on:keyup={stopLexicalPropagation}
          onPointerDown={keepEditorFocus}
          onMouseDown={keepEditorFocus}
        >
          <CalloutToneIcon tone={props.tone} />
        </Dropdown.Trigger>
        <Dropdown.Content
          data-block-control
          class="min-w-40 max-w-64"
          // Kobalte focuses the trigger right after this handler, whatever
          // it does, so focus moves back to the editor after that.
          onCloseAutoFocus={() => queueMicrotask(props.onClose)}
        >
          <Dropdown.Group>
            <Dropdown.RadioGroup
              value={props.tone}
              onChange={(value) => {
                const tone = CALLOUT_TONES.find((option) => option === value);
                if (tone && tone !== props.tone) props.onChange(tone);
              }}
            >
              <For each={CALLOUT_TONES}>
                {(tone) => (
                  <Dropdown.RadioItem closeOnSelect value={tone}>
                    <CalloutToneIcon tone={tone} class="size-4" />
                    <span class="flex-1">{toneLabel(tone)}</span>
                    <Dropdown.ItemIndicator>
                      <CheckIcon class="size-3.5 text-accent" />
                    </Dropdown.ItemIndicator>
                  </Dropdown.RadioItem>
                )}
              </For>
            </Dropdown.RadioGroup>
          </Dropdown.Group>
        </Dropdown.Content>
      </Dropdown>
    </Show>
  );
}
