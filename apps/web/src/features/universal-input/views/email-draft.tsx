import { MarkdownTextarea } from '@core/component/LexicalMarkdown/component/core/MarkdownTextarea';
import { triggerFocusInput } from '@core/directive/focusInput';
import { fireAndForget } from '@core/util/fireAndForget';
import { createMemo, createSignal, For, onCleanup, Show } from 'solid-js';
import { ComposeFieldRow } from '../../email-compose/components/compose-field-row';
import { ComposeRecipientInput } from '../../email-compose/components/compose-recipient-input';
import { ComposeSubjectField } from '../../email-compose/components/compose-subject-field';
import { FromInboxSelector } from '../../email-compose/components/from-inbox-selector';
import { recipientsOfOtherFields } from '../../email-compose/core/email-recipient';
import { fromInboxOptions } from '../../email-compose/core/email-sender';
import type { InputDisplay } from '../context/capabilities';
import { createRecipientSelection } from '../primitives/recipient-selection';
import type { UniversalInputController } from '../primitives/universal-input';
import {
  composerRecipients,
  recipientAddresses,
} from '../queries/composer-recipients';

/** Email's actual controls, with draft ownership and inference supplied by the session. */
export function EmailDraft(props: {
  state: UniversalInputController;
  actions: InputDisplay;
}) {
  const s = props.state;
  const a = props.actions;
  const [showCopies, setShowCopies] = createSignal(false);
  const recipientFields = [
    { key: 'recipients', label: 'To' },
    { key: 'cc', label: 'Cc' },
    { key: 'bcc', label: 'Bcc' },
  ] as const;
  type RecipientKey = (typeof recipientFields)[number]['key'];
  const inputs: Partial<Record<RecipientKey, HTMLInputElement>> = {};
  const shown = (key: RecipientKey) =>
    key === 'recipients' ||
    showCopies() ||
    !!s.fields()[key] ||
    s.draft().edited.email.includes(key);
  const selectionOf = (key: RecipientKey) =>
    createRecipientSelection(
      createMemo(() => s.fields()[key]),
      (text) => composerRecipients(text, a.person, true),
      recipientAddresses,
      (text) => s.edit(key, text)
    );
  const selections = {
    recipients: selectionOf('recipients'),
    cc: selectionOf('cc'),
    bcc: selectionOf('bcc'),
  };
  onCleanup(() => a.captureEmailEditor?.(undefined));
  return (
    <div>
      <ComposeFieldRow label="From">
        <FromInboxSelector
          pill
          class="w-fit max-w-full"
          links={fromInboxOptions(a.inboxes()).filter(
            (inbox) => !inbox.isAlias
          )}
          activeInboxId={a.selectedInbox(s.fields())?.id}
          onSelect={(id) => s.edit('inboxId', id)}
          disabled={s.sending()}
        />
      </ComposeFieldRow>
      <For each={recipientFields}>
        {(field) => {
          const selection = selections[field.key];
          return (
            <Show when={shown(field.key)}>
              <ComposeFieldRow
                label={field.label}
                trailing={
                  field.key === 'recipients' &&
                  !(shown('cc') && shown('bcc')) ? (
                    <button
                      type="button"
                      class="text-xs text-ink-muted hover:text-ink"
                      onClick={() => {
                        const revealed = shown('cc') ? 'bcc' : 'cc';
                        setShowCopies(true);
                        triggerFocusInput(() => {
                          const input = inputs[revealed];
                          return input?.isConnected ? input : undefined;
                        });
                      }}
                    >
                      Cc/Bcc
                    </button>
                  ) : undefined
                }
              >
                <ComposeRecipientInput
                  createSource={a.createRecipientSource}
                  selectedOptions={selection.selected()}
                  onInputChange={(value) => {
                    if (value && !s.draft().edited.email.includes(field.key))
                      s.edit(field.key, s.fields()[field.key]);
                  }}
                  setSelectedOptions={selection.select}
                  addedElsewhere={recipientsOfOtherFields(
                    {
                      recipients: selections.recipients.selected(),
                      cc: selections.cc.selected(),
                      bcc: selections.bcc.selected(),
                    },
                    field.key
                  )}
                  inputRef={(element) => {
                    inputs[field.key] = element;
                    element.setAttribute('aria-label', field.label);
                  }}
                  focusOnMount={false}
                  disabled={s.sending()}
                  includeSelf
                  placeholder="Macro users or email addresses"
                />
              </ComposeFieldRow>
            </Show>
          );
        }}
      </For>
      <ComposeSubjectField
        value={s.fields().subject}
        onChange={(value) => s.edit('subject', value)}
        disabled={s.sending()}
      />
      <div class="py-4">
        <MarkdownTextarea
          value={s.fields().body}
          editable={() => !s.sending()}
          onChange={(value) => {
            if (value !== s.fields().body) s.edit('body', value);
          }}
          captureEditor={a.captureEmailEditor}
          placeholder="Outgoing message"
          floatingFormatMenu
          autoLinkMatchMode="common-tlds"
          portalScope="local"
          domRef={(element) =>
            element.setAttribute('aria-label', 'Outgoing message')
          }
          class="h-auto min-h-28 text-base text-ink [&>[contenteditable]]:min-h-28"
          onEnter={(event) => {
            if (!(event.metaKey || event.ctrlKey) || event.isComposing)
              return false;
            fireAndForget(s.submit(), 'universal-input');
            return true;
          }}
        />
      </div>
    </div>
  );
}
