// The channel's media surfaces that load after their message is measured,
// each in its own section: images and videos stored without a size, a video
// with one, a video too thin for its controls, and an image document
// mentioned in a message's text. Files come
// from `/held/<name>`, which the test holds back and releases; the mentioned
// image's preview and signed URL are the stand-ins in `document-images/`.
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { JSX } from 'solid-js';
import { render } from 'solid-js/web';
import { MediaGrid } from '../Media/MediaGrid';
import type { MediaItem } from '../Media/media-items';
import { MentionedImages } from '../Message/MentionedImages';
import '@fontsource-variable/inter';
import '../../../index.css';

document.documentElement.dataset.touchDevice = String(isTouchDevice());
applyTheme('Macro Dark');

function item(
  kind: MediaItem['kind'],
  name: string,
  size?: { width: number; height: number }
): MediaItem {
  return {
    id: name,
    kind,
    src: `/held/${name}`,
    fullSrc: `/held/${name}`,
    width: size?.width ?? null,
    height: size?.height ?? null,
  };
}

// As an agent writes a mention of a file it made: the file type as blockName.
const MENTION = `<m-document-mention>${JSON.stringify({
  documentId: 'photo-1200x800.png',
  documentName: 'photo-1200x800.png',
  blockName: 'png',
})}</m-document-mention>`;

function Section(props: { name: string; children: JSX.Element }) {
  return (
    <section class="flow-root" data-section={props.name}>
      {props.children}
    </section>
  );
}

function Fixture() {
  return (
    // The app styles keep the page from scrolling, so this scrolls instead.
    <div class="h-dvh overflow-y-auto">
      <div
        class="flex flex-col gap-4 p-4"
        style={{ width: 'min(100%, 900px)' }}
      >
        <Section name="unsized-image">
          <MediaGrid
            variant="message"
            items={[item('image', 'banner-1600x400.png')]}
            onOpen={() => {}}
          />
        </Section>
        <Section name="unsized-gallery">
          <MediaGrid
            variant="message"
            items={[
              item('image', 'poster-400x1200.png'),
              item('image', 'square-300x300.png'),
            ]}
            onOpen={() => {}}
          />
        </Section>
        <Section name="unsized-video">
          <MediaGrid
            variant="message"
            items={[item('video', 'clip-640x360.webm')]}
            onOpen={() => {}}
          />
        </Section>
        <Section name="sized-video">
          <MediaGrid
            variant="message"
            items={[
              item('video', 'clip-480x360.webm', { width: 480, height: 360 }),
            ]}
            onOpen={() => {}}
          />
        </Section>
        <Section name="thin-video">
          <MediaGrid
            variant="message"
            items={[
              item('video', 'clip-640x360.webm', { width: 1920, height: 160 }),
            ]}
            onOpen={() => {}}
          />
        </Section>
        <Section name="mentioned-image">
          <MentionedImages content={MENTION} />
        </Section>
      </div>
    </div>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
