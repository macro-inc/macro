import { t } from '@app/lib/i18n';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import { Button } from '@ui';

/** Ends Search's list once a load has read its pages without finding a row
 * and more remain, as Mail's list does; pressing it reads on. */
export function SearchFurther(props: { onSearchFurther: () => void }) {
  return (
    <div class="my-1 flex min-h-12 items-center justify-center">
      <Button
        data-owns-enter
        variant="secondary"
        size="xs"
        class="bg-surface focus-visible:bg-list-hover"
        onClick={() => props.onSearchFurther()}
      >
        <CaretDownIcon class="size-2.5" />
        {t('searchResults.searchFurther')}
      </Button>
    </div>
  );
}
