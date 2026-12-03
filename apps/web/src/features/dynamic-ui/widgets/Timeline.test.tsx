import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Timeline } from './Timeline';

vi.mock('@core/component/ItemPreview', () => ({
  ItemPreview: (props: { id: string; type?: string; messageId?: string }) => (
    <span
      data-testid="item-preview"
      data-id={props.id}
      data-type={props.type}
      data-message-id={props.messageId}
    />
  ),
}));

afterEach(cleanup);

describe('timeline entity compatibility', () => {
  it('keeps database events readable without document previews or navigation', () => {
    render(() => (
      <Timeline
        events={[
          {
            time: 'Today',
            title: 'Database updated',
            entity: { id: 'database-id', type: 'database' },
          },
        ]}
      />
    ));
    expect(screen.getByText('Database updated')).toBeTruthy();
    expect(screen.queryByTestId('item-preview')).toBeNull();
    expect(screen.queryByRole('link')).toBeNull();
  });

  it('keeps previews for supported document entities', () => {
    render(() => (
      <Timeline
        events={[
          {
            time: 'Today',
            title: 'Document updated',
            entity: { id: 'document-id', type: 'document' },
          },
        ]}
      />
    ));
    const preview = screen.getByTestId('item-preview');
    expect(preview.getAttribute('data-id')).toBe('document-id');
    expect(preview.getAttribute('data-type')).toBe('document');
  });

  it('shows a channel message as its channel, opening at the message', () => {
    render(() => (
      <Timeline
        events={[
          {
            time: 'Tuesday',
            title: 'Out sick',
            entity: {
              id: 'message-id',
              type: 'channel_message',
              channelId: 'channel-id',
            },
          },
        ]}
      />
    ));
    const preview = screen.getByTestId('item-preview');
    expect(preview.getAttribute('data-id')).toBe('channel-id');
    expect(preview.getAttribute('data-type')).toBe('channel');
    expect(preview.getAttribute('data-message-id')).toBe('message-id');
  });

  it('leaves out an entity it cannot load instead of showing No Access', () => {
    render(() => (
      <Timeline
        events={[
          {
            time: 'Tuesday',
            title: 'Out sick',
            entity: { id: 'message-id', type: 'channel_message' },
          },
          {
            time: 'Wednesday',
            title: 'Joined',
            entity: { id: 'user-id', type: 'user' },
          },
        ]}
      />
    ));
    expect(screen.getByText('Out sick')).toBeTruthy();
    expect(screen.getByText('Joined')).toBeTruthy();
    expect(screen.queryByTestId('item-preview')).toBeNull();
  });
});
