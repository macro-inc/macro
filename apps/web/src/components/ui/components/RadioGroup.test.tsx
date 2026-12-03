import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal, For } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import { RadioGroup } from './RadioGroup';

afterEach(cleanup);

type Choice = { value: string; disabled?: boolean };

const choices: Choice[] = [{ value: 'a' }, { value: 'b' }, { value: 'c' }];

function Choices(props: { items: Choice[] }) {
  return (
    <For each={props.items}>
      {(item) => (
        <RadioGroup.Item value={item.value} disabled={item.disabled}>
          <RadioGroup.ItemControl />
          <RadioGroup.ItemLabel>{item.value}</RadioGroup.ItemLabel>
        </RadioGroup.Item>
      )}
    </For>
  );
}

const tabStops = () =>
  screen
    .getAllByRole('radio')
    .filter((radio) => radio.tabIndex !== -1)
    .map((radio) => radio.getAttribute('value'));

describe('RadioGroup', () => {
  it('stops Tab only on the checked radio of an uncontrolled group, and follows the choice', () => {
    render(() => (
      <RadioGroup aria-label="Letters" defaultValue="b">
        <Choices items={choices} />
      </RadioGroup>
    ));
    expect(tabStops()).toEqual(['b']);

    fireEvent.click(screen.getByRole('radio', { name: 'c' }));
    expect(tabStops()).toEqual(['c']);
  });

  it('follows the value of a controlled group', () => {
    const [value, setValue] = createSignal('a');
    render(() => (
      <RadioGroup aria-label="Letters" value={value()} onChange={setValue}>
        <Choices items={choices} />
      </RadioGroup>
    ));
    expect(tabStops()).toEqual(['a']);

    setValue('c');
    expect(tabStops()).toEqual(['c']);
  });

  it('keeps every radio a tab stop when no radio that can take focus is checked', () => {
    const [value, setValue] = createSignal<string>();
    render(() => (
      <RadioGroup aria-label="Letters" value={value()}>
        <Choices items={[{ value: 'a' }, { value: 'b', disabled: true }]} />
      </RadioGroup>
    ));
    expect(tabStops()).toEqual(['a', 'b']);

    setValue('b');
    expect(tabStops()).toEqual(['a', 'b']);

    setValue('gone');
    expect(tabStops()).toEqual(['a', 'b']);
  });
});
