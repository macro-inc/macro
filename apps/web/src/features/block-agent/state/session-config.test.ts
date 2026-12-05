import { Model } from '@core/component/AI/constant/model';
import { describe, expect, it } from 'vitest';
import {
  effortConfigOption,
  effortLabel,
  type SelectSessionConfigOption,
} from './session-config';
import { shownSessionModel, shownSessionModels } from './session-model';

const config: SelectSessionConfigOption = {
  id: 'reasoning_effort',
  name: 'Reasoning effort',
  category: 'thought_level',
  type: 'select',
  description: null,
  currentValue: 'default',
  options: ['default', 'low', 'medium', 'high'].map((value) => ({
    value,
    name: value[0].toUpperCase() + value.slice(1),
    group: null,
    description: null,
  })),
};

describe('native effort presentation', () => {
  it('preserves the runtime default without assuming a reasoning level', () => {
    const option = effortConfigOption([config]);
    expect(option?.options.map((choice) => choice.value)).toEqual([
      'default',
      'low',
      'medium',
      'high',
    ]);
    expect(effortLabel(option)).toBe('Default');
    expect(effortLabel(option, 'default')).toBe('Default');
    expect(effortLabel(option, 'low')).toBe('Low');
  });

  it('preserves external harness choices', () => {
    const external = { ...config, id: 'external-effort' };
    expect(effortConfigOption([external])).toBe(external);
    expect(effortLabel(external)).toBe('Default');
  });
});

it.each([
  ['openai/gpt-5.6', 'in-memory', Model.gpt62Sol],
  ['anthropic/claude-haiku-4-5', 'macro-inmem', Model.haiku55],
  [Model.gpt62Sol, 'in-memory', Model.gpt62Sol],
  ['openai/gpt-5.6', 'macrod', 'openai/gpt-5.6'],
  ['openai/gpt-5.6', undefined, 'openai/gpt-5.6'],
])('shows %s on %s as %s', (model, harness, shown) => {
  expect(shownSessionModel(model, harness)).toBe(shown);
});

it('offers a replacement once when the runtime still lists retired models', () => {
  const models = [
    { id: 'openai/gpt-5.6' },
    { id: 'openai/gpt-6.1-sol' },
    { id: Model.sonnet55 },
  ];
  expect(shownSessionModels(models, 'in-memory').map(({ id }) => id)).toEqual([
    Model.gpt62Sol,
    Model.sonnet55,
  ]);
  expect(shownSessionModels(models, 'macrod')).toEqual(models);
});
