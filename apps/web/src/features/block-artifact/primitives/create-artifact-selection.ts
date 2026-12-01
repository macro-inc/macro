import { type Accessor, createSignal } from 'solid-js';

/** Which version and scene of an artifact the block shows. */
export type ArtifactSelection = {
  /** The version shown; `undefined` follows the current one. */
  version: Accessor<number | undefined>;
  /** The scene opened; `undefined` is `index.html`. */
  scene: Accessor<string | undefined>;
  showVersion: (version: number | undefined) => void;
  showScene: (scene: string | undefined) => void;
};

/**
 * The block's version and scene. Choosing a version clears the scene: an
 * older version may not have it.
 */
export function createArtifactSelection(): ArtifactSelection {
  const [version, setVersion] = createSignal<number | undefined>();
  const [scene, setScene] = createSignal<string | undefined>();
  return {
    version,
    scene,
    showVersion(next) {
      setScene(undefined);
      setVersion(next);
    },
    showScene: setScene,
  };
}
