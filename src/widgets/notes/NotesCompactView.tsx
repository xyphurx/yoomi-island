import {
  useEffect,
  useRef,
  useState,
  type ChangeEvent,
  type KeyboardEvent,
} from 'react';
import type { WidgetViewProps } from '../../types/widget';
import {
  CheckIcon,
  CopyIcon,
  EnterIcon,
  PinIcon,
  SparkleIcon,
} from './icons';
import {
  createQuickNote,
  selectNoteById,
  toggleNotePin,
  useNotesStore,
} from './notesStore';
import {
  copyTextToClipboard,
  formatRelativeTime,
  getNoteDisplayTitle,
  stripMarkdownPreview,
} from './notesUtils';

export function NotesCompactView({
  onOpenWorkbench,
  onNotify,
}: WidgetViewProps) {
  const { notes, loading } = useNotesStore();
  const [quickText, setQuickText] = useState('');
  const [quickPinned, setQuickPinned] = useState(false);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [nowMs, setNowMs] = useState(() => Date.now());

  const inputRef = useRef<HTMLTextAreaElement | null>(null);
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    const interval = window.setInterval(() => {
      setNowMs(Date.now());
    }, 60_000);
    return () => {
      window.clearInterval(interval);
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  const syncTextareaHeight = (el: HTMLTextAreaElement | null) => {
    if (!el) return;
    el.style.height = 'auto';
    const nextHeight = Math.min(el.scrollHeight, 68);
    el.style.height = `${Math.max(nextHeight, 22)}px`;
  };

  const handleInputChange = (e: ChangeEvent<HTMLTextAreaElement>) => {
    setQuickText(e.target.value);
    syncTextareaHeight(e.target);
  };

  const handleQuickSubmit = async () => {
    const trimmed = quickText.trim();
    if (!trimmed) return;

    const shouldPin = quickPinned;
    setQuickText('');
    setQuickPinned(false);
    if (inputRef.current) {
      inputRef.current.style.height = '22px';
    }

    const saved = await createQuickNote(trimmed, shouldPin);
    if (saved) {
      onNotify(
        shouldPin ? '已记下并置顶灵感' : '已记下一条灵感',
        shouldPin ? 'love' : 'happy'
      );
    } else {
      onNotify('保存便签失败', 'info');
    }
  };

  const handleKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.nativeEvent.isComposing || e.keyCode === 229) return;
    const isCtrlEnter = (e.ctrlKey || e.metaKey) && e.key === 'Enter';
    const isPlainEnter =
      e.key === 'Enter' && !e.shiftKey && !e.ctrlKey && !e.metaKey && !e.altKey;

    if (isCtrlEnter || isPlainEnter) {
      e.preventDefault();
      void handleQuickSubmit();
    }
  };

  const handleCopy = async (id: string, text: string) => {
    const ok = await copyTextToClipboard(text);
    if (!ok) {
      onNotify('复制失败，请手动复制', 'info');
      return;
    }
    setCopiedId(id);
    onNotify('已复制 ✓', 'info');
    if (copyTimerRef.current !== null) {
      window.clearTimeout(copyTimerRef.current);
    }
    copyTimerRef.current = window.setTimeout(() => {
      setCopiedId(null);
      copyTimerRef.current = null;
    }, 1600);
  };

  const handleTogglePin = async (id: string, currentlyPinned: boolean) => {
    const updated = await toggleNotePin(id);
    if (updated) {
      onNotify(
        currentlyPinned ? '已取消置顶' : '已置顶便签',
        currentlyPinned ? 'info' : 'love'
      );
    }
  };

  const handleOpenInWorkbench = (id?: string) => {
    if (id) {
      selectNoteById(id);
    }
    onOpenWorkbench?.('notes', id);
  };

  const canSubmit = quickText.trim().length > 0;
  const pinnedCount = notes.filter((n) => n.pinned).length;

  return (
    <div className="yn-compact">
      <div className={`yn-capture ${canSubmit ? 'has-content' : ''}`}>
        <textarea
          ref={inputRef}
          rows={1}
          value={quickText}
          onChange={handleInputChange}
          onKeyDown={handleKeyDown}
          placeholder="写下此刻的灵感… Enter / Ctrl+Enter 秒记"
          className="yn-capture__input yn-scroll"
          aria-label="极速记录灵感便签"
        />
        <div className="yn-capture__actions">
          <button
            type="button"
            className={`yn-icon-btn ${quickPinned ? 'is-active' : ''}`}
            onClick={() => setQuickPinned((v) => !v)}
            title={quickPinned ? '已开启：保存后自动置顶' : '保存后自动置顶'}
            aria-pressed={quickPinned}
          >
            <PinIcon size={13} filled={quickPinned} />
          </button>
          <button
            type="button"
            className="yn-capture__submit"
            disabled={!canSubmit}
            onClick={() => void handleQuickSubmit()}
            title="秒记 (Enter / Ctrl+Enter)"
          >
            <EnterIcon size={12} />
            <span>秒记</span>
          </button>
        </div>
      </div>

      <div className="yn-compact__meta">
        <span className="yn-compact__label">
          {pinnedCount > 0 ? `置顶 ${pinnedCount} · 共 ${notes.length} 条` : `最近便签 · ${notes.length} 条`}
        </span>
        <button
          type="button"
          className="yn-text-link"
          onClick={() => handleOpenInWorkbench()}
        >
          进入工作台 →
        </button>
      </div>

      <div className="yn-compact__list yn-scroll">
        {loading && notes.length === 0 ? (
          <div className="yn-compact__empty">正在加载便签…</div>
        ) : notes.length === 0 ? (
          <div className="yn-compact__empty">
            <SparkleIcon size={16} />
            <span>还没有灵感记录，在上方写下第一条吧</span>
          </div>
        ) : (
          notes.map((note) => {
            const title = getNoteDisplayTitle(note);
            const preview = stripMarkdownPreview(note.content, 82);
            const isCopied = copiedId === note.id;
            const copyPayload = note.content.trim() || note.title.trim();

            return (
              <div
                key={note.id}
                role="button"
                tabIndex={0}
                className={`yn-compact-card ${note.pinned ? 'is-pinned' : ''}`}
                onClick={() => handleOpenInWorkbench(note.id)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    handleOpenInWorkbench(note.id);
                  }
                }}
              >
                <div className="yn-compact-card__main">
                  <div className="yn-compact-card__top">
                    {note.pinned && (
                      <span className="yn-pin-badge" title="已置顶">
                        <PinIcon size={10} filled />
                      </span>
                    )}
                    <span className="yn-compact-card__title">{title}</span>
                    <span className="yn-compact-card__time">
                      {formatRelativeTime(note.updatedAt, nowMs)}
                    </span>
                  </div>
                  <div className="yn-compact-card__bottom">
                    <p className="yn-compact-card__excerpt">{preview}</p>
                    {note.tags.length > 0 && (
                      <span className="yn-chip yn-chip--mini">
                        #{note.tags[0]}
                      </span>
                    )}
                  </div>
                </div>

                <div
                  className="yn-compact-card__actions"
                  onClick={(e) => e.stopPropagation()}
                >
                  <button
                    type="button"
                    className={`yn-pill-btn ${isCopied ? 'is-copied' : ''}`}
                    onClick={() => void handleCopy(note.id, copyPayload)}
                    title="一键复制便签内容"
                  >
                    {isCopied ? (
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
                  <button
                    type="button"
                    className={`yn-icon-btn ${note.pinned ? 'is-active' : ''}`}
                    onClick={() => void handleTogglePin(note.id, note.pinned)}
                    title={note.pinned ? '取消置顶' : '置顶'}
                  >
                    <PinIcon size={13} filled={note.pinned} />
                  </button>
                </div>
              </div>
            );
          })
        )}
      </div>
    </div>
  );
}
