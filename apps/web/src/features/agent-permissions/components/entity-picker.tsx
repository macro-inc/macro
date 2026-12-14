import { t } from '@app/lib/i18n';
import MagnifyingGlassIcon from '@icon/system/regular/magnifying-glass.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import { Dropdown, InputGroup } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { type EntityOption, filterEntityOptions } from '../core/policy-table';
import { EntityIcon } from './entity-icon';

/**
 * "+ Add exception": a menu of the entities still following the default,
 * with a search field (the SDK has dozens).
 */
export function EntityPicker(props: {
  options: readonly EntityOption[];
  disabled?: boolean;
  onPick: (option: EntityOption) => void;
}) {
  const [open, setOpen] = createSignal(false);
  const [search, setSearch] = createSignal('');
  const matches = () => filterEntityOptions(props.options, search());
  const changeOpen = (next: boolean) => {
    setOpen(next);
    if (!next) setSearch('');
  };
  const pick = (option: EntityOption) => {
    changeOpen(false);
    props.onPick(option);
  };
  return (
    <Dropdown open={open()} onOpenChange={changeOpen}>
      <Dropdown.Trigger variant="ghost" size="sm" disabled={props.disabled}>
        <PlusIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />
        {t('agentPermissions.addException')}
      </Dropdown.Trigger>
      <Dropdown.Content
        class="min-w-64 max-w-[min(20rem,calc(100vw-1rem))] max-h-none"
        portalScope="local"
      >
        <div class="p-1">
          <InputGroup size="sm">
            <InputGroup.Addon align="inline-start">
              <MagnifyingGlassIcon class="size-3.5 text-ink-muted" />
            </InputGroup.Addon>
            <InputGroup.Input
              ref={(element) => requestAnimationFrame(() => element.focus())}
              aria-label={t('agentPermissions.searchEntities')}
              placeholder={t('agentPermissions.searchEntities')}
              value={search()}
              onInput={(event) => setSearch(event.currentTarget.value)}
              onKeyDown={(event) => {
                // Typed characters go to the field, not the menu's typeahead;
                // arrows and Escape still drive the menu.
                if (event.key === 'Escape' || event.key.startsWith('Arrow')) {
                  return;
                }
                event.stopPropagation();
                const first = matches()[0];
                if (event.key === 'Enter' && first) pick(first);
              }}
            />
          </InputGroup>
        </div>
        <div class="max-h-72 overflow-y-auto">
          <Dropdown.Group>
            <For each={matches()}>
              {(option) => (
                <Dropdown.Item onSelect={() => pick(option)}>
                  <EntityIcon entity={option.entity} />
                  <span class="min-w-0 flex-1 truncate">{option.label}</span>
                </Dropdown.Item>
              )}
            </For>
          </Dropdown.Group>
          <Show when={matches().length === 0}>
            <p class="px-3 py-2 text-sm text-ink-muted">
              {t('agentPermissions.noEntityMatches')}
            </p>
          </Show>
        </div>
      </Dropdown.Content>
    </Dropdown>
  );
}
