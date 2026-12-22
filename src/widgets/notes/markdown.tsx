import { Fragment, useEffect, useRef, useState, type ReactNode } from 'react';
import { CheckIcon, CopyIcon } from './icons';
import {
  copyTextToClipboard,
  FENCE_LINE_RE,
  isValidHashtag,
  TASK_ITEM_RE,
} from './notesUtils';

export interface MarkdownPreviewProps {
  content: string;
  className?: string;
  onToggleTask?: (taskIndex: number) => void;
  onCopyCode?: (code: string) => void;
  onTagClick?: (tag: string) => void;
}

interface InlineOptions {
  onTagClick?: (tag: string) => void;
}

type BlockNode =
  | { type: 'heading'; level: 1 | 2 | 3 | 4; text: string }
  | { type: 'code'; lang: string; code: string }
  | { type: 'blockquote'; lines: string[] }
  | { type: 'hr' }
  | {
      type: 'ul';
      items: Array<{ text: string; checked?: boolean; taskIndex?: number }>;
    }
  | { type: 'ol'; items: string[] }
  | { type: 'paragraph'; lines: string[] };

const HEADING_RE = /^(#{1,4})\s+(.*)$/;
const HR_RE = /^\s*(?:---+|___+|\*\*\*+)\s*$/;
const UL_RE = /^\s*[-*+]\s+(.*)$/;
const OL_RE = /^\s*\d+\.\s+(.*)$/;
const BLOCKQUOTE_RE = /^\s*>\s?(.*)$/;
const SAFE_URL_RE = /^(?:https?:\/\/|mailto:)/i;

const INLINE_TOKEN_RE =
  /(`[^`\n]+`)|(\[([^\]\n]+)\]\(([^)\s]+)\))|(\*\*\*([^*\n]+)\*\*\*)|(\*\*([^*\n]+)\*\*)|(~~([^~\n]+)~~)|(\*([^*\n]+)\*)|((?:^|[\s(（【「])#([\u4e00-\u9fffA-Za-z0-9_-]{1,24}))/g;

function sanitizeUrl(rawUrl: string): string | null {
  const trimmed = rawUrl.trim();
  if (!SAFE_URL_RE.test(trimmed)) return null;
  try {
    const parsed = new URL(trimmed);
    if (
      parsed.protocol === 'http:' ||
      parsed.protocol === 'https:' ||
      parsed.protocol === 'mailto:'
    ) {
      return parsed.href;
    }
    return null;
  } catch {
    return null;
  }
}

function renderInline(
  text: string,
  options: InlineOptions,
  depth = 0
): ReactNode[] {
  if (!text) return [];
  if (depth > 3) return [text];

  const nodes: ReactNode[] = [];
  const regex = new RegExp(INLINE_TOKEN_RE.source, 'g');
  let lastIndex = 0;
  let keyCounter = 0;
  let match: RegExpExecArray | null;

  while ((match = regex.exec(text)) !== null) {
    const matchIndex = match.index;

    // Hashtag token may include a leading whitespace/punctuation char
    if (match[13] && match[14]) {
      const full = match[13];
      const tag = match[14];
      const hashPos = full.indexOf('#');
      const prefix = full.slice(0, hashPos);

      if (!isValidHashtag(tag)) {
        continue;
      }

      const preText = text.slice(lastIndex, matchIndex) + prefix;
      if (preText) {
        nodes.push(<Fragment key={`t-${keyCounter++}`}>{preText}</Fragment>);
      }

      if (options.onTagClick) {
        const clickHandler = options.onTagClick;
        nodes.push(
          <button
            key={`tag-${keyCounter++}`}
            type="button"
            className="yn-md-tag yn-md-tag--clickable"
            onClick={(e) => {
              e.stopPropagation();
              clickHandler(tag);
            }}
          >
            #{tag}
          </button>
        );
      } else {
        nodes.push(
          <span key={`tag-${keyCounter++}`} className="yn-md-tag">
            #{tag}
          </span>
        );
      }

      lastIndex = regex.lastIndex;
      continue;
    }

    if (matchIndex > lastIndex) {
      nodes.push(
        <Fragment key={`t-${keyCounter++}`}>
          {text.slice(lastIndex, matchIndex)}
        </Fragment>
      );
    }

    if (match[1]) {
      // Inline code
      const code = match[1].slice(1, -1);
      nodes.push(
        <code key={`code-${keyCounter++}`} className="yn-md-inline-code">
          {code}
        </code>
      );
    } else if (match[2] && match[3] && match[4]) {
      // Link
      const label = match[3];
      const safeHref = sanitizeUrl(match[4]);
      if (safeHref) {
        nodes.push(
          <a
            key={`a-${keyCounter++}`}
            href={safeHref}
            target="_blank"
            rel="noopener noreferrer"
            className="yn-md-link"
          >
            {renderInline(label, options, depth + 1)}
          </a>
        );
      } else {
        nodes.push(<Fragment key={`u-${keyCounter++}`}>{label}</Fragment>);
      }
    } else if (match[5] && match[6]) {
      // Bold + Italic
      nodes.push(
        <strong key={`bi-${keyCounter++}`}>
          <em>{renderInline(match[6], options, depth + 1)}</em>
        </strong>
      );
    } else if (match[7] && match[8]) {
      // Bold
      nodes.push(
        <strong key={`b-${keyCounter++}`}>
          {renderInline(match[8], options, depth + 1)}
        </strong>
      );
    } else if (match[9] && match[10]) {
      // Strikethrough
      nodes.push(
        <del key={`s-${keyCounter++}`} className="yn-md-del">
          {renderInline(match[10], options, depth + 1)}
        </del>
      );
    } else if (match[11] && match[12]) {
      // Italic
      nodes.push(
        <em key={`i-${keyCounter++}`}>
          {renderInline(match[12], options, depth + 1)}
        </em>
      );
    }

    lastIndex = regex.lastIndex;
  }

  if (lastIndex < text.length) {
    nodes.push(<Fragment key={`end-${keyCounter++}`}>{text.slice(lastIndex)}</Fragment>);
  }

  return nodes;
}

function parseBlocks(content: string): BlockNode[] {
  const lines = content.split(/\r?\n/);
  const blocks: BlockNode[] = [];
  let i = 0;
  let taskIndex = 0;

  while (i < lines.length) {
    const line = lines[i];

    if (line.trim() === '') {
      i += 1;
      continue;
    }

    // Fenced code block
    if (FENCE_LINE_RE.test(line)) {
      const lang = line.trim().slice(3).trim();
      const codeLines: string[] = [];
      i += 1;
      while (i < lines.length && !FENCE_LINE_RE.test(lines[i])) {
        codeLines.push(lines[i]);
        i += 1;
      }
      if (i < lines.length) i += 1; // Skip closing fence
      blocks.push({ type: 'code', lang, code: codeLines.join('\n') });
      continue;
    }

    // Horizontal rule
    if (HR_RE.test(line)) {
      blocks.push({ type: 'hr' });
      i += 1;
      continue;
    }

    // Heading
    const headingMatch = HEADING_RE.exec(line.trim());
    if (headingMatch) {
      const level = Math.min(4, headingMatch[1].length) as 1 | 2 | 3 | 4;
      blocks.push({ type: 'heading', level, text: headingMatch[2].trim() });
      i += 1;
      continue;
    }

    // Blockquote
    if (BLOCKQUOTE_RE.test(line)) {
      const quoteLines: string[] = [];
      while (i < lines.length) {
        const qm = BLOCKQUOTE_RE.exec(lines[i]);
        if (!qm) break;
        quoteLines.push(qm[1]);
        i += 1;
      }
      blocks.push({ type: 'blockquote', lines: quoteLines });
      continue;
    }

    // Unordered list / Task list
    if (TASK_ITEM_RE.test(line) || UL_RE.test(line)) {
      const items: Array<{ text: string; checked?: boolean; taskIndex?: number }> = [];
      while (i < lines.length) {
        const tm = TASK_ITEM_RE.exec(lines[i]);
        if (tm) {
          items.push({
            text: tm[4] ?? '',
            checked: tm[2].toLowerCase() === 'x',
            taskIndex,
          });
          taskIndex += 1;
          i += 1;
          continue;
        }
        const um = UL_RE.exec(lines[i]);
        if (um) {
          items.push({ text: um[1] });
          i += 1;
          continue;
        }
        break;
      }
      blocks.push({ type: 'ul', items });
      continue;
    }

    // Ordered list
    if (OL_RE.test(line)) {
      const items: string[] = [];
      while (i < lines.length) {
        const om = OL_RE.exec(lines[i]);
        if (!om) break;
        items.push(om[1]);
        i += 1;
      }
      blocks.push({ type: 'ol', items });
      continue;
    }

    // Paragraph (consecutive regular lines)
    const paraLines: string[] = [];
    while (i < lines.length) {
      const curr = lines[i];
      if (
        curr.trim() === '' ||
        FENCE_LINE_RE.test(curr) ||
        HR_RE.test(curr) ||
        HEADING_RE.test(curr.trim()) ||
        BLOCKQUOTE_RE.test(curr) ||
        TASK_ITEM_RE.test(curr) ||
        UL_RE.test(curr) ||
        OL_RE.test(curr)
      ) {
        break;
      }
      paraLines.push(curr);
      i += 1;
    }
    if (paraLines.length > 0) {
      blocks.push({ type: 'paragraph', lines: paraLines });
    }
  }

  return blocks;
}

interface CodeBlockProps {
  lang: string;
  code: string;
  onCopyCode?: (code: string) => void;
}

function CodeBlock({ lang, code, onCopyCode }: CodeBlockProps) {
  const [copied, setCopied] = useState(false);
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
      }
    };
  }, []);

  const handleCopy = async () => {
    const ok = await copyTextToClipboard(code);
    if (!ok) return;
    setCopied(true);
    onCopyCode?.(code);
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
    }
    timerRef.current = window.setTimeout(() => {
      setCopied(false);
      timerRef.current = null;
    }, 1500);
  };

  return (
    <div className="yn-md-codeblock">
      <div className="yn-md-codeblock__bar">
        <span className="yn-md-codeblock__lang">{lang || 'code'}</span>
        <button
          type="button"
          className={`yn-md-codeblock__copy ${copied ? 'is-copied' : ''}`}
          onClick={() => void handleCopy()}
          title="复制代码"
        >
          {copied ? (
            <>
              <CheckIcon size={12} />
              <span>已复制</span>
            </>
          ) : (
            <>
              <CopyIcon size={12} />
              <span>复制</span>
            </>
          )}
        </button>
      </div>
      <pre className="yn-md-codeblock__pre yn-scroll">
        <code>{code}</code>
      </pre>
    </div>
  );
}

function HeadingWaveAccent() {
  return (
    <svg
      className="yn-md-h2__wave"
      viewBox="0 0 64 6"
      fill="none"
      aria-hidden="true"
      preserveAspectRatio="none"
    >
      <path
        d="M1 3.5C6.5 1 11.5 6 17 3.5C22.5 1 27.5 6 33 3.5C38.5 1 43.5 6 49 3.5C54.5 1 59.5 6 63 3.5"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinecap="round"
      />
    </svg>
  );
}

export function MarkdownPreview({
  content,
  className,
  onToggleTask,
  onCopyCode,
  onTagClick,
}: MarkdownPreviewProps) {
  const trimmed = content.trim();
  if (!trimmed) {
    return (
      <div className={`yn-md yn-md--empty ${className ?? ''}`}>
        <span>在左侧输入 Markdown 内容，这里会实时呈现柔和排版…</span>
      </div>
    );
  }

  const blocks = parseBlocks(content);
  const inlineOptions: InlineOptions = { onTagClick };

  return (
    <div className={`yn-md ${className ?? ''}`}>
      {blocks.map((block, idx) => {
        switch (block.type) {
          case 'heading': {
            const inner = renderInline(block.text, inlineOptions);
            if (block.level === 1) {
              return (
                <h1 key={idx} className="yn-md-h1">
                  {inner}
                </h1>
              );
            }
            if (block.level === 2) {
              return (
                <h2 key={idx} className="yn-md-h2">
                  <span className="yn-md-h2__label">
                    {inner}
                    <HeadingWaveAccent />
                  </span>
                </h2>
              );
            }
            if (block.level === 3) {
              return (
                <h3 key={idx} className="yn-md-h3">
                  {inner}
                </h3>
              );
            }
            return (
              <h4 key={idx} className="yn-md-h4">
                {inner}
              </h4>
            );
          }

          case 'code':
            return (
              <CodeBlock
                key={idx}
                lang={block.lang}
                code={block.code}
                onCopyCode={onCopyCode}
              />
            );

          case 'hr':
            return <hr key={idx} className="yn-md-hr" />;

          case 'blockquote':
            return (
              <blockquote key={idx} className="yn-md-quote">
                {block.lines.map((line, lIdx) => (
                  <p key={lIdx}>
                    {line.trim() ? renderInline(line, inlineOptions) : '\u00A0'}
                  </p>
                ))}
              </blockquote>
            );

          case 'ul': {
            const hasTasks = block.items.some((it) => it.taskIndex !== undefined);
            return (
              <ul
                key={idx}
                className={`yn-md-ul ${hasTasks ? 'yn-md-ul--has-tasks' : ''}`}
              >
                {block.items.map((item, itemIdx) => {
                  if (item.taskIndex !== undefined) {
                    const tIdx = item.taskIndex;
                    const checked = Boolean(item.checked);
                    return (
                      <li
                        key={itemIdx}
                        className={`yn-md-task ${checked ? 'is-checked' : ''}`}
                      >
                        <button
                          type="button"
                          role="checkbox"
                          aria-checked={checked}
                          className={`yn-md-checkbox ${checked ? 'is-checked' : ''}`}
                          disabled={!onToggleTask}
                          onClick={() => onToggleTask?.(tIdx)}
                        >
                          {checked && <CheckIcon size={10} />}
                        </button>
                        <span className="yn-md-task__text">
                          {renderInline(item.text, inlineOptions)}
                        </span>
                      </li>
                    );
                  }
                  return (
                    <li key={itemIdx} className="yn-md-li">
                      {renderInline(item.text, inlineOptions)}
                    </li>
                  );
                })}
              </ul>
            );
          }

          case 'ol':
            return (
              <ol key={idx} className="yn-md-ol">
                {block.items.map((item, itemIdx) => (
                  <li key={itemIdx} className="yn-md-li">
                    {renderInline(item, inlineOptions)}
                  </li>
                ))}
              </ol>
            );

          case 'paragraph':
            return (
              <p key={idx} className="yn-md-p">
                {block.lines.map((line, lIdx) => (
                  <Fragment key={lIdx}>
                    {lIdx > 0 && <br />}
                    {renderInline(line, inlineOptions)}
                  </Fragment>
                ))}
              </p>
            );
        }
      })}
    </div>
  );
}
