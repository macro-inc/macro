import '@app/index.css';
import { MobileSettingsProvider } from '@app/features/settings/context/mobile-settings';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { UserContextProvider } from '@core/context/user';
import { queryClient as client } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import type { SelectSessionConfigOption } from '../../block-agent/state/session-config';
import { UnifiedModelSelector } from '../model-selector';

const MODELS = [
  { id: 'google/gemini-4-hydrogen', label: 'Gemini 4 Hydrogen' },
  { id: 'anthropic/claude-sonnet-5-5', label: 'Sonnet 5.5' },
];

const SONNET_EFFORT: SelectSessionConfigOption = {
  id: 'reasoning_effort',
  name: 'Thinking',
  description: 'Reasoning level',
  category: 'thought_level',
  type: 'select',
  currentValue: 'default',
  options: [
    { value: 'default', name: 'Default', description: null, group: null },
    { value: 'low', name: 'Low', description: null, group: null },
    { value: 'high', name: 'High', description: null, group: null },
  ],
};

function Fixture() {
  const [model, setModel] = createSignal(MODELS[0].id);
  return (
    <main class="flex min-h-screen justify-end bg-page p-8 text-ink">
      <UnifiedModelSelector
        state={{
          model: model(),
          models: MODELS,
          suggestedModels: MODELS,
          effort:
            model() === 'anthropic/claude-sonnet-5-5'
              ? SONNET_EFFORT
              : undefined,
          effortValue:
            model() === 'anthropic/claude-sonnet-5-5' ? 'default' : undefined,
          onModel: (id) => {
            setModel(id);
          },
          onEffort: () => {},
          onSpeed: () => {},
        }}
      />
    </main>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Fixture root missing');
client.setDefaultOptions({ queries: { retry: false } });
render(
  () => (
    <QueryClientProvider client={client}>
      <AnalyticsContextProvider>
        <PosthogProvider>
          <UserContextProvider>
            <MobileSettingsProvider>
              <Fixture />
            </MobileSettingsProvider>
          </UserContextProvider>
        </PosthogProvider>
      </AnalyticsContextProvider>
    </QueryClientProvider>
  ),
  root
);
