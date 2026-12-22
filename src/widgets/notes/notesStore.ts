import { useEffect, useSyncExternalStore } from 'react';
import { onNotesChangedEvent } from '../../lib/tauriBridge';
import {
  notesDelete,
  notesList,
  notesSave,
  type NoteItem,
  type NoteSaveInput,
} from './notesApi';
import {
  deriveTitleFromContent,
  extractHashtags,
  sortNotes,
  toggleMarkdownTask,
} from './notesUtils';

export interface NotesStoreSnapshot {
  notes: NoteItem[];
  selectedId: string | null;
  loading: boolean;
  loaded: boolean;
  saving: boolean;
  lastSavedAt: number | null;
  error: string | null;
}

type Listener = () => void;

const listeners = new Set<Listener>();
const noteVersions = new Map<string, number>();
const resolvedTempIds = new Map<string, string>();
const BROWSER_NOTES_EVENT = 'yoomi:browser-notes-changed';

let loadPromise: Promise<void> | null = null;
let syncWatcherInstalled = false;
let inFlightLocalMutations = 0;

function beginLocalMutation(): void {
  inFlightLocalMutations += 1;
}

function endLocalMutation(): void {
  window.setTimeout(() => {
    inFlightLocalMutations = Math.max(0, inFlightLocalMutations - 1);
  }, 90);
}

function notifyBrowserNotesChanged(): void {
  if (typeof window === 'undefined') return;
  window.dispatchEvent(new CustomEvent(BROWSER_NOTES_EVENT));
}

function resolveId(id: string): string {
  return resolvedTempIds.get(id) ?? id;
}

let state: NotesStoreSnapshot = {
  notes: [],
  selectedId: null,
  loading: false,
  loaded: false,
  saving: false,
  lastSavedAt: null,
  error: null,
};

function emit(): void {
  for (const listener of listeners) {
    listener();
  }
}

function setState(patch: Partial<NotesStoreSnapshot>): void {
  state = { ...state, ...patch };
  emit();
}

function bumpVersion(id: string): number {
  const next = (noteVersions.get(id) ?? 0) + 1;
  noteVersions.set(id, next);
  return next;
}

function ensureCrossWindowSyncInstalled(): void {
  if (syncWatcherInstalled || typeof window === 'undefined') return;
  syncWatcherInstalled = true;

  // Tauri native cross-window sync ("notes:changed" emitted by src-tauri on save/delete)
  onNotesChangedEvent(() => {
    if (inFlightLocalMutations > 0) return;
    void refreshNotes();
  });

  // Browser preview multi-instance / storage sync
  window.addEventListener('storage', (e) => {
    if (e.key === 'yoomi_island_notes_v1') {
      void refreshNotes();
    }
  });
  window.addEventListener(BROWSER_NOTES_EVENT, () => {
    if (inFlightLocalMutations > 0) return;
    void refreshNotes();
  });
}

export function subscribeNotes(listener: Listener): () => void {
  ensureCrossWindowSyncInstalled();
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function getNotesSnapshot(): NotesStoreSnapshot {
  return state;
}

export async function ensureNotesLoaded(): Promise<void> {
  ensureCrossWindowSyncInstalled();
  if (state.loaded) return;
  if (loadPromise) return loadPromise;

  setState({ loading: true, error: null });
  loadPromise = notesList()
    .then((items) => {
      const sorted = sortNotes(items);
      const selectedId =
        state.selectedId && sorted.some((n) => n.id === state.selectedId)
          ? state.selectedId
          : (sorted[0]?.id ?? null);
      setState({
        notes: sorted,
        selectedId,
        loading: false,
        loaded: true,
        error: null,
      });
    })
    .catch((err: unknown) => {
      const msg = err instanceof Error ? err.message : '加载便签失败';
      setState({ loading: false, loaded: true, error: msg });
    })
    .finally(() => {
      loadPromise = null;
    });

  return loadPromise;
}

export async function refreshNotes(): Promise<void> {
  try {
    const items = sortNotes(await notesList());
    const selectedId =
      state.selectedId && items.some((n) => n.id === state.selectedId)
        ? state.selectedId
        : (items[0]?.id ?? null);
    setState({ notes: items, selectedId, loaded: true, error: null });
  } catch (err: unknown) {
    const msg = err instanceof Error ? err.message : '刷新便签失败';
    setState({ error: msg });
  }
}

export function selectNoteById(id: string | null): void {
  const effective = id ? resolveId(id) : null;
  if (state.selectedId !== effective) {
    setState({ selectedId: effective });
  }
  if (!state.loaded) {
    void ensureNotesLoaded();
  } else if (effective && !state.notes.some((n) => n.id === effective)) {
    void refreshNotes();
  }
}

export const selectNote = selectNoteById;

export async function createQuickNote(
  rawText: string,
  pinned = false
): Promise<NoteItem | null> {
  const content = rawText.trim();
  if (!content) return null;

  const title = deriveTitleFromContent(content);
  const tags = extractHashtags(content);
  const now = new Date().toISOString();
  const tempId = `temp-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 7)}`;

  const optimistic: NoteItem = {
    id: tempId,
    title,
    content,
    pinned,
    tags,
    createdAt: now,
    updatedAt: now,
  };

  setState({
    notes: sortNotes([optimistic, ...state.notes]),
    selectedId: tempId,
    saving: true,
    error: null,
  });

  beginLocalMutation();
  try {
    const saved = await notesSave({
      title,
      content,
      pinned,
      tags,
    });
    resolvedTempIds.set(tempId, saved.id);
    const nextNotes = sortNotes(
      state.notes.map((item) => (item.id === tempId ? saved : item))
    );
    const nextSelected = state.selectedId === tempId ? saved.id : state.selectedId;
    setState({
      notes: nextNotes,
      selectedId: nextSelected,
      saving: false,
      lastSavedAt: Date.now(),
    });
    notifyBrowserNotesChanged();
    return saved;
  } catch (err: unknown) {
    const msg = err instanceof Error ? err.message : '保存便签失败';
    setState({
      notes: state.notes.filter((item) => item.id !== tempId),
      selectedId: state.selectedId === tempId ? (state.notes[1]?.id ?? null) : state.selectedId,
      saving: false,
      error: msg,
    });
    return null;
  } finally {
    endLocalMutation();
  }
}

export async function createBlankNote(initialTag?: string): Promise<NoteItem | null> {
  const tags = initialTag ? [initialTag] : [];
  setState({ saving: true, error: null });

  beginLocalMutation();
  try {
    const saved = await notesSave({
      title: '',
      content: '',
      pinned: false,
      tags,
    });
    const nextNotes = sortNotes([
      saved,
      ...state.notes.filter((item) => item.id !== saved.id),
    ]);
    setState({
      notes: nextNotes,
      selectedId: saved.id,
      saving: false,
      lastSavedAt: Date.now(),
    });
    notifyBrowserNotesChanged();
    return saved;
  } catch (err: unknown) {
    const msg = err instanceof Error ? err.message : '新建便签失败';
    setState({
      saving: false,
      error: msg,
    });
    return null;
  } finally {
    endLocalMutation();
  }
}

export async function updateNote(
  input: NoteSaveInput & { id: string }
): Promise<NoteItem | null> {
  const effectiveId = resolveId(input.id);
  const existing = state.notes.find((n) => n.id === effectiveId);
  const version = bumpVersion(effectiveId);
  const now = new Date().toISOString();

  const optimistic: NoteItem = {
    id: effectiveId,
    title: input.title,
    content: input.content,
    pinned: input.pinned,
    tags: [...input.tags],
    createdAt: existing?.createdAt ?? now,
    updatedAt: now,
  };

  const optimisticList = existing
    ? sortNotes(state.notes.map((n) => (n.id === effectiveId ? optimistic : n)))
    : sortNotes([optimistic, ...state.notes]);

  setState({
    notes: optimisticList,
    saving: true,
    error: null,
  });

  beginLocalMutation();
  try {
    const payload: NoteSaveInput = effectiveId.startsWith('temp-')
      ? {
          title: input.title,
          content: input.content,
          pinned: input.pinned,
          tags: [...input.tags],
        }
      : {
          id: effectiveId,
          title: input.title,
          content: input.content,
          pinned: input.pinned,
          tags: [...input.tags],
        };

    const saved = await notesSave(payload);
    if (effectiveId.startsWith('temp-')) {
      resolvedTempIds.set(effectiveId, saved.id);
    }

    // Avoid overwriting newer optimistic edits if user kept typing
    if (noteVersions.get(effectiveId) !== version) {
      return saved;
    }

    const reconciled = sortNotes(
      state.notes.map((n) => (n.id === effectiveId ? saved : n))
    );
    const nextSelected = state.selectedId === effectiveId ? saved.id : state.selectedId;

    setState({
      notes: reconciled,
      selectedId: nextSelected,
      saving: false,
      lastSavedAt: Date.now(),
    });
    notifyBrowserNotesChanged();
    return saved;
  } catch (err: unknown) {
    const msg = err instanceof Error ? err.message : '自动保存失败';
    setState({ saving: false, error: msg });
    return null;
  } finally {
    endLocalMutation();
  }
}

export async function toggleNotePin(id: string): Promise<NoteItem | null> {
  const target = state.notes.find((n) => n.id === id);
  if (!target) return null;
  return updateNote({
    id: target.id,
    title: target.title,
    content: target.content,
    pinned: !target.pinned,
    tags: target.tags,
  });
}

export async function toggleNoteTask(
  id: string,
  taskIndex: number
): Promise<NoteItem | null> {
  const target = state.notes.find((n) => n.id === id);
  if (!target) return null;
  const nextContent = toggleMarkdownTask(target.content, taskIndex);
  if (nextContent === target.content) return target;
  return updateNote({
    id: target.id,
    title: target.title,
    content: nextContent,
    pinned: target.pinned,
    tags: target.tags,
  });
}

export async function removeNote(id: string): Promise<boolean> {
  const previousNotes = state.notes;
  const previousSelected = state.selectedId;
  const idx = previousNotes.findIndex((n) => n.id === id);
  if (idx === -1) return false;

  const nextNotes = previousNotes.filter((n) => n.id !== id);
  let nextSelected = previousSelected;
  if (previousSelected === id) {
    const fallback = nextNotes[idx] ?? nextNotes[idx - 1] ?? null;
    nextSelected = fallback?.id ?? null;
  }

  setState({
    notes: nextNotes,
    selectedId: nextSelected,
    error: null,
  });

  if (id.startsWith('temp-')) {
    return true;
  }

  beginLocalMutation();
  try {
    await notesDelete(id);
    notifyBrowserNotesChanged();
    return true;
  } catch (err: unknown) {
    const msg = err instanceof Error ? err.message : '删除便签失败';
    setState({
      notes: previousNotes,
      selectedId: previousSelected,
      error: msg,
    });
    return false;
  } finally {
    endLocalMutation();
  }
}

export function useNotesStore(): NotesStoreSnapshot {
  const snapshot = useSyncExternalStore(subscribeNotes, getNotesSnapshot, getNotesSnapshot);

  useEffect(() => {
    void ensureNotesLoaded();
  }, []);

  return snapshot;
}
