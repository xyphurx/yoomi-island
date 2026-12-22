import type { WidgetModule } from '../../types/widget';
import { NotesCompactView } from './NotesCompactView';
import { NotesFullView } from './NotesFullView';
import './notes.css';

export const notesWidget: WidgetModule = {
  id: 'notes',
  name: '随手记',
  icon: 'notes',
  order: 1,
  CompactView: NotesCompactView,
  FullView: NotesFullView,
};

export type { NoteItem, NoteSaveInput } from './notesApi';
