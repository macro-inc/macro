import { t } from '@app/lib/i18n';
import ArrowsOutLineVertical from '@icon/system/regular/arrows-out-line-vertical.svg';
import CaretRight from '@icon/system/regular/caret-right.svg';
import Check from '@icon/system/regular/check.svg';
import SlidersHorizontal from '@icon/system/regular/sliders-horizontal.svg';
import Stack from '@icon/system/regular/stack.svg';
import { Dropdown } from '@ui';
import { For, Show } from 'solid-js';
import {
  decodeEmbedSettings,
  decodePropDeclarations,
  type EmbedSettings,
} from '../core/embed-settings';
import { useArtifact } from '../queries/artifact';
import { openArtifactPropsDialog } from './artifact-props-dialog';

/** The scene picker's value for the main page, which has no scene id. */
const MAIN_PAGE = '';

/**
 * What an editor can set on an artifact embedded in a document, as rows of
 * its card's menu: the scene, the props, whether the card shows its header,
 * and fitting the page again after a resize by hand.
 */
export function ArtifactEmbedMenuItems(props: {
  documentId: string;
  blockParams: Readonly<Record<string, string>> | undefined;
  resizedByHand: boolean;
  /** Change some settings, on the card as it is when they are saved. */
  onChange: (patch: Partial<EmbedSettings>) => void;
  onFitHeight: () => void;
}) {
  const artifact = useArtifact(() => props.documentId);
  const settings = () => decodeEmbedSettings(props.blockParams);
  const current = () => (artifact.isSuccess ? artifact.data : undefined);
  const scenes = () => current()?.current.scenes ?? [];
  const declarations = () =>
    decodePropDeclarations(current()?.current.declares.props);

  const editProps = () => {
    const loaded = current();
    if (!loaded) return;
    openArtifactPropsDialog({
      name: loaded.name,
      declarations: declarations(),
      values: settings().props,
      onSave: (values) => props.onChange({ props: values }),
    });
  };

  return (
    <Dropdown.Group>
      <Show when={scenes().length > 0}>
        <Dropdown.Sub>
          <Dropdown.SubTrigger>
            <Stack class="size-4 shrink-0" />
            <span class="flex-1 truncate">{t('artifacts.scene')}</span>
            <CaretRight class="size-3.5 shrink-0" />
          </Dropdown.SubTrigger>
          <Dropdown.SubContent>
            <Dropdown.RadioGroup
              value={settings().scene ?? MAIN_PAGE}
              onChange={(scene) =>
                props.onChange({
                  scene: scene === MAIN_PAGE ? undefined : scene,
                })
              }
            >
              <Dropdown.RadioItem value={MAIN_PAGE}>
                <span class="flex-1 truncate">{t('artifacts.mainScene')}</span>
                <Dropdown.ItemIndicator>
                  <Check class="size-3.5" />
                </Dropdown.ItemIndicator>
              </Dropdown.RadioItem>
              <For each={scenes()}>
                {(scene) => (
                  <Dropdown.RadioItem value={scene.id}>
                    <span class="flex-1 truncate">{scene.title}</span>
                    <Dropdown.ItemIndicator>
                      <Check class="size-3.5" />
                    </Dropdown.ItemIndicator>
                  </Dropdown.RadioItem>
                )}
              </For>
            </Dropdown.RadioGroup>
          </Dropdown.SubContent>
        </Dropdown.Sub>
      </Show>
      <Show when={declarations().length > 0}>
        <Dropdown.Item onSelect={editProps}>
          <SlidersHorizontal class="size-4 shrink-0" />
          <span class="flex-1 truncate">{t('artifacts.properties')}</span>
        </Dropdown.Item>
      </Show>
      <Dropdown.CheckboxItem
        checked={settings().showTitle}
        onChange={(showTitle) => props.onChange({ showTitle })}
      >
        <span class="flex-1 truncate">{t('artifacts.showTitle')}</span>
      </Dropdown.CheckboxItem>
      <Show when={props.resizedByHand}>
        <Dropdown.Item onSelect={props.onFitHeight}>
          <ArrowsOutLineVertical class="size-4 shrink-0" />
          <span class="flex-1 truncate">{t('artifacts.fitHeight')}</span>
        </Dropdown.Item>
      </Show>
    </Dropdown.Group>
  );
}
