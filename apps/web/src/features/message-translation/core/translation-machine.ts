import type { MachineDef } from '@macro-inc/machine';

export type TranslationState =
  | { t: 'original'; translations?: readonly (string | null)[] }
  | { t: 'loading' }
  | { t: 'translated'; translations: readonly (string | null)[] };

export type TranslationEvent =
  | { t: 'toggle' }
  | { t: 'completed'; translations: readonly (string | null)[] }
  | { t: 'failed' };

export type TranslationCommand =
  | { t: 'restore' }
  | { t: 'apply-cached'; translations: readonly (string | null)[] };

/** Requests belong to loading; ignored toggles never restart its scope. */
export const translationMachine: MachineDef<
  TranslationState,
  TranslationEvent,
  TranslationCommand
> = {
  original: {
    on: (state, event) => {
      if (event.t !== 'toggle') return;
      if (!state.translations) return { state: { t: 'loading' } };
      return {
        state: { t: 'translated', translations: state.translations },
        commands: [{ t: 'apply-cached', translations: state.translations }],
      };
    },
  },
  loading: {
    on: (_state, event) => {
      if (event.t === 'completed')
        return { state: { t: 'translated', translations: event.translations } };
      if (event.t === 'failed') return { state: { t: 'original' } };
    },
  },
  translated: {
    on: (state, event) => {
      if (event.t !== 'toggle') return;
      return {
        state: { t: 'original', translations: state.translations },
        commands: [{ t: 'restore' }],
      };
    },
  },
};
