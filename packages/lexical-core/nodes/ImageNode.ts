import {
  $applyNodeReplacement,
  type DOMConversionMap,
  type LexicalNode,
  type NodeKey,
  type SerializedLexicalNode,
  type Spread,
} from 'lexical';
import { type DecoratorComponent, getDecorator } from '../decoratorRegistry';
import { $applyIdFromSerialized } from '../plugins/nodeIdPlugin';
import {
  createMediaTypeGuard,
  createSerializedMediaTypeGuard,
  type MediaInfo,
  MediaNode,
} from './MediaNode';

/**
 * Horizontal placement of a top-level image. Absent means the default:
 * centered, or left for an image with constrained dimensions (email images).
 */
export type ImageAlign = 'left' | 'center' | 'right';

/**
 * The visible part of an image, as fractions (0 to 1) of its natural width
 * and height. The original file is kept, so a crop can be reset.
 */
export type ImageCrop = {
  x: number;
  y: number;
  width: number;
  height: number;
};

type ImageExtraProps = {
  alt: string;
  /** `null` is how collaboration hands back a cleared field. */
  align?: ImageAlign | null;
  crop?: ImageCrop | null;
};

export type SerializedImageNode = Spread<
  MediaInfo & ImageExtraProps,
  SerializedLexicalNode
>;

export type ImageDecoratorProps = MediaInfo & {
  key: NodeKey;
  alt: string;
  align?: ImageAlign;
  crop?: ImageCrop;
};

/** The longest alt text the editor accepts. */
export const IMAGE_ALT_MAX_LENGTH = 250;

/** `value` as an alignment, or `undefined` (the default) when it is not one. */
export function parseImageAlign(value: unknown): ImageAlign | undefined {
  return value === 'left' || value === 'center' || value === 'right'
    ? value
    : undefined;
}

const MIN_CROP_FRACTION = 0.01;

/**
 * `value` as a crop inside the image, or `undefined` when it is missing,
 * malformed, or covers the whole image.
 */
export function parseImageCrop(value: unknown): ImageCrop | undefined {
  if (!value || typeof value !== 'object') return undefined;
  const { x, y, width, height } = value as Record<string, unknown>;
  if (
    typeof x !== 'number' ||
    typeof y !== 'number' ||
    typeof width !== 'number' ||
    typeof height !== 'number' ||
    ![x, y, width, height].every(Number.isFinite)
  ) {
    return undefined;
  }
  const left = Math.min(Math.max(x, 0), 1 - MIN_CROP_FRACTION);
  const top = Math.min(Math.max(y, 0), 1 - MIN_CROP_FRACTION);
  const crop = {
    x: left,
    y: top,
    width: Math.min(Math.max(width, MIN_CROP_FRACTION), 1 - left),
    height: Math.min(Math.max(height, MIN_CROP_FRACTION), 1 - top),
  };
  const whole =
    crop.x === 0 && crop.y === 0 && crop.width === 1 && crop.height === 1;
  return whole ? undefined : crop;
}

function parseCropAttribute(value: string | null): ImageCrop | undefined {
  if (!value) return undefined;
  try {
    return parseImageCrop(JSON.parse(value));
  } catch {
    return undefined;
  }
}

export class ImageNode extends MediaNode<ImageExtraProps> {
  __alt: string;
  __align?: ImageAlign;
  __crop?: ImageCrop;

  constructor(
    srcType: string,
    id: string,
    url: string,
    alt: string,
    width: number,
    height: number,
    constrainedWidth?: number,
    constrainedHeight?: number,
    scale?: number,
    key?: NodeKey
  ) {
    super(
      srcType,
      id,
      url,
      width,
      height,
      constrainedWidth,
      constrainedHeight,
      scale,
      key
    );
    this.__alt = alt;
  }

  static getType(): string {
    return 'image';
  }

  getMediaType() {
    return 'image' as const;
  }

  protected getExtraProps(): ImageExtraProps {
    return {
      alt: this.__alt,
      align: this.__align,
      crop: this.__crop,
    };
  }

  protected applyExtraPropsFromJSON(json: Partial<ImageExtraProps>): void {
    if (json.alt !== undefined) {
      this.__alt = json.alt;
    }
    if (json.align !== undefined) this.__align = parseImageAlign(json.align);
    if (json.crop !== undefined) this.__crop = parseImageCrop(json.crop);
  }

  getDOMElement(): HTMLElement {
    const element = document.createElement('img');
    return element;
  }

  getAlt() {
    return this.__alt;
  }

  setAlt(alt: string, rerender = true) {
    const writable = this.getWritable();
    writable.__alt = alt;
    if (rerender) writable.__componentDirty = true;
  }

  getAlign(): ImageAlign | undefined {
    return this.__align;
  }

  setAlign(align: ImageAlign | undefined, rerender = true): this {
    const writable = this.getWritable();
    writable.__align = parseImageAlign(align);
    if (rerender) writable.__componentDirty = true;
    return writable;
  }

  getCrop(): ImageCrop | undefined {
    return this.__crop;
  }

  setCrop(crop: ImageCrop | undefined, rerender = true): this {
    const writable = this.getWritable();
    writable.__crop = parseImageCrop(crop);
    if (rerender) writable.__componentDirty = true;
    return writable;
  }

  static clone(node: ImageNode): ImageNode {
    const newNode = new ImageNode(
      node.__srcType,
      node.__id,
      node.__url,
      node.__alt,
      node.__width,
      node.__height,
      node.__constrainedWidth,
      node.__constrainedHeight,
      node.__scale,
      node.__key
    );
    newNode.__align = node.__align;
    newNode.__crop = node.__crop;
    newNode.__componentDirty = node.__componentDirty;
    newNode.__cachedDecoratorComponent = node.__cachedDecoratorComponent;
    return newNode;
  }

  static importJSON(serializedNode: SerializedImageNode): ImageNode {
    const node =
      $createImageNode(serializedNode).updateFromJSON(serializedNode);
    $applyIdFromSerialized(node, serializedNode);
    return node;
  }

  updateFromJSON(serializedNode: SerializedImageNode): this {
    const self = super.updateFromJSON(serializedNode);
    self.setAlt(serializedNode.alt ?? '');
    // Loro stores an absent field as null.
    self.setAlign(parseImageAlign(serializedNode.align));
    self.setCrop(parseImageCrop(serializedNode.crop));
    return self;
  }

  exportJSON(): SerializedImageNode {
    return {
      ...super.exportJSON(),
      alt: this.__alt,
      align: this.__align,
      crop: this.__crop,
      type: 'image',
    };
  }

  exportDOM() {
    const result = super.exportDOM();
    const img = result.element?.querySelector('img');
    if (img) {
      img.setAttribute('alt', this.__alt);
      if (this.__align) img.setAttribute('data-align', this.__align);
      if (this.__crop)
        img.setAttribute('data-crop', JSON.stringify(this.__crop));
    }
    return result;
  }

  static importDOM(): DOMConversionMap<HTMLElement> | null {
    return {
      img: (domNode: HTMLElement) => {
        const src = domNode.getAttribute('src');
        const alt = domNode.getAttribute('alt');
        const width = domNode.getAttribute('width');
        const height = domNode.getAttribute('height');
        const scale = domNode.getAttribute('data-scale');
        const srcType = domNode.getAttribute('data-src-type');
        const id = domNode.getAttribute('data-image-id');
        const constrainedWidth = domNode.getAttribute('data-constrained-width');
        const constrainedHeight = domNode.getAttribute(
          'data-constrained-height'
        );
        const align = parseImageAlign(domNode.getAttribute('data-align'));
        const crop = parseCropAttribute(domNode.getAttribute('data-crop'));

        if (src && id && srcType) {
          return {
            conversion: () => {
              const node = $createImageNode({
                srcType: srcType,
                id,
                url: src,
                alt: alt || '',
                width: width ? parseInt(width, 10) : 0,
                height: height ? parseInt(height, 10) : 0,
                scale: scale ? parseFloat(scale) : 1,
                constrainedWidth: constrainedWidth
                  ? parseInt(constrainedWidth, 10)
                  : undefined,
                constrainedHeight: constrainedHeight
                  ? parseInt(constrainedHeight, 10)
                  : undefined,
                align,
                crop,
              });
              return { node };
            },
            priority: 1,
          };
        }
        return null;
      },
      div: (domNode: HTMLElement) => {
        // Match only the exported wrapper shape (<div> whose sole child is
        // the <img>). Claiming any div with a descendant img would steal
        // ancestor containers (quote wrappers, merged paragraph divs) and
        // collapse them to just the image, dropping their other content.
        const img = domNode.firstElementChild;
        if (
          domNode.childElementCount !== 1 ||
          img?.tagName !== 'IMG' ||
          domNode.textContent?.trim() !== ''
        )
          return null;

        const src = img.getAttribute('src');
        const alt = img.getAttribute('alt');
        const width = img.getAttribute('width');
        const height = img.getAttribute('height');
        const scale = img.getAttribute('data-scale');
        const srcType = img.getAttribute('data-src-type');
        const id = img.getAttribute('data-image-id');
        const constrainedWidth = img.getAttribute('data-constrained-width');
        const constrainedHeight = img.getAttribute('data-constrained-height');
        const align = parseImageAlign(img.getAttribute('data-align'));
        const crop = parseCropAttribute(img.getAttribute('data-crop'));

        if (src && id && srcType) {
          return {
            conversion: () => {
              const node = $createImageNode({
                srcType: srcType,
                id,
                url: src,
                alt: alt || '',
                width: width ? parseInt(width, 10) : 0,
                height: height ? parseInt(height, 10) : 0,
                scale: scale ? parseFloat(scale) : 1,
                constrainedWidth: constrainedWidth
                  ? parseInt(constrainedWidth, 10)
                  : undefined,
                constrainedHeight: constrainedHeight
                  ? parseInt(constrainedHeight, 10)
                  : undefined,
                align,
                crop,
              });
              return { node };
            },
            priority: 2, // Higher priority for our wrapped format
          };
        }
        return null;
      },
    };
  }

  decorate(): DecoratorComponent<ImageDecoratorProps> | undefined {
    if (!this.__componentDirty && this.__cachedDecoratorComponent) {
      return this.__cachedDecoratorComponent;
    }
    const decorator = getDecorator<ImageDecoratorProps>(ImageNode);
    if (decorator) {
      const comp = () => decorator(this.exportComponentProps());
      this.__cachedDecoratorComponent = comp;
      this.__componentDirty = false;
      return comp;
    }
  }

  protected createNodeFromParams(params: {
    srcType: string;
    id: string;
    url: string;
    alt: string;
    width: number;
    height: number;
  }): LexicalNode {
    return $createImageNode(params);
  }

  exportComponentProps(): ImageDecoratorProps {
    return {
      srcType: this.__srcType,
      id: this.__id,
      url: this.__url,
      width: this.__width,
      height: this.__height,
      alt: this.__alt,
      key: this.__key,
      scale: this.__scale,
      constrainedWidth: this.__constrainedWidth,
      constrainedHeight: this.__constrainedHeight,
      align: this.__align,
      crop: this.__crop,
    };
  }
}

export function $createImageNode(params: {
  srcType: string;
  id?: string;
  url?: string;
  alt?: string;
  width?: number;
  height?: number;
  constrainedWidth?: number;
  constrainedHeight?: number;
  scale?: number;
  align?: ImageAlign | null;
  crop?: ImageCrop | null;
}) {
  const node = $applyNodeReplacement(
    new ImageNode(
      params.srcType,
      params.id ?? '',
      params.url ?? '',
      params.alt ?? '',
      params.width ?? 0,
      params.height ?? 0,
      params.constrainedWidth,
      params.constrainedHeight,
      params.scale ?? 1
    )
  );
  node.__align = parseImageAlign(params.align);
  node.__crop = parseImageCrop(params.crop);
  return node;
}

export const $isImageNode = createMediaTypeGuard(ImageNode);
export const isSerializedImageNode = createSerializedMediaTypeGuard('image');
