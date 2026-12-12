import { t } from '@app/lib/i18n';
import { isModality } from '@core/mobile/inputModality';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowCounterClockwiseIcon from '@icon/system/regular/arrow-counter-clockwise.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import LockIcon from '@icon/system/regular/lock.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import { Dropdown, Spinner } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { highlightFirstMenuItemOnOpen } from '@ui/utils/menuKeyboardNavigation';
import {
  createEffect,
  createMemo,
  type JSX,
  Match,
  on,
  Show,
  Switch,
} from 'solid-js';
import { useCrmContext } from '../context/crm-context';
import type {
  RecordPrivacy,
  RecordPrivacyAnswer,
  RecordPrivacyKind,
} from '../core/record-privacy';
import {
  createRecordPrivacyControl,
  privacyRefusalMessage,
  type RecordPrivacyController,
} from '../primitives/record-privacy';

/**
 * A record header's Team / Just me control, beside Archive. It shows while
 * private records are on for the viewer; its menu reads the record's
 * eligibility only when it opens. On touch the same menu opens as a sheet,
 * where a refused choice's reason is its second line.
 */
export function RecordPrivacyControl(props: {
  kind: RecordPrivacyKind;
  id: string;
  /** Whether the record shows as private now, from its own read. */
  private: boolean;
}) {
  const enabled = useCrmContext().privateRecordsEnabled();
  return (
    <Show when={enabled()}>
      <Show when={props.id} keyed>
        {(id) => (
          <RecordPrivacyHost
            kind={props.kind}
            id={id}
            private={props.private}
          />
        )}
      </Show>
    </Show>
  );
}

/** One record's control; a different record gets its own. */
function RecordPrivacyHost(props: {
  kind: RecordPrivacyKind;
  id: string;
  private: boolean;
}) {
  const context = useCrmContext();
  const controller = createRecordPrivacyControl(
    {
      createSource: context.createRecordPrivacy,
      commands: context.changeRecordPrivacy(),
      feedback: context.feedback,
    },
    () => ({ kind: props.kind, id: props.id })
  );
  return <RecordPrivacyMenu controller={controller} private={props.private} />;
}

function RecordPrivacyMenu(props: {
  controller: RecordPrivacyController;
  private: boolean;
}) {
  const label = () => t('crmRecord.privacyMenu');
  let content: HTMLElement | undefined;
  // The menu opens on its loading row, with no item to highlight; once its
  // items arrive the first is highlighted, as when it opens with them.
  const kind = createMemo(() => props.controller.state().kind);
  createEffect(
    on(
      kind,
      (current) => {
        // Try again's row leaves as its read starts and would drop focus to
        // the page; the menu holds it, as on an open that starts loading.
        if (current === 'loading') {
          if (
            props.controller.open() &&
            content?.isConnected &&
            !content.contains(document.activeElement)
          )
            content.focus({ preventScroll: true });
        } else if (content && !isModality('touch'))
          highlightFirstMenuItemOnOpen(content);
      },
      { defer: true }
    )
  );
  return (
    <Dropdown
      open={props.controller.open()}
      onOpenChange={(open) => {
        if (!open || !props.controller.pending())
          props.controller.setOpen(open);
      }}
    >
      <Dropdown.Trigger
        variant="secondary"
        size="xs"
        class="shrink-0 focus-visible:ring-2 focus-visible:ring-accent/20 touch:min-h-6 touch:min-w-11 touch:my-2.5 touch:before:absolute touch:before:-inset-x-px touch:before:top-1/2 touch:before:h-11 touch:before:-translate-y-1/2 touch:before:content-['']"
        aria-label={label()}
        tooltip={label()}
        // Not `disabled` while saving, which would drop the focus the closing
        // menu returns here; opening waits for the save instead.
        aria-busy={props.controller.pending() || undefined}
        aria-disabled={props.controller.pending() || undefined}
        data-disabled={props.controller.pending() ? '' : undefined}
      >
        <Switch>
          <Match when={props.controller.pending()}>
            <Spinner decorative class="size-3 mobile:size-4" />
          </Match>
          <Match when={props.private}>
            <LockIcon class="size-3 mobile:size-4" />
          </Match>
          <Match when={!props.private}>
            <UsersIcon class="size-3 mobile:size-4" />
          </Match>
        </Switch>
      </Dropdown.Trigger>
      <Dropdown.Content
        ref={(element: HTMLElement) => {
          content = element;
        }}
        class="min-w-56 max-w-80 touch:max-w-[calc(100vw-32px)]"
        aria-label={label()}
      >
        <Dropdown.Group>
          <Switch>
            <Match when={props.controller.state().kind === 'loading'}>
              <Skeleton.Root
                label={t('crmRecord.privacyLoading')}
                class="flex flex-col gap-2 px-2 py-1.5"
              >
                <Skeleton.Line size="sm" width={96} />
                <Skeleton.Line size="sm" width={112} />
              </Skeleton.Root>
            </Match>
            <Match when={props.controller.state().kind === 'error'}>
              <Dropdown.Item
                closeOnSelect={false}
                onSelect={props.controller.retry}
              >
                <ArrowCounterClockwiseIcon class="size-4 shrink-0" />
                {t('crmRecord.privacyLoadFailed')}
              </Dropdown.Item>
            </Match>
            <Match
              when={(() => {
                const state = props.controller.state();
                return state.kind === 'ready' ? state.answer : undefined;
              })()}
            >
              {(answer) => (
                <>
                  <PrivacyChoice
                    controller={props.controller}
                    answer={answer()}
                    visibility="team"
                    icon={<UsersIcon class="size-4 shrink-0" />}
                    label={t('crmRecord.teamVisibility')}
                  />
                  <PrivacyChoice
                    controller={props.controller}
                    answer={answer()}
                    visibility="private"
                    icon={<LockIcon class="size-4 shrink-0" />}
                    label={t('crmRecord.privateVisibility')}
                  />
                </>
              )}
            </Match>
          </Switch>
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}

function PrivacyChoice(props: {
  controller: RecordPrivacyController;
  answer: RecordPrivacyAnswer;
  visibility: RecordPrivacy;
  icon: JSX.Element;
  label: string;
}) {
  const refusal = () => props.controller.refusal(props.visibility);
  const current = () => props.answer.visibility === props.visibility;
  return (
    <Dropdown.Item
      role="menuitemradio"
      aria-checked={current()}
      disabledReason={(() => {
        const reason = refusal();
        return reason ? privacyRefusalMessage(reason) : undefined;
      })()}
      onSelect={() =>
        fireAndForget(props.controller.choose(props.visibility), 'crm')
      }
    >
      {props.icon}
      <span class="min-w-0 flex-1 truncate">{props.label}</span>
      <Show when={current()}>
        <CheckIcon class="size-3.5 shrink-0 text-ink-muted" />
      </Show>
    </Dropdown.Item>
  );
}
