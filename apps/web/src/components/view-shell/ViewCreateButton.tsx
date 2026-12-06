import { t } from '@app/lib/i18n';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import { createElementSize } from '@solid-primitives/resize-observer';
import { Button, type ButtonProps, cn } from '@ui';
import { createSignal, Show, splitProps } from 'solid-js';
import { ViewSidebar } from './ViewSidebar';

/**
 * Shared desktop New action, including polymorphic dropdown triggers. Inside
 * an `@container/split-header` 600px or narrower it shows only its icon (and
 * its caret, for a menu), unless the host controls fitting with `iconOnly`.
 */
export function ViewCreateButton(
  props: ButtonProps & {
    presentation?: 'sidebar' | 'toolbar';
    menu?: boolean;
    iconOnly?: boolean;
  }
) {
  const [local, rest] = splitProps(props, [
    'presentation',
    'menu',
    'iconOnly',
    'class',
    'children',
    'aria-label',
    'tooltip',
  ]);
  const sidebar = () => local.presentation === 'sidebar';
  const label = () => local['aria-label'] ?? t('create.new');
  const [labelElement, setLabelElement] = createSignal<HTMLSpanElement>();
  const labelSize = createElementSize(labelElement);
  // A plain accessor: a conditional written in the JSX prop compiles to a
  // memo, which Tooltip's event handlers would create outside any root.
  const tooltip = () => {
    if (sidebar() || typeof local.tooltip === 'object') return local.tooltip;
    if (local.tooltip && local.tooltip !== t('create.new')) {
      return local.tooltip;
    }
    return {
      content: local.tooltip ?? label(),
      get disabled() {
        const element = labelElement();
        return (
          !local.iconOnly &&
          (labelSize.width ?? 0) > 0 &&
          !!element &&
          element.scrollWidth <= element.clientWidth
        );
      },
    };
  };

  return (
    <Button
      {...rest}
      variant="secondary"
      finish="raised"
      size={local.iconOnly ? 'icon-md' : 'md'}
      aria-label={label()}
      tooltip={tooltip()}
      class={cn(
        sidebar() &&
          'h-(--sidebar-row-height) w-full min-w-0 justify-start gap-(--sidebar-label-gap) px-(--sidebar-item-inset) text-left',
        !sidebar() &&
          local.iconOnly === undefined &&
          !local.menu &&
          '@max-[600px]/split-header:w-8 @max-[600px]/split-header:px-0',
        local.class
      )}
    >
      <Show when={sidebar()} fallback={<PlusIcon class="size-4" />}>
        <ViewSidebar.Icon>
          <PlusIcon class="size-4" />
        </ViewSidebar.Icon>
      </Show>
      <Show when={!local.iconOnly}>
        <span
          ref={setLabelElement}
          class={cn(
            'truncate',
            !sidebar() &&
              local.iconOnly === undefined &&
              '@max-[600px]/split-header:hidden'
          )}
        >
          {t('create.new')}
        </span>
      </Show>
      <Show when={local.menu && !local.iconOnly}>
        <Show when={sidebar()} fallback={<CaretDownIcon class="size-3" />}>
          <ViewSidebar.Trailing>
            <CaretDownIcon class="size-3" />
          </ViewSidebar.Trailing>
        </Show>
      </Show>
    </Button>
  );
}
