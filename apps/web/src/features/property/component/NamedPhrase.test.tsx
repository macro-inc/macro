import { render } from '@solidjs/testing-library';
import { expect, it } from 'vitest';
import { NamedPhrase } from './NamedPhrase';

it('places the styled name where the language puts it', () => {
  const view = render(() => (
    <p data-testid="phrase">
      <NamedPhrase
        phrase={(name) => `Nach ${name} filtern`}
        name={<strong>Design</strong>}
      />
    </p>
  ));
  const phrase = view.getByTestId('phrase');
  expect(phrase.textContent).toBe('Nach Design filtern');
  expect(phrase.querySelector('strong')?.previousSibling?.textContent).toBe(
    'Nach '
  );
});
