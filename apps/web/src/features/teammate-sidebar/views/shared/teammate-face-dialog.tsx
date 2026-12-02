import { PortraitPicker } from '@app/features/agent-creator/components/portrait-picker';
import { randomLook } from '@app/features/agent-creator/core/agent-portrait';
import type { AgentFace } from '@app/features/agent-creator/core/character';
import { t } from '@app/lib/i18n';
import XIcon from '@icon/system/regular/x.svg';
import { Button, Dialog, Panel } from '@ui';
import { createSignal, Show } from 'solid-js';

/**
 * The creator's portrait editor over the sidebar, for a teammate that already
 * exists: Save stores the face as its picture. It starts on the picture the
 * teammate has, or a fresh portrait when it has none.
 */
export function TeammateFaceDialog(props: {
  open: boolean;
  /** The teammate's current picture, if it has one. */
  pictureUrl: string | undefined;
  initial: string;
  onClose: () => void;
  onSave: (face: AgentFace) => Promise<void>;
}) {
  return (
    <Dialog
      open={props.open}
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
    >
      <Show when={props.open}>
        <FaceEditor
          pictureUrl={props.pictureUrl}
          initial={props.initial}
          onClose={props.onClose}
          onSave={props.onSave}
        />
      </Show>
    </Dialog>
  );
}

function FaceEditor(props: {
  pictureUrl: string | undefined;
  initial: string;
  onClose: () => void;
  onSave: (face: AgentFace) => Promise<void>;
}) {
  // Each opening starts from the teammate's face as it is now.
  const [face, setFace] = createSignal<AgentFace>(
    props.pictureUrl
      ? { kind: 'picture', url: props.pictureUrl }
      : { kind: 'portrait', look: randomLook() }
  );
  const [saving, setSaving] = createSignal(false);
  const [failed, setFailed] = createSignal(false);

  const save = async () => {
    setSaving(true);
    setFailed(false);
    try {
      await props.onSave(face());
      props.onClose();
    } catch {
      setFailed(true);
    } finally {
      setSaving(false);
    }
  };

  return (
    <Panel
      depth={2}
      class="w-[min(30rem,92vw)] rounded-xl text-ink"
      data-teammate-face-dialog
    >
      <Panel.Header class="gap-1 px-2">
        <Dialog.CloseButton
          as={Button}
          variant="ghost"
          size="icon-sm"
          disabled={saving()}
        >
          <XIcon class="pointer-events-none size-3.5 shrink-0 touch:size-6" />
        </Dialog.CloseButton>
        <Dialog.Title as="span" class="m-0 p-0 text-sm font-medium">
          {t('teammateSidebar.editPictureTitle')}
        </Dialog.Title>
      </Panel.Header>
      <Panel.Body class="flex flex-col gap-3 p-3">
        <PortraitPicker
          face={face()}
          onFace={setFace}
          initial={props.initial}
        />
        <Show when={failed()}>
          <p role="alert" class="text-sm text-failure-ink">
            {t('teammateSidebar.pictureFailed')}
          </p>
        </Show>
        <div class="flex justify-end gap-1 pt-2">
          <Button variant="ghost" disabled={saving()} onClick={props.onClose}>
            {t('teammateSidebar.cancelPicture')}
          </Button>
          <Button variant="primary" disabled={saving()} onClick={save}>
            {saving()
              ? t('teammateSidebar.savingPicture')
              : t('teammateSidebar.savePicture')}
          </Button>
        </div>
      </Panel.Body>
    </Panel>
  );
}
