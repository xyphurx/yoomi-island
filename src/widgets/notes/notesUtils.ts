import type { NoteItem } from './notesApi';

export const FENCE_LINE_RE = /^\s*```/;
export const TASK_ITEM_RE = /^(\s*[-*+]\s+\[)([ xX])(\](?:\s+(.*))?)$/;

const HEX_COLOR_RE = /^(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/;
const PURE_DIGITS_RE = /^\d+$/;
const HASHTAG_EXTRACT_RE = /(?:^|[\s(（【「])#([\u4e00-\u9fffA-Za-z0-9_-]{1,24})/g;

export function sortNotes(notes: readonly NoteItem[]): NoteItem[] {
  return [...notes].sort((a, b) => {
    if (a.pinned !== b.pinned) {
      return a.pinned ? -1 : 1;
    }
    const ta = Date.parse(a.updatedAt);
    const tb = Date.parse(b.updatedAt);
    if (!Number.isNaN(ta) && !Number.isNaN(tb) && ta !== tb) {
      return tb - ta;
    }
    return b.updatedAt.localeCompare(a.updatedAt);
  });
}

export function normalizeTag(raw: string): string {
  return raw.trim().replace(/^#+/, '').replace(/\s+/g, '-').slice(0, 24);
}

export function isValidHashtag(tag: string): boolean {
  if (!tag) return false;
  if (HEX_COLOR_RE.test(tag)) return false;
  if (PURE_DIGITS_RE.test(tag)) return false;
  return true;
}

export function extractHashtags(text: string): string[] {
  const withoutFences = text.replace(/```[\s\S]*?```/g, ' ');
  const withoutInlineCode = withoutFences.replace(/`[^`]*`/g, ' ');
  const found: string[] = [];
  const seen = new Set<string>();

  HASHTAG_EXTRACT_RE.lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = HASHTAG_EXTRACT_RE.exec(withoutInlineCode)) !== null) {
    const tag = match[1];
    if (!isValidHashtag(tag)) continue;
    const key = tag.toLowerCase();
    if (!seen.has(key)) {
      seen.add(key);
      found.push(tag);
    }
  }
  return found;
}

export function mergeTags(existing: readonly string[], extra: readonly string[]): string[] {
  const result: string[] = [];
  const seen = new Set<string>();
  for (const raw of [...existing, ...extra]) {
    const tag = normalizeTag(raw);
    if (!tag) continue;
    const key = tag.toLowerCase();
    if (!seen.has(key)) {
      seen.add(key);
      result.push(tag);
    }
  }
  return result;
}

export function deriveTitleFromContent(content: string): string {
  const lines = content.split(/\r?\n/);
  for (const rawLine of lines) {
    const trimmed = rawLine.trim();
    if (!trimmed || FENCE_LINE_RE.test(trimmed)) continue;
    const cleaned = trimmed
      .replace(/^#{1,6}\s+/, '')
      .replace(/^>\s*/, '')
      .replace(/^[-*+]\s+\[[ xX]\]\s*/, '')
      .replace(/^[-*+]\s+/, '')
      .replace(/^\d+\.\s+/, '')
      .replace(/\[([^\]]+)\]\([^)]+\)/g, '$1')
      .replace(/[*~`]/g, '')
      .trim();
    if (cleaned) {
      return cleaned.length > 36 ? `${cleaned.slice(0, 36)}…` : cleaned;
    }
  }
  return '无标题灵感';
}

export function getNoteDisplayTitle(note: Pick<NoteItem, 'title' | 'content'>): string {
  const explicit = note.title.trim();
  if (explicit) return explicit;
  return deriveTitleFromContent(note.content);
}

export function stripMarkdownPreview(content: string, maxLen = 96): string {
  const lines = content
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0 && !FENCE_LINE_RE.test(line));

  const joined = lines
    .map((line) =>
      line
        .replace(/^#{1,6}\s+/, '')
        .replace(/^>\s*/, '')
        .replace(/^[-*+]\s+\[[xX]\]\s*/, '✓ ')
        .replace(/^[-*+]\s+\[\s\]\s*/, '○ ')
        .replace(/^[-*+]\s+/, '· ')
        .replace(/^\d+\.\s+/, '')
        .replace(/\[([^\]]+)\]\([^)]+\)/g, '$1')
        .replace(/(\*\*|__|\*|~~|`)/g, '')
    )
    .join('  ')
    .replace(/\s+/g, ' ')
    .trim();

  if (!joined) return '空白便签';
  return joined.length > maxLen ? `${joined.slice(0, maxLen)}…` : joined;
}

export function toggleMarkdownTask(content: string, targetIndex: number): string {
  const lines = content.split(/\r?\n/);
  let inFence = false;
  let taskIdx = 0;

  const updated = lines.map((line) => {
    if (FENCE_LINE_RE.test(line)) {
      inFence = !inFence;
      return line;
    }
    if (inFence) return line;

    const match = TASK_ITEM_RE.exec(line);
    if (!match) return line;

    const currentIdx = taskIdx;
    taskIdx += 1;
    if (currentIdx !== targetIndex) return line;

    const isChecked = match[2].toLowerCase() === 'x';
    return `${match[1]}${isChecked ? ' ' : 'x'}${match[3]}`;
  });

  return updated.join('\n');
}

export function formatRelativeTime(iso: string, nowMs = Date.now()): string {
  const ts = Date.parse(iso);
  if (Number.isNaN(ts)) return '';

  const diffSec = Math.floor((nowMs - ts) / 1000);
  if (diffSec < 45) return '刚刚';
  if (diffSec < 3600) return `${Math.max(1, Math.floor(diffSec / 60))}分钟前`;
  if (diffSec < 86400) return `${Math.floor(diffSec / 3600)}小时前`;

  const date = new Date(ts);
  const now = new Date(nowMs);

  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (
    date.getFullYear() === yesterday.getFullYear() &&
    date.getMonth() === yesterday.getMonth() &&
    date.getDate() === yesterday.getDate()
  ) {
    return '昨天';
  }

  if (date.getFullYear() === now.getFullYear()) {
    return `${date.getMonth() + 1}月${date.getDate()}日`;
  }

  return `${date.getFullYear()}/${date.getMonth() + 1}/${date.getDate()}`;
}

export function formatFullTimestamp(iso: string): string {
  const ts = Date.parse(iso);
  if (Number.isNaN(ts)) return '';
  const d = new Date(ts);
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getMonth() + 1}月${d.getDate()}日 ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

export function countReadableChars(text: string): number {
  return text.replace(/\s+/g, '').length;
}

export async function copyTextToClipboard(text: string): Promise<boolean> {
  if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      // Fallback below
    }
  }
  if (typeof document === 'undefined') return false;
  try {
    const textarea = document.createElement('textarea');
    textarea.value = text;
    textarea.setAttribute('readonly', '');
    textarea.style.position = 'fixed';
    textarea.style.top = '-9999px';
    textarea.style.opacity = '0';
    document.body.appendChild(textarea);
    textarea.select();
    const ok = document.execCommand('copy');
    document.body.removeChild(textarea);
    return ok;
  } catch {
    return false;
  }
}

export function formatNoteAsMarkdown(note: Pick<NoteItem, 'title' | 'content'>): string {
  const title = note.title.trim();
  const content = note.content.trim();
  if (!title) return content;
  if (!content) return `# ${title}`;
  const firstLine = content.split(/\r?\n/)[0]?.trim() ?? '';
  if (firstLine === `# ${title}` || firstLine === title) {
    return content;
  }
  return `# ${title}\n\n${content}`;
}
