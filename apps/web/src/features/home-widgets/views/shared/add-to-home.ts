/**
 * Adding an item to the person's Home: from its title menu, or Home's own
 * Add widget, which picks a document or database first. Each is the
 * person's own click; nothing adds a widget for them. An artifact goes
 * through its own flow (`block-artifact`), which asks for the props its
 * page declares and remixes a team listing first.
 */

import { useAddArtifactToHome } from '@app/features/block-artifact/views/shared/add-to-home';
import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { EntityPickerDialog } from '@core/component/EntityPickerDialog';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
import { openDialog } from '@ui';
import { type HomeItem, homeItem } from '../../core/home-widgets';
import { useAddHomeWidget } from '../../queries/home-widgets';

/** Where the person asked to add it; a span attribute, never content. */
export type AddToHomeSource = 'menu' | 'home';

/** Pick a document or database the person can open; `undefined` when dismissed. */
async function pickItem(): Promise<HomeItem | undefined> {
  let picked: HomeItem | undefined;
  const dialog = openDialog(EntityPickerDialog, {
    labels: {
      get title() {
        return t('homeWidgets.pickTitle');
      },
      get search() {
        return t('homeWidgets.pickSearch');
      },
      get searching() {
        return t('homeWidgets.pickSearching');
      },
      get noResults() {
        return t('homeWidgets.pickNoResults');
      },
      get loadMore() {
        return t('homeWidgets.pickLoadMore');
      },
    },
    buckets: ['document', 'note', 'database'],
    accepts: (entity: EntityData) => homeItem(entity) !== undefined,
    onPick: (entity: EntityData) => {
      picked = homeItem(entity);
    },
  });
  await dialog.closed;
  return picked;
}

/**
 * Add to Home, and Home's Add widget, for one surface. Create it where the
 * surface sets up: its mutations must not be made after an await.
 */
export function useAddToHome() {
  const addWidget = useAddHomeWidget();
  const addArtifact = useAddArtifactToHome();

  const add = (item: HomeItem, source: AddToHomeSource) => {
    if (item.itemType === 'document' && item.fileType === 'artifact') {
      addArtifact.add(item.itemId, { source });
      return;
    }

    // The add request joins the person's click.
    const interaction = beginInteraction('home.widget.add', {
      attributes: {
        'home_widget.item_type': item.itemType,
        'home_widget.item_id': item.itemId,
        'home_widget.source': source,
      },
    });
    try {
      addWidget.mutate({
        itemType: item.itemType,
        itemId: item.itemId,
        settings: {},
        parent: interaction.span,
      });
    } finally {
      interaction.end();
    }
  };

  async function pickAndAdd() {
    const picked = await pickItem();
    if (picked) add(picked, 'home');
  }

  return {
    /** Whether an add, or an artifact's remix before it, is in flight. */
    pending: () => addWidget.isPending || addArtifact.pending(),
    add,
    pickAndAdd: () => fireAndForget(pickAndAdd(), 'home-widget'),
  };
}
