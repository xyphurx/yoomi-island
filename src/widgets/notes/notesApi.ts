import { sortNotes } from './notesUtils';

export interface NoteItem {
  id: string;
  title: string;
  content: string;
  pinned: boolean;
  tags: string[];
  createdAt: string;
  updatedAt: string;
}

export interface NoteSaveInput {
  id?: string;
  title: string;
  content: string;
  pinned: boolean;
  tags: string[];
}

const STORAGE_KEY = 'yoomi_island_notes_v1';

export function isTauriEnv(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

async function tauriInvoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<T>(command, args);
}

function generateId(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID();
  }
  return `note-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
}

function createSeedNotes(): NoteItem[] {
  const now = Date.now();
  const oneMinAgo = new Date(now - 60 * 1000).toISOString();
  const twelveMinAgo = new Date(now - 12 * 60 * 1000).toISOString();

  return [
    {
      id: 'seed-welcome-tip',
      title: '随手记小贴士 · 秒记与 Markdown',
      content: [
        '## 灵感随时落笔',
        '在紧凑面板顶部输入想法，按 `Enter` 秒记，`Shift+Enter` 换行，悬停卡片即可**一键复制**。',
        '',
        '- [x] 支持轻量 Markdown 实时分栏预览',
        '- [x] 支持置顶常用片段与 `#标签` 检索',
        '- [ ] 试试点击勾选这个待办项 ✨',
        '',
        '> 好的工具像一朵停在屏幕顶端的云，平时安静，需要时立刻出现。',
        '',
        '```ts',
        'const shortcut = "Ctrl+Enter 秒记 / Ctrl+S 保存";',
        '```',
        '',
        '#效率 #Markdown',
      ].join('\n'),
      pinned: true,
      tags: ['效率', 'Markdown'],
      createdAt: twelveMinAgo,
      updatedAt: oneMinAgo,
    },
    {
      id: 'seed-inspiration',
      title: '今日桌面灵感碎片',
      content: [
        '## Warm Blue 配色记录',
        '白天是微透的冰蓝雾白，入夜则沉静成柔和的深海藏蓝，灵感来自 [umili.xyz](https://www.umili.xyz/) 的圆润灵动岛美学。',
        '',
        '- 顶部悬停唤醒，移开后轻盈收起',
        '- 未来还可以接入番茄钟、剪贴板历史和音乐胶囊',
        '',
        '#灵感 #设计',
      ].join('\n'),
      pinned: false,
      tags: ['灵感', '设计'],
      createdAt: twelveMinAgo,
      updatedAt: twelveMinAgo,
    },
  ];
}

function readLocalNotes(): NoteItem[] {
  if (typeof window === 'undefined') return createSeedNotes();
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (raw === null) {
      const seeded = createSeedNotes();
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify(seeded));
      return seeded;
    }
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) {
      const seeded = createSeedNotes();
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify(seeded));
      return seeded;
    }
    const valid = parsed.filter(
      (item): item is NoteItem =>
        typeof item === 'object' &&
        item !== null &&
        typeof (item as NoteItem).id === 'string' &&
        typeof (item as NoteItem).content === 'string'
    );
    return sortNotes(valid);
  } catch {
    return createSeedNotes();
  }
}

function writeLocalNotes(notes: readonly NoteItem[]): void {
  if (typeof window === 'undefined') return;
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(sortNotes(notes)));
  } catch {
    // Ignore storage quota / private mode errors
  }
}

export async function notesList(): Promise<NoteItem[]> {
  if (isTauriEnv()) {
    const items = await tauriInvoke<NoteItem[]>('notes_list');
    return sortNotes(items);
  }
  return sortNotes(readLocalNotes());
}

export async function notesSave(note: NoteSaveInput): Promise<NoteItem> {
  if (isTauriEnv()) {
    return tauriInvoke<NoteItem>('notes_save', { note });
  }

  const list = readLocalNotes();
  const now = new Date().toISOString();
  const targetId = note.id?.trim() ? note.id.trim() : generateId();
  const existing = list.find((item) => item.id === targetId);

  const saved: NoteItem = {
    id: targetId,
    title: note.title,
    content: note.content,
    pinned: note.pinned,
    tags: [...note.tags],
    createdAt: existing?.createdAt ?? now,
    updatedAt: now,
  };

  const next = existing
    ? list.map((item) => (item.id === targetId ? saved : item))
    : [saved, ...list];

  writeLocalNotes(next);
  return saved;
}

export async function notesDelete(id: string): Promise<void> {
  if (isTauriEnv()) {
    await tauriInvoke<void>('notes_delete', { id });
    return;
  }
  const list = readLocalNotes().filter((item) => item.id !== id);
  writeLocalNotes(list);
}

export async function notesOpenDir(): Promise<boolean> {
  if (isTauriEnv()) {
    await tauriInvoke<void>('notes_open_dir');
    return true;
  }
  return false;
}
