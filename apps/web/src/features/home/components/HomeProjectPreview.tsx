import { EntityDetail } from '@app/components/entity-detail/EntityDetail';
import { ViewBreadcrumbs } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { createSearchParams } from '@app/lib/split-router';
import { homeProjectSearch } from '../home-route-schema';
import { useHomeView } from '../home-view-context';

/** A task project's detail, hosted by Home instead of the Tasks workspace. */
export function HomeProjectPreview() {
  const { previewTarget, previewNavigationRequest, closePreview } =
    useHomeView();
  const [search, setSearch] = createSearchParams(homeProjectSearch);
  const id = () => previewTarget()!.blockId;

  return (
    <ViewBreadcrumbs.Root
      value={`initiative:${id()}`}
      onChange={(next) => {
        if (next === 'home') closePreview();
      }}
    >
      <ViewBreadcrumbs.Item value="home" metadata={null} order={0}>
        {(item) => (
          <ViewBreadcrumbs.ReturnButton onClick={item.onSelect}>
            {t('nav.home')}
          </ViewBreadcrumbs.ReturnButton>
        )}
      </ViewBreadcrumbs.Item>
      <EntityDetail
        target={{ type: 'initiative', id: id() }}
        navigationRequest={previewNavigationRequest()}
        initiative={{
          section: search.section,
          discussionId: search.discussionId,
          breadcrumbOrder: 1,
          onSectionChange: (section) =>
            setSearch({ section, discussionId: undefined }),
          onDelete: closePreview,
        }}
      />
    </ViewBreadcrumbs.Root>
  );
}
