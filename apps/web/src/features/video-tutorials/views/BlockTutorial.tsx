import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Match, Show, Switch } from 'solid-js';
import { TUTORIALS, type Tutorial } from '../catalog';
import {
  TutorialPillView,
  TutorialRowView,
  TutorialSidebarItemView,
} from '../components/TutorialEntries';
import { TutorialSupportLip } from '../components/TutorialSupportLip';
import { TutorialVideoDialog } from '../components/TutorialVideoDialog';
import { TUTORIAL_IDS, type TutorialId } from '../core/tutorial-id';
import { createSupportLink } from '../primitives/create-support-link';
import {
  createTutorialState,
  type TutorialState,
} from '../primitives/create-tutorial-state';
import {
  keyboardAfterDismiss,
  TUTORIAL_ENTRY,
} from '../primitives/tutorial-keyboard';

/**
 * "Have questions about Macro CRM? Talk to us in your support channel." under
 * the video, when the person has a support channel. Mounts with the open
 * dialog, so the channel list is read only then. Following it closes the
 * dialog.
 */
function SupportLip(props: { block: string; onFollow: () => void }) {
  const support = createSupportLink();
  return (
    <Show when={support.channelId()}>
      {(channelId) => (
        <TutorialSupportLip
          block={props.block}
          onSelect={() => {
            props.onFollow();
            support.open(channelId());
          }}
        />
      )}
    </Show>
  );
}

/**
 * A translated view's own words for its sidebar entry. The tutorials aren't
 * translated yet, so a view in the interface language brings its messages
 * for the parts it shows.
 */
export type TutorialEntryWording = {
  label: () => string;
  description: (length: string) => string;
  dismiss: () => string;
};

function Entry(props: {
  tutorial: Tutorial;
  variant: 'row' | 'pill' | 'sidebar';
  class?: string;
  /** Label the entry with the block's name, among other tutorials. */
  named?: boolean;
  wording?: TutorialEntryWording;
}) {
  const state: TutorialState = createTutorialState(props.tutorial.id);
  const shown = () => TUTORIALS[state.shown()] ?? props.tutorial;
  // The shelf after a video ends: every other tutorial, in the blocks' order.
  const more = () =>
    TUTORIAL_IDS.flatMap((id) => {
      const tutorial = TUTORIALS[id];
      return tutorial && id !== state.shown() ? [tutorial] : [];
    });
  // The dialog has no trigger, so closing it hands the keyboard back to the
  // control that opened it, unless the support link took the person away or
  // focus already moved to something outside the dialog.
  let opener: HTMLElement | undefined;
  let followedSupport = false;
  const open = (event: MouseEvent) => {
    opener =
      event.currentTarget instanceof HTMLElement
        ? event.currentTarget
        : undefined;
    followedSupport = false;
    state.openVideo();
  };
  const returnKeyboard = (event: Event) => {
    if (event.defaultPrevented) return;
    event.preventDefault();
    if (!followedSupport && opener?.isConnected)
      opener.focus({ preventScroll: true });
  };
  // While the keyboard is on the entry, removing it would leave the keyboard
  // on nothing, so it moves to a neighbour picked before the entry goes. A
  // mouse press from elsewhere keeps focus where it was (Dismiss cancels its
  // mousedown), so it stays there.
  const dismiss = (event: MouseEvent) => {
    const root =
      event.currentTarget instanceof Element
        ? event.currentTarget.closest(TUTORIAL_ENTRY)
        : null;
    const next = root?.contains(document.activeElement)
      ? keyboardAfterDismiss(root)
      : undefined;
    state.dismiss();
    next?.focus({ preventScroll: true });
  };
  const entry = () => ({
    title: props.tutorial.title,
    snippet: props.tutorial.snippet,
    length: props.tutorial.length,
    onOpen: open,
    onDismiss: dismiss,
  });
  return (
    <Show when={!state.dismissed()}>
      <Switch>
        <Match when={props.variant === 'row'}>
          <TutorialRowView {...entry()} />
        </Match>
        <Match when={props.variant === 'pill'}>
          <TutorialPillView {...entry()} class={props.class} />
        </Match>
        <Match when={props.variant === 'sidebar'}>
          <TutorialSidebarItemView
            {...entry()}
            label={
              props.wording?.label() ??
              (props.named ? props.tutorial.block : undefined)
            }
            description={props.wording?.description(props.tutorial.length)}
            dismissLabel={props.wording?.dismiss()}
          />
        </Match>
      </Switch>
      <TutorialVideoDialog
        open={state.open()}
        onOpenChange={state.setOpen}
        title={shown().title}
        length={shown().length}
        videoUrl={shown().videoUrl}
        posterUrl={shown().posterUrl}
        onPlayStarted={state.recordPlay}
        more={more()}
        onSelectTutorial={state.show}
        onCloseAutoFocus={returnKeyboard}
        footer={(close) => (
          <SupportLip
            block={shown().block}
            onFollow={() => {
              state.recordSupportClick();
              followedSupport = true;
              close();
            }}
          />
        )}
      />
    </Show>
  );
}

/**
 * The block's tutorial, if it has one and this isn't a touch device. Phones,
 * tablets and the native apps never show tutorials, so on them no entry,
 * dialog or video mounts.
 */
function availableTutorial(id: TutorialId): Tutorial | undefined {
  if (isTouchDevice()) return undefined;
  return TUTORIALS[id];
}

/**
 * A block's "Learn how to use" row, pinned at the top of its main list. Renders
 * nothing until the block's video exists in the catalog, on touch devices, or once
 * dismissed.
 */
export function TutorialRow(props: { tutorial: TutorialId }) {
  return (
    <Show when={availableTutorial(props.tutorial)}>
      {(tutorial) => <Entry tutorial={tutorial()} variant="row" />}
    </Show>
  );
}

/** The entry as a button, centered in a block's empty state. */
export function TutorialPill(props: { tutorial: TutorialId; class?: string }) {
  return (
    <Show when={availableTutorial(props.tutorial)}>
      {(tutorial) => (
        <Entry tutorial={tutorial()} variant="pill" class={props.class} />
      )}
    </Show>
  );
}

/**
 * The entry as a sidebar item, at the top of a block's sidebar. `named` labels
 * it with the block ("Macro Docs") for a sidebar that lists several tutorials.
 */
export function TutorialSidebarItem(props: {
  tutorial: TutorialId;
  named?: boolean;
  wording?: TutorialEntryWording;
}) {
  return (
    <Show when={availableTutorial(props.tutorial)}>
      {(tutorial) => (
        <Entry
          tutorial={tutorial()}
          variant="sidebar"
          named={props.named}
          wording={props.wording}
        />
      )}
    </Show>
  );
}
