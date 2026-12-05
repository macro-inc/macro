import { LIST_VIEWS } from '@app/constants/list-views';
import { expect, it } from 'vitest';
import { mobileListExits } from './mobile-list-exits';

it.each(LIST_VIEWS)(
  'goes back after Mark unread only to Search (%s)',
  (list) => {
    const goBack = () => {};
    const exits = mobileListExits(list, goBack);
    expect(exits.onDeleted).toBe(goBack);
    expect(exits.onMarkedUnread).toBe(list === 'search' ? goBack : undefined);
  }
);
