import {
  decodePropDeclarations,
  propsForPage,
} from '@app/features/block-artifact/core/embed-settings';
import { useArtifact } from '@app/features/block-artifact/queries/artifact';
import { openArtifactPropsDialog } from '@app/features/block-artifact/views/artifact-props-dialog';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { enableArtifacts } from '@core/constant/featureFlags';
import type { ShapeItem } from '@macro-inc/graphics';
import { Show } from 'solid-js';
import { InspectorSection } from '../../components/inspector-section';
import { InspectorSelect } from '../../components/inspector-select';
import {
  setArtifactEmbedCommand,
  setDocumentDisplayCommand,
} from '../../core/document-display';
import { useCanvasView } from './canvas-view-parts';

/** The scene picker's value for the main page, which has no scene id. */
const MAIN_PAGE = '';

function InspectorButton(props: { onClick: () => void; children: string }) {
  return (
    <button
      type="button"
      class="w-full rounded border border-edge-muted p-2 text-xs hover:bg-hover"
      onClick={() => props.onClick()}
    >
      {props.children}
    </button>
  );
}

/**
 * What the inspector sets on an artifact placed on the canvas: showing its
 * page live, the scene it opens and the props it passes, as a document
 * embed sets them from its card's menu.
 */
export function ArtifactDocumentInspector(props: {
  item: ShapeItem<'document'>;
}) {
  const { editor } = useCanvasView();
  const flag = useFeatureFlag(enableArtifacts);
  const artifact = useArtifact(() => props.item.geometry.documentId);
  const current = () => (artifact.isSuccess ? artifact.data : undefined);
  const scenes = () => current()?.current.scenes ?? [];
  const declarations = () =>
    decodePropDeclarations(current()?.current.declares.props);
  const values = () =>
    propsForPage(declarations(), props.item.geometry.props ?? {});

  const set = (patch: {
    scene?: string | undefined;
    props?: Record<string, string | number | boolean>;
  }) =>
    editor.execute(setArtifactEmbedCommand, {
      id: props.item.id,
      scene: 'scene' in patch ? patch.scene : props.item.geometry.subpath,
      props: patch.props ?? props.item.geometry.props ?? {},
    });

  const editProps = () => {
    const loaded = current();
    if (!loaded) return;
    openArtifactPropsDialog({
      name: loaded.name,
      declarations: declarations(),
      values: values(),
      onSave: (props) => set({ props: { ...props } }),
    });
  };

  return (
    <Show when={flag().enabled}>
      <Show when={props.item.geometry.display !== 'embed'}>
        <div class="mx-3 mb-3">
          <InspectorButton
            onClick={() =>
              editor.execute(setDocumentDisplayCommand, {
                id: props.item.id,
                display: 'embed',
              })
            }
          >
            {t('artifacts.embedShowLive')}
          </InspectorButton>
        </div>
      </Show>
      <Show when={scenes().length > 0}>
        <InspectorSection title={t('artifacts.scene')}>
          <InspectorSelect
            label={t('artifacts.scene')}
            value={props.item.geometry.subpath ?? MAIN_PAGE}
            options={[
              { value: MAIN_PAGE, label: t('artifacts.mainScene') },
              ...scenes().map((scene) => ({
                value: scene.id,
                label: scene.title,
              })),
            ]}
            onChange={(scene) =>
              set({ scene: scene === MAIN_PAGE ? undefined : scene })
            }
          />
        </InspectorSection>
      </Show>
      <Show when={declarations().length > 0}>
        <InspectorSection title={t('artifacts.properties')}>
          <p class="text-xs text-ink-muted">
            {t('artifacts.propertiesSet', {
              set: Object.keys(values()).length,
              total: declarations().length,
            })}
          </p>
          <InspectorButton onClick={editProps}>
            {t('artifacts.editProperties')}
          </InspectorButton>
        </InspectorSection>
      </Show>
    </Show>
  );
}
