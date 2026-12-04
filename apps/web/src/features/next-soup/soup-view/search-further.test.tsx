import { fireEvent, render, screen } from '@solidjs/testing-library';
import { expect, it, vi } from 'vitest';
import { SearchFurther } from './search-further';

it('says the next pages held no match and reads on when pressed', () => {
  const onSearchFurther = vi.fn();
  render(() => <SearchFurther onSearchFurther={onSearchFurther} />);

  fireEvent.click(
    screen.getByRole('button', {
      name: 'No matches in the next pages. Search further',
    })
  );

  expect(onSearchFurther).toHaveBeenCalledOnce();
});

it('shows keyboard focus as the Show more chats row beside it does', () => {
  render(() => <SearchFurther onSearchFurther={vi.fn()} />);

  // The shared Button's own focus style leaves the text its usual colour.
  expect(
    screen
      .getByRole('button', {
        name: 'No matches in the next pages. Search further',
      })
      .classList.contains('focus-visible:bg-list-hover')
  ).toBe(true);
});
