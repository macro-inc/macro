import { crmMentionRecord } from '@app/features/crm/mention-record';
import { findContactMentionRecord } from '@app/features/crm/record-adapter';
import { t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { toast } from '@core/component/Toast/Toast';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { openInNewSplitForMention } from '@core/util/openInNewSplit';
import { useNativeSplitNavigationHandler } from '@core/util/useSplitNavigationHandler';
import BuildingIcon from '@icon/system/regular/buildings.svg';
import UserIcon from '@icon/system/regular/user.svg';
import {
  type ContactMentionDecoratorProps,
  contactMentionDisplayName,
} from '@macro-inc/lexical-core';
import { cn } from '@ui';
import { COMMAND_PRIORITY_NORMAL, KEY_ENTER_COMMAND } from 'lexical';
import { createSignal, Show, useContext } from 'solid-js';
import { Portal } from 'solid-js/web';
import { match } from 'ts-pattern';
import { LexicalWrapperContext } from '../../context/LexicalWrapperContext';
import { floatWithElement } from '../../directive/floatWithElement';
import { autoRegister } from '../../plugins';
import { MentionTooltip } from './MentionTooltip';

false && floatWithElement;

export function ContactMention(props: ContactMentionDecoratorProps) {
  const lexicalWrapper = useContext(LexicalWrapperContext);
  const editor = lexicalWrapper?.editor;
  const selection = () => lexicalWrapper?.selection;

  const { openWithSplit } = useSplitLayout()!;

  const [popupOpen, setPopupOpen] = createSignal(false);
  let mentionRef!: HTMLSpanElement;

  const isSelectedAsNode = () => {
    const sel = selection();
    if (!sel) return false;
    return sel.type === 'node' && sel.nodeKeys.has(props.key);
  };

  const openContact = (e: MouseEvent | KeyboardEvent | null) => {
    const preferNewSplit = openInNewSplitForMention(e?.shiftKey, e != null);
    const record = crmMentionRecord(props);
    if (record) {
      openWithSplit(record, { preferNewSplit });
      return;
    }
    fireAndForget(openByAddress(preferNewSplit), 'contact-mention');
  };

  const openByAddress = async (preferNewSplit: boolean) => {
    const found = await findContactMentionRecord(props);
    if (found.isErr()) {
      toast.failure(
        match(found.error)
          .with({ kind: 'crm-access-denied' }, () => t('crm.accessDenied'))
          .with({ kind: 'lookup-failed' }, () =>
            t(
              props.isCompany
                ? 'crm.mentionCompanyLookupFailed'
                : 'crm.mentionContactLookupFailed'
            )
          )
          .exhaustive()
      );
      return;
    }
    if (!found.value) {
      toast.failure(
        t(
          props.isCompany
            ? 'crm.mentionCompanyNotFound'
            : 'crm.mentionContactNotFound'
        )
      );
      return;
    }
    openWithSplit(found.value, { preferNewSplit });
  };

  const displayName = () => contactMentionDisplayName(props);

  if (editor) {
    autoRegister(
      editor.registerCommand(
        KEY_ENTER_COMMAND,
        (e) => {
          if (isSelectedAsNode()) {
            openContact(e);
            return true;
          }
          return false;
        },
        COMMAND_PRIORITY_NORMAL
      )
    );
  }

  const navHandlers = useNativeSplitNavigationHandler(openContact);

  return (
    <>
      <span
        ref={mentionRef}
        class={cn(
          'relative p-0.5 cursor-default rounded-md bg-accent/8 hover:bg-accent/20 focus:bg-accent/20 text-accent',
          isSelectedAsNode() && 'bg-active'
        )}
        {...navHandlers}
        onPointerEnter={(e) => {
          if (e.pointerType !== 'touch') setPopupOpen(true);
        }}
        onPointerLeave={() => setPopupOpen(false)}
      >
        <span
          data-contact-id={props.contactId}
          data-email-or-domain={props.emailOrDomain}
          data-is-company={props.isCompany}
          data-contact-mention="true"
        >
          {/* The face is one unbreakable box, so a long address can't wrap:
              it truncates at the line's width (less the chip's padding)
              instead of widening the message. The hover card shows it whole. */}
          <span class="inline-flex max-w-[calc(100%-0.25rem)] items-center gap-1">
            <Show
              when={props.isCompany}
              fallback={<UserIcon class="size-3 shrink-0" />}
            >
              <BuildingIcon class="size-3 shrink-0" />
            </Show>
            <span class="min-w-0 truncate">{displayName()}</span>
          </span>
        </span>
        <MentionTooltip show={isSelectedAsNode()} text="Open" />
      </span>

      <Show when={popupOpen() && !isTouchDevice()}>
        <Portal>
          <div
            data-contact-card
            class="absolute select-none overflow-hidden z-toast-region w-64 border border-edge bg-surface text-ink rounded-lg p-3"
            use:floatWithElement={{ element: () => mentionRef }}
          >
            <div class="flex items-center gap-2">
              <Show
                when={props.isCompany}
                fallback={<UserIcon class="size-5 shrink-0" />}
              >
                <BuildingIcon class="size-5 shrink-0" />
              </Show>
              <div class="min-w-0 flex-1">
                <div class="font-semibold wrap-anywhere">{props.name}</div>
                <Show when={props.emailOrDomain}>
                  <div class="text-sm text-ink-muted wrap-anywhere">
                    {props.emailOrDomain}
                  </div>
                </Show>
              </div>
            </div>
            <div class="mt-2 text-xs text-ink-muted">
              {t(
                props.isCompany
                  ? 'crm.mentionCompanyCardHint'
                  : 'crm.mentionContactCardHint'
              )}
            </div>
          </div>
        </Portal>
      </Show>
    </>
  );
}
