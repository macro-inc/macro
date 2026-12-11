import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, describe, expect, it } from 'vitest';
import { AiGrantActions } from './ai-grant-actions';

const noop = () => {};

function actions(reconnectable?: boolean) {
  render(() => (
    <AiGrantActions
      status="action-required"
      held
      reconnectable={reconnectable}
      onConnect={noop}
      onReconnect={noop}
      onEnable={noop}
      onDisable={noop}
      onDisconnect={noop}
    />
  ));
}

afterEach(cleanup);

describe('a held connection that needs reconnecting', () => {
  it('offers Reconnect where connecting again goes somewhere', () => {
    actions();
    expect(screen.getByRole('button', { name: 'Reconnect' })).toBeTruthy();
  });

  it('offers no Reconnect where no source can connect the app', () => {
    actions(false);
    expect(screen.queryByRole('button', { name: 'Reconnect' })).toBeNull();
  });
});
