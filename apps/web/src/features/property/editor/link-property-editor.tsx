import { t } from '@app/lib/i18n';
import type { ListNavActions } from '@core/util/useListKeyBindings';
import CircleDashedEmpty from '@icon/system/regular/circle-dashed.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import {
  CommandMenuEmptyState,
  CommandMenuList,
  createCommandListController,
} from '@ui';
import type { Result } from 'neverthrow';
import {
  type Accessor,
  createEffect,
  createMemo,
  Match,
  on,
  type Setter,
  Show,
  Switch,
} from 'solid-js';
import type {
  Property,
  PropertyApiValues,
  PropertyDefinitionDomain,
} from '../types';
import {
  addLinkValue,
  type LinkValueError,
  linkValueErrorMessage,
  normalizeLinkInput,
  removeLinkValue,
} from '../utils/linkValues';
import { PropertyDataTypeIcon } from '../utils/PropertyDataTypeIcon';
import {
  propertyDisplayName,
  propertyNameInSentence,
} from '../utils/system-labels';
import { createGuardedHighlight } from './guarded-highlight';
import { type SavedValueState, SavedValueStatus } from './saved-value-status';

type LinkPropertyRow =
  | { type: 'set'; url: string; next: Result<string[], LinkValueError> }
  | { type: 'link'; url: string }
  | { type: 'clear' };

/**
 * Sets, replaces, removes and clears a Link property's links from the property
 * editor's search field, with the property row's validation and value shape.
 */
export function LinkPropertyEditor(props: {
  property: Property | PropertyDefinitionDomain;
  searchValue: Accessor<string>;
  selectedIndex: Accessor<number>;
  setSelectedIndex: Setter<number>;
  onSave: (
    apiValues: PropertyApiValues,
    event?: KeyboardEvent | MouseEvent
  ) => void;
  setKeybindings: (binding: ListNavActions) => void;
  setPlaceholder: Setter<string>;
  selectedEntityCount: number;
  /** Whether the item's saved links have been read; see `PropertyValueEditor`. */
  savedValueState: SavedValueState;
}) {
  // Only one item's links can be listed. For several items a typed link
  // replaces each item's value, as the select and entity editors do.
  const links = (): string[] => {
    const property = props.property;
    if (props.selectedEntityCount !== 1) return [];
    if (!('value' in property) || property.valueType !== 'LINK') return [];
    return property.value ?? [];
  };

  createEffect(() => {
    props.setPlaceholder(
      t('taskProperties.enterUrlFor', {
        property: propertyDisplayName(props.property),
      })
    );
  });

  createEffect(
    on(props.searchValue, () => props.setSelectedIndex(0), { defer: true })
  );

  // Adding to links that haven't been read would save only the new one and
  // drop the rest; a single link is replaced either way.
  const waitsForLinks = () =>
    props.property.isMultiSelect && props.savedValueState !== 'known';

  const rows = createMemo((): LinkPropertyRow[] => {
    const typed = props.searchValue().trim();
    const nextRows: LinkPropertyRow[] = [];
    if (waitsForLinks()) return nextRows;

    if (typed) {
      nextRows.push({
        type: 'set',
        url: normalizeLinkInput(typed),
        next: addLinkValue(links(), typed, props.property.isMultiSelect),
      });
    }

    for (const url of links()) nextRows.push({ type: 'link', url });
    if (links().length > 1) nextRows.push({ type: 'clear' });

    return nextRows;
  });

  // Every save closes the editor, as the text editor's do: the links listed
  // come from the property, which a save only updates once it lands.
  const saveLinks = (values: string[] | null) => {
    props.onSave({ valueType: 'LINK', values });
  };

  const selectRow = (row: LinkPropertyRow) => {
    if (row.type === 'set') {
      if (row.next.isOk()) saveLinks(row.next.value);
      return;
    }

    if (row.type === 'link') {
      saveLinks(removeLinkValue(links(), row.url));
      return;
    }

    saveLinks(null);
  };

  const listController = createCommandListController({
    items: rows,
    selectedIndex: props.selectedIndex,
    setSelectedIndex: props.setSelectedIndex,
  });

  // With nothing typed every row removes a link, so Enter on an empty field
  // must not delete one.
  const highlight = createGuardedHighlight({
    rows,
    guarded: () => !props.searchValue().trim(),
    searchValue: props.searchValue,
    selectedIndex: props.selectedIndex,
    listController,
  });

  props.setKeybindings({
    select: () => {
      const row = rows()[highlight.highlightedIndex()];
      if (row) selectRow(row);
    },
    next: highlight.selectNext,
    previous: highlight.selectPrevious,
  });

  const addsToLinks = () => props.property.isMultiSelect && links().length > 0;

  return (
    <Show
      when={rows().length > 0}
      fallback={
        <Show
          when={waitsForLinks()}
          fallback={
            <CommandMenuEmptyState>
              {t('taskProperties.typeOrPasteUrl')}
            </CommandMenuEmptyState>
          }
        >
          <SavedValueStatus
            state={props.savedValueState}
            valuesLabel={t('entityActions.propertyLinks')}
          />
        </Show>
      }
    >
      <CommandMenuList
        items={rows()}
        selectedIndex={highlight.highlightedIndex()}
        scrollSelectedIntoView={listController.shouldScrollSelectedIntoView()}
        itemId={(_, index) => `property-value-option-${index}`}
        itemDisabled={(row) => row.type === 'set' && row.next.isErr()}
        onSelect={(row) => selectRow(row)}
        onItemMouseMove={highlight.selectFromPointer}
      >
        {(row) => (
          <Switch>
            <Match when={row.type === 'set' && row}>
              {(setRow) => (
                <>
                  <PropertyDataTypeIcon
                    property={props.property}
                    class="opacity-50"
                  />
                  <Show
                    when={setRow().next.match(
                      () => undefined,
                      linkValueErrorMessage
                    )}
                    fallback={
                      <span class="min-w-0 flex-1 truncate text-left text-sm font-medium">
                        <Show
                          when={addsToLinks()}
                          fallback={
                            <>
                              {t('taskProperties.setLinkTo', {
                                property: propertyDisplayName(props.property),
                              })}{' '}
                              <span class="text-ink-muted">{setRow().url}</span>
                            </>
                          }
                        >
                          {t('taskProperties.addLink')}{' '}
                          <span class="text-ink-muted">{setRow().url}</span>
                        </Show>
                      </span>
                    }
                  >
                    {(message) => (
                      <span class="min-w-0 flex-1 truncate text-left text-sm text-failure-ink">
                        {message()}
                      </span>
                    )}
                  </Show>
                </>
              )}
            </Match>
            <Match when={row.type === 'link' && row}>
              {(linkRow) => (
                <>
                  <LinkIcon class="size-4 shrink-0 text-ink-muted" />
                  <span class="min-w-0 flex-1 truncate text-left text-sm">
                    {linkRow().url}
                  </span>
                  <span class="shrink-0 text-xs text-ink-muted">
                    {t('taskProperties.remove')}
                  </span>
                </>
              )}
            </Match>
            <Match when={row.type === 'clear'}>
              <CircleDashedEmpty class="size-4 text-ink-muted opacity-50" />
              <span class="min-w-0 flex-1 truncate text-left text-ink-muted">
                {t('taskProperties.clearAll', {
                  property: propertyNameInSentence(props.property),
                })}
              </span>
            </Match>
          </Switch>
        )}
      </CommandMenuList>
    </Show>
  );
}
