import { t } from '@app/lib/i18n';
import { Show } from 'solid-js';
import { CollapsibleList } from '../components/CollapsibleList';
import type { EntityData } from '../types/entity';
import type { SearchLocation } from '../types/search';
import { isSearchEntity } from '../types/search';
import { SearchContentHitRow } from './search-content-hit-row';

interface ExtractorContentHitsProps {
  entity: EntityData;
  onClick?: (e: PointerEvent | MouseEvent, location?: SearchLocation) => void;
  visibleCount?: number;
}

/**
 * Renders collapsible list of content hit rows
 */
export function ContentHits(props: ExtractorContentHitsProps) {
  const contentHits = () => {
    if (!isSearchEntity(props.entity)) return [];
    // channel_message entities render their content inline in the row,
    // so skip the expandable content hits section to avoid duplication
    if (props.entity.type === 'channel_message') return [];
    return props.entity.search.contentHitData ?? [];
  };

  const visibleCount = () => props.visibleCount ?? 1;

  return (
    <Show when={contentHits().length > 0}>
      <CollapsibleList
        items={contentHits()}
        visibleCount={visibleCount()}
        // With none shown (Search rows), they are matches, not more of them.
        expandText={(count) =>
          visibleCount() > 0
            ? t('searchResults.moreMatches', { count })
            : t('searchResults.showMatches', { count })
        }
        collapseText={t('common.showLess')}
      >
        {(hit, index, count) => (
          <SearchContentHitRow
            hit={hit}
            onClick={props.onClick}
            index={index}
            count={count}
          />
        )}
      </CollapsibleList>
    </Show>
  );
}
