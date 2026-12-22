import { createElement, lazy } from 'react';
import type { WidgetModule } from '../../types/widget';
import { NotesCompactView } from './NotesCompactView';
import { useNotesStore } from './notesStore';
import './notes.css';

// Lazy-split full Markdown editor so the resident main island never loads it into RAM
const NotesFullViewLazy = lazy(() => import('./NotesFullView'));

function NotesRailBadge() {
  const { notes } = useNotesStore();
  return createElement('span', { className: 'wb-rail__badge' }, String(notes.length));
}

export const notesWidget: WidgetModule = {
  id: 'notes',
  name: '随手记',
  icon: 'notes',
  order: 1,
  CompactView: NotesCompactView,
  FullView: NotesFullViewLazy,
  RailBadge: NotesRailBadge,
};

export type { NoteItem, NoteSaveInput } from './notesApi';
