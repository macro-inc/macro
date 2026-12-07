import { GlobalAppStateProvider } from '@components/app/GlobalAppState';
import type { BlockOrchestrator } from '@core/orchestrator';
import type { NotificationSource } from '@notifications';
import { MutationUndoProvider } from '@queries/undo';
import '@fontsource-variable/inter';
import '@app/index.css';
import { CollectionPanes, ViewShell } from '@app/components/view-shell';
import { CreateContextProvider } from '@app/features/command/context/create-context';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import {
  createMemoryHistory,
  createMemoryPaneStore,
  createSplitRouter,
  SplitRouter,
} from '@app/lib/split-router';
import { createTestPolicy } from '@app/lib/split-router/tests/fixtures';
import {
  appRoute,
  driveRootDocumentRoute,
  driveSplitRoute,
  legacyContentRoute,
} from '@app/routes/routes';
import { SplitBackButton } from '@components/app/split-layout/components/SplitBackButton';
import {
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { UserContextProvider } from '@core/context/user';
import {
  attachGlobalDOMScope,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import {
  type EntityData,
  type KnownFolder,
  KnownFoldersProvider,
} from '@entity';
import { TagSetsProvider } from '@property/tags/tag-sets-context';
import { authKeys, type UserInfoData } from '@queries/auth/user-info';
import type { TagSetResponse } from '@service-properties/generated/schemas/tagSetResponse';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { DragDropProvider, DragDropSensors } from '@thisbeyond/solid-dnd';
import { ImperativeDialogHost } from '@ui';
import { startOfDay } from 'date-fns';
import {
  type Accessor,
  createMemo,
  createSignal,
  For,
  Match,
  on,
  onCleanup,
  Show,
  Switch,
} from 'solid-js';
import { render } from 'solid-js/web';
import { macroDarkTheme } from '../../theme/themes/macro-dark';
import { macroLightTheme } from '../../theme/themes/macro-light';
import { themeCssVars } from '../../theme/utils/themeCssVars';
import { type DriveHostActions, DriveProvider } from '../context/drive-context';
import {
  type DriveRedesignHostActions,
  DriveRedesignProvider,
} from '../context/drive-redesign-context';
import type {
  DriveFolderMetadata,
  DriveListItem,
  DriveListSource,
  DriveSharedSection,
  DriveSidebarSource,
} from '../context/drive-source';
import {
  isDriveModifiedPreset,
  matchesDateRange,
  modifiedPresetRange,
  resolveCreatorOptionIds,
} from '../core/drive-filters';
import { OPTIMISTIC_FOLDER_ID_PREFIX } from '../core/drive-optimistic-folders';
import {
  DRIVE_SHARE_SOURCE_FACET_ID,
  type DriveShareProvenance,
  driveShareProvenanceKey,
  driveShareScopeFromFacet,
} from '../core/drive-share-provenance';
import type { DriveTrashItem } from '../core/drive-trash';
import { driveLocationKey } from '../core/location-label';
import type { DriveState } from '../core/types';
import { DriveCreateContextMenu } from '../drive-redesign-create-menu';
import { createDriveActiveSelection } from '../primitives/drive-browse-state';
import { createDriveInlineEdit } from '../primitives/drive-inline-edit';
import { createDriveList } from '../primitives/drive-list';
import { createDriveState } from '../primitives/drive-state';
import { createDriveUndoManager } from '../primitives/drive-undo';
import { createDriveViewPreferences } from '../primitives/drive-view-preferences';
import type { DriveTrashSource } from '../queries/drive-trash';
import { DriveRedesignMobileWorkspace } from '../views/mobile/drive-redesign-mobile';
import { DriveRedesignGrid } from '../views/redesign/drive-redesign-grid';
import { DriveRedesignHeader } from '../views/redesign/drive-redesign-header';
import { DriveRedesignList } from '../views/redesign/drive-redesign-list';
import { DriveRedesignSidebar } from '../views/redesign/drive-redesign-sidebar';
import { DriveRedesignStarred } from '../views/redesign/drive-redesign-starred';
import { DriveRedesignTrash } from '../views/redesign/drive-redesign-trash';
import { folderToProjectEntity } from '../views/shared/use-drive-display-items';

const params = new URLSearchParams(location.search);
const isMobileFixture = params.get('mobile') === '1';
// The app's own sidebar instead of the stand-in navigation.
const realSidebar = params.has('sidebar');
// Thirty more root folders, documents, shared documents, trashed files and
// favorites, so My Drive, Recent, Shared with me, Starred, Trash and the
// sidebar outgrow a phone screen.
const MANY_ITEMS = params.has('many');
const MANY_COUNT = 30;
const manyIndexes = () =>
  MANY_ITEMS ? Array.from({ length: MANY_COUNT }, (_, index) => index + 1) : [];
const padded = (n: number) => String(n).padStart(2, '0');
// Root folders and files with 60-character names, in every kind a Grid card
// previews, to hold card layouts to long titles and mixed previews.
const STRESS_ITEMS = params.has('stress');
declare global {
  interface Window {
    /**
     * Fails the next inline rename or folder create, as a refused write does;
     * `'held'` fails it only once `releaseDriveInlineCommit` is called.
     */
    failNextDriveInlineCommit?: boolean | 'held';
    /** Holds the next inline folder create until `releaseDriveInlineCommit`. */
    holdNextDriveInlineCreate?: boolean;
    releaseDriveInlineCommit?: () => void;
    /**
     * Holds every rename, saved or not, until its release in
     * `driveRenameReleases` (in the order the renames started) is called.
     */
    holdDriveRenames?: boolean;
    driveRenameReleases?: Array<() => void>;
    /** The ids each Share call was given, in order. */
    driveShareCalls?: string[][];
    /** The id of each entity whose link Drive's host copied, in order. */
    driveCopyLinkCalls?: string[];
  }
}
const holdRename = async () => {
  if (!window.holdDriveRenames) return;
  await new Promise<void>((resolve) => {
    window.driveRenameReleases = [
      ...(window.driveRenameReleases ?? []),
      resolve,
    ];
  });
};
const shouldFailInlineCommit = async () => {
  const fail = window.failNextDriveInlineCommit;
  if (fail === undefined || fail === false) return false;
  window.failNextDriveInlineCommit = false;
  if (fail === 'held')
    await new Promise<void>((resolve) => {
      window.releaseDriveInlineCommit = resolve;
    });
  return true;
};
const holdInlineCreate = async () => {
  if (!window.holdNextDriveInlineCreate) return;
  window.holdNextDriveInlineCreate = false;
  await new Promise<void>((resolve) => {
    window.releaseDriveInlineCommit = resolve;
  });
};
if (isMobileFixture) {
  document.documentElement.dataset.touchDevice = 'true';
  document.documentElement.dataset.platform = 'ios';
}
if (params.get('theme') === 'dark') {
  document.documentElement.setAttribute('data-theme-light', 'false');
  document.documentElement.style.colorScheme = 'dark';
} else {
  document.documentElement.setAttribute('data-theme-light', 'true');
  document.documentElement.style.colorScheme = 'light';
}
// The theme's CSS variables, resolved as the app's root resolves them:
// without them a light document keeps the dark default surfaces.
for (const [name, value] of Object.entries(
  themeCssVars(
    params.get('theme') === 'dark' ? macroDarkTheme : macroLightTheme
  )
)) {
  document.documentElement.style.setProperty(name, value);
}

const ALICE_ID = 'user-alice';
const BOB_ID = 'user-bob';

const NOW = new Date();
const minsAgo = (m: number) =>
  new Date(NOW.getTime() - m * 60_000).toISOString();

const SEEDED_FOLDERS: DriveFolderMetadata[] = [
  {
    id: 'folder-product',
    name: 'Product',
    parentId: null,
    userId: ALICE_ID,
    createdAt: minsAgo(240),
    updatedAt: minsAgo(15),
  },
  {
    id: 'folder-specs',
    name: 'Specs',
    parentId: 'folder-product',
    userId: ALICE_ID,
    createdAt: minsAgo(200),
    updatedAt: minsAgo(12),
  },
  {
    id: 'folder-q3',
    name: 'Q3 Launch',
    parentId: 'folder-specs',
    userId: ALICE_ID,
    createdAt: minsAgo(180),
    updatedAt: minsAgo(10),
  },
  {
    // A fourth level, so the header's breadcrumbs collapse.
    id: 'folder-q3-assets',
    name: 'Launch Assets and Partner Review Materials',
    parentId: 'folder-q3',
    userId: ALICE_ID,
    createdAt: minsAgo(170),
    updatedAt: minsAgo(9),
  },
  {
    id: 'folder-design',
    name: 'Design Assets',
    parentId: 'folder-product',
    userId: ALICE_ID,
    createdAt: minsAgo(190),
    updatedAt: minsAgo(20),
  },
  {
    id: 'folder-engineering',
    name: 'Engineering',
    parentId: null,
    userId: ALICE_ID,
    createdAt: minsAgo(300),
    updatedAt: minsAgo(30),
  },
  {
    id: 'folder-archive',
    name: 'Quarterly Archive',
    parentId: null,
    userId: ALICE_ID,
    createdAt: minsAgo(500),
    updatedAt: minsAgo(45),
  },
  {
    id: 'folder-empty',
    name: 'New Initiatives',
    parentId: null,
    userId: ALICE_ID,
    createdAt: minsAgo(50),
    updatedAt: minsAgo(50),
  },
  {
    id: 'folder-partner',
    name: 'Partner Portal',
    parentId: null,
    userId: BOB_ID,
    createdAt: minsAgo(120),
    updatedAt: minsAgo(25),
  },
  // Shared folders below a shared parent, one named like an owned folder.
  {
    id: 'folder-partner-specs',
    name: 'Specs',
    parentId: 'folder-partner',
    userId: BOB_ID,
    createdAt: minsAgo(110),
    updatedAt: minsAgo(24),
  },
  {
    id: 'folder-partner-briefs',
    name: 'Partner Briefs',
    parentId: 'folder-partner-specs',
    userId: BOB_ID,
    createdAt: minsAgo(100),
    updatedAt: minsAgo(23),
  },
];

const INITIAL_FOLDERS: DriveFolderMetadata[] = [
  ...SEEDED_FOLDERS,
  ...manyIndexes().map((i) => ({
    id: `folder-many-${i}`,
    name: `Client Folder ${padded(i)}`,
    parentId: null,
    userId: ALICE_ID,
    createdAt: minsAgo(700 + i),
    updatedAt: minsAgo(300 + i),
  })),
  ...(STRESS_ITEMS
    ? [
        {
          id: 'folder-stress-long',
          name: 'Customer Success Playbooks and Renewals Strategy Workstreams',
          parentId: null,
          userId: ALICE_ID,
          createdAt: minsAgo(400),
          updatedAt: minsAgo(11),
        },
        {
          id: 'folder-stress-long-child',
          name: 'Renewals',
          parentId: 'folder-stress-long',
          userId: ALICE_ID,
          createdAt: minsAgo(390),
          updatedAt: minsAgo(40),
        },
        {
          id: 'folder-stress-shared',
          name: 'Partner Integration Requirements and Joint Launch Plans 2027',
          parentId: null,
          userId: BOB_ID,
          createdAt: minsAgo(380),
          updatedAt: minsAgo(13),
        },
      ]
    : []),
];

const STRESS_FILES: Array<{ name: string; fileType: string; owner?: string }> =
  [
    {
      name: 'Enterprise Onboarding Runbook for Regional Support Team 2.md',
      fileType: 'md',
    },
    {
      name: 'Annual Security Compliance Audit Findings & Remediations.pdf',
      fileType: 'pdf',
    },
    {
      name: 'Homepage Hero Illustration Variants for Spring Campaigns.png',
      fileType: 'png',
    },
    {
      name: 'Revenue Forecast Model by Segment and Region for FY2027.xlsx',
      fileType: 'xlsx',
    },
    {
      name: 'Information Architecture Whiteboard for Settings Area.canvas',
      fileType: 'canvas',
    },
    {
      name: 'Product Walkthrough Recording for the New Billing Screen.mp4',
      fileType: 'mp4',
    },
    {
      name: 'Webhook Retry Scheduler with Exponential Backoff Handling.ts',
      fileType: 'ts',
    },
    {
      name: 'Master Services Agreement Template and Regional Addenda.docx',
      fileType: 'docx',
      owner: BOB_ID,
    },
  ];

const LONG_FILENAME =
  'Quarterly Executive Business Review — Enterprise Expansion & Platform Architecture Notes (Final v4.2 Revised Edition).md';

// One tag far longer than a menu row, to hold the Tags menu to its width.
const FIXTURE_TAG_SETS = [
  {
    scope: 'user',
    definition: { id: 'tags-definition' },
    options: [
      {
        id: 'tag-launch',
        propertyDefinitionId: 'tags-definition',
        displayOrder: 0,
        color: '#3b82f6',
        value: { type: 'string', value: 'Launch' },
      },
      {
        id: 'tag-long',
        propertyDefinitionId: 'tags-definition',
        displayOrder: 1,
        color: '#22c55e',
        value: {
          type: 'string',
          value:
            'Quarterly planning follow-ups for the platform and infrastructure working group',
        },
      },
    ],
  },
] as TagSetResponse[];

function makeInitialDocs(): EntityData[] {
  const docs: EntityData[] = [
    {
      type: 'document',
      id: 'doc-plan',
      name: 'Q3 Operating Plan.md',
      fileType: 'md',
      ownerId: ALICE_ID,
      updatedAt: minsAgo(5),
      createdAt: minsAgo(60),
    },
    {
      type: 'document',
      id: 'doc-long',
      name: LONG_FILENAME,
      fileType: 'md',
      ownerId: ALICE_ID,
      updatedAt: minsAgo(8),
      createdAt: minsAgo(65),
    },
    {
      type: 'document',
      id: 'doc-handbook',
      name: 'Employee Handbook.pdf',
      fileType: 'pdf',
      ownerId: ALICE_ID,
      updatedAt: minsAgo(14),
      createdAt: minsAgo(120),
    },
    {
      type: 'document',
      id: 'doc-q3-spec',
      name: 'Launch Readiness Checklist.md',
      fileType: 'md',
      ownerId: ALICE_ID,
      projectId: 'folder-q3',
      updatedAt: minsAgo(6),
      createdAt: minsAgo(80),
    },
    {
      type: 'document',
      id: 'doc-design-hero',
      name: 'Brand Hero Mockup.png',
      fileType: 'png',
      ownerId: ALICE_ID,
      projectId: 'folder-design',
      updatedAt: minsAgo(18),
      createdAt: minsAgo(90),
    },
    {
      type: 'document',
      id: 'doc-shared-direct',
      name: 'Board Review Memo.md',
      fileType: 'md',
      ownerId: BOB_ID,
      updatedAt: minsAgo(4),
      createdAt: minsAgo(70),
    },
    {
      type: 'document',
      id: 'doc-shared-dm',
      name: '1:1 Feedback Notes.md',
      fileType: 'md',
      ownerId: BOB_ID,
      updatedAt: minsAgo(9),
      createdAt: minsAgo(95),
    },
    {
      type: 'document',
      id: 'doc-shared-channel',
      name: 'API Migration Plan.md',
      fileType: 'md',
      ownerId: BOB_ID,
      updatedAt: minsAgo(16),
      createdAt: minsAgo(110),
    },
    {
      type: 'document',
      id: 'doc-shared-sla',
      name: 'Partner SLA Terms.pdf',
      fileType: 'pdf',
      ownerId: BOB_ID,
      projectId: 'folder-partner',
      updatedAt: minsAgo(22),
      createdAt: minsAgo(140),
    },
    {
      type: 'document',
      id: 'doc-agent-summary',
      name: 'Daily Research Digest.md',
      fileType: 'md',
      ownerId: 'macro|research-agent@seed.macro.local',
      updatedAt: minsAgo(3),
      createdAt: minsAgo(30),
    },
    {
      // Shared in a group chat: a channel with no name of its own.
      type: 'document',
      id: 'doc-shared-group-chat',
      name: 'Offsite Agenda.md',
      fileType: 'md',
      ownerId: BOB_ID,
      updatedAt: minsAgo(19),
      createdAt: minsAgo(120),
    },
  ];

  // 40 archive documents inside Quarterly Archive to test large folder handling.
  for (let i = 1; i <= 40; i += 1) {
    docs.push({
      type: 'document',
      id: `doc-archive-${i}`,
      name: `Weekly Metrics Report #${String(i).padStart(2, '0')}`,
      fileType: 'md',
      ownerId: ALICE_ID,
      projectId: 'folder-archive',
      updatedAt: minsAgo(60 + i),
      createdAt: minsAgo(600 + i),
    });
  }

  for (const i of manyIndexes()) {
    docs.push(
      {
        type: 'document',
        id: `doc-many-${i}`,
        name: `Planning Notes #${padded(i)}`,
        fileType: 'md',
        ownerId: ALICE_ID,
        updatedAt: minsAgo(100 + i),
        createdAt: minsAgo(800 + i),
      },
      {
        type: 'document',
        id: `doc-shared-many-${i}`,
        name: `Partner Brief #${padded(i)}`,
        fileType: 'md',
        ownerId: BOB_ID,
        updatedAt: minsAgo(200 + i),
        createdAt: minsAgo(900 + i),
      }
    );
  }

  if (STRESS_ITEMS) {
    // Interleaved with the seeded files by modified time.
    STRESS_FILES.forEach((file, index) => {
      docs.push({
        type: 'document',
        id: `doc-stress-${file.fileType}`,
        name: file.name,
        fileType: file.fileType,
        ownerId: file.owner ?? ALICE_ID,
        updatedAt: minsAgo(2 + index * 3),
        createdAt: minsAgo(500 + index),
      });
    });
  }

  return docs;
}

function DriveRedesignFixture() {
  useHotKeyRoot();
  const [attachSplit, scopeId] = useHotkeyDOMScope('drive-fixture-split');
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false, enabled: false } },
  });
  // With `?signedIn` the viewer is signed in, so Share opens instead of
  // asking to log in. The real sidebar's folder menus read the same viewer:
  // they offer Rename and New subfolder only to the folder's owner. No
  // session exists, and tests abort every service call.
  if (params.has('signedIn') || realSidebar) {
    const viewer: UserInfoData = {
      id: ALICE_ID,
      userId: ALICE_ID,
      authenticated: true,
      permissions: [],
      email: '',
      name: null,
      licenseStatus: 'inactive',
      tutorialComplete: true,
      isAgent: false,
      group: null,
      hasChromeExt: false,
      hasTrialed: false,
      aiDataConsent: false,
      referralCode: '',
      createdAt: undefined,
    };
    queryClient.setQueryData(authKeys.userInfo.queryKey, viewer);
  }
  const router = createSplitRouter({
    routes: {
      definitions: [
        {
          ...appRoute,
          children: [
            { ...driveSplitRoute, children: [driveRootDocumentRoute] },
            legacyContentRoute,
          ],
        },
      ],
      defaultRoute: () => ({
        matches: [
          { id: 'app', params: {} },
          { id: 'drive', params: {} },
        ],
      }),
    },
    history: createMemoryHistory('/drive'),
    paneStore: createMemoryPaneStore(),
    policy: createTestPolicy().policy,
  });
  onCleanup(() => router.dispose());

  const [folders, setFolders] = createSignal<DriveFolderMetadata[]>([
    ...INITIAL_FOLDERS,
  ]);
  const [docs, setDocs] = createSignal<EntityData[]>(makeInitialDocs());
  const [trashed, setTrashed] = createSignal<DriveTrashItem[]>([
    {
      id: 'trash-old-draft',
      itemType: 'document',
      name: 'Deprecated Onboarding Draft.md',
      fileType: 'md',
      deletedAt: minsAgo(12),
      updatedAt: minsAgo(20),
      ownerId: ALICE_ID,
      parentFolderId: 'folder-product',
    },
    ...manyIndexes().map(
      (i): DriveTrashItem => ({
        id: `trash-many-${i}`,
        itemType: 'document',
        name: `Old Draft #${padded(i)}.md`,
        fileType: 'md',
        deletedAt: minsAgo(20 + i),
        updatedAt: minsAgo(40 + i),
        ownerId: ALICE_ID,
        parentFolderId: null,
      })
    ),
  ]);
  const [favorites, setFavorites] = createSignal<Favorite[]>([
    {
      entityId: 'doc-plan',
      entityType: 'document',
      fileType: 'md',
      sortOrder: 0,
      createdAt: minsAgo(10),
    },
    ...manyIndexes().map(
      (i): Favorite => ({
        entityId: `doc-archive-${i}`,
        entityType: 'document',
        fileType: 'md',
        sortOrder: i,
        createdAt: minsAgo(10 + i),
      })
    ),
  ]);
  const [openedLog, setOpenedLog] = createSignal<string[]>([]);

  const [rawState, setRawState] = createSignal<DriveState>({
    location: { kind: 'tab', tab: 'owned' },
    scope: 'default',
    sort: 'updated_at',
    search: '',
    facets: {},
    rootOpen: true,
    favoritesOpen: true,
    databasesOpen: true,
    expandedFolderIds: [],
  });

  const AGENT_ID = 'macro|research-agent@seed.macro.local';
  const [askAiCalls, setAskAiCalls] = createSignal(0);

  const matchesFilters = (
    entity: EntityData,
    term: string,
    facets: DriveState['facets']
  ): boolean => {
    if (term && !entity.name.toLocaleLowerCase().includes(term)) return false;
    const typeFilter = facets.type ?? [];
    if (typeFilter.length > 0) {
      if (entity.type !== 'document') return false;
      const ft = (entity.fileType ?? '').toLowerCase();
      const matchedType =
        (typeFilter.includes('file-pdf') && ft === 'pdf') ||
        (typeFilter.includes('doc-markdown') && ft === 'md');
      if (!matchedType) return false;
    }
    const creatorFilter = facets['created-by'] ?? [];
    if (creatorFilter.length > 0) {
      const allowed = new Set(
        creatorFilter.flatMap((id) =>
          resolveCreatorOptionIds(id, {
            userId: ALICE_ID,
            myAgentIds: [AGENT_ID],
            teamAgentIds: [AGENT_ID],
          })
        )
      );
      if (
        !('ownerId' in entity) ||
        !entity.ownerId ||
        !allowed.has(entity.ownerId)
      ) {
        return false;
      }
    }
    const modifiedFilter = (facets.modified ?? []).filter(
      isDriveModifiedPreset
    );
    if (modifiedFilter.length > 0) {
      const matchedModified = modifiedFilter.some((preset) =>
        matchesDateRange(
          'updatedAt' in entity ? entity.updatedAt : undefined,
          modifiedPresetRange(preset)
        )
      );
      if (!matchedModified) return false;
    }
    return true;
  };

  const candidatesForLocation = (
    location: DriveState['location'],
    hasTypeFilter: boolean,
    hasCreatorFilter: boolean,
    scope: DriveState['scope']
  ): EntityData[] => {
    if (location.kind === 'folder' && location.id) {
      const childFolders = hasTypeFilter
        ? []
        : folders()
            .filter((folder) => folder.parentId === location.id)
            .map(folderToProjectEntity);
      const childDocs = docs().filter(
        (doc) => 'projectId' in doc && doc.projectId === location.id
      );
      return [...childFolders, ...childDocs];
    }
    if (location.kind !== 'tab') return [];
    if (location.tab === 'shared') {
      return docs().filter(
        (doc) => 'ownerId' in doc && doc.ownerId !== ALICE_ID
      );
    }
    if (location.tab === 'owned') {
      // `all` lists every owner's files, as Soup's My Drive does.
      return hasCreatorFilter || scope === 'all'
        ? docs()
        : docs().filter((doc) => 'ownerId' in doc && doc.ownerId === ALICE_ID);
    }
    if (location.tab === 'recent')
      return docs().slice(0, MANY_ITEMS ? 8 + MANY_COUNT : 8);
    return [];
  };

  const buildItemsFor = (
    location: DriveState['location'],
    search: string,
    facets: DriveState['facets'],
    scope: DriveState['scope']
  ): DriveListItem[] => {
    const term = search.trim().toLocaleLowerCase();
    const typeFilter = facets.type ?? [];
    const creatorFilter = facets['created-by'] ?? [];
    return candidatesForLocation(
      location,
      typeFilter.length > 0,
      creatorFilter.length > 0,
      scope
    )
      .filter((entity) => matchesFilters(entity, term, facets))
      .map((entity) => ({ kind: 'entity' as const, id: entity.id, entity }));
  };

  // Shared with me (All) reads one paged query per section, as the data
  // source does: Shared directly lists one row a page, Team & Channels the
  // rest at once. `?sharedFail` fails Shared directly's first read until its
  // Try again.
  const readsSharedSections = () => {
    const current = rawState();
    return (
      current.location.kind === 'tab' &&
      current.location.tab === 'shared' &&
      driveShareScopeFromFacet(current.facets[DRIVE_SHARE_SOURCE_FACET_ID]) ===
        'all' &&
      !current.search.trim()
    );
  };
  const DIRECT_SECTION_IDS = ['doc-shared-direct', 'doc-shared-dm'];
  const [directPages, setDirectPages] = createSignal(1);
  const directListed = () => DIRECT_SECTION_IDS.slice(0, directPages());
  const [directFailed, setDirectFailed] = createSignal(
    params.has('sharedFail')
  );
  const sharedSections: readonly DriveSharedSection[] = [
    {
      scope: 'direct',
      has: (id) => !directFailed() && directListed().includes(id),
      hasMore: () =>
        !directFailed() && directPages() < DIRECT_SECTION_IDS.length,
      isLoading: () => false,
      isLoadingMore: () => false,
      failed: directFailed,
      loadMore: async () => {
        if (directFailed()) setDirectFailed(false);
        else setDirectPages((pages) => pages + 1);
      },
    },
    {
      scope: 'team_or_channel',
      has: (id) => !DIRECT_SECTION_IDS.includes(id),
      hasMore: () => false,
      isLoading: () => false,
      isLoadingMore: () => false,
      failed: () => false,
      loadMore: async () => {},
    },
  ];

  const mainItems = createMemo(() => {
    const items = buildItemsFor(
      rawState().location,
      rawState().search,
      rawState().facets,
      rawState().scope
    );
    if (!readsSharedSections()) return items;
    return items.filter(
      (item) =>
        !DIRECT_SECTION_IDS.includes(item.id) ||
        (!directFailed() && directListed().includes(item.id))
    );
  });

  const source: DriveListSource = {
    items: mainItems,
    isLoading: () => false,
    isFetching: () => false,
    isLoadingMore: () => false,
    sharedSections: () => (readsSharedSections() ? sharedSections : undefined),
    // Sections page on their own, as in the data source.
    hasMore: () => false,
    hasData: () => true,
    error: () => undefined,
    featuredIds: () => [],
    deferInteractions: () => false,
    loadMore: async () => {},
    refresh: async () => {},
  };

  const createFolderContents = (
    folderId: Accessor<string | null>
  ): DriveListSource => {
    const items = createMemo(() => {
      const id = folderId();
      return buildItemsFor(
        id === null ? { kind: 'tab', tab: 'owned' } : { kind: 'folder', id },
        '',
        {},
        'default'
      );
    });
    return {
      items,
      isLoading: () => false,
      isFetching: () => false,
      isLoadingMore: () => false,
      hasMore: () => false,
      hasData: () => true,
      error: () => undefined,
      featuredIds: () => [],
      deferInteractions: () => false,
      loadMore: async () => {},
      refresh: async () => {},
    };
  };

  const list = createDriveList({
    source,
    onActivate: (row) => setOpenedLog((prev) => [...prev, row.entity.name]),
  });

  const state = createDriveState({
    state: rawState,
    setState: setRawState,
    folders,
    list,
    showList: () => {},
  });

  const sidebar: DriveSidebarSource = {
    folders,
    foldersLoading: () => false,
    foldersError: () => false,
    retryFolders: async () => {},
    favorites,
    databases: () => [],
    databasesError: () => false,
    retryDatabases: async () => {},
  };

  const preferences = createDriveViewPreferences();
  const locationKey = createMemo(() =>
    driveLocationKey(state.value().location)
  );
  const inlineEdit = createDriveInlineEdit({
    visit: createMemo(on(locationKey, () => ({}))),
  });
  const activeSelection = createDriveActiveSelection();
  let focusSearchHandler: (() => void) | undefined;

  const undo = createDriveUndoManager({
    undoMove: async (items) => {
      for (const entry of items) {
        if (entry.entity.type === 'project') {
          setFolders((prev) =>
            prev.map((f) =>
              f.id === entry.entity.id
                ? { ...f, parentId: entry.previousProjectId }
                : f
            )
          );
        } else {
          setDocs((prev) =>
            prev.map((d) =>
              d.id === entry.entity.id
                ? { ...d, projectId: entry.previousProjectId ?? undefined }
                : d
            )
          );
        }
      }
      return true;
    },
    undoRename: async (entity, previousName) => {
      if (entity.type === 'project') {
        setFolders((prev) =>
          prev.map((f) =>
            f.id === entity.id ? { ...f, name: previousName } : f
          )
        );
      } else {
        setDocs((prev) =>
          prev.map((d) =>
            d.id === entity.id ? { ...d, name: previousName } : d
          )
        );
      }
      return true;
    },
    undoTrash: async (items) => {
      for (const entity of items) {
        const found = trashed().find((item) => item.id === entity.id);
        setTrashed((prev) => prev.filter((item) => item.id !== entity.id));
        if (found && found.itemType === 'project') {
          setFolders((prev) => [
            ...prev,
            {
              id: found.id,
              name: found.name,
              parentId: found.parentFolderId ?? null,
              userId: ALICE_ID,
              createdAt: minsAgo(30),
              updatedAt: minsAgo(1),
            },
          ]);
        } else if (found) {
          setDocs((prev) => [
            {
              type: 'document',
              id: found.id,
              name: found.name,
              fileType: found.fileType ?? 'md',
              ownerId: ALICE_ID,
              projectId: found.parentFolderId ?? undefined,
              updatedAt: minsAgo(1),
              createdAt: minsAgo(30),
            },
            ...prev,
          ]);
        }
      }
      return true;
    },
  });

  const trashSource: DriveTrashSource = {
    items: trashed,
    isLoading: () => false,
    isFetching: () => false,
    isLoadingMore: () => false,
    hasMore: () => false,
    error: () => undefined,
    loadMore: async () => {},
    refresh: async () => {},
    restoreItems: async (targets) => {
      const ids = new Set(targets.map((t) => t.id));
      const restoring = trashed().filter((item) => ids.has(item.id));
      setTrashed((prev) => prev.filter((item) => !ids.has(item.id)));
      for (const item of restoring) {
        if (item.itemType === 'project') {
          setFolders((prev) => [
            ...prev,
            {
              id: item.id,
              name: item.name,
              parentId: item.parentFolderId ?? null,
              userId: ALICE_ID,
              createdAt: minsAgo(30),
              updatedAt: minsAgo(1),
            },
          ]);
        } else {
          setDocs((prev) => [
            {
              type: 'document',
              id: item.id,
              name: item.name,
              fileType: item.fileType ?? 'md',
              ownerId: ALICE_ID,
              projectId: item.parentFolderId ?? undefined,
              updatedAt: minsAgo(1),
              createdAt: minsAgo(30),
            },
            ...prev,
          ]);
        }
      }
      return { restored: restoring.length, failed: 0 };
    },
    permanentlyDeleteItems: async (targets) => {
      const ids = new Set(targets.map((t) => t.id));
      const count = trashed().filter((item) => ids.has(item.id)).length;
      setTrashed((prev) => prev.filter((item) => !ids.has(item.id)));
      return { deleted: count, failed: 0 };
    },
  };

  let createdSeq = 1;
  const host: DriveRedesignHostActions = {
    createFolderInline: async (name, parentId) => {
      // Lists the folder under a temporary id while the write runs, as the
      // real host's optimistic overlay does.
      const tempId = `${OPTIMISTIC_FOLDER_ID_PREFIX}${createdSeq}`;
      setFolders((prev) => [
        ...prev,
        {
          id: tempId,
          name: name.trim(),
          parentId,
          userId: ALICE_ID,
          createdAt: minsAgo(0),
          updatedAt: minsAgo(0),
        },
      ]);
      const failed = await shouldFailInlineCommit();
      if (!failed) await holdInlineCreate();
      setFolders((prev) => prev.filter((folder) => folder.id !== tempId));
      if (failed) return undefined;
      const id = `folder-created-${createdSeq++}`;
      setFolders((prev) => [
        ...prev,
        {
          id,
          name: name.trim(),
          parentId,
          userId: ALICE_ID,
          createdAt: minsAgo(0),
          updatedAt: minsAgo(0),
        },
      ]);
      return id;
    },
    openCreateFolderWithFiles: () => {},
    renameEntityInline: async (entity, nextName) => {
      await holdRename();
      if (await shouldFailInlineCommit()) return false;
      const previousName = entity.name;
      if (entity.type === 'project') {
        setFolders((prev) =>
          prev.map((f) => (f.id === entity.id ? { ...f, name: nextName } : f))
        );
      } else {
        setDocs((prev) =>
          prev.map((d) => (d.id === entity.id ? { ...d, name: nextName } : d))
        );
      }
      undo.recordRename({
        entity: {
          id: entity.id,
          type: entity.type === 'project' ? 'project' : 'document',
          name: nextName,
        },
        previousName,
        nextName,
      });
      return true;
    },
    moveEntitiesWithUndo: async (
      entities,
      destinationFolderId,
      destinationName
    ) => {
      const undoItems = entities.map((entity) => ({
        entity: {
          id: entity.id,
          type: (entity.type === 'project' ? 'project' : 'document') as
            | 'project'
            | 'document',
          name: entity.name,
        },
        previousProjectId:
          'projectId' in entity ? (entity.projectId ?? null) : null,
      }));
      for (const entity of entities) {
        if (entity.type === 'project') {
          setFolders((prev) =>
            prev.map((f) =>
              f.id === entity.id ? { ...f, parentId: destinationFolderId } : f
            )
          );
        } else {
          setDocs((prev) =>
            prev.map((d) =>
              d.id === entity.id
                ? { ...d, projectId: destinationFolderId ?? undefined }
                : d
            )
          );
        }
      }
      undo.recordMove({
        items: undoItems,
        destinationFolderId,
        destinationName,
      });
      return true;
    },
    openMoveDialog: () => {},
    trashEntitiesWithUndo: async (entities) => {
      const ids = new Set(entities.map((e) => e.id));
      const newTrash: DriveTrashItem[] = entities.map((entity) => ({
        id: entity.id,
        itemType: entity.type === 'project' ? 'project' : 'document',
        name: entity.name,
        fileType: 'fileType' in entity ? entity.fileType : undefined,
        deletedAt: minsAgo(0),
        updatedAt: minsAgo(0),
        ownerId: ALICE_ID,
        parentFolderId:
          'projectId' in entity ? (entity.projectId ?? null) : null,
      }));
      setFolders((prev) => prev.filter((f) => !ids.has(f.id)));
      setDocs((prev) => prev.filter((d) => !ids.has(d.id)));
      setTrashed((prev) => [...newTrash, ...prev]);
      undo.recordTrash(
        entities.map((e) => ({
          id: e.id,
          type: e.type === 'project' ? 'project' : 'document',
          name: e.name,
        }))
      );
      return true;
    },
    toggleStarEntities: async (entities) => {
      setFavorites((prev) => {
        const next = [...prev];
        for (const entity of entities) {
          const idx = next.findIndex((f) => f.entityId === entity.id);
          if (idx >= 0) {
            next.splice(idx, 1);
          } else {
            next.push({
              entityId: entity.id,
              entityType: entity.type === 'project' ? 'project' : 'document',
              fileType: 'fileType' in entity ? (entity.fileType ?? null) : null,
              sortOrder: next.length,
              createdAt: minsAgo(0),
            });
          }
        }
        return next;
      });
    },
    isStarred: (entity) => favorites().some((f) => f.entityId === entity.id),
    unstarFavorite: async (fav) => {
      setFavorites((prev) => prev.filter((f) => f.entityId !== fav.entityId));
    },
    duplicateEntities: async () => {},
    shareEntities: (entities) => {
      window.driveShareCalls = [
        ...(window.driveShareCalls ?? []),
        entities.map((entity) => entity.id),
      ];
    },
    copyLink: async (entity) => {
      window.driveCopyLinkCalls = [
        ...(window.driveCopyLinkCalls ?? []),
        entity.id,
      ];
    },
    createNewItem: (blockName) => {
      const id = `doc-created-${createdSeq++}`;
      setDocs((prev) => [
        {
          type: 'document',
          id,
          name: `Untitled ${blockName}`,
          fileType: blockName === 'md' ? 'md' : 'md',
          ownerId: ALICE_ID,
          projectId: state.projectId(),
          updatedAt: minsAgo(0),
          createdAt: minsAgo(0),
        },
        ...prev,
      ]);
    },
    undoLatestWithToast: async () => {
      await undo.undoLatest();
    },
    canMutateEntity: (entity) =>
      !('ownerId' in entity) || entity.ownerId === ALICE_ID,
    openFolderInNewSplit: () => {},
    askAi: async () => {
      setAskAiCalls((count) => count + 1);
    },
  };

  const actions: DriveHostActions = {
    userId: () => ALICE_ID,
    canOpenNewSplit: () => false,
    openEntity: (entity) => {
      if (entity.type === 'project') {
        state.selectFolder(entity.id);
      } else {
        setOpenedLog((prev) => [...prev, entity.name]);
      }
    },
    openShortcut: (entity) => setOpenedLog((prev) => [...prev, entity.name]),
    openFavorite: (_fav, name) => setOpenedLog((prev) => [...prev, name]),
    openCreated: () => true,
    openFolderInNewSplit: () => {},
    shareFolder: () => {},
    uploadFiles: () => {},
    uploadFolder: () => {},
    dropFiles: () => {},
  };

  const knownFolders = createMemo(
    () =>
      new Map<string, KnownFolder>(
        folders().map((f) => [
          f.id,
          { id: f.id, name: f.name, parentId: f.parentId, ownerId: f.userId },
        ])
      )
  );

  const panel = {
    handle: {
      id: 'fixture-pane',
      isFirst: () => true,
      content: () => ({ type: 'drive', state: {} }),
    },
    isPanelActive: () => true,
    splitHotkeyScope: scopeId,
    panelRef: () => document.getElementById('fixture-main') ?? undefined,
    contentOffsetTop: () => 0,
  } as unknown as SplitPanelContextType;

  const isTrash = () => {
    const loc = state.value().location;
    return loc.kind === 'tab' && loc.tab === 'trash';
  };
  const isStarred = () => {
    const loc = state.value().location;
    return loc.kind === 'tab' && loc.tab === 'starred';
  };
  const startInlineFolder = () => {
    inlineEdit.startCreateFolder({
      parentId: state.projectId() ?? null,
      surface: preferences.viewMode(),
    });
  };

  return (
    <QueryClientProvider client={queryClient}>
      <UserContextProvider>
        <EmailLinksContextProvider>
          <SplitRouter.Root router={router}>
            <SplitRouter.Scope pane={router.panes()[0]!}>
              <TagSetsProvider tagSets={() => FIXTURE_TAG_SETS}>
                <DragDropProvider>
                  <DragDropSensors />
                  <KnownFoldersProvider value={knownFolders}>
                    <GlobalAppStateProvider
                      // Item menus read who the viewer muted and unread
                      // notifications; the sidebar listens for new ones.
                      notificationSource={
                        {
                          mutedEntities: () => [],
                          notificationsByEntity: () => ({}),
                          subscribe: () => () => {},
                        } as unknown as NotificationSource
                      }
                      blockOrchestrator={{} as BlockOrchestrator}
                    >
                      <MutationUndoProvider>
                        <SplitPanelContext.Provider value={panel}>
                          <DriveProvider
                            value={{
                              state,
                              source,
                              list,
                              sidebar,
                              actions,
                              tutorials: () => [],
                              redesignEnabled: () => true,
                            }}
                          >
                            <DriveRedesignProvider
                              value={{
                                preferences,
                                inlineEdit,
                                undo,
                                trash: trashSource,
                                host,
                                userName: (userId) =>
                                  userId === BOB_ID ? 'Bob Rivera' : '',
                                today: startOfDay(new Date()),
                                agents: {
                                  myAgents: () => [
                                    {
                                      userId: AGENT_ID,
                                      teamId: 'team-1',
                                      name: 'Research Agent',
                                      createdBy: ALICE_ID,
                                      createdAt: minsAgo(500),
                                      jobDescription: 'Research',
                                      personality: 'Direct',
                                      status: 'running',
                                    },
                                  ],
                                  teamAgents: () => [
                                    {
                                      userId: AGENT_ID,
                                      teamId: 'team-1',
                                      name: 'Research Agent',
                                      createdBy: ALICE_ID,
                                      createdAt: minsAgo(500),
                                      jobDescription: 'Research',
                                      personality: 'Direct',
                                      status: 'running',
                                    },
                                  ],
                                  myAgentIds: () => [AGENT_ID],
                                  teamAgentIds: () => [AGENT_ID],
                                  hasTeamAgents: () => true,
                                },
                                shareProvenance: (() => {
                                  const entries = new Map<
                                    string,
                                    DriveShareProvenance
                                  >([
                                    [
                                      driveShareProvenanceKey(
                                        'document',
                                        'doc-shared-direct'
                                      ),
                                      {
                                        entityType: 'document',
                                        entityId: 'doc-shared-direct',
                                        kind: 'direct',
                                      },
                                    ],
                                    [
                                      driveShareProvenanceKey(
                                        'document',
                                        'doc-shared-dm'
                                      ),
                                      {
                                        entityType: 'document',
                                        entityId: 'doc-shared-dm',
                                        kind: 'dm',
                                        channelId: 'dm-bob',
                                      },
                                    ],
                                    [
                                      driveShareProvenanceKey(
                                        'document',
                                        'doc-shared-channel'
                                      ),
                                      {
                                        entityType: 'document',
                                        entityId: 'doc-shared-channel',
                                        kind: 'channel',
                                        channelId: 'ch-eng',
                                        channelName: 'engineering',
                                      },
                                    ],
                                    [
                                      driveShareProvenanceKey(
                                        'document',
                                        'doc-shared-group-chat'
                                      ),
                                      {
                                        entityType: 'document',
                                        entityId: 'doc-shared-group-chat',
                                        kind: 'channel',
                                        channelId: 'ch-group-offsite',
                                        channelName: null,
                                      },
                                    ],
                                    [
                                      driveShareProvenanceKey(
                                        'document',
                                        'doc-shared-sla'
                                      ),
                                      {
                                        entityType: 'document',
                                        entityId: 'doc-shared-sla',
                                        kind: 'team',
                                        teamId: 'team-1',
                                        teamName: 'Acme Core',
                                      },
                                    ],
                                    [
                                      driveShareProvenanceKey(
                                        'project',
                                        'folder-partner'
                                      ),
                                      {
                                        entityType: 'project',
                                        entityId: 'folder-partner',
                                        kind: 'channel',
                                        channelId: 'ch-partners',
                                        channelName: 'partnerships',
                                      },
                                    ],
                                  ]);
                                  return {
                                    byKey: () => entries,
                                    get: (entity: {
                                      type: string;
                                      id: string;
                                    }) =>
                                      entries.get(
                                        driveShareProvenanceKey(
                                          entity.type,
                                          entity.id
                                        )
                                      ),
                                    isLoading: () => false,
                                    hasError: () => false,
                                    refresh: () => {},
                                  };
                                })(),
                                createFolderContents,
                                ...activeSelection,
                                focusSearch: () => focusSearchHandler?.(),
                                registerFocusSearch: (handler) => {
                                  focusSearchHandler = handler;
                                  return () => {
                                    if (focusSearchHandler === handler) {
                                      focusSearchHandler = undefined;
                                    }
                                  };
                                },
                              }}
                            >
                              <div
                                ref={(el) => attachGlobalDOMScope(el)}
                                data-ask-ai-calls={askAiCalls()}
                                class="flex h-screen w-screen overflow-hidden bg-page text-ink"
                              >
                                {/* The shell's Back control, for tests that
                                    hold Drive's own Back to its look. */}
                                <Show when={params.has('backReference')}>
                                  <div
                                    data-testid="split-back-reference"
                                    class="fixed bottom-2 left-2 z-50"
                                  >
                                    <SplitBackButton onBack={() => {}} />
                                  </div>
                                </Show>
                                <div
                                  id="fixture-main"
                                  ref={attachSplit}
                                  class="flex size-full min-h-0 min-w-0 flex-1 overflow-hidden"
                                >
                                  <Show
                                    when={isMobileFixture}
                                    fallback={
                                      <ViewShell.Root
                                        contentLayout="collection"
                                        asidePreferenceKey="documents"
                                        aside={{ preserveDuringResize: false }}
                                        main={{ preferredWidth: 680 }}
                                      >
                                        <ViewShell.Aside>
                                          <Show
                                            when={!realSidebar}
                                            fallback={
                                              <DriveRedesignSidebar
                                                onStartInlineFolder={
                                                  startInlineFolder
                                                }
                                              />
                                            }
                                          >
                                            <nav
                                              aria-label="Drive views"
                                              class="flex h-full flex-col gap-1 border-r border-edge-muted bg-panel p-3 text-sm"
                                            >
                                              <button
                                                type="button"
                                                class="rounded-lg px-2.5 py-1.5 text-left hover:bg-hover"
                                                onClick={() =>
                                                  state.selectTab('owned')
                                                }
                                              >
                                                My Drive
                                              </button>
                                              <button
                                                type="button"
                                                class="rounded-lg px-2.5 py-1.5 text-left hover:bg-hover"
                                                onClick={() =>
                                                  state.selectTab('recent')
                                                }
                                              >
                                                Recent
                                              </button>
                                              <button
                                                type="button"
                                                class="rounded-lg px-2.5 py-1.5 text-left hover:bg-hover"
                                                onClick={() =>
                                                  state.selectTab('shared')
                                                }
                                              >
                                                Shared with me
                                              </button>
                                              <button
                                                type="button"
                                                class="rounded-lg px-2.5 py-1.5 text-left hover:bg-hover"
                                                onClick={() =>
                                                  state.selectTab('starred')
                                                }
                                              >
                                                Starred
                                              </button>
                                              <button
                                                type="button"
                                                class="rounded-lg px-2.5 py-1.5 text-left hover:bg-hover"
                                                onClick={() =>
                                                  state.selectTab('trash')
                                                }
                                              >
                                                Trash
                                              </button>
                                              <div class="mt-3 px-2.5 text-xs font-semibold text-ink-muted">
                                                Folders
                                              </div>
                                              <For
                                                each={folders().filter(
                                                  (f) =>
                                                    !f.parentId &&
                                                    f.userId === ALICE_ID
                                                )}
                                              >
                                                {(folder) => (
                                                  <button
                                                    type="button"
                                                    class="rounded-lg px-2.5 py-1.5 text-left hover:bg-hover"
                                                    onClick={() =>
                                                      state.selectFolder(
                                                        folder.id
                                                      )
                                                    }
                                                  >
                                                    {folder.name}
                                                  </button>
                                                )}
                                              </For>
                                            </nav>
                                          </Show>
                                        </ViewShell.Aside>
                                        <CollectionPanes
                                          hasDetail={false}
                                          list={
                                            <div class="flex size-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-surface">
                                              <DriveRedesignHeader
                                                onStartInlineFolder={
                                                  startInlineFolder
                                                }
                                              />
                                              <ViewShell.Content>
                                                <div class="flex size-full min-h-0 min-w-0 flex-row overflow-hidden">
                                                  <div class="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
                                                    <DriveCreateContextMenu
                                                      disabled={
                                                        isTrash() || isStarred()
                                                      }
                                                      onStartInlineFolder={
                                                        startInlineFolder
                                                      }
                                                    >
                                                      <Switch>
                                                        <Match when={isTrash()}>
                                                          <DriveRedesignTrash />
                                                        </Match>
                                                        <Match
                                                          when={isStarred()}
                                                        >
                                                          <DriveRedesignStarred />
                                                        </Match>
                                                        <Match
                                                          when={
                                                            preferences.viewMode() ===
                                                            'grid'
                                                          }
                                                        >
                                                          <DriveRedesignGrid
                                                            onStartInlineFolder={
                                                              startInlineFolder
                                                            }
                                                          />
                                                        </Match>
                                                        <Match when={true}>
                                                          <DriveRedesignList
                                                            onStartInlineFolder={
                                                              startInlineFolder
                                                            }
                                                          />
                                                        </Match>
                                                      </Switch>
                                                    </DriveCreateContextMenu>
                                                  </div>
                                                </div>
                                              </ViewShell.Content>
                                            </div>
                                          }
                                        >
                                          {null}
                                        </CollectionPanes>
                                      </ViewShell.Root>
                                    }
                                  >
                                    <DriveRedesignMobileWorkspace />
                                  </Show>
                                </div>
                                <div data-testid="opened-log" class="sr-only">
                                  {openedLog().join('|')}
                                </div>
                                <ImperativeDialogHost />
                              </div>
                            </DriveRedesignProvider>
                          </DriveProvider>
                        </SplitPanelContext.Provider>
                      </MutationUndoProvider>
                    </GlobalAppStateProvider>
                  </KnownFoldersProvider>
                </DragDropProvider>
              </TagSetsProvider>
            </SplitRouter.Scope>
          </SplitRouter.Root>
        </EmailLinksContextProvider>
      </UserContextProvider>
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (root) {
  render(
    () => (
      <AnalyticsContextProvider>
        <PosthogProvider>
          <CreateContextProvider focusedPaneId={() => 'fixture-pane'}>
            <MemoryRouter>
              <Route path="*" component={DriveRedesignFixture} />
            </MemoryRouter>
          </CreateContextProvider>
        </PosthogProvider>
      </AnalyticsContextProvider>
    ),
    root
  );
}
