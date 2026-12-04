import '@app/index.css';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { type CrmContext, CrmProvider } from '../context/crm-context';
import type {
  CrmMutation,
  CrmStageInput,
  CrmStagesResult,
} from '../context/crm-sources';
import type { DealStage } from '../core/stages';
import { StagesSection } from '../views/crm-settings';

document.documentElement.dataset.touchDevice = String(isTouchDevice());

const MACRO_STAGES: DealStage[] = [
  { id: 'lead', label: 'Lead' },
  { id: 'demo', label: 'Demo' },
  { id: 'customer', label: 'Customer' },
];

const [stages, setStages] = createSignal(MACRO_STAGES);
const [customized, setCustomized] = createSignal(true);

const unused = (): never => {
  throw new Error('Unused fixture capability');
};

function mutation<Input, Output>(
  apply: (input: Input) => Output
): CrmMutation<Input, Output> {
  return {
    isPending: false,
    mutate: (input, options) => {
      options?.onSuccess?.(apply(input));
      options?.onSettled?.();
    },
    mutateAsync: async (input) => apply(input),
  };
}

const replaceStages = mutation<CrmStageInput[], CrmStagesResult>((input) => {
  const next = input.map((stage, index) => ({
    id: stage.id ?? `stage-${index}`,
    label: stage.label,
  }));
  setStages(next);
  setCustomized(true);
  return { customized: true, stages: next };
});

const resetStages = mutation<void, void>(() => {
  setStages(MACRO_STAGES);
  setCustomized(false);
});

// The stage section reads only these; anything else it reaches for throws.
const capabilities: Partial<CrmContext> = {
  feedback: { success() {}, failure() {} },
  createDefaultStages: () => ({
    stages,
    isCustomized: customized,
    isLoading: () => false,
    isError: () => false,
    retry: async () => {},
  }),
  createReplaceStages: () => replaceStages,
  createResetStages: () => resetStages,
  createCapabilities: () => ({
    role: () => 'admin',
    permissions: () => ({
      editStages: 'admin',
      moveClosedDeals: 'admin',
      deleteRecords: 'admin',
    }),
    isLoading: () => false,
    canEditCrm: () => true,
    canEditStages: () => true,
    canMoveClosedDeals: () => true,
    canDeleteRecords: () => true,
  }),
  createTeamConfigSource: () => ({
    config: () => ({ excludePersonalEmails: true }),
    isLoading: () => false,
    isError: () => false,
    update: mutation(() => undefined),
  }),
};
const context = new Proxy(capabilities, {
  get: (target, key) =>
    key in target ? target[key as keyof CrmContext] : unused,
}) as CrmContext;

render(
  () => (
    <CrmProvider value={context}>
      <main class="mx-auto max-w-2xl p-4">
        <StagesSection />
      </main>
    </CrmProvider>
  ),
  document.getElementById('root')!
);
