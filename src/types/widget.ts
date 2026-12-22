import type { ComponentType, LazyExoticComponent } from 'react';

export type IslandState = 'fullscreen-strip' | 'mini' | 'compact';
export type PanelSizeMode = IslandState | 'full';
export type ResolvedTheme = 'light' | 'dark';
export type PetMood = 'idle' | 'love' | 'happy' | 'info';

export interface WidgetViewProps {
  islandState: PanelSizeMode;
  theme: ResolvedTheme;
  selectedNoteId?: string | null;
  onRequestState: (next: IslandState) => void;
  onOpenWorkbench?: (tab?: string, noteId?: string) => void;
  onNotify: (message: string, mood?: 'happy' | 'love' | 'info') => void;
}

export type WidgetComponent =
  | ComponentType<WidgetViewProps>
  | LazyExoticComponent<ComponentType<WidgetViewProps>>;

export interface WidgetModule {
  id: string;
  name: string;
  icon: string;
  order: number;
  CompactView: ComponentType<WidgetViewProps>;
  FullView: WidgetComponent;
  MiniBadge?: ComponentType<{ theme: ResolvedTheme }>;
  RailBadge?: ComponentType<{ theme: ResolvedTheme }>;
}
