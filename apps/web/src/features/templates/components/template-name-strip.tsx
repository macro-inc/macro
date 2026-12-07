import { t } from '@app/lib/i18n';
import { onElementConnect } from '@core/util/onElementConnect';
import LayoutIcon from '@icon/system/regular/layout.svg';
import { Input } from '@ui';
import type { Accessor } from 'solid-js';
import { Show } from 'solid-js';

/** Template identity, separate from the footer's sharing default. */
export function TemplateNameStrip(props: {
  mode: Accessor<'new' | 'editing' | null>;
  name: Accessor<string>;
  saving: Accessor<boolean>;
  onNameChange(name: string): void;
  labels?: Partial<{
    name: string;
    placeholder: string;
  }>;
}) {
  const placeholder = () =>
    props.labels?.placeholder ?? t('create.taskTemplateNamePlaceholder');
  return (
    <Show when={props.mode() !== null}>
      <div class="flex min-w-0 flex-1 items-center gap-2">
        <LayoutIcon aria-hidden="true" class="size-4 shrink-0 text-ink" />
        <div class="min-w-0 flex-1 border-b border-edge-muted focus-within:border-accent">
          <Input
            variant="bare"
            maxLength={120}
            size="md"
            ref={(input) =>
              onElementConnect(input, () => {
                if (props.mode() === 'new') input.focus();
              })
            }
            class="ph-no-capture min-w-0 w-full truncate rounded-none px-0 text-base placeholder:text-base font-semibold"
            aria-label={props.labels?.name ?? t('create.taskTemplateName')}
            placeholder={placeholder()}
            autocomplete="off"
            data-1p-ignore
            value={props.name()}
            disabled={props.saving()}
            onInput={(event) => props.onNameChange(event.currentTarget.value)}
          />
        </div>
      </div>
    </Show>
  );
}
