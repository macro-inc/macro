import { t } from '@app/lib/i18n';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { ListNavActions } from '@core/util/useListKeyBindings';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import CheckCircleIcon from '@icon/system/regular/check-circle.svg';
import CircleDashedEmpty from '@icon/system/regular/circle-dashed.svg';
import MinusCircleIcon from '@icon/system/regular/minus-circle.svg';
import XIcon from '@icon/system/regular/x.svg';
import {
  Button,
  CommandMenuList,
  CommandMenuShell,
  createCommandListController,
  Dialog,
  Hotkey,
  Input,
  SingleSelectCheck,
} from '@ui';
import {
  createMemo,
  createSignal,
  createUniqueId,
  Match,
  onCleanup,
  onMount,
  type Setter,
  Show,
  Switch,
} from 'solid-js';
import type {
  Property,
  PropertyApiValues,
  PropertyDefinitionDomain,
} from '../types';
import { PropertyDataTypeIcon } from '../utils/PropertyDataTypeIcon';
import { propertyDisplayName } from '../utils/system-labels';
import {
  getExistingBooleanValue,
  getExistingTextOrNumberValue,
  resolveScalarSubmit,
  type ScalarInputPropertyValueType,
} from './scalar-value';

function isImeComposing(event: KeyboardEvent): boolean {
  return event.isComposing || event.keyCode === 229;
}

function ScalarPropertyHeader(props: {
  property: Property | PropertyDefinitionDomain;
  onBack?: () => void;
}) {
  return (
    <CommandMenuShell.Header class="my-0 gap-2.5 px-4 py-2.5">
      <Show when={props.onBack}>
        {(onBack) => (
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label={t('taskProperties.backToProperties')}
            tooltip={t('taskProperties.backToProperties')}
            onClick={() => onBack()()}
            class="-ml-1.5 shrink-0"
          >
            <ArrowLeftIcon class="size-3.5 shrink-0 pointer-events-none" />
          </Button>
        )}
      </Show>
      <PropertyDataTypeIcon
        property={props.property}
        class="size-4 shrink-0 text-ink-muted"
      />
      <Dialog.Title
        as="span"
        class="min-w-0 flex-1 truncate text-sm font-semibold text-ink"
      >
        {propertyDisplayName(props.property)}
      </Dialog.Title>
      <Dialog.CloseButton
        aria-label={t('common.close')}
        tooltip={t('common.close')}
        as={Button}
        variant="ghost"
        size="icon-sm"
      >
        <XIcon class="size-3.5 touch:size-5 shrink-0 pointer-events-none" />
      </Dialog.CloseButton>
    </CommandMenuShell.Header>
  );
}

/**
 * Direct value editor for STRING and NUMBER properties. Shows the property
 * identity once in the header and a dedicated input + Save/Clear controls in
 * the body instead of a single-row search list.
 */
export function ScalarPropertyEditor(props: {
  property: Property | PropertyDefinitionDomain;
  valueType: ScalarInputPropertyValueType;
  selectedEntityCount: number;
  onSave: (apiValues: PropertyApiValues) => void;
  setKeybindings: (binding: ListNavActions | undefined) => void;
  onBack?: () => void;
  registerFocus?: (focus: (() => void) | undefined) => void;
}) {
  const existingValue = createMemo(() =>
    props.selectedEntityCount === 1
      ? getExistingTextOrNumberValue(props.property)
      : null
  );
  const hasExistingValue = () => existingValue() !== null;

  // Derive the shown value from the saved property until the user edits, so
  // late-arriving reads and clears stay in sync without effect-copying state.
  const [editedDraft, setEditedDraft] = createSignal<string | null>(null);
  const [submitAttempted, setSubmitAttempted] = createSignal(false);
  const draft = () =>
    editedDraft() ?? (existingValue() !== null ? String(existingValue()) : '');

  const errorId = createUniqueId();
  let inputRef: HTMLInputElement | undefined;

  // Scalar inputs own Enter and arrow keys natively so focused header/Clear
  // buttons work normally with keyboard navigation.
  props.setKeybindings(undefined);

  const focusInput = () => {
    if (!inputRef) return;
    inputRef.focus();
    if (inputRef.value.length > 0) {
      inputRef.select();
    }
  };

  props.registerFocus?.(focusInput);
  onCleanup(() => props.registerFocus?.(undefined));

  onMount(() => {
    if (!isTouchDevice()) {
      focusInput();
    }
  });

  const resolution = createMemo(() =>
    resolveScalarSubmit({
      valueType: props.valueType,
      rawValue: draft(),
      hasExistingValue: hasExistingValue(),
    })
  );

  const validationError = () => {
    const res = resolution();
    if (res.kind === 'invalid') return res.message;
    if (res.kind === 'incomplete' && submitAttempted()) return res.message;
    return null;
  };

  const canSubmit = () => {
    const kind = resolution().kind;
    return kind === 'save' || kind === 'clear';
  };

  const isClearingOnSubmit = () => resolution().kind === 'clear';
  const showSeparateClearButton = () =>
    hasExistingValue() && draft().trim().length > 0;

  const submit = () => {
    const res = resolution();
    if (res.kind === 'save' || res.kind === 'clear') {
      props.onSave(res.apiValue);
      return;
    }
    if (res.kind === 'incomplete' || res.kind === 'invalid') {
      setSubmitAttempted(true);
    }
  };

  const clearExisting = () => {
    if (!hasExistingValue()) return;
    props.onSave({ valueType: props.valueType, value: null });
  };

  const handleKeyDown = (event: KeyboardEvent) => {
    if (isImeComposing(event)) {
      if (event.key === 'Enter') event.preventDefault();
      if (event.key === 'Escape') event.stopPropagation();
      return;
    }

    if (event.key === 'Enter') {
      event.preventDefault();
      submit();
      return;
    }

    if (
      event.key === 'Backspace' &&
      !event.repeat &&
      !event.metaKey &&
      !event.ctrlKey &&
      !event.altKey &&
      event.currentTarget instanceof HTMLInputElement &&
      event.currentTarget.value === '' &&
      props.onBack
    ) {
      event.preventDefault();
      props.onBack();
    }
  };

  const isNumber = () => props.valueType === 'NUMBER';

  return (
    <>
      <ScalarPropertyHeader property={props.property} onBack={props.onBack} />
      <CommandMenuShell.Body>
        <form
          class="flex flex-col gap-1.5 px-4 py-3.5"
          onSubmit={(event) => {
            event.preventDefault();
            submit();
          }}
        >
          <div class="flex items-center gap-2 mobile:flex-col mobile:items-stretch mobile:gap-3">
            <Input
              ref={(el) => {
                inputRef = el;
              }}
              type="text"
              inputMode={isNumber() ? 'decimal' : undefined}
              size="md"
              variant="outline"
              aria-label={propertyDisplayName(props.property)}
              aria-invalid={validationError() ? true : undefined}
              aria-describedby={validationError() ? errorId : undefined}
              placeholder={
                isNumber()
                  ? t('taskProperties.enterNumber')
                  : t('taskProperties.typeValue')
              }
              value={draft()}
              onInput={(event) => {
                setSubmitAttempted(false);
                setEditedDraft(event.currentTarget.value);
              }}
              onKeyDown={handleKeyDown}
              class="min-w-0 flex-1 mobile:flex-none"
            />
            <div class="flex shrink-0 items-center justify-end gap-2">
              <Show when={showSeparateClearButton()}>
                <Button
                  type="button"
                  variant="ghost"
                  size="md"
                  onClick={clearExisting}
                >
                  {t('common.clear')}
                </Button>
              </Show>
              <Button
                type="submit"
                variant="primary"
                size="md"
                class="gap-2"
                disabled={!canSubmit()}
              >
                {isClearingOnSubmit()
                  ? t('common.clear')
                  : t('taskProperties.save')}
                <Hotkey shortcut="enter" theme="current" />
              </Button>
            </div>
          </div>
          <Show when={validationError()}>
            {(message) => (
              <p
                id={errorId}
                role="alert"
                class="px-1 text-xs text-failure-ink"
              >
                {message()}
              </p>
            )}
          </Show>
        </form>
      </CommandMenuShell.Body>
    </>
  );
}

type BooleanRow =
  | { type: 'value'; value: boolean; label: string; shortcut: string }
  | { type: 'clear' };

/**
 * Direct selectable editor for BOOLEAN properties (True / False, plus Clear
 * when a value is already set).
 */
export function BooleanPropertyEditor(props: {
  property: Property | PropertyDefinitionDomain;
  selectedEntityCount: number;
  onSave: (apiValues: PropertyApiValues) => void;
  setKeybindings: (binding: ListNavActions | undefined) => void;
  onBack?: () => void;
  registerFocus?: (focus: (() => void) | undefined) => void;
}) {
  const existingValue = createMemo(() =>
    props.selectedEntityCount === 1
      ? getExistingBooleanValue(props.property)
      : null
  );

  // Derive the highlighted index from the saved value until the user moves it.
  const [movedIndex, setMovedIndex] = createSignal<number | null>(null);
  const selectedIndex = () =>
    movedIndex() ?? (existingValue() === false ? 1 : 0);

  let containerRef: HTMLDivElement | undefined;

  const focusContainer = () => {
    containerRef?.focus();
  };

  props.registerFocus?.(focusContainer);
  onCleanup(() => props.registerFocus?.(undefined));

  onMount(() => {
    if (!isTouchDevice()) {
      focusContainer();
    }
  });

  const rows = createMemo<BooleanRow[]>(() => {
    const base: BooleanRow[] = [
      {
        type: 'value',
        value: true,
        label: t('taskProperties.valueTrue'),
        shortcut: '1',
      },
      {
        type: 'value',
        value: false,
        label: t('taskProperties.valueFalse'),
        shortcut: '2',
      },
    ];
    if (existingValue() !== null) {
      base.push({ type: 'clear' });
    }
    return base;
  });

  const selectRow = (row: BooleanRow) => {
    if (row.type === 'clear') {
      props.onSave({ valueType: 'BOOLEAN', value: null });
      return;
    }
    props.onSave({ valueType: 'BOOLEAN', value: row.value });
  };

  const setSelectedIndex: Setter<number> = (next) => {
    const resolved = typeof next === 'function' ? next(selectedIndex()) : next;
    setMovedIndex(() => resolved);
    return resolved;
  };

  const listController = createCommandListController({
    items: rows,
    selectedIndex,
    setSelectedIndex,
    onSelect: selectRow,
  });

  // Boolean list handles navigation on its focusable container so header
  // buttons (Back / Close) retain native Enter activation when focused via Tab.
  props.setKeybindings(undefined);

  const handleKeyDown = (event: KeyboardEvent) => {
    if (event.key === 'ArrowDown' || (event.key === 'j' && event.ctrlKey)) {
      event.preventDefault();
      listController.selectNext();
      return;
    }
    if (event.key === 'ArrowUp' || (event.key === 'k' && event.ctrlKey)) {
      event.preventDefault();
      listController.selectPrevious();
      return;
    }
    if (event.key === 'Enter') {
      event.preventDefault();
      listController.selectSelected();
      return;
    }

    if (event.metaKey || event.ctrlKey || event.altKey) return;

    const key = event.key.toLowerCase();
    if (key === '1' || key === 't' || key === 'y') {
      event.preventDefault();
      props.onSave({ valueType: 'BOOLEAN', value: true });
      return;
    }
    if (key === '2' || key === 'f' || key === 'n') {
      event.preventDefault();
      props.onSave({ valueType: 'BOOLEAN', value: false });
      return;
    }
    if (event.key === 'Backspace' && !event.repeat && props.onBack) {
      event.preventDefault();
      props.onBack();
    }
  };

  return (
    <>
      <ScalarPropertyHeader property={props.property} onBack={props.onBack} />
      <CommandMenuShell.Body>
        <div
          ref={(el) => {
            containerRef = el;
          }}
          tabIndex={0}
          aria-label={t('taskProperties.propertyOptionsLabel', {
            property: propertyDisplayName(props.property),
          })}
          aria-activedescendant={`property-boolean-option-${selectedIndex()}`}
          class="rounded-lg outline-none keyboard-focus:focus-visible:outline-2 keyboard-focus:focus-visible:-outline-offset-2 keyboard-focus:focus-visible:outline-edge-focus"
          onKeyDown={handleKeyDown}
        >
          <CommandMenuList
            items={rows()}
            selectedIndex={selectedIndex()}
            scrollSelectedIntoView={listController.shouldScrollSelectedIntoView()}
            itemId={(_, index) => `property-boolean-option-${index}`}
            beforeItem={(row) =>
              row.type === 'clear' ? (
                <div class="mx-2 my-1 h-px bg-edge-muted/50" />
              ) : null
            }
            onSelect={(row) => selectRow(row)}
            onItemMouseMove={(index) =>
              listController.setSelectedIndexFromPointer(index)
            }
          >
            {(row) => (
              <Switch>
                <Match when={row.type === 'clear'}>
                  <CircleDashedEmpty class="size-4 shrink-0 text-ink-muted opacity-50" />
                  <span class="min-w-0 flex-1 truncate text-sm font-medium text-ink-muted">
                    {t('taskProperties.clearValue')}
                  </span>
                </Match>
                <Match when={row.type === 'value' && row}>
                  {(option) => (
                    <>
                      <Show
                        when={option().value}
                        fallback={
                          <MinusCircleIcon class="size-4 shrink-0 text-ink-muted opacity-70" />
                        }
                      >
                        <CheckCircleIcon class="size-4 shrink-0 text-ink-muted opacity-70" />
                      </Show>
                      <span class="min-w-0 flex-1 truncate text-sm font-medium">
                        {option().label}
                      </span>
                      <SingleSelectCheck
                        active={existingValue() === option().value}
                      />
                      <div class="text-xxs px-1.5 py-0.5 border border-edge-muted text-ink-muted font-mono rounded-xs">
                        <Hotkey shortcut={option().shortcut} />
                      </div>
                    </>
                  )}
                </Match>
              </Switch>
            )}
          </CommandMenuList>
        </div>
      </CommandMenuShell.Body>
    </>
  );
}
