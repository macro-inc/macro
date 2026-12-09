import type { MachineDef } from '@macro-inc/machine';

export type TranslationState =
  | { t: 'original'; content?: string }
  | { t: 'loading' }
  | { t: 'translated'; content: string };

export type TranslationEvent =
  | { t: 'toggle' }
  | { t: 'completed'; content: string }
  | { t: 'failed' };

export type TranslationCommand =
  | { t: 'restore' }
  | { t: 'apply-cached'; content: string };

/** Requests belong to loading; ignored toggles never restart its scope. */
export const translationMachine: MachineDef<
  TranslationState,
  TranslationEvent,
  TranslationCommand
> = {
  original: {
    on: (state, event) => {
      if (event.t !== 'toggle') return;
      if (state.content === undefined) return { state: { t: 'loading' } };
      return {
        state: { t: 'translated', content: state.content },
        commands: [{ t: 'apply-cached', content: state.content }],
      };
    },
  },
  loading: {
    on: (_state, event) => {
      if (event.t === 'completed')
        return { state: { t: 'translated', content: event.content } };
      if (event.t === 'failed') return { state: { t: 'original' } };
    },
  },
  translated: {
    on: (state, event) => {
      if (event.t !== 'toggle') return;
      return {
        state: { t: 'original', content: state.content },
        commands: [{ t: 'restore' }],
      };
    },
  },
};
