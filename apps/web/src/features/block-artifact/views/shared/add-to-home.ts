/**
 * Adding an artifact to the person's Home, from every place that offers it:
 * the artifact's title menu, its chat card, the Artifacts page, and Home's
 * own Add widget. Each is the person's own click; nothing adds a widget for
 * them. Adding one listed in the team gallery remixes it first and adds the
 * copy, so nobody else's later edits run on the person's Home as them. The
 * widget asks for the props its version declares, as placing an embed does.
 */

import { beginInteraction } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import { openDialog } from '@ui';
import { ResultAsync } from 'neverthrow';
import {
  decodePropDeclarations,
  type EmbedProps,
  type PropDeclaration,
} from '../../core/embed-settings';
import { fetchArtifact } from '../../queries/artifact';
import { useRemixArtifact } from '../../queries/gallery';
import {
  type AddHomeWidgetArgs,
  useAddHomeWidget,
  useRemoveHomeWidget,
} from '../../queries/home-widgets';
import {
  ArtifactPickerDialog,
  type PickedArtifact,
} from '../artifact-picker-dialog';
import { openArtifactPropsDialog } from '../artifact-props-dialog';

/** Where the person asked to add it; a span attribute, never content. */
export type AddToHomeSource = 'menu' | 'chat' | 'gallery' | 'home';

export type AddToHomeOptions = {
  source: AddToHomeSource;
  /** The scene to show; the main page when absent. */
  scene?: string;
  /** Remix it first and add the person's own copy (a team gallery listing). */
  remixFirst?: boolean;
  /** The props to show, which skips asking for them (a widget's own). */
  props?: EmbedProps;
  /** A widget this one takes the place of, removed once it is added. */
  replaces?: string;
};

/** Ask for the props the artifact declares; `undefined` when dismissed. */
async function askForProps(
  name: string,
  declarations: readonly PropDeclaration[]
): Promise<EmbedProps | undefined> {
  let saved: EmbedProps | undefined;
  const dialog = openArtifactPropsDialog({
    name,
    declarations,
    values: {},
    onSave: (props) => {
      saved = props;
    },
  });
  await dialog.closed;
  return saved;
}

/** Pick one of the artifacts the person can open; `undefined` when dismissed. */
async function pickArtifact(): Promise<PickedArtifact | undefined> {
  let picked: PickedArtifact | undefined;
  const dialog = openDialog(ArtifactPickerDialog, {
    onPick: (artifact) => {
      picked = artifact;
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
  const remove = useRemoveHomeWidget();
  const remix = useRemixArtifact();

  const add = (args: AddHomeWidgetArgs, replaces: string | undefined) =>
    addWidget.mutate(args, {
      onSuccess: () => {
        if (replaces !== undefined && replaces !== args.documentId) {
          remove.mutate(replaces);
        }
      },
    });

  /**
   * One add, from the person's click to the request, as one interaction:
   * the remix, the props dialog and the add request all join its trace.
   */
  async function addFlow(documentId: string, options: AddToHomeOptions) {
    const interaction = beginInteraction('artifact.home_widget.add', {
      attributes: {
        'artifact.id': documentId,
        'artifact.home_widget.source': options.source,
        'artifact.home_widget.remix': options.remixFirst === true,
      },
    });
    const run = <T>(work: () => Promise<T>) => interaction.span.run(work);
    try {
      let target = documentId;
      if (options.remixFirst) {
        // The mutation shows its own failure.
        const remixed = await ResultAsync.fromPromise(
          run(() => remix.mutateAsync(documentId)),
          () => 'remix_failed' as const
        );
        if (remixed.isErr()) return;
        target = remixed.value.documentId;
      }

      const artifact = await ResultAsync.fromPromise(
        run(() => fetchArtifact(target)),
        () => 'artifact_unavailable' as const
      );
      if (artifact.isErr()) {
        // The server decides whether the person can open it.
        add(
          {
            documentId: target,
            settings: { scene: options.scene, props: { ...options.props } },
            parent: interaction.span,
          },
          options.replaces
        );
        return;
      }

      const declarations = decodePropDeclarations(
        artifact.value.current.declares.props
      );
      let props: EmbedProps = options.props ?? {};
      if (options.props === undefined && declarations.length > 0) {
        const asked = await askForProps(artifact.value.name, declarations);
        if (asked === undefined) return;
        props = asked;
      }

      add(
        {
          documentId: target,
          settings: { scene: options.scene, props: { ...props } },
          parent: interaction.span,
        },
        options.replaces
      );
    } finally {
      interaction.end();
    }
  }

  /** Pick an artifact, then add it (Home's Add widget). */
  async function pickAndAdd() {
    const picked = await pickArtifact();
    if (!picked) return;
    await addFlow(picked.id, { source: 'home' });
  }

  return {
    /** Whether an add, or the remix before it, is in flight. */
    pending: () => addWidget.isPending || remix.isPending,
    add: (documentId: string, options: AddToHomeOptions) =>
      fireAndForget(addFlow(documentId, options), 'artifact-home-widget'),
    pickAndAdd: () => fireAndForget(pickAndAdd(), 'artifact-home-widget'),
  };
}
