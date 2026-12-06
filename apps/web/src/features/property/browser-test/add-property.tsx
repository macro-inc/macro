import '@app/index.css';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { UserContextProvider } from '@core/context/user';
import { Property } from '@property';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { fetchPropertyDefinitionWithOptions } from '@queries/properties/definitions';
import type { PropertyDefinition } from '@service-properties/generated/schemas/propertyDefinition';
import type { PropertyOption } from '@service-properties/generated/schemas/propertyOption';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, For } from 'solid-js';
import { render } from 'solid-js/web';
import { macroDarkTheme } from '../../theme/themes/macro-dark';
import { macroLightTheme } from '../../theme/themes/macro-light';
import { entityPropertyFromApi } from '../api/converters';
import { AddPropertyButton } from '../component/AddPropertyButton';
import { PropertiesProvider } from '../context/PropertiesContext';
import type { Property as PropertyValue } from '../types';
import {
  EXISTING,
  TIMESTAMP,
  VIEWER_EMAIL,
  VIEWER_ID,
} from './add-property-data';

// `?theme=light` or `?theme=dark` applies that Macro theme.
const themeParam = new URLSearchParams(location.search).get('theme');
if (themeParam) {
  const light = themeParam === 'light';
  document.documentElement.dataset.themeLight = String(light);
  const theme = light ? macroLightTheme : macroDarkTheme;
  for (const [token, value] of Object.entries(theme.colorTokens)) {
    document.documentElement.style.setProperty(`--color-${token}`, value);
  }
}

const FIRST_DOCUMENT = '01990000-0000-7000-8000-00000000d010';
const SECOND_DOCUMENT = '01990000-0000-7000-8000-00000000d011';

queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: VIEWER_ID,
  email: VIEWER_EMAIL,
  authenticated: true,
});

function emptyProperty(
  entityId: string,
  definition: PropertyDefinition,
  options?: PropertyOption[]
) {
  return entityPropertyFromApi({
    definition,
    options,
    property: {
      id: `${entityId}:${definition.id}`,
      entity_id: entityId,
      entity_type: 'DOCUMENT',
      property_definition_id: definition.id,
      created_at: TIMESTAMP,
      updated_at: TIMESTAMP,
    },
  });
}

function Fixture() {
  const [entityId, setEntityId] = createSignal(FIRST_DOCUMENT);
  const [properties, setProperties] = createSignal<
    Record<string, PropertyValue[]>
  >({
    [FIRST_DOCUMENT]: [emptyProperty(FIRST_DOCUMENT, EXISTING)],
    [SECOND_DOCUMENT]: [],
  });
  const [saveCalls, setSaveCalls] = createSignal(0);
  const save = async () => {
    setSaveCalls((count) => count + 1);
  };

  return (
    <main class="flex flex-col items-start gap-4 p-8">
      <PropertiesProvider
        entityId={entityId()}
        entityType="DOCUMENT"
        canEdit
        properties={() => properties()[entityId()] ?? []}
        onRefresh={() => {}}
        onPropertyAdded={() => {}}
        onPropertyDeleted={() => {}}
        saveHandler={{ saveProperty: save, saveDate: save }}
        addProperty={async (id) => {
          const target = entityId();
          const result = await fetchPropertyDefinitionWithOptions(id);
          if (!result) throw new Error(`Missing property definition ${id}`);
          const property =
            'definition' in result
              ? emptyProperty(
                  target,
                  result.definition,
                  result.property_options
                )
              : emptyProperty(target, result);
          setProperties((current) => ({
            ...current,
            [target]: [...(current[target] ?? []), property],
          }));
        }}
      >
        <AddPropertyButton />
        <For each={properties()[entityId()]}>
          {(property) => (
            <Property.Root property={property} canEdit onSave={save}>
              <Property.Pill>{property.displayName}</Property.Pill>
              <Property.ValuePopoverEditor />
            </Property.Root>
          )}
        </For>
      </PropertiesProvider>
      <output data-testid="save-calls">{saveCalls()}</output>
      <button type="button" onClick={() => setEntityId(SECOND_DOCUMENT)}>
        Open second document
      </button>
    </main>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Fixture root missing');
render(
  () => (
    <QueryClientProvider client={queryClient}>
      <AnalyticsContextProvider>
        <PosthogProvider>
          <UserContextProvider>
            <Fixture />
            <ToastRegion />
          </UserContextProvider>
        </PosthogProvider>
      </AnalyticsContextProvider>
    </QueryClientProvider>
  ),
  root
);
