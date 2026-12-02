import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import CheckCircleFill from '@icon/system/fill/check-circle-fill.svg';
import ArrowRightIcon from '@icon/system/regular/arrow-right.svg';
import PaperPlaneIcon from '@icon/system/regular/paper-plane-right.svg';
import { Button, cn, InlineCheckbox, InputGroup } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { useViewReply } from '../context/generative-ui';
import type { ChoiceOption, WidgetOf } from '../view';
import { InlineText } from './InlineText';
import { WidgetFrame } from './WidgetFrame';

export type ChoicesProps = Omit<WidgetOf<'choices'>, 'type'>;

/** Several picked replies, one to a line, read as one message. */
export const MULTIPLE_REPLY_SEPARATOR = '\n';

/** The reply a set of picked options sends, in the options' order. */
export function joinedReply(
  options: readonly ChoiceOption[],
  picked: readonly number[]
): string {
  return options
    .filter((_, index) => picked.includes(index))
    .map((option) => option.reply.trim())
    .join(MULTIPLE_REPLY_SEPARATOR);
}

/** A reply as compared with a label: its words, not its case or end stop. */
function comparable(text: string): string {
  return text
    .trim()
    .replace(/[.!]+$/, '')
    .toLocaleLowerCase();
}

/** Picking the option sends words other than its label. */
export function sendsOther(option: ChoiceOption): boolean {
  return comparable(option.reply) !== comparable(option.label);
}

/** The options an answer picked: its whole text, or each of its lines. */
export function pickedBy(
  options: readonly ChoiceOption[],
  answer: string | undefined,
  multiple: boolean
): number[] {
  if (answer === undefined) return [];
  const text = answer.trim();
  const parts = multiple
    ? text.split(MULTIPLE_REPLY_SEPARATOR).map((part) => part.trim())
    : [text];
  return options.flatMap((option, index) =>
    parts.includes(option.reply.trim()) ? [index] : []
  );
}

/**
 * A question the agent asks with its answers laid out: picking one sends
 * its reply as the person's next message, as if they had typed it. Several
 * can be picked when the widget allows, and sent together; a field takes an
 * answer of the person's own when it allows that. Once a later message
 * answers the question the options stay, marked with what was picked, and
 * take no more input.
 */
export function Choices(props: ChoicesProps) {
  const host = useViewReply();
  const [sent, setSent] = createSignal<string>();
  const [sending, setSending] = createSignal(false);
  const [checked, setChecked] = createSignal<number[]>([]);
  const [other, setOther] = createSignal('');
  const multiple = () => !!props.multiple;

  const answer = () => host?.answer() ?? sent();
  const answered = () => answer() !== undefined;
  const live = () => !!host && host.canReply() && !answered() && !sending();
  const picked = () => pickedBy(props.options, answer(), multiple());
  /** The answer was typed rather than picked from the options. */
  const ownAnswer = () => {
    const text = answer();
    return text !== undefined && picked().length === 0 ? text : undefined;
  };

  const send = async (text: string) => {
    if (!host || !live() || text.trim() === '') return;
    setSending(true);
    const outcome = await host.send(text);
    setSending(false);
    // Only a refusal leaves the question open: a reply that may have been
    // taken is never sent twice.
    if (outcome === 'refused') toast.failure(t('generativeUi.sendFailed'));
    else setSent(text);
  };
  const start = (text: string) =>
    fireAndForget(send(text), 'dynamic-ui-choices');

  const toggle = (index: number) =>
    setChecked((current) =>
      current.includes(index)
        ? current.filter((item) => item !== index)
        : [...current, index]
    );

  return (
    <WidgetFrame kind="choices" summary={props.summary}>
      <div
        role="group"
        aria-label={props.prompt}
        aria-disabled={!live() || undefined}
        class="flex min-w-0 flex-col gap-3"
      >
        <p class="text-sm font-semibold leading-5 text-ink wrap-break-word">
          <InlineText text={props.prompt} />
        </p>
        <div class="flex min-w-0 flex-col gap-1.5">
          <For each={props.options}>
            {(option, index) => {
              const isPicked = () => picked().includes(index());
              const isChecked = () =>
                answered() ? isPicked() : checked().includes(index());
              return (
                <button
                  type="button"
                  role={multiple() ? 'checkbox' : undefined}
                  aria-checked={multiple() ? isChecked() : undefined}
                  aria-pressed={
                    !multiple() && answered() ? isPicked() : undefined
                  }
                  disabled={!live()}
                  data-picked={isPicked() || undefined}
                  onClick={() =>
                    multiple() ? toggle(index()) : start(option.reply)
                  }
                  class={cn(
                    'group/option flex w-full min-w-0 items-center gap-3 rounded-lg border px-3 py-2.5 text-left outline-none transition-[background-color,border-color,opacity] duration-150 motion-reduce:transition-none touch:min-h-[44px]',
                    'focus-visible:outline-2 focus-visible:-outline-offset-1 focus-visible:outline-accent',
                    isPicked()
                      ? 'border-accent/60 bg-accent-bg'
                      : isChecked()
                        ? 'border-accent/50 bg-surface'
                        : 'border-edge-muted bg-surface',
                    live() &&
                      'not-touch:hover:border-edge not-touch:hover:bg-hover',
                    answered() && !isPicked() && 'opacity-55',
                    !live() && !answered() && 'opacity-80'
                  )}
                >
                  <Show when={multiple()}>
                    <InlineCheckbox checked={isChecked()} size="md" />
                  </Show>
                  <span class="flex min-w-0 flex-1 flex-col gap-0.5">
                    <span class="text-sm font-medium leading-5 text-ink wrap-break-word">
                      <InlineText text={option.label} />
                    </span>
                    <Show when={option.description}>
                      <span class="text-xs leading-4 text-ink-muted wrap-break-word">
                        <InlineText text={option.description} />
                      </span>
                    </Show>
                    {/* What a pick says in the person's name, whenever it is
                        more than the label: never sent unseen, and part of
                        the button's accessible name. */}
                    <Show when={sendsOther(option)}>
                      <span
                        data-choice-reply
                        class="text-xs leading-4 text-ink-subtle wrap-break-word"
                      >
                        {t('generativeUi.sends', {
                          reply: option.reply.trim(),
                        })}
                      </span>
                    </Show>
                  </span>
                  <Show when={!multiple()}>
                    <Show
                      when={isPicked()}
                      fallback={
                        <Show when={live()}>
                          <ArrowRightIcon
                            class="size-4 shrink-0 text-ink-extra-muted opacity-0 transition-opacity group-hover/option:opacity-100 group-focus-visible/option:opacity-100 motion-reduce:transition-none touch:opacity-100"
                            aria-hidden="true"
                          />
                        </Show>
                      }
                    >
                      <CheckCircleFill
                        class="size-4 shrink-0 text-accent"
                        aria-hidden="true"
                      />
                    </Show>
                  </Show>
                </button>
              );
            }}
          </For>
        </div>
        <Show when={ownAnswer()}>
          {(text) => (
            <p class="rounded-lg bg-hover px-3 py-2 text-sm leading-5 text-ink wrap-break-word">
              <span class="text-ink-muted">{t('generativeUi.answered')} </span>
              {text()}
            </p>
          )}
        </Show>
        <Show when={props.allowOther && live()}>
          <form
            class="min-w-0"
            onSubmit={(event) => {
              event.preventDefault();
              start(other());
            }}
          >
            <InputGroup>
              <InputGroup.Input
                value={other()}
                onInput={(event) => setOther(event.currentTarget.value)}
                placeholder={t('generativeUi.otherPlaceholder')}
                aria-label={t('generativeUi.otherPlaceholder')}
              />
              <InputGroup.Addon align="inline-end">
                <InputGroup.Button
                  type="submit"
                  size="icon-md"
                  aria-label={t('generativeUi.send')}
                  disabled={other().trim() === ''}
                >
                  <PaperPlaneIcon class="size-4" />
                </InputGroup.Button>
              </InputGroup.Addon>
            </InputGroup>
          </form>
        </Show>
        <Show when={multiple() && !answered() && host?.canReply()}>
          <div class="flex items-center justify-between gap-3">
            <span class="text-xs text-ink-muted" aria-live="polite">
              {t('generativeUi.pickedCount', { count: checked().length })}
            </span>
            <Button
              variant="secondary"
              size="sm"
              disabled={!live() || checked().length === 0}
              onClick={() => start(joinedReply(props.options, checked()))}
            >
              {t('generativeUi.send')}
            </Button>
          </div>
        </Show>
      </div>
    </WidgetFrame>
  );
}
