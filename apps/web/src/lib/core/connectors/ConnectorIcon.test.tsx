import { cleanup, fireEvent, render } from '@solidjs/testing-library';
import { afterEach, describe, expect, it } from 'vitest';
import { ConnectorIcon, nameFromSlug } from './ConnectorIcon';

afterEach(cleanup);

function monogram(container: HTMLElement): string | undefined {
  return (
    container.querySelector('[data-connector-monogram]')?.textContent?.trim() ||
    undefined
  );
}

describe('ConnectorIcon', () => {
  it('spells the name in a monogram when there is no icon', () => {
    const { container } = render(() => (
      <ConnectorIcon appSlug="acme_crm" name="Acme CRM" />
    ));
    expect(monogram(container)).toBe('A');
    expect(container.querySelector('img')).toBeNull();
  });

  it('spells the slug when no name is given', () => {
    const { container } = render(() => (
      <ConnectorIcon appSlug="zendesk_sell" />
    ));
    expect(monogram(container)).toBe('Z');
  });

  it('shows the icon through the image proxy, then a monogram when it fails', () => {
    const { container } = render(() => (
      <ConnectorIcon
        appSlug="acme"
        name="Acme"
        iconUrl="https://acme.example/icon.png"
      />
    ));
    const img = container.querySelector('img');
    expect(img?.getAttribute('src')).toContain(
      encodeURIComponent('https://acme.example/icon.png')
    );
    expect(monogram(container)).toBeUndefined();

    fireEvent.error(img as HTMLImageElement);

    expect(container.querySelector('img')).toBeNull();
    expect(monogram(container)).toBe('A');
  });

  it('prefers a bundled logo to a monogram', () => {
    const { container } = render(() => <ConnectorIcon appSlug="github" />);
    expect(container.querySelector('svg')).not.toBeNull();
    expect(monogram(container)).toBeUndefined();
  });
});

describe('nameFromSlug', () => {
  it('title-cases slug words', () => {
    expect(nameFromSlug('google_calendar')).toBe('Google Calendar');
    expect(nameFromSlug('notion-mcp')).toBe('Notion Mcp');
  });
});
