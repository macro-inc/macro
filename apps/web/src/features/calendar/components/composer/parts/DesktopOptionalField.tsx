import { t } from '@app/lib/i18n';
import { triggerFocusInput } from '@core/directive/focusInput';
import CloseIcon from '@icon/system/regular/x.svg';
import { Button } from '@ui';
import { type ComponentProps, createMemo, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import {
  type ComposerOptionalField,
  createComposerOptionalFields,
} from '../../../primitives/create-composer-optional-fields';
import { calendarDescriptionText } from '../../../utils/calendar-description';
import { ComposerDescription } from './ComposerDescription';
import { ComposerLocation } from './ComposerLocation';

export function DesktopOptionalField(props: {
  field: ComposerOptionalField;
  compact?: boolean;
  resolveAppLink?: ComponentProps<typeof ComposerDescription>['resolveAppLink'];
}) {
  const model = useCalendarComposer();
  const fields = createComposerOptionalFields({
    value: (field) => model.state()[field],
    disabled: model.fieldIsDisabled,
  });
  let root: HTMLDivElement | undefined, input: HTMLElement | undefined;
  const label = () =>
    t(
      props.field === 'description'
        ? 'calendar.addDescription'
        : 'calendar.addLocation'
    );
  const summary = createMemo(() =>
    props.field === 'description'
      ? calendarDescriptionText(model.state().description)
      : model.state().location
  );
  return (
    <div
      ref={root}
      data-optional-field={props.field}
      class="w-full"
      classList={{ relative: !props.compact }}
    >
      <Show
        when={fields.visible(props.field)}
        fallback={
          <button
            type="button"
            class="flex min-h-8 w-full items-center px-3 py-1 text-left text-sm before:absolute before:-z-10 before:inset-0 before:content-[''] keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-muted"
            classList={{ 'text-ink-subtle': !summary() }}
            disabled={model.fieldIsDisabled(props.field)}
            aria-expanded={false}
            onClick={(event) => {
              if (fields.reveal(props.field))
                triggerFocusInput(() => input, event.currentTarget);
            }}
          >
            <span class="line-clamp-2 whitespace-pre-line">
              {summary() || label()}
            </span>
          </button>
        }
      >
        <div onFocusIn={() => fields.reveal(props.field)}>
          <Show
            when={props.field === 'description'}
            fallback={
              <ComposerLocation
                plain={props.compact}
                inputRef={(element) => (input = element)}
              />
            }
          >
            <ComposerDescription
              plain={props.compact}
              inputRef={(element) => (input = element)}
              resolveAppLink={props.resolveAppLink}
            />
          </Show>
        </div>
        <Show
          when={
            fields.empty(props.field) && !model.fieldIsDisabled(props.field)
          }
        >
          <Button
            variant="ghost"
            size="icon-sm"
            class="absolute right-1 top-1"
            aria-label={t(
              props.field === 'description'
                ? 'calendar.removeDescription'
                : 'calendar.removeLocation'
            )}
            onClick={() => {
              if (fields.remove(props.field))
                queueMicrotask(() =>
                  root
                    ?.querySelector<HTMLButtonElement>('button')
                    ?.focus({ preventScroll: true })
                );
            }}
          >
            <CloseIcon class="size-4" />
          </Button>
        </Show>
      </Show>
    </div>
  );
}
