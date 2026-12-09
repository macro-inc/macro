import type {
  ArtifactLibrary,
  ArtifactLibraryEdit,
} from '@macro-inc/graphics/loro';
import { type Accessor, createContext, useContext } from 'solid-js';
import type { ArtifactImages } from '../core/artifact-document';

export const NO_ARTIFACT_LIBRARY: ArtifactLibrary = {
  styles: {},
  components: {},
};

/** Where an artifact's uploaded pictures are stored and served from. */
export interface ArtifactImageStore extends ArtifactImages {
  /** Stores a picture and returns its id, or nothing when it was refused. */
  upload: (file: File) => Promise<string | undefined>;
}

export const ArtifactLibraryContext = createContext<{
  library: Accessor<ArtifactLibrary>;
  /** Absent for viewers and for canvases that are not shared. */
  edit?: (edit: ArtifactLibraryEdit) => void;
  /**
   * Makes a change to the scene with these library edits in the same step of
   * history. Absent where `edit` is.
   */
  editWith?: (
    edits: readonly ArtifactLibraryEdit[],
    change: () => void
  ) => void;
  /** The source of the artifact on this canvas that others import by this name. */
  component?: (name: string) => string | undefined;
  /** Where uploaded images are stored and served from. */
  images?: ArtifactImageStore;
}>({ library: () => NO_ARTIFACT_LIBRARY });

export const useArtifactLibrary = () => useContext(ArtifactLibraryContext);
