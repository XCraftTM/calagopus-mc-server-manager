import { faDiscord, faGithub, faGitlab } from '@fortawesome/free-brands-svg-icons';
import {
  faBook,
  faBug,
  faChevronLeft,
  faChevronRight,
  faCode,
  faGlobe,
  faHeart,
  faLink,
  type IconDefinition,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Button as LinkButton, Text } from '@mantine/core';
import { useState } from 'react';
import Markdown from 'react-markdown';
import rehypeRaw from 'rehype-raw';
import rehypeSanitize, { defaultSchema } from 'rehype-sanitize';
import remarkGfm from 'remark-gfm';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Group from '@/elements/layout/Group.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import type { ProjectPage as Page, ProjectGalleryImage, ProjectLink } from '../../lib/types.ts';
import { useExtTranslations } from '../../translations.ts';

/**
 * What a store description may keep: GitHub's rules (no scripts, styles or event handlers) plus
 * image sizes, alignment and YouTube embeds, which many projects use.
 */
const schema = {
  ...defaultSchema,
  tagNames: [...(defaultSchema.tagNames ?? []), 'center', 'u', 'iframe', 'figure', 'figcaption', 'video', 'source'],
  attributes: {
    ...defaultSchema.attributes,
    img: [...(defaultSchema.attributes?.img ?? []), 'width', 'height', 'align', 'loading'],
    p: [...(defaultSchema.attributes?.p ?? []), 'align'],
    div: [...(defaultSchema.attributes?.div ?? []), 'align'],
    td: [...(defaultSchema.attributes?.td ?? []), 'align', 'width'],
    iframe: [
      ['src', /^https:\/\/(www\.)?(youtube(-nocookie)?\.com\/embed\/|player\.vimeo\.com\/video\/)/],
      'width',
      'height',
      'allowFullScreen',
      'title',
    ],
    video: ['src', 'controls', 'width', 'height', 'poster'],
    source: ['src', 'type'],
  },
  protocols: { ...defaultSchema.protocols, src: ['http', 'https'] },
};

/**
 * HTML descriptions (CurseForge, SpigotMC) as one HTML block for the Markdown parser: without
 * blank lines and indentation nothing in them reads as Markdown (indented lines would become code).
 */
function htmlBlock(html: string) {
  const flat = html
    .split('\n')
    .map((l) => l.trim())
    .filter(Boolean)
    .join('\n');
  return `<div>\n${flat}\n</div>`;
}

/** The project's long description, sanitized; links open in a new tab. */
export function ProjectDescription({ page }: { page: Page }) {
  const { t } = useExtTranslations();
  if (!page.body) return null;
  return (
    <div className='mcm-project-body'>
      <Markdown
        remarkPlugins={[remarkGfm]}
        rehypePlugins={[rehypeRaw, [rehypeSanitize, schema]]}
        components={{
          a: ({ node: _node, ...props }) => <a {...props} target='_blank' rel='noreferrer noopener' />,
          img: ({ node: _node, ...props }) => <img {...props} loading='lazy' alt={props.alt ?? ''} />,
          // embeds and videos further down the description load when they come near, not all at once
          iframe: ({ node: _node, ...props }) => (
            <iframe {...props} loading='lazy' title={props.title || t('content.embeddedVideo', {})} />
          ),
          video: ({ node: _node, ...props }) => <video {...props} preload='metadata' />,
        }}
      >
        {page.body_format === 'html' ? htmlBlock(page.body) : page.body}
      </Markdown>
    </div>
  );
}

const LINK_ICONS: Record<ProjectLink['kind'], IconDefinition> = {
  website: faGlobe,
  source: faCode,
  issues: faBug,
  wiki: faBook,
  discord: faDiscord,
  donate: faHeart,
  other: faLink,
};

function linkIcon(link: ProjectLink) {
  if (link.kind === 'source' && link.url.includes('github.com')) return faGithub;
  if (link.kind === 'source' && link.url.includes('gitlab.')) return faGitlab;
  return LINK_ICONS[link.kind] ?? faLink;
}

/** Quick links like on the store page: source, issues, wiki, Discord, donations. */
export function ProjectLinks({ links }: { links: ProjectLink[] }) {
  const { t } = useExtTranslations();
  if (links.length === 0) return null;
  return (
    <Group gap={6}>
      {links.map((l) => (
        <LinkButton
          key={`${l.kind}|${l.url}`}
          size='xs'
          variant='default'
          component='a'
          href={l.url}
          target='_blank'
          rel='noreferrer noopener'
          color={l.kind === 'donate' ? 'pink' : undefined}
          leftSection={<FontAwesomeIcon icon={linkIcon(l)} className={l.kind === 'donate' ? 'text-pink-400' : ''} />}
        >
          {l.kind === 'other' || (l.kind === 'donate' && l.label)
            ? (l.label ?? t('content.links.other', {}))
            : t(`content.links.${l.kind}`, {})}
        </LinkButton>
      ))}
    </Group>
  );
}

/** The store's screenshots as a grid; a click opens the image large, with arrows to browse. */
export function ProjectGallery({ images }: { images: ProjectGalleryImage[] }) {
  const [open, setOpen] = useState<number | null>(null);
  const current = open === null ? null : images[open];
  return (
    <>
      <div className='mcm-gallery'>
        {images.map((img, i) => (
          <button key={img.url} type='button' className='mcm-gallery-item' onClick={() => setOpen(i)}>
            <img src={img.thumbnail ?? img.url} alt={img.title ?? ''} loading='lazy' />
            {img.title && (
              <Text size='sm' fw={600} truncate className='mcm-gallery-title'>
                {img.title}
              </Text>
            )}
          </button>
        ))}
      </div>
      <Modal
        className='mcm-root'
        opened={!!current}
        onClose={() => setOpen(null)}
        size='auto'
        title={current?.title ?? ''}
        centered
      >
        {current && open !== null && (
          <div className='mcm-gallery-view'>
            <img src={current.url} alt={current.title ?? ''} />
            {current.description && (
              <Text size='sm' c='dimmed' mt='xs'>
                {current.description}
              </Text>
            )}
            {images.length > 1 && (
              <Group justify='center' gap='xs' mt='xs'>
                <ActionIcon
                  variant='default'
                  aria-label='previous'
                  onClick={() => setOpen((open + images.length - 1) % images.length)}
                >
                  <FontAwesomeIcon icon={faChevronLeft} />
                </ActionIcon>
                <Text size='sm' c='dimmed'>
                  {open + 1} / {images.length}
                </Text>
                <ActionIcon variant='default' aria-label='next' onClick={() => setOpen((open + 1) % images.length)}>
                  <FontAwesomeIcon icon={faChevronRight} />
                </ActionIcon>
              </Group>
            )}
          </div>
        )}
      </Modal>
    </>
  );
}
