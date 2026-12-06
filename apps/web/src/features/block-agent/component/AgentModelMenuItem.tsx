import {
  ModelRow,
  type ModelRowProps,
} from '@core/component/AI/component/input/ModelCatalogPicker';
import { ModelIcon } from '@core/component/AI/component/ProviderIcon';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import CaretRight from '@icon/system/regular/caret-right.svg';
import Check from '@icon/system/regular/check.svg';
import { useAgentCapabilitiesQuery } from '@queries/agents/capabilities';
import { providerCredentialRejectedMessage } from '@queries/agents/probe-errors';
import { Dropdown } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { createSignal, For, Show, Suspense } from 'solid-js';
import {
  type EffortChoice,
  effortConfigOption,
  type SelectSessionConfigOption,
} from '../state/session-config';

/** Discover only the hovered model; a live session's current snapshot takes precedence. */
export function AgentModelMenuItem(
  props: ModelRowProps & {
    harness?: string;
    effort?: SelectSessionConfigOption;
    effortValue?: string;
    onSelectEffort: (effort: EffortChoice) => void;
  }
) {
  const discoverable = () =>
    ['cursor', 'in-memory', 'macro-inmem'].includes(props.harness ?? '');
  return (
    <Show
      when={discoverable() || props.effort}
      fallback={<ModelRow {...props} />}
    >
      <EffortModelSubmenu {...props} />
    </Show>
  );
}

function EffortModelSubmenu(
  props: ModelRowProps & {
    harness?: string;
    effort?: SelectSessionConfigOption;
    effortValue?: string;
    onSelectEffort: (effort: EffortChoice) => void;
  }
) {
  const [open, setOpen] = createSignal(false);
  const query = useAgentCapabilitiesQuery(() => {
    const harness =
      props.harness === 'macro-inmem' ? 'in-memory' : props.harness;
    return open() &&
      !props.effort &&
      (harness === 'cursor' || harness === 'in-memory')
      ? { harness, model: props.option.id }
      : undefined;
  });
  const effort = () =>
    props.effort ??
    (query.isSuccess
      ? effortConfigOption(query.data.configOptions)
      : undefined);
  return (
    <Dropdown.Sub open={open()} onOpenChange={setOpen} overlap>
      <Dropdown.SubTrigger
        disabled={props.disabled}
        class="min-h-8 gap-2"
        textValue={props.option.label}
        title={props.option.description ?? props.option.label}
        onKeyDown={(event) => {
          if (props.disabled) return;
          if (event.key === 'Enter' || event.key === ' ') {
            event.preventDefault();
            event.stopPropagation();
            props.onSelect();
          }
        }}
        onClick={() => {
          if (props.disabled) return;
          if (!isTouchDevice()) props.onSelect();
        }}
      >
        <ModelIcon model={props.option.id} />
        <span class="min-w-0 flex-1 whitespace-normal wrap-anywhere text-sm">
          {props.option.label}
        </span>
        <Show when={props.hint}>
          <span class="shrink-0 text-xs text-ink-extra-muted">
            {props.hint}
          </span>
        </Show>
        <Show when={props.selected}>
          <Check class="size-3.5 shrink-0 text-accent" />
        </Show>
        <CaretRight class="size-3 shrink-0 text-ink-muted" />
      </Dropdown.SubTrigger>
      <Dropdown.SubContent
        aria-label={`Effort for ${props.option.label}`}
        class="w-48 max-w-[calc(100vw-1rem)] max-h-[var(--kb-popper-content-available-height)] overflow-y-auto overscroll-contain"
        onPointerDown={(event: PointerEvent) => event.stopPropagation()}
        onMouseDown={(event: MouseEvent) => event.stopPropagation()}
      >
        <Suspense fallback={null}>
          <Dropdown.Group>
            <Dropdown.Item
              closeOnSelect
              class="whitespace-normal wrap-anywhere"
              onSelect={props.onSelect}
            >
              Use {props.option.label}
            </Dropdown.Item>
            <Dropdown.GroupLabel>Reasoning effort</Dropdown.GroupLabel>
            <Show
              when={effort()}
              fallback={
                <Show
                  when={!query.isFetching}
                  fallback={
                    <Skeleton.Root
                      label="Loading effort options"
                      class="flex flex-col"
                    >
                      <For each={[72, 96, 64]}>
                        {(width) => (
                          <span class="flex h-8 items-center px-2">
                            <Skeleton.Line size="sm" width={width} />
                          </span>
                        )}
                      </For>
                    </Skeleton.Root>
                  }
                >
                  <div role="status" class="px-2 py-2 text-xs text-ink-muted">
                    {query.isError
                      ? (providerCredentialRejectedMessage(query.error) ??
                        'Effort options unavailable.')
                      : 'No effort options for this model.'}
                  </div>
                </Show>
              }
            >
              {(config) => (
                <For each={config().options}>
                  {(option) => (
                    <Dropdown.Item
                      closeOnSelect
                      title={option.description ?? undefined}
                      onSelect={() => {
                        props.onSelectEffort({
                          configId: config().id,
                          value: option.value,
                          name: option.name,
                        });
                        props.onClose?.();
                      }}
                    >
                      <span class="min-w-0 flex-1 whitespace-normal wrap-anywhere">
                        {option.name}
                      </span>
                      <Show
                        when={
                          props.selected &&
                          option.value ===
                            (props.effortValue ?? config().currentValue)
                        }
                      >
                        <Check class="size-3.5 text-accent" />
                      </Show>
                    </Dropdown.Item>
                  )}
                </For>
              )}
            </Show>
          </Dropdown.Group>
        </Suspense>
      </Dropdown.SubContent>
    </Dropdown.Sub>
  );
}
