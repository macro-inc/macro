import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import CaretLeftIcon from '@icon/system/regular/caret-left.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import XIcon from '@icon/system/regular/x.svg';
import { useCreatePropertyDefinitionMutation } from '@queries/properties/definitions';
import { useCurrentTeamQuery } from '@queries/team/teams';
import type { CreatePropertyScope } from '@service-properties/generated/schemas/createPropertyScope';
import { Button, cn, Hotkey, Tabs } from '@ui';
import { createSignal, For, onMount, Show } from 'solid-js';
import { createStore } from 'solid-js/store';
import { usePropertiesContext } from '../../context/PropertiesContext';
import { createPropertyErrorMessage } from '../../utils/create-property-error';
import { getPropertyDataTypeDropdownOptions } from '../../utils/display';
import { PropertyDataTypeIcon } from '../../utils/PropertyDataTypeIcon';
import {
  buildPropertyDataType,
  hasDuplicateOptionValues,
  type PropertyTypeValue,
  propertyTypeIconProperty,
  propertyTypeTakesMulti,
  propertyTypeTakesOptions,
  uniqueOptionValues,
} from '../../utils/property-data-type';

export type CreateStep = 'create' | 'options';

const TYPE_OPTIONS = getPropertyDataTypeDropdownOptions();
const GRID_COLUMNS = 2;
const INPUT_CLASS =
  'h-8 w-full min-w-0 rounded-md border border-edge-muted bg-transparent px-2 text-sm text-ink outline-none placeholder:text-ink-placeholder focus:border-accent';

type Form = {
  name: string;
  type: PropertyTypeValue;
  multi: boolean;
  owner: CreatePropertyScope;
  options: string[];
  draftOption: string;
  error: string | undefined;
};

/**
 * Step two of Add property: name, type and owner, then the options of an
 * option type. Cmd+Enter (Ctrl+Enter) creates from anywhere in the step.
 */
export function CreatePropertyForm(props: {
  initialName: string;
  step: CreateStep;
  onStep: (step: CreateStep) => void;
  onBack: () => void;
  defaultOwner: CreatePropertyScope | undefined;
  onOwnerChosen: (owner: CreatePropertyScope) => void;
  onCreated: (definitionId: string) => void;
  /** True while a create is in flight; the popover stays open until it lands. */
  onBusy: (busy: boolean) => void;
}) {
  const [form, setForm] = createStore<Form>({
    name: props.initialName,
    type: 'string',
    multi: false,
    owner: props.defaultOwner ?? 'team',
    options: [],
    draftOption: '',
    error: undefined,
  });
  const teamQuery = useCurrentTeamQuery();
  const hasTeam = () => Boolean(teamQuery.data?.team);
  const scope = (): CreatePropertyScope =>
    form.owner === 'team' && hasTeam() ? 'team' : 'user';
  const takesOptions = () => propertyTypeTakesOptions(form.type);
  const isNumberOptions = () => form.type === 'select_number';

  const ctx = usePropertiesContext();
  const mutation = useCreatePropertyDefinitionMutation();

  // Options as created: the added ones and the one still being typed.
  const optionValues = () => [...form.options, form.draftOption];

  const optionError = (): string | undefined => {
    if (!isNumberOptions()) return undefined;
    const bad = uniqueOptionValues(optionValues()).some(
      (value) => !Number.isFinite(Number(value))
    );
    return bad ? t('propertyPopover.invalidNumberOption') : undefined;
  };

  const canCreate = () => {
    if (!form.name.trim() || mutation.isPending) return false;
    if (props.step === 'create') return true;
    const options = uniqueOptionValues(optionValues());
    return (
      options.length > 0 &&
      !hasDuplicateOptionValues(form.options) &&
      !optionError()
    );
  };

  const create = () => {
    const name = form.name.trim();
    if (!name || mutation.isPending) return;
    if (props.step === 'create' && takesOptions()) {
      props.onStep('options');
      return;
    }
    if (!canCreate()) return;
    const owner = scope();
    const interaction = beginInteraction('property.add.create', {
      attributes: {
        'property.type': form.type,
        'property.scope': owner,
        'entity.type': ctx.entityType,
        ...(ctx.entityId ? { 'entity.id': ctx.entityId } : {}),
      },
    });
    setForm('error', undefined);
    props.onBusy(true);
    // A form closed by its own success never hears onSettled; each outcome
    // releases the popover itself.
    const settle = () => {
      props.onBusy(false);
      interaction.end();
    };
    // The write runs in the interaction's trace.
    interaction.span.run(() =>
      mutation.mutate(
        {
          body: {
            scope: owner,
            display_name: name,
            data_type: buildPropertyDataType(form.type, {
              multi: form.multi,
              optionValues: optionValues(),
            }),
          },
        },
        {
          onSuccess: (definition) => {
            interaction.span.setAttr('property.definition_id', definition.id);
            settle();
            props.onOwnerChosen(owner);
            props.onCreated(definition.id);
          },
          onError: (error) => {
            interaction.span.error(error);
            settle();
            setForm('error', createPropertyErrorMessage(error, name));
          },
        }
      )
    );
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.isComposing || event.keyCode === 229) return;
    if (event.key !== 'Enter') return;
    // Enter on a type chooses it and goes on, like Enter in the name field.
    const onType =
      event.target instanceof HTMLElement &&
      event.target.getAttribute('role') === 'radio';
    if (event.metaKey || event.ctrlKey || onType) {
      event.preventDefault();
      create();
    }
  };

  return (
    <form
      class="flex min-h-0 flex-1 flex-col"
      onKeyDown={onKeyDown}
      onSubmit={(event) => {
        event.preventDefault();
        create();
      }}
    >
      <div class="flex items-center gap-1 p-2 pb-1">
        <button
          type="button"
          class="flex size-7 shrink-0 items-center justify-center rounded-md text-ink-muted hover:bg-hover hover:text-ink"
          aria-label={t('propertyPopover.back')}
          disabled={mutation.isPending}
          onClick={() =>
            props.step === 'options' ? props.onStep('create') : props.onBack()
          }
        >
          <CaretLeftIcon class="size-3.5" />
        </button>
        <Show
          when={props.step === 'create'}
          fallback={
            <p class="min-w-0 flex-1 truncate px-1 text-sm font-medium text-ink">
              {t('propertyPopover.optionsTitle', { name: form.name.trim() })}
            </p>
          }
        >
          <NameInput
            value={form.name}
            onInput={(name) => {
              setForm({ name, error: undefined });
            }}
          />
        </Show>
      </div>
      <Show
        when={props.step === 'create'}
        fallback={
          <OptionsEditor
            options={form.options}
            draft={form.draftOption}
            numbers={isNumberOptions()}
            onDraft={(draftOption) =>
              setForm({ draftOption, error: undefined })
            }
            onAdd={() => {
              const value = form.draftOption.trim();
              if (!value) return false;
              setForm({
                options: uniqueOptionValues([...form.options, value]),
                draftOption: '',
              });
              return true;
            }}
            onRemove={(value) =>
              setForm(
                'options',
                form.options.filter((option) => option !== value)
              )
            }
          />
        }
      >
        <TypeGrid
          value={form.type}
          onChange={(type) =>
            setForm({
              type,
              error: undefined,
              multi: propertyTypeTakesMulti(type) ? form.multi : false,
            })
          }
        />
        <Show when={propertyTypeTakesMulti(form.type)}>
          <div class="flex items-center justify-between gap-2 px-3 pb-2">
            <span class="text-xs text-ink-muted">
              {t('propertyPopover.selectionLabel')}
            </span>
            <Tabs
              aria-label={t('propertyPopover.selectionLabel')}
              size="sm"
              options={[
                {
                  value: 'single',
                  label: t('propertyPopover.selectionSingle'),
                },
                { value: 'multi', label: t('propertyPopover.selectionMulti') },
              ]}
              value={form.multi ? 'multi' : 'single'}
              onChange={(value) => setForm('multi', value === 'multi')}
            />
          </div>
        </Show>
      </Show>
      <Show when={form.error ?? optionError()}>
        {(message) => (
          <p role="alert" class="px-3 pb-1 text-xs text-failure-ink">
            {message()}
          </p>
        )}
      </Show>
      <div class="flex items-center gap-2 border-t border-edge-muted p-2">
        <Show when={props.step === 'create' && hasTeam()}>
          <Tabs
            aria-label={t('propertyPopover.ownerLabel')}
            size="sm"
            options={[
              { value: 'team', label: t('propertyPopover.ownerTeam') },
              { value: 'user', label: t('propertyPopover.ownerPersonal') },
            ]}
            value={scope()}
            onChange={(owner) => setForm('owner', owner)}
          />
        </Show>
        <Button
          type="submit"
          size="sm"
          class="ml-auto gap-1.5"
          disabled={
            props.step === 'create' && takesOptions()
              ? !form.name.trim()
              : !canCreate()
          }
        >
          <span>
            {props.step === 'create' && takesOptions()
              ? t('propertyPopover.next')
              : t('propertyPopover.create')}
          </span>
          <Hotkey shortcut="cmd+enter" theme="current" />
        </Button>
      </div>
    </form>
  );
}

function NameInput(props: { value: string; onInput: (name: string) => void }) {
  let input: HTMLInputElement | undefined;
  // Focus as it mounts, so keys typed straight after Enter reach it.
  onMount(() => {
    input?.focus();
    input?.select();
  });
  return (
    <input
      ref={input}
      type="text"
      aria-label={t('propertyPopover.nameLabel')}
      placeholder={t('propertyPopover.namePlaceholder')}
      class={INPUT_CLASS}
      value={props.value}
      onInput={(event) => props.onInput(event.currentTarget.value)}
    />
  );
}

/**
 * The types as a two-column radio group: arrows move the choice (Left and
 * Right by one, Up and Down by a row) and only the chosen type is a tab stop.
 */
function TypeGrid(props: {
  value: PropertyTypeValue;
  onChange: (value: PropertyTypeValue) => void;
}) {
  const buttons: HTMLButtonElement[] = [];
  const selectedIndex = () =>
    Math.max(
      TYPE_OPTIONS.findIndex((option) => option.value === props.value),
      0
    );
  const moveTo = (index: number) => {
    const count = TYPE_OPTIONS.length;
    const next = (index + count) % count;
    const option = TYPE_OPTIONS[next];
    if (!option) return;
    props.onChange(option.value);
    buttons[next]?.focus();
  };
  return (
    <div
      role="radiogroup"
      aria-label={t('propertyPopover.typeLabel')}
      class="grid min-h-0 grid-cols-2 gap-0.5 overflow-y-auto overscroll-contain px-1.5 pb-1.5"
      onKeyDown={(event) => {
        const steps: Record<string, number> = {
          ArrowLeft: -1,
          ArrowRight: 1,
          ArrowUp: -GRID_COLUMNS,
          ArrowDown: GRID_COLUMNS,
        };
        const step = steps[event.key];
        if (step === undefined || event.metaKey || event.ctrlKey) return;
        event.preventDefault();
        moveTo(selectedIndex() + step);
      }}
    >
      <For each={TYPE_OPTIONS}>
        {(option, index) => {
          const selected = () => option.value === props.value;
          return (
            <button
              ref={(element) => {
                buttons[index()] = element;
              }}
              type="button"
              role="radio"
              aria-checked={selected()}
              tabIndex={selected() ? 0 : -1}
              class={cn(
                'flex h-8 min-w-0 items-center gap-2 rounded-md px-2 text-left text-sm text-ink outline-none hover:bg-hover focus-visible:bg-hover',
                selected() && 'bg-hover'
              )}
              onClick={() => props.onChange(option.value)}
            >
              <PropertyDataTypeIcon
                property={propertyTypeIconProperty(option.value)}
                class="size-4"
              />
              <span class="min-w-0 flex-1 truncate">{option.label}</span>
              <Show when={selected()}>
                <CheckIcon class="size-3.5 shrink-0 text-accent" />
              </Show>
            </button>
          );
        }}
      </For>
    </div>
  );
}

/** The options of an option type; Enter in the field adds one. */
function OptionsEditor(props: {
  options: readonly string[];
  draft: string;
  numbers: boolean;
  onDraft: (value: string) => void;
  onAdd: () => boolean;
  onRemove: (value: string) => void;
}) {
  const [input, setInput] = createSignal<HTMLInputElement>();
  // Focus as it mounts, so keys typed straight after Next reach it.
  onMount(() => input()?.focus());
  return (
    <div class="flex min-h-0 flex-1 flex-col gap-1 px-2 pb-2">
      <input
        ref={setInput}
        type="text"
        inputMode={props.numbers ? 'decimal' : 'text'}
        aria-label={t('propertyPopover.optionPlaceholder')}
        placeholder={
          props.numbers
            ? t('propertyPopover.numberOptionPlaceholder')
            : t('propertyPopover.optionPlaceholder')
        }
        class={INPUT_CLASS}
        value={props.draft}
        onInput={(event) => props.onDraft(event.currentTarget.value)}
        onKeyDown={(event) => {
          if (event.isComposing || event.keyCode === 229) return;
          if (event.key !== 'Enter' || event.metaKey || event.ctrlKey) return;
          // Enter adds the typed option; with nothing typed it creates.
          if (props.onAdd()) event.preventDefault();
        }}
      />
      <ul
        aria-label={t('propertyPopover.optionsLabel')}
        class="flex min-h-0 flex-col gap-0.5 overflow-y-auto overscroll-contain"
      >
        <For each={props.options}>
          {(value) => (
            <li class="flex h-8 items-center gap-2 rounded-md px-2 text-sm text-ink hover:bg-hover">
              <span class="min-w-0 flex-1 truncate">{value}</span>
              <button
                type="button"
                class="shrink-0 rounded-sm p-1 text-ink-muted hover:text-ink"
                aria-label={t('propertyPopover.removeOption', { value })}
                onClick={() => props.onRemove(value)}
              >
                <XIcon class="size-3" />
              </button>
            </li>
          )}
        </For>
      </ul>
    </div>
  );
}
