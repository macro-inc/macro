import { cleanup, render } from '@solidjs/testing-library';
import { afterEach, expect, it } from 'vitest';
import { Render } from './render';
import type { Widget } from './view';

afterEach(cleanup);

it('draws nothing for a widget a newer server added', () => {
  // A view decoded by a newer server than this build can hold a widget type
  // this build has never seen.
  const future = JSON.parse('{"type":"gauge","value":3}') as Widget;
  const view = render(() => <Render node={future} />);
  expect(view.container.innerHTML).toBe('');
});
