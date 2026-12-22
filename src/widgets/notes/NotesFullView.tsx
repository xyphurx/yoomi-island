import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
} from 'react';
import type { WidgetViewProps } from '../../types/widget';
import {
  CheckIcon,
  CloseIcon,
  CopyIcon,
  EditIcon,
  EyeIcon,
  FolderIcon,
  PinIcon,
  PlusIcon,
  SearchIcon,
  SparkleIcon,
  SplitIcon,
  TrashIcon,
} from './icons';
import { MarkdownPreview } from './markdown';
import { notesOpenDir } from './notesApi';
import {
  createBlankNote,
  removeNote,
  selectNoteById,
  updateNote,
  useNotesStore,
} from './notesStore';
import {
  copyTextToClipboard,
  countReadableChars,
  formatFullTimestamp,
  formatNoteAsMarkdown,
  formatRelativeTime,
  getNoteDisplayTitle,
  mergeTags,
  normalizeTag,
  stripMarkdownPreview,
  toggleMarkdownTask,
} from './notesUtils';

type FilterMode = 'all' | 'pinned';
type ViewMode = 'edit' | 'split' | 'preview';

interface DraftState {
  id: string;
  title: string;
  content: string;
  pinned: boolean;
  tags: string[];
  dirty: boolean;
}

const AUTOSAVE_DELAY_MS = 450;

export function NotesFullView({ selectedNoteId, onNotify }: WidgetViewProps) {
  const { notes, selectedId, loading, saving } = useNotesStore();

  const [searchQuery, setSearchQuery] = useState('');
  const [filterMode, setFilterMode] = useState<FilterMode>('all');
  const [activeTag, setActiveTag] = useState<string | null>(null);
  const [viewMode, setViewMode] = useState<ViewMode>('split');

  const [draftTitle, setDraftTitle] = useState('');
  const [draftContent, setDraftContent] = useState('');
  const [draftPinned, setDraftPinned] = useState(false);
  const [draftTags, setDraftTags] = useState<string[]>([]);
  const [tagInput, setTagInput] = useState('');
  const [saveBadge, setSaveBadge] = useState<'saved' | 'saving' | 'dirty'>('saved');

  const [copiedMarkdown, setCopiedMarkdown] = useState(false);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [nowMs, setNowMs] = useState(() => Date.now());

  const titleInputRef = useRef<HTMLInputElement | null>(null);
  const editorRef = useRef<HTMLTextAreaElement | null>(null);
  const autosaveTimerRef = useRef<number | null>(null);
  const copyTimerRef = useRef<number | null>(null);
  const deleteConfirmTimerRef = useRef<number | null>(null);

  const loadedNoteIdRef = useRef<string | null>(null);
  const loadedUpdatedAtRef = useRef<string | null>(null);
  const draftRef = useRef<DraftState | null>(null);

  useEffect(() => {
    if (selectedNoteId) {
      selectNoteById(selectedNoteId);
    }
  }, [selectedNoteId]);

  const activeNote = useMemo(() => {
    if (notes.length === 0) return null;
    if (selectedId) {
      const found = notes.find((n) => n.id === selectedId);
      if (found) return found;
    }
    return notes[0] ?? null;
  }, [notes, selectedId]);

  const flushDraft = useCallback(async () => {
    if (autosaveTimerRef.current !== null) {
      window.clearTimeout(autosaveTimerRef.current);
      autosaveTimerRef.current = null;
    }
    const current = draftRef.current;
    if (!current || !current.dirty) return;

    draftRef.current = { ...current, dirty: false };
    setSaveBadge('saving');
    const saved = await updateNote({
      id: current.id,
      title: current.title,
      content: current.content,
      pinned: current.pinned,
      tags: current.tags,
    });
    if (saved && draftRef.current?.id === current.id) {
      draftRef.current = { ...draftRef.current, id: saved.id };
      loadedNoteIdRef.current = saved.id;
    }
    if (!draftRef.current?.dirty) {
      setSaveBadge('saved');
    }
  }, []);

  const scheduleAutosave = useCallback(() => {
    if (autosaveTimerRef.current !== null) {
      window.clearTimeout(autosaveTimerRef.current);
    }
    setSaveBadge('dirty');
    autosaveTimerRef.current = window.setTimeout(() => {
      autosaveTimerRef.current = null;
      void flushDraft();
    }, AUTOSAVE_DELAY_MS);
  }, [flushDraft]);

  // Load draft whenever the selected note switches
  useEffect(() => {
    const nextId = activeNote?.id ?? null;

    if (loadedNoteIdRef.current === nextId) {
      // Same note: sync external changes from the main island window when local draft is clean
      if (activeNote && draftRef.current && !draftRef.current.dirty) {
        if (activeNote.updatedAt !== loadedUpdatedAtRef.current) {
          loadedUpdatedAtRef.current = activeNote.updatedAt;
          setDraftTitle(activeNote.title);
          setDraftContent(activeNote.content);
          setDraftPinned(activeNote.pinned);
          setDraftTags(activeNote.tags);
          draftRef.current = {
            id: activeNote.id,
            title: activeNote.title,
            content: activeNote.content,
            pinned: activeNote.pinned,
            tags: [...activeNote.tags],
            dirty: false,
          };
        }
      }
      return;
    }

    // Flush any pending edits on previous note before switching
    if (draftRef.current?.dirty) {
      void flushDraft();
    }

    loadedNoteIdRef.current = nextId;
    loadedUpdatedAtRef.current = activeNote?.updatedAt ?? null;
    setConfirmDeleteId(null);
    setTagInput('');

    if (activeNote) {
      setDraftTitle(activeNote.title);
      setDraftContent(activeNote.content);
      setDraftPinned(activeNote.pinned);
      setDraftTags(activeNote.tags);
      setSaveBadge('saved');
      draftRef.current = {
        id: activeNote.id,
        title: activeNote.title,
        content: activeNote.content,
        pinned: activeNote.pinned,
        tags: [...activeNote.tags],
        dirty: false,
      };
    } else {
      setDraftTitle('');
      setDraftContent('');
      setDraftPinned(false);
      setDraftTags([]);
      setSaveBadge('saved');
      draftRef.current = null;
    }
  }, [activeNote, flushDraft]);

  // Flush pending edits on unmount & clean up timers
  useEffect(() => {
    const clock = window.setInterval(() => setNowMs(Date.now()), 60_000);
    return () => {
      window.clearInterval(clock);
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
      if (deleteConfirmTimerRef.current !== null) {
        window.clearTimeout(deleteConfirmTimerRef.current);
      }
      void flushDraft();
    };
  }, [flushDraft]);

  const mutateDraft = (patch: Partial<Omit<DraftState, 'id' | 'dirty'>>, immediate = false) => {
    if (!draftRef.current) return;
    const next: DraftState = {
      ...draftRef.current,
      ...patch,
      dirty: true,
    };
    draftRef.current = next;
    if (patch.title !== undefined) setDraftTitle(patch.title);
    if (patch.content !== undefined) setDraftContent(patch.content);
    if (patch.pinned !== undefined) setDraftPinned(patch.pinned);
    if (patch.tags !== undefined) setDraftTags(patch.tags);

    if (immediate) {
      void flushDraft();
    } else {
      scheduleAutosave();
    }
  };

  const handleCreateNote = async () => {
    await flushDraft();
    const created = await createBlankNote(activeTag ?? undefined);
    if (created) {
      onNotify('已新建空白便签', 'happy');
      window.requestAnimationFrame(() => {
        titleInputRef.current?.focus();
      });
    }
  };

  const handleSelectNote = async (id: string) => {
    if (id === activeNote?.id) return;
    await flushDraft();
    selectNoteById(id);
  };

  const handleTogglePin = () => {
    if (!draftRef.current) return;
    const nextPinned = !draftRef.current.pinned;
    mutateDraft({ pinned: nextPinned }, true);
    onNotify(nextPinned ? '已置顶当前便签' : '已取消置顶', nextPinned ? 'love' : 'info');
  };

  const handleAddTag = (raw: string) => {
    const clean = normalizeTag(raw);
    if (!clean || !draftRef.current) return;
    const nextTags = mergeTags(draftRef.current.tags, [clean]);
    setTagInput('');
    if (nextTags.length !== draftRef.current.tags.length) {
      mutateDraft({ tags: nextTags }, true);
    }
  };

  const handleRemoveTag = (tagToRemove: string) => {
    if (!draftRef.current) return;
    const nextTags = draftRef.current.tags.filter((t) => t !== tagToRemove);
    mutateDraft({ tags: nextTags }, true);
  };

  const handleTagKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.nativeEvent.isComposing || e.keyCode === 229) return;
    if (e.key === 'Enter' || e.key === ',') {
      e.preventDefault();
      handleAddTag(tagInput);
    } else if (e.key === 'Backspace' && !tagInput && draftTags.length > 0) {
      handleRemoveTag(draftTags[draftTags.length - 1]);
    }
  };

  const handleCopyMarkdown = async () => {
    if (!draftRef.current) return;
    const markdown = formatNoteAsMarkdown({
      title: draftRef.current.title,
      content: draftRef.current.content,
    });
    const ok = await copyTextToClipboard(markdown);
    if (!ok) {
      onNotify('复制失败，请手动复制', 'info');
      return;
    }
    setCopiedMarkdown(true);
    onNotify('已复制 Markdown ✓', 'info');
    if (copyTimerRef.current !== null) {
      window.clearTimeout(copyTimerRef.current);
    }
    copyTimerRef.current = window.setTimeout(() => {
      setCopiedMarkdown(false);
      copyTimerRef.current = null;
    }, 1600);
  };

  const handleRequestDelete = () => {
    if (!activeNote) return;
    setConfirmDeleteId(activeNote.id);
    if (deleteConfirmTimerRef.current !== null) {
      window.clearTimeout(deleteConfirmTimerRef.current);
    }
    deleteConfirmTimerRef.current = window.setTimeout(() => {
      setConfirmDeleteId(null);
      deleteConfirmTimerRef.current = null;
    }, 4500);
  };

  const handleConfirmDelete = async () => {
    if (!activeNote) return;
    const targetId = activeNote.id;
    if (autosaveTimerRef.current !== null) {
      window.clearTimeout(autosaveTimerRef.current);
      autosaveTimerRef.current = null;
    }
    if (draftRef.current?.id === targetId) {
      draftRef.current.dirty = false;
    }
    setConfirmDeleteId(null);
    const ok = await removeNote(targetId);
    if (ok) {
      onNotify('已删除便签', 'info');
    }
  };

  const handleEditorKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
      e.preventDefault();
      void flushDraft().then(() => {
        onNotify('已保存便签 ✓', 'happy');
      });
      return;
    }

    if (e.key === 'Tab' && !e.ctrlKey && !e.metaKey && !e.altKey) {
      e.preventDefault();
      const target = e.currentTarget;
      const start = target.selectionStart;
      const end = target.selectionEnd;
      const value = target.value;
      const indent = '  ';
      const nextValue = value.slice(0, start) + indent + value.slice(end);
      mutateDraft({ content: nextValue });
      window.requestAnimationFrame(() => {
        if (editorRef.current) {
          editorRef.current.selectionStart = start + indent.length;
          editorRef.current.selectionEnd = start + indent.length;
        }
      });
    }
  };

  const handleToggleTask = (taskIndex: number) => {
    if (!draftRef.current) return;
    const nextContent = toggleMarkdownTask(draftRef.current.content, taskIndex);
    if (nextContent !== draftRef.current.content) {
      mutateDraft({ content: nextContent }, true);
    }
  };

  const handleOpenLocalDir = async () => {
    try {
      const opened = await notesOpenDir();
      if (opened) {
        onNotify('已打开本地便签目录', 'info');
      } else {
        onNotify('浏览器预览模式使用本地缓存存储', 'info');
      }
    } catch {
      onNotify('打开便签目录失败', 'info');
    }
  };

  const handleTagFilterClick = (tag: string) => {
    setActiveTag((curr) => (curr === tag ? null : tag));
  };

  const pinnedCount = useMemo(
    () => notes.filter((n) => n.pinned).length,
    [notes]
  );

  const filteredNotes = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    const tagSearch = q.startsWith('#') ? q.slice(1) : null;

    return notes.filter((note) => {
      if (filterMode === 'pinned' && !note.pinned) return false;
      if (
        activeTag &&
        !note.tags.some((t) => t.toLowerCase() === activeTag.toLowerCase())
      ) {
        return false;
      }
      if (!q) return true;
      if (tagSearch !== null) {
        return note.tags.some((t) => t.toLowerCase().includes(tagSearch));
      }
      return (
        note.title.toLowerCase().includes(q) ||
        note.content.toLowerCase().includes(q) ||
        note.tags.some((t) => t.toLowerCase().includes(q))
      );
    });
  }, [notes, searchQuery, filterMode, activeTag]);

  const charCount = countReadableChars(draftContent);
  const isConfirmingDelete = Boolean(activeNote && confirmDeleteId === activeNote.id);
  const saveIndicatorText =
    saving || saveBadge === 'saving'
      ? '保存中…'
      : saveBadge === 'dirty'
        ? '待保存…'
        : '已保存';

  return (
    <div className="yn-full">
      {/* Left Sidebar */}
      <aside className="yn-sidebar">
        <div className="yn-sidebar__head">
          <div className="yn-search">
            <SearchIcon size={13} className="yn-search__icon" />
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="搜索便签或 #标签…"
              className="yn-search__input"
              aria-label="搜索便签"
            />
            {searchQuery && (
              <button
                type="button"
                className="yn-search__clear"
                onClick={() => setSearchQuery('')}
                title="清空搜索"
              >
                <CloseIcon size={11} />
              </button>
            )}
          </div>
          <button
            type="button"
            className="yn-new-btn"
            onClick={() => void handleCreateNote()}
            title="新建便签"
          >
            <PlusIcon size={13} />
            <span>新建</span>
          </button>
        </div>

        <div className="yn-filters">
          <button
            type="button"
            className={`yn-filter-pill ${filterMode === 'all' ? 'is-active' : ''}`}
            onClick={() => setFilterMode('all')}
          >
            全部 <span>{notes.length}</span>
          </button>
          <button
            type="button"
            className={`yn-filter-pill ${filterMode === 'pinned' ? 'is-active' : ''}`}
            onClick={() => setFilterMode('pinned')}
          >
            已置顶 <span>{pinnedCount}</span>
          </button>
          {activeTag && (
            <button
              type="button"
              className="yn-filter-pill is-tag"
              onClick={() => setActiveTag(null)}
              title="点击清除标签筛选"
            >
              #{activeTag}
              <CloseIcon size={10} />
            </button>
          )}
        </div>

        <div className="yn-sidebar__list yn-scroll">
          {loading && notes.length === 0 ? (
            <div className="yn-sidebar__empty">加载便签中…</div>
          ) : filteredNotes.length === 0 ? (
            <div className="yn-sidebar__empty">
              <span>{notes.length === 0 ? '暂无便签' : '没有匹配的便签'}</span>
              {(searchQuery || filterMode !== 'all' || activeTag) && (
                <button
                  type="button"
                  className="yn-text-link"
                  onClick={() => {
                    setSearchQuery('');
                    setFilterMode('all');
                    setActiveTag(null);
                  }}
                >
                  重置筛选
                </button>
              )}
            </div>
          ) : (
            filteredNotes.map((note) => {
              const isSelected = activeNote?.id === note.id;
              const title = getNoteDisplayTitle(note);
              const excerpt = stripMarkdownPreview(note.content, 68);

              return (
                <div
                  key={note.id}
                  role="button"
                  tabIndex={0}
                  className={`yn-note-item ${isSelected ? 'is-selected' : ''} ${note.pinned ? 'is-pinned' : ''}`}
                  onClick={() => void handleSelectNote(note.id)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault();
                      void handleSelectNote(note.id);
                    }
                  }}
                >
                  <div className="yn-note-item__head">
                    {note.pinned && (
                      <span className="yn-pin-badge" title="已置顶">
                        <PinIcon size={10} filled />
                      </span>
                    )}
                    <span className="yn-note-item__title">{title}</span>
                  </div>
                  <p className="yn-note-item__excerpt">{excerpt}</p>
                  <div className="yn-note-item__foot">
                    <div className="yn-note-item__tags">
                      {note.tags.slice(0, 2).map((tag) => (
                        <button
                          key={tag}
                          type="button"
                          className={`yn-chip ${activeTag === tag ? 'is-active' : ''}`}
                          onClick={(e) => {
                            e.stopPropagation();
                            handleTagFilterClick(tag);
                          }}
                        >
                          #{tag}
                        </button>
                      ))}
                      {note.tags.length > 2 && (
                        <span className="yn-chip yn-chip--more">
                          +{note.tags.length - 2}
                        </span>
                      )}
                    </div>
                    <span className="yn-note-item__time">
                      {formatRelativeTime(note.updatedAt, nowMs)}
                    </span>
                  </div>
                </div>
              );
            })
          )}
        </div>

        <div className="yn-sidebar__footer">
          <button
            type="button"
            className="yn-dir-btn"
            onClick={() => void handleOpenLocalDir()}
            title="打开本地 Markdown 便签目录"
          >
            <FolderIcon size={13} />
            <span>本地便签目录</span>
          </button>
        </div>
      </aside>

      {/* Right Editor & Preview Workspace */}
      <section className="yn-workspace">
        {!activeNote ? (
          <div className="yn-workspace__empty">
            <SparkleIcon size={24} className="yn-workspace__empty-icon" />
            <p className="yn-workspace__empty-title">准备记录新的灵感</p>
            <p className="yn-workspace__empty-sub">
              支持 Markdown 排版、任务清单与一键复制
            </p>
            <button
              type="button"
              className="yn-primary-btn"
              onClick={() => void handleCreateNote()}
            >
              <PlusIcon size={14} />
              <span>新建一条灵感便签</span>
            </button>
          </div>
        ) : (
          <>
            <header className="yn-toolbar">
              <div className="yn-toolbar__top">
                <input
                  ref={titleInputRef}
                  type="text"
                  value={draftTitle}
                  onChange={(e) => mutateDraft({ title: e.target.value })}
                  onKeyDown={(e) => {
                    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
                      e.preventDefault();
                      void flushDraft().then(() => onNotify('已保存便签 ✓', 'happy'));
                    } else if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
                      e.preventDefault();
                      editorRef.current?.focus();
                    }
                  }}
                  placeholder="输入便签标题…"
                  className="yn-title-input"
                  aria-label="便签标题"
                />

                <div className="yn-toolbar__actions">
                  <span
                    className={`yn-save-status ${saveBadge === 'saved' && !saving ? 'is-saved' : ''}`}
                  >
                    {saveBadge === 'saved' && !saving && <CheckIcon size={11} />}
                    <span>{saveIndicatorText}</span>
                  </span>

                  <button
                    type="button"
                    className={`yn-tool-btn ${draftPinned ? 'is-active' : ''}`}
                    onClick={handleTogglePin}
                    title={draftPinned ? '取消置顶' : '置顶便签'}
                  >
                    <PinIcon size={13} filled={draftPinned} />
                    <span>{draftPinned ? '已置顶' : '置顶'}</span>
                  </button>

                  <button
                    type="button"
                    className={`yn-tool-btn ${copiedMarkdown ? 'is-copied' : ''}`}
                    onClick={() => void handleCopyMarkdown()}
                    title="一键复制 Markdown"
                  >
                    {copiedMarkdown ? <CheckIcon size={13} /> : <CopyIcon size={13} />}
                    <span>{copiedMarkdown ? '已复制' : '复制 MD'}</span>
                  </button>

                  {isConfirmingDelete ? (
                    <div className="yn-delete-confirm">
                      <button
                        type="button"
                        className="yn-tool-btn yn-tool-btn--danger"
                        onClick={() => void handleConfirmDelete()}
                      >
                        确认删除
                      </button>
                      <button
                        type="button"
                        className="yn-tool-btn"
                        onClick={() => setConfirmDeleteId(null)}
                      >
                        取消
                      </button>
                    </div>
                  ) : (
                    <button
                      type="button"
                      className="yn-icon-btn yn-icon-btn--danger"
                      onClick={handleRequestDelete}
                      title="删除便签"
                    >
                      <TrashIcon size={13} />
                    </button>
                  )}
                </div>
              </div>

              <div className="yn-toolbar__sub">
                <div className="yn-tags-bar">
                  {draftTags.map((tag) => (
                    <span key={tag} className="yn-tag-pill">
                      <button
                        type="button"
                        className="yn-tag-pill__label"
                        onClick={() => handleTagFilterClick(tag)}
                        title="按此标签筛选"
                      >
                        #{tag}
                      </button>
                      <button
                        type="button"
                        className="yn-tag-pill__remove"
                        onClick={() => handleRemoveTag(tag)}
                        title={`移除标签 ${tag}`}
                      >
                        <CloseIcon size={10} />
                      </button>
                    </span>
                  ))}
                  <input
                    type="text"
                    value={tagInput}
                    onChange={(e) => setTagInput(e.target.value)}
                    onKeyDown={handleTagKeyDown}
                    onBlur={() => {
                      if (tagInput.trim()) handleAddTag(tagInput);
                    }}
                    placeholder="+ 标签"
                    className="yn-tag-input"
                    aria-label="添加标签"
                  />
                </div>

                <div className="yn-mode-switch" role="tablist" aria-label="视图模式">
                  <button
                    type="button"
                    role="tab"
                    aria-selected={viewMode === 'edit'}
                    className={`yn-mode-btn ${viewMode === 'edit' ? 'is-active' : ''}`}
                    onClick={() => setViewMode('edit')}
                  >
                    <EditIcon size={12} />
                    <span>编辑</span>
                  </button>
                  <button
                    type="button"
                    role="tab"
                    aria-selected={viewMode === 'split'}
                    className={`yn-mode-btn ${viewMode === 'split' ? 'is-active' : ''}`}
                    onClick={() => setViewMode('split')}
                  >
                    <SplitIcon size={12} />
                    <span>分栏</span>
                  </button>
                  <button
                    type="button"
                    role="tab"
                    aria-selected={viewMode === 'preview'}
                    className={`yn-mode-btn ${viewMode === 'preview' ? 'is-active' : ''}`}
                    onClick={() => setViewMode('preview')}
                  >
                    <EyeIcon size={12} />
                    <span>预览</span>
                  </button>
                </div>
              </div>
            </header>

            <div className={`yn-panes yn-panes--${viewMode}`}>
              {(viewMode === 'edit' || viewMode === 'split') && (
                <div className="yn-pane yn-pane--editor">
                  <textarea
                    ref={editorRef}
                    value={draftContent}
                    onChange={(e) => mutateDraft({ content: e.target.value })}
                    onKeyDown={handleEditorKeyDown}
                    placeholder={'用 Markdown 记录此刻的想法…\n\n小技巧：\n## 标题   - [ ] 待办   > 引用   `代码`   #标签'}
                    className="yn-editor yn-scroll"
                    spellCheck={false}
                    aria-label="Markdown 便签内容编辑器"
                  />
                </div>
              )}

              {(viewMode === 'split' || viewMode === 'preview') && (
                <div className="yn-pane yn-pane--preview yn-scroll">
                  <MarkdownPreview
                    content={draftContent}
                    onToggleTask={handleToggleTask}
                    onCopyCode={() => onNotify('已复制代码片段 ✓', 'info')}
                    onTagClick={handleTagFilterClick}
                  />
                </div>
              )}
            </div>

            <footer className="yn-statusbar">
              <span>{charCount} 字</span>
              <span className="yn-statusbar__dot">·</span>
              <span>更新于 {formatFullTimestamp(activeNote.updatedAt)}</span>
              <span className="yn-statusbar__spacer" />
              <span className="yn-statusbar__hint">Tab 缩进 · Ctrl+S 立即保存</span>
            </footer>
          </>
        )}
      </section>
    </div>
  );
}

export default NotesFullView;
