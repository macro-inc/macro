import { t } from '@app/lib/i18n';
import { PropertyEntitySelector } from '@property/editors/selectors/PropertyEntitySelector';
import { usePropertyEntityDisplay } from '@property/hooks';
import { EntityType } from '@service-properties/generated/schemas/entityType';
import {
  ActionDialogShell,
  Button,
  Dialog,
  Input,
  type ManagedDialogProps,
  openDialog,
  ToggleSwitch,
} from '@ui';
import {
  createSignal,
  For,
  Match,
  Show,
  Suspense,
  Switch,
  untrack,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import {
  type EmbedProps,
  type EmbedPropValue,
  type PropDeclaration,
  propsForPage,
} from '../core/embed-settings';

export type ArtifactPropsDialogProps = ManagedDialogProps & {
  /** The artifact's name, for the title. */
  name: string;
  declarations: readonly PropDeclaration[];
  values: EmbedProps;
  onSave: (values: EmbedProps) => void;
};

/**
 * The picker type for an entity prop's `entityType`, as Macro names entity
 * types (`project`, `document`, …), when the app's entity picker can pick it.
 */
function pickerType(entityType: string): EntityType | undefined {
  const type = entityType.toUpperCase();
  if (type === EntityType.DATABASE_ROW) return undefined;
  return Object.values(EntityType).find((candidate) => candidate === type);
}

function FieldLabel(props: { name: string; for?: string }) {
  return (
    <label for={props.for} class="block font-mono text-xs text-ink-muted">
      {props.name}
    </label>
  );
}

function ChosenEntity(props: { id: string; type: EntityType }) {
  const display = usePropertyEntityDisplay(
    () => props.id,
    () => props.type
  );
  return (
    <span class="flex min-w-0 items-center gap-1.5 text-sm">
      <span class="inline-flex shrink-0">{display.icon()}</span>
      <span class="truncate">{display.name()}</span>
    </span>
  );
}

function EntityField(props: {
  name: string;
  type: EntityType;
  value: string | undefined;
  onChange: (value: string | undefined) => void;
}) {
  const [choosing, setChoosing] = createSignal(false);
  const pick = (ids: Set<string>) => {
    // The selector reports picking the chosen row again as no selection.
    const id = ids.values().next().value;
    if (!id) return;
    props.onChange(id);
    setChoosing(false);
  };
  return (
    <div class="space-y-1.5">
      <FieldLabel name={props.name} />
      <div class="flex min-h-8 items-center gap-2">
        <div class="min-w-0 flex-1">
          <Show when={props.value}>
            {(id) => <ChosenEntity id={id()} type={props.type} />}
          </Show>
        </div>
        <Button
          size="sm"
          variant="secondary"
          onClick={() => setChoosing((open) => !open)}
        >
          {props.value
            ? t('artifacts.propertyChange')
            : t('artifacts.propertyChoose')}
        </Button>
        <Show when={props.value}>
          <Button
            size="sm"
            variant="ghost"
            onClick={() => props.onChange(undefined)}
          >
            {t('artifacts.propertyClear')}
          </Button>
        </Show>
      </div>
      <Show when={choosing()}>
        <div class="max-h-72 overflow-hidden rounded-lg border border-edge-muted">
          <Suspense
            fallback={
              <p class="p-3 text-sm text-ink-muted">{t('artifacts.loading')}</p>
            }
          >
            <PropertyEntitySelector
              config={{
                isMultiSelect: false,
                placeholder: t('artifacts.propertyFind'),
                specificEntityType: props.type,
              }}
              selectedOptions={() => new Set(props.value ? [props.value] : [])}
              setSelectedOptions={pick}
              onCancel={() => setChoosing(false)}
            />
          </Suspense>
        </div>
      </Show>
    </div>
  );
}

function PropField(props: {
  declaration: PropDeclaration;
  value: EmbedPropValue | undefined;
  onChange: (value: EmbedPropValue | undefined) => void;
}) {
  const id = `artifact-prop-${props.declaration.name}`;
  const entityPicker = () =>
    props.declaration.type === 'entity'
      ? pickerType(props.declaration.entityType)
      : undefined;
  return (
    <Switch>
      <Match when={props.declaration.type === 'string'}>
        <div class="space-y-1.5">
          <FieldLabel name={props.declaration.name} for={id} />
          <Input
            id={id}
            value={typeof props.value === 'string' ? props.value : ''}
            onInput={(event) =>
              props.onChange(event.currentTarget.value || undefined)
            }
          />
        </div>
      </Match>
      <Match when={props.declaration.type === 'number'}>
        <div class="space-y-1.5">
          <FieldLabel name={props.declaration.name} for={id} />
          <Input
            id={id}
            type="number"
            value={typeof props.value === 'number' ? String(props.value) : ''}
            onInput={(event) => {
              const number = event.currentTarget.valueAsNumber;
              props.onChange(Number.isFinite(number) ? number : undefined);
            }}
          />
        </div>
      </Match>
      <Match when={props.declaration.type === 'boolean'}>
        <div class="space-y-1.5">
          <FieldLabel name={props.declaration.name} />
          <ToggleSwitch
            size="md"
            label={t('artifacts.propertyYes')}
            checked={props.value === true}
            onChange={(checked) => props.onChange(checked)}
          />
        </div>
      </Match>
      <Match when={entityPicker()}>
        {(type) => (
          <EntityField
            name={props.declaration.name}
            type={type()}
            value={typeof props.value === 'string' ? props.value : undefined}
            onChange={props.onChange}
          />
        )}
      </Match>
      <Match when={props.declaration.type === 'entity'}>
        <div class="space-y-1.5">
          <FieldLabel name={props.declaration.name} />
          <p class="text-sm text-ink-muted">
            {t('artifacts.propertyUnsupported')}
          </p>
        </div>
      </Match>
    </Switch>
  );
}

/**
 * Set the props an embed passes to its page, one field per prop the
 * artifact's version declares: text, number, a switch, or the app's entity
 * picker for an entity. Saving keeps only values of their declared type.
 */
export function ArtifactPropsDialog(props: ArtifactPropsDialogProps) {
  const [draft, setDraft] = createStore<
    Record<string, EmbedPropValue | undefined>
  >({ ...untrack(() => props.values) });

  const close = () => props.onOpenChange(false);

  const save = () => {
    const values: Record<string, EmbedPropValue> = {};
    for (const [name, value] of Object.entries(draft)) {
      if (value !== undefined) values[name] = value;
    }
    props.onSave(propsForPage(props.declarations, values));
    close();
  };

  return (
    <Dialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      position="center"
      class="w-120"
    >
      <ActionDialogShell>
        <form
          class="contents"
          onSubmit={(event) => {
            event.preventDefault();
            save();
          }}
        >
          <ActionDialogShell.Body class="space-y-4">
            <ActionDialogShell.Header>
              <ActionDialogShell.Title>
                {t('artifacts.propertiesTitle', { name: props.name })}
              </ActionDialogShell.Title>
              <ActionDialogShell.Description>
                {t('artifacts.propertiesDescription')}
              </ActionDialogShell.Description>
            </ActionDialogShell.Header>
            <Show
              when={props.declarations.length > 0}
              fallback={
                <p class="text-sm text-ink-muted">
                  {t('artifacts.propertiesNone')}
                </p>
              }
            >
              <For each={props.declarations}>
                {(declaration) => (
                  <PropField
                    declaration={declaration}
                    value={draft[declaration.name]}
                    onChange={(value) => setDraft(declaration.name, value)}
                  />
                )}
              </For>
            </Show>
          </ActionDialogShell.Body>
          <ActionDialogShell.Footer>
            <Button type="button" variant="ghost" onClick={close}>
              {t('artifacts.propertiesCancel')}
            </Button>
            <Button type="submit">{t('artifacts.propertiesSave')}</Button>
          </ActionDialogShell.Footer>
        </form>
      </ActionDialogShell>
    </Dialog>
  );
}

/** Ask for an embed's props; a dismissed dialog saves nothing. */
export function openArtifactPropsDialog(
  options: Omit<ArtifactPropsDialogProps, keyof ManagedDialogProps>
) {
  return openDialog(ArtifactPropsDialog, options);
}
