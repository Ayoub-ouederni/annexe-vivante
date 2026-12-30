// A link to send to someone, by any means they like.

import { useState } from 'preact/hooks';

interface Props {
  /** From the `#` on. */
  path: string;
  /** What the button says. */
  children: string;
  /** For whom, when several of these are on the page. */
  who?: string;
  main?: boolean;
}

export const wholeLink = (path: string) => location.href.replace(/#.*$/, '') + path;

/** The link of a page that only runs on this computer is of no use to anybody else. */
export const isOnlyHere = /^(localhost|127\.|\[::1\])/.test(location.hostname);

export function CopyLink({ path, children, who, main }: Props) {
  const [copied, setCopied] = useState(false);
  const link = wholeLink(path);
  const copy = async () => {
    await navigator.clipboard.writeText(link).catch(() => prompt('Copy this link', link));
    setCopied(true);
    setTimeout(() => setCopied(false), 2500);
  };
  return (
    <button class={main ? 'main' : ''} aria-label={who && `${children} for ${who}`} onClick={copy}>
      {copied ? 'Copied' : children}
    </button>
  );
}
