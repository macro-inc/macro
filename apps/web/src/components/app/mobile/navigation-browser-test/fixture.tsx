// The composer's namespace first, as the app loads it: notification
// navigation reaches it through a cycle that otherwise reads it too early.
import '@app/features/channel/Input/Input';
import '@fontsource-variable/inter';
import '../../../../index.css';
import { MediaViewerDialog } from '@app/features/channel/Media/MediaViewerDialog';
import { usePendingNotificationNavigationEffect } from '@app/features/notifications/PendingNotificationNavigationEffect';
import {
  createMemoryHistory,
  createMemoryPaneStore,
  createSplitRouter,
  type Entry,
  type SplitRoutes,
} from '@app/lib/split-router';
import { SplitRouterProvider } from '@app/lib/split-router/solid/context';
import { paneRoute } from '@app/routes/app-route';
import {
  appRoute,
  homeSplitRoute,
  legacyContentRoute,
  notFoundRoute,
} from '@app/routes/routes';
import { setGlobalSplitManager } from '@app/signal/splitLayout';
import { SplitLayoutContext } from '@components/app/split-layout/context';
import {
  createSplitLayout,
  type SplitManager,
} from '@components/app/split-layout/layoutManager';
import { createMobilePaneStack } from '@components/app/split-layout/mobile/createMobilePaneStack';
import { MobileSplitContainer } from '@components/app/split-layout/mobile/MobileSplitContainer';
import { createAppPanePolicy } from '@components/app/split-layout/split-router/app-pane-policy';
import {
  resolveContentLocation,
  splitContentFromLocation,
} from '@components/app/split-layout/split-router/legacy-route';
import { ImageGalleryPreview } from '@core/component/ImageGalleryPreview';
import { ShareDialogFrame } from '@core/component/TopBar/ShareDialogFrame';
import { blocks } from '@core/constant/allBlocks';
import { createBlockOrchestrator } from '@core/orchestrator';
import PlusIcon from '@icon/system/regular/plus.svg';
import { receiveNotificationTap } from '@notifications/notification-navigation-intent';
import { mockIPC } from '@tauri-apps/api/mocks';
import { Button, Dialog, Dropdown } from '@ui';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { macroLightTheme } from '../../../../features/theme/themes/macro-light';
import { createPushApi } from '../../../../lib/tauri/push-api';
import { closeFrontPaneKilledWhileOpening } from '../../../../lib/tauri/termination-recovery';
import type { DesktopSnapshot } from '../../../../observability/desktop';
import type { Event } from '../../../../observability/generated/native-diagnostics';
import { MobileCreateMenu } from '../MobileCreateMenu';
import { MobileDrawer } from '../MobileDrawer';
import { PickerSheet } from '../PickerSheet';

for (const [token, value] of Object.entries(macroLightTheme.colorTokens)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}
document.documentElement.dataset.themeLight = 'true';

const RECIPIENT = 'macro|fixture@example.com';
/** A 1×1 photo, so the media viewer needs no service. */
const PHOTO =
  'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=';
const [pressed, setPressed] = createSignal<string[]>([]);
const press = (control: string) => setPressed((list) => [...list, control]);

/**
 * A document with the overlays a page opens: stacked sheets, a dialog, the
 * full-screen media viewers, a menu, the share dialog and the create menu.
 */
function DocumentPage() {
  const [properties, setProperties] = createSignal(false);
  const [picker, setPicker] = createSignal(false);
  const [rename, setRename] = createSignal(false);
  const [photo, setPhoto] = createSignal(false);
  const [share, setShare] = createSignal(false);
  return (
    <div class="flex flex-col items-start gap-3 p-4 pt-16">
      <h1 class="text-lg font-semibold">Document</h1>
      <Button onClick={() => setProperties(true)}>Properties</Button>
      <Button onClick={() => setRename(true)}>Rename</Button>
      <Button onClick={() => setPhoto(true)}>Photo</Button>
      <Button onClick={() => setShare(true)}>Share</Button>
      <Dropdown>
        <Dropdown.Trigger>Options</Dropdown.Trigger>
        <Dropdown.Content>
          <Dropdown.Item onSelect={() => press('Duplicate')}>
            Duplicate
          </Dropdown.Item>
        </Dropdown.Content>
      </Dropdown>
      {/* An image in an email, which holds its viewer's open state itself. */}
      <div data-testid="gallery">
        <ImageGalleryPreview
          images={[{ id: 'image-one', width: 120, height: 80 }]}
          attachmentIds={['image-one']}
          variant="small"
        />
      </div>
      <MediaViewerDialog
        items={() => [
          {
            id: 'photo-one',
            src: PHOTO,
            fullSrc: PHOTO,
            kind: 'image',
            width: 1,
            height: 1,
          },
        ]}
        open={photo()}
        onOpenChange={setPhoto}
        currentIndex={() => 0}
        onCurrentIndexChange={() => {}}
      />
      <ShareDialogFrame open={share()} onOpenChange={setShare}>
        <h2 class="p-4">Share document</h2>
      </ShareDialogFrame>
      <MobileCreateMenu
        items={[
          { label: 'Note', icon: PlusIcon, onSelect: () => press('Note') },
        ]}
      />
      <MobileDrawer open={properties()} onOpenChange={setProperties}>
        <MobileDrawer.Portal>
          <MobileDrawer.Overlay />
          <MobileDrawer.Content aria-label="Properties" targetHeight={60}>
            <MobileDrawer.Handle />
            <MobileDrawer.ScrollBody class="gap-3 px-6">
              <Button onClick={() => setPicker(true)}>Assignee</Button>
            </MobileDrawer.ScrollBody>
            <PickerSheet.Root open={picker()} onCancel={() => setPicker(false)}>
              <PickerSheet.Header
                title="Assignee"
                onDone={() => setPicker(false)}
              />
              <PickerSheet.Body>
                <input aria-label="Search people" class="m-4" />
              </PickerSheet.Body>
            </PickerSheet.Root>
          </MobileDrawer.Content>
        </MobileDrawer.Portal>
      </MobileDrawer>
      <Dialog open={rename()} onOpenChange={setRename}>
        <Dialog.Title class="p-4">Rename document</Dialog.Title>
        <input aria-label="Name" class="m-4" />
      </Dialog>
    </div>
  );
}

/** A channel, with a sheet of its own for a tap on the channel already open. */
function ChannelPage() {
  const [members, setMembers] = createSignal(false);
  return (
    <div class="flex flex-col items-start gap-3 p-4 pt-16">
      <h1 class="text-lg font-semibold">Channel</h1>
      <Button onClick={() => press('Reply')}>Reply</Button>
      <Button onClick={() => setMembers(true)}>Members</Button>
      <MobileDrawer open={members()} onOpenChange={setMembers}>
        <MobileDrawer.Portal>
          <MobileDrawer.Overlay />
          <MobileDrawer.Content aria-label="Members">
            <MobileDrawer.Handle />
            <MobileDrawer.Item>Ada</MobileDrawer.Item>
          </MobileDrawer.Content>
        </MobileDrawer.Portal>
      </MobileDrawer>
    </div>
  );
}

/** An opened PDF; the real viewer is covered by `features/block-pdf`. */
function PdfPage() {
  return (
    <div class="p-4 pt-16">
      <h1 class="text-lg font-semibold">PDF</h1>
    </div>
  );
}

Reflect.set(blocks, 'md', { name: 'md', component: DocumentPage });
Reflect.set(blocks, 'channel', { name: 'channel', component: ChannelPage });
Reflect.set(blocks, 'pdf', { name: 'pdf', component: PdfPage });

const PREVIOUS_DOCUMENT = '0193f0aa-0000-7000-8000-000000000001';

/**
 * What the iOS app reports after it reloaded a WebView whose content process
 * it lost: `?killed` while a PDF had just opened in front, `?killed=background`
 * after the app went to the background.
 */
function killedSnapshot(kind: string): DesktopSnapshot {
  const killedAt = Date.now() - 1_000;
  const background: [msBeforeKill: number, event: Event][] =
    kind === 'background' ? [[5_000, { kind: 'background' }]] : [];
  const events: [msBeforeKill: number, event: Event][] = [
    [30_000, { kind: 'started', previous_instance_id: null }],
    [
      21_000,
      {
        kind: 'navigated',
        cause: 'navigate',
        route: 'legacy-content',
        from_route: null,
        entity_type: 'pdf',
      },
    ],
    ...background,
    [0, { kind: 'web_content_terminated' }],
  ];
  return {
    identity: {
      instanceId: 'native-instance',
      recordingId: null,
      tracesUrl: null,
      nativeVersion: '2.0.22',
      os: 'ios',
      hostPid: 1,
    },
    samples: [],
    droppedSamples: 0,
    recentEvents: {
      events: events.map(([msBeforeKill, event], index) => ({
        sequence: index + 1,
        timestampMs: killedAt - msBeforeKill,
        frontendInstanceId: PREVIOUS_DOCUMENT,
        event,
      })),
      currentFrontendInstanceId: PREVIOUS_DOCUMENT,
      heartbeat: null,
      dropped: 0,
      memoryWarningReporting: true,
    },
  };
}

// The app's URL, as the iOS app's hash router reads it at startup, after the
// killed document had opened `?opened` (session storage outlives the kill).
const query = new URLSearchParams(location.search);
const killed = query.get('killed');
if (killed !== null) {
  sessionStorage.setItem(
    'macro-opened-panes',
    JSON.stringify({
      frontend: PREVIOUS_DOCUMENT,
      paths: query.getAll('opened'),
    })
  );
  closeFrontPaneKilledWhileOpening(killedSnapshot(killed));
}
const START = location.hash.slice(1) || '/md/doc-one';

const routes: SplitRoutes = {
  definitions: [
    {
      ...appRoute,
      children: [homeSplitRoute, legacyContentRoute, notFoundRoute],
    },
  ],
  defaultRoute: () => paneRoute({ id: 'view-home', params: {} }),
};

// The native notification bridge, answering as the iOS app does.
mockIPC((command) => {
  if (command === 'plugin:notifications|acknowledge_notification') return;
  if (command === 'plugin:notifications|release_notification_cover') return;
  throw new Error(`Unexpected native command: ${command}`);
});
const PUSH = createPushApi('ios');

function App() {
  let manager!: SplitManager;
  const router = createSplitRouter({
    routes,
    history: createMemoryHistory(START),
    paneStore: createMemoryPaneStore<Entry>(),
    policy: createAppPanePolicy({
      manager: () => manager,
      toContent: splitContentFromLocation,
      defaultLocation: () => ({ route: routes.defaultRoute() }),
      stacked: () => true,
    }),
  });
  const orchestrator = createBlockOrchestrator();
  manager = createSplitLayout(orchestrator, {
    router,
    toLocation: (content) => resolveContentLocation(router.routes, content),
    toContent: splitContentFromLocation,
    stacked: () => true,
  });
  setGlobalSplitManager(manager);
  const stack = createMobilePaneStack(manager);
  usePendingNotificationNavigationEffect(
    { notifications: () => [] },
    () => RECIPIENT,
    () => true
  );

  Reflect.set(window, 'navigationFixture', {
    /** A notification tap the iOS app delivers, warm, for a channel message. */
    tapNotification: (channelId: string) =>
      receiveNotificationTap(
        {
          type: 'BACKGROUND_TAP',
          deliveryId: crypto.randomUUID(),
          payload: {
            notificationId: crypto.randomUUID(),
            recipientId: RECIPIENT,
            navigation: JSON.stringify({
              type: 'channel',
              channelId,
              messageId: crypto.randomUUID(),
              threadId: null,
            }),
          },
        },
        PUSH.acknowledge
      ),
    /** What an agent or a mention does: open content from code. */
    openChannel: (id: string) => manager.openWithSplit({ type: 'channel', id }),
    /** What a tap on an attachment or a document mention does. */
    openPdf: (id: string) => manager.openWithSplit({ type: 'pdf', id }),
    /** A link from outside the app. */
    followLink: (path: string) => router.navigate(path),
    pressed,
  });

  return (
    <SplitRouterProvider router={router}>
      <SplitLayoutContext.Provider value={{ manager }}>
        <div class="fixed inset-0 bg-page text-ink">
          <MobileSplitContainer
            splitManager={manager}
            stack={stack}
            splits={manager.splits}
            panelRefs={new Map()}
          />
        </div>
        {/* App chrome: never unmounts, whatever the panes show. */}
        <MobileDrawer>
          <MobileDrawer.Trigger as={Button} class="fixed right-4 bottom-8">
            Create
          </MobileDrawer.Trigger>
          <MobileDrawer.Portal>
            <MobileDrawer.Overlay />
            <MobileDrawer.Content aria-label="Create">
              <MobileDrawer.Handle />
              <MobileDrawer.Item onClick={() => press('Document')}>
                Document
              </MobileDrawer.Item>
            </MobileDrawer.Content>
          </MobileDrawer.Portal>
        </MobileDrawer>
      </SplitLayoutContext.Provider>
    </SplitRouterProvider>
  );
}

const root = document.getElementById('root');
if (root) render(() => <App />, root);
