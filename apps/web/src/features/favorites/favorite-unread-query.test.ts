import type { EntityData } from '@entity';
import type { UnifiedNotification } from '@notifications/types';
import {
  firstPageRecord,
  recordedFirstPage,
  recordedIds,
} from '@queries/soup/graphql/first-page-golden';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { type Accessor, createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import {
  favoriteEntityFields,
  favoriteUnreadSoupInput,
} from './favorite-unread-query';
import {
  createFavoritesUnread,
  type FavoritesUnreadSource,
  favoritesUnreadSoupInput,
  favoriteUnreadBatches,
  type ReadFavoriteEntities,
  type UnreadRef,
} from './favorites-unread';

type FavoriteEntityType = Favorite['entityType'];

const [ENTITY_ID] = recordedIds('13', 1);

// Every favorite type: the indicator builds its input for each, and is only
// enabled for those `favoriteEntityFields` selects.
const TYPES = [
  'user',
  'chat',
  'channel',
  'channel_message',
  'document',
  'project',
  'email_thread',
  'calendar_event',
  'team',
  'call',
  'foreign_entity',
  'static_file',
  'crm_company',
  'crm_contact',
  'crm_pipeline',
  'reminder',
  'harness',
  'skill',
  'agent_session',
  'scheduled_action',
  'initiative',
  'database',
  'database_row',
  'form',
  'external_chat',
] as const satisfies readonly FavoriteEntityType[];
const _everyType: [
  Exclude<FavoriteEntityType, (typeof TYPES)[number]>,
] extends [never]
  ? true
  : never = true;

describe('favorite unread reads', () => {
  it.each(TYPES)(
    'a %s favorite sends the first page and input key it sent before',
    (entityType) => {
      expect(
        firstPageRecord(
          favoriteUnreadSoupInput({ entityId: ENTITY_ID, entityType })
        )
      ).toEqual(recordedFirstPage(`favorite.${entityType}`));
    }
  );

  it('reads a project favorite as the folder itself', () => {
    const favorite = { entityId: ENTITY_ID, entityType: 'project' as const };
    expect(favoriteUnreadSoupInput(favorite).filters?.projectFilter).toEqual({
      literal: { projectIdSelf: ENTITY_ID },
    });
  });

  it('selects no entity for other favorite types', () => {
    expect(
      favoriteEntityFields({ entityId: ENTITY_ID, entityType: 'chat' })
    ).toBeUndefined();
  });
});

type FavoriteRef = Pick<Favorite, 'entityId' | 'entityType'>;

const doc = (n: number): UnreadRef => ({
  entityType: 'document',
  entityId: `00000000-0000-4000-8000-${String(n).padStart(12, '0')}`,
});
const folder = (n: number): UnreadRef => ({
  entityType: 'project',
  entityId: `00000000-0000-4000-9000-${String(n).padStart(12, '0')}`,
});
const database = (n: number): FavoriteRef => ({
  entityType: 'database',
  entityId: `00000000-0000-4000-a000-${String(n).padStart(12, '0')}`,
});

function notification(
  favorite: FavoriteRef,
  state: UnifiedNotification['state']
): UnifiedNotification {
  return {
    id: `${favorite.entityId}:${state}`,
    entity_id: favorite.entityId,
    entity_type: favorite.entityType,
    created_at: '2026-12-01T00:00:00.000Z',
    updated_at: '2026-12-01T00:00:00.000Z',
    state,
    sent: true,
    viewed_at: null,
    notification_event_type: 'commented_on_document',
    notification_metadata: {
      tag: 'commented_on_document',
      content: {},
    } as UnifiedNotification['notification_metadata'],
  };
}

function entity(
  favorite: FavoriteRef,
  states: UnifiedNotification['state'][]
): EntityData {
  // Soup rows carry their notifications beside the entity's own fields.
  const fields = {
    id: favorite.entityId,
    name: 'Starred',
    ownerId: 'owner',
    notifications: states.map((state) => notification(favorite, state)),
  };
  if (favorite.entityType === 'project') {
    const folder = { ...fields, type: 'project' as const };
    return folder;
  }
  const file = { ...fields, type: 'document' as const };
  return file;
}

type FakeRead = {
  input: Accessor<SoupInitialInput | undefined>;
  options: ReturnType<Parameters<ReadFavoriteEntities>[1]>;
  setEntities: (entities: EntityData[]) => void;
  refreshes: number;
};

/** Soup reads that answer only what a test sets, and count refreshes. */
function fakeReads() {
  const reads: FakeRead[] = [];
  const read: ReadFavoriteEntities = (input, options) => {
    // An answer is for the input it was read with.
    const [answer, setAnswer] = createSignal<{
      entities: EntityData[];
      input: string;
    }>();
    const fake: FakeRead = {
      input,
      get options() {
        return options();
      },
      setEntities: (entities) =>
        setAnswer({ entities, input: JSON.stringify(input()) }),
      refreshes: 0,
    };
    reads.push(fake);
    return {
      get data() {
        const answered = answer();
        return answered
          ? { entities: answered.entities, groups: undefined }
          : undefined;
      },
      get hasPageData() {
        return answer()?.input === JSON.stringify(input());
      },
      get isPending() {
        return answer() === undefined;
      },
      get isEnabled() {
        return options().enabled;
      },
      refresh: async () => {
        fake.refreshes += 1;
      },
    };
  };
  return { reads, read };
}

function fakeSource() {
  const listeners = new Set<(notification: UnifiedNotification) => void>();
  const source: FavoritesUnreadSource = {
    notificationsByEntity: () => ({}),
    subscribe: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
  const notify = (favorite: FavoriteRef) => {
    for (const listener of listeners)
      listener(notification(favorite, 'unseen'));
  };
  return { source, notify };
}

function mount(favorites: readonly FavoriteRef[], authenticated = true) {
  const { reads, read } = fakeReads();
  const { source, notify } = fakeSource();
  const [current, setFavorites] = createSignal(favorites);
  const [signedIn, setSignedIn] = createSignal<boolean | undefined>(
    authenticated
  );
  return createRoot((dispose) => {
    const unread = createFavoritesUnread({
      favorites: current,
      authenticated: signedIn,
      source,
      read,
    });
    return {
      dispose,
      unread,
      reads,
      notify,
      setFavorites,
      setSignedIn,
    };
  });
}

const sidebarFavorites = (n: number): FavoriteRef[] =>
  Array.from({ length: n }, (_, i) => [
    doc(i),
    doc(n + i),
    folder(i),
    database(i),
  ]).flat();

describe('starred unread batches', () => {
  // The sidebar used to read each starred document and folder on its own.
  it.each([
    [15, 1],
    [30, 1],
    [66, 1],
    [67, 2],
  ])(
    '%i of each starred kind cost %i read(s) of only documents and folders',
    (n, batches) => {
      const view = mount(sidebarFavorites(n));
      expect(view.reads).toHaveLength(batches);
      const covered = view.reads.flatMap(
        (read) => read.options.graphqlCacheFirstEntities
      );
      expect(covered).toHaveLength(3 * n);
      expect(new Set(covered.map((ref) => ref.entityType))).toEqual(
        new Set(['DOCUMENT', 'PROJECT'])
      );
      for (const read of view.reads) {
        expect(read.options.enabled).toBe(true);
        expect(read.input()?.limit).toBe(
          read.options.graphqlCacheFirstEntities.length
        );
      }
      view.dispose();
    }
  );

  it('reads nothing while signed out or with no document or folder starred', () => {
    const signedOut = mount([doc(1), folder(1)], false);
    expect(signedOut.reads.map((read) => read.options.enabled)).toEqual([
      false,
    ]);
    signedOut.dispose();

    const databasesOnly = mount([database(1), database(2)]);
    expect(databasesOnly.reads).toHaveLength(0);
    databasesOnly.dispose();
  });

  it('marks the favorites whose entity has an unseen notification', () => {
    const seen = doc(1);
    const unseen = doc(2);
    const both = folder(3);
    const done = folder(4);
    const none = doc(5);
    const view = mount([seen, unseen, both, done, none, database(6)]);
    const [read] = view.reads;
    expect([seen, unseen, both].some(view.unread)).toBe(false);

    read.setEntities([
      entity(seen, ['seen']),
      entity(unseen, ['unseen']),
      entity(both, ['seen', 'unseen']),
      entity(done, ['done']),
      entity(none, []),
      // A row the read did not ask for marks nothing.
      entity(doc(7), ['unseen']),
    ]);
    expect(
      [seen, unseen, both, done, none, database(6), doc(7)].map(view.unread)
    ).toEqual([false, true, true, false, false, false, false]);
    view.dispose();
  });

  it('keeps one read when a favorite is added, and its answer until the next', () => {
    const view = mount([doc(1), doc(2)]);
    const [read] = view.reads;
    read.setEntities([entity(doc(1), ['unseen'])]);
    view.setFavorites([doc(1), doc(2), folder(3)]);
    expect(view.reads).toHaveLength(1);
    expect(read.input()?.limit).toBe(3);
    expect(view.unread(doc(1))).toBe(true);
    view.dispose();
  });

  it('keeps a dot while the batch its favorite moved into reads again', () => {
    const favorites = Array.from({ length: 201 }, (_, i) => doc(i));
    const last = doc(200);
    const view = mount(favorites);
    const [first, second] = view.reads;
    first.setEntities(favorites.slice(0, 200).map((ref) => entity(ref, [])));
    second.setEntities([entity(last, ['unseen'])]);
    expect(view.unread(last)).toBe(true);

    // Removing the first favorite moves the last into the first batch, which
    // shows its previous answer, without the last, until it reads again.
    view.setFavorites(favorites.slice(1));
    expect(first.options.graphqlCacheFirstEntities).toHaveLength(200);
    expect(view.unread(last)).toBe(true);

    first.setEntities(
      favorites.slice(1).map((ref) => entity(ref, ref === last ? ['seen'] : []))
    );
    expect(view.unread(last)).toBe(false);
    view.dispose();
  });

  it('drops a dot once its batch answers without its favorite', () => {
    const view = mount([doc(1), doc(2)]);
    const [read] = view.reads;
    read.setEntities([entity(doc(1), ['unseen']), entity(doc(2), [])]);
    expect(view.unread(doc(1))).toBe(true);
    read.setEntities([entity(doc(2), [])]);
    expect(view.unread(doc(1))).toBe(false);
    view.dispose();
  });

  // The call site's cost at N and 2N: what it reads, what comes back against
  // the rows the sidebar renders, and what it reads again after a write.
  it.each([
    { n: 40, batches: [120], refreshes: [1] },
    { n: 80, batches: [200, 40], refreshes: [0, 1] },
  ])(
    '$n of each starred kind read $batches rows and re-read one batch per write',
    ({ n, batches, refreshes }) => {
      const favorites = sidebarFavorites(n);
      const view = mount(favorites);
      const asked = view.reads.map(
        (read) => read.options.graphqlCacheFirstEntities
      );
      expect(asked.map((refs) => refs.length)).toEqual(batches);

      for (const [index, read] of view.reads.entries())
        read.setEntities(
          asked[index].map((ref) =>
            entity(
              {
                entityType:
                  ref.entityType === 'PROJECT' ? 'project' : 'document',
                entityId: ref.entityId,
              },
              ['unseen']
            )
          )
        );
      // Every row read is a starred row the sidebar renders.
      expect(asked.flat()).toHaveLength(3 * n);
      expect(favorites.filter(view.unread)).toHaveLength(3 * n);
      expect(favorites).toHaveLength(4 * n);

      // A notification about a row the sidebar does not show reads nothing.
      view.notify(doc(10_000));
      view.notify(database(0));
      expect(view.reads.map((read) => read.refreshes)).toEqual(
        refreshes.map(() => 0)
      );
      // One about a starred folder reads its batch again, and only that one.
      view.notify(folder(n - 1));
      expect(view.reads.map((read) => read.refreshes)).toEqual(refreshes);
      view.dispose();
    }
  );
});

describe('favoritesUnreadSoupInput', () => {
  it.each([doc(1), folder(1)])(
    'a batch of one %o sends what the single read sends',
    (favorite) => {
      expect(favoritesUnreadSoupInput([favorite])).toEqual(
        favoriteUnreadSoupInput(favorite)
      );
    }
  );

  it('names each document by id and each folder itself, and no other row', () => {
    const [batch] = favoriteUnreadBatches([
      folder(2),
      doc(1),
      database(1),
      folder(1),
      doc(1),
    ]);
    const input = favoritesUnreadSoupInput(batch);
    expect(input.limit).toBe(3);
    expect(input.filters?.documentFilter).toEqual({
      literal: { id: doc(1).entityId },
    });
    expect(JSON.stringify(input.filters?.projectFilter)).toContain(
      folder(1).entityId
    );
    expect(JSON.stringify(input.filters?.projectFilter)).toContain(
      folder(2).entityId
    );
    expect(JSON.stringify(input.filters?.projectFilter)).not.toContain(
      '"projectId"'
    );
    expect(input.filters?.databaseFilter).toBeUndefined();
  });

  it('splits more than 200 documents and folders into reads of 200', () => {
    const batches = favoriteUnreadBatches(sidebarFavorites(150));
    expect(batches.map((batch) => batch.length)).toEqual([200, 200, 50]);
  });
});
