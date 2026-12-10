/**
 * @vitest-environment jsdom
 */
import { ChangesControllerProvider } from '@app/features/changes/context/changes-controller';
import { createPaneViewState } from '@app/features/changes/pane-view-state';
import { createChanges } from '@app/features/changes/primitives/create-changes';
import { createMockChangesContext } from '@app/features/changes/tests/mock-context';
import { ConnectorsOutageNotice } from '@app/features/settings/connections/outage-banner';
import { useSidePanel } from '@components/app/side-panel';
import { cleanup, render } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { AgentBlockLayout } from './AgentBlockLayout';

beforeAll(() => {
  if (typeof globalThis.ResizeObserver === 'undefined') {
    globalThis.ResizeObserver = class ResizeObserver {
      observe() {}
      unobserve() {}
      disconnect() {}
    };
  }
  if (typeof window.matchMedia !== 'function') {
    window.matchMedia = (query: string) =>
      ({
        matches: false,
        media: query,
        onchange: null,
        addListener: () => {},
        removeListener: () => {},
        addEventListener: () => {},
        removeEventListener: () => {},
        dispatchEvent: () => false,
      }) as MediaQueryList;
  }
});

afterEach(cleanup);

function SidePanelContextProbe(props: {
  onResolve: (hasContext: boolean) => void;
}) {
  props.onResolve(useSidePanel() !== null);
  return null;
}

function LayoutHarness(props: { onSidePanelContext: (ok: boolean) => void }) {
  const context = createMockChangesContext({
    summary: undefined,
    patch: '',
    sessionId: 'session-1',
  });
  const [dismissed, setDismissed] = createSignal<string>();
  const controller = createChanges({
    context,
    view: createPaneViewState(),
    dismissed: [dismissed, setDismissed],
  });

  return (
    <ChangesControllerProvider value={controller}>
      <AgentBlockLayout
        sidePanel={
          <SidePanelContextProbe onResolve={props.onSidePanelContext} />
        }
        banners={
          <>
            <div
              data-testid="agent-preview-banner"
              class="shrink-0 border-b border-edge bg-panel px-4 py-2 text-sm"
            >
              Agent is sharing a preview
            </div>
            <ConnectorsOutageNotice class="mx-4 mt-3 shrink-0" />
          </>
        }
        transcript={<div data-testid="agent-transcript">Transcript</div>}
        composer={<div data-testid="agent-composer">Composer</div>}
      />
    </ChangesControllerProvider>
  );
}

describe('AgentBlockLayout', () => {
  it('places session banners inside the ChangesSplit flex column above the transcript and composer', () => {
    let hasSidePanelContext = false;
    const { container, getByRole, getByTestId } = render(() => (
      <LayoutHarness
        onSidePanelContext={(ok) => {
          hasSidePanelContext = ok;
        }}
      />
    ));

    const changesHost = container.querySelector('[data-changes-host]');
    const changesContent = container.querySelector('[data-changes-content]');
    const previewBanner = getByTestId('agent-preview-banner');
    const outageBanner = getByRole('status');
    const transcript = getByTestId('agent-transcript');
    const composer = getByTestId('agent-composer');

    expect(hasSidePanelContext).toBe(true);
    expect(changesHost).not.toBeNull();
    expect(changesContent).not.toBeNull();
    // Banners must live inside ChangesSplit's flex column rather than as block
    // siblings before the size-full ChangesSplit root (which pushes the bottom
    // of the composer past the pane's overflow-hidden edge).
    expect(changesContent?.contains(previewBanner)).toBe(true);
    expect(changesContent?.contains(outageBanner)).toBe(true);
    expect(changesContent?.contains(transcript)).toBe(true);
    expect(changesContent?.contains(composer)).toBe(true);
    expect(
      previewBanner.compareDocumentPosition(outageBanner) &
        Node.DOCUMENT_POSITION_FOLLOWING
    ).not.toBe(0);
    expect(
      outageBanner.compareDocumentPosition(transcript) &
        Node.DOCUMENT_POSITION_FOLLOWING
    ).not.toBe(0);
    expect(
      transcript.compareDocumentPosition(composer) &
        Node.DOCUMENT_POSITION_FOLLOWING
    ).not.toBe(0);
    expect(changesHost?.previousElementSibling).toBeNull();
  });
});
