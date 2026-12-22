import type { ComponentType } from 'react';

export type IslandState = 'fullscreen-strip' | 'mini' | 'compact' | 'full';
export type ResolvedTheme = 'light' | 'dark';
export type PetMood = 'idle' | 'love' | 'happy' | 'info';

export interface WidgetViewProps {
  islandState: IslandState;
  theme: ResolvedTheme;
  onRequestState: (next: IslandState) => void;
  onNotify: (message: string, mood?: 'happy' | 'love' | 'info') => void;
}

export interface WidgetModule {
  id: string;
  name: string;
  icon: string;
  order: number;
  CompactView: ComponentType<WidgetViewProps>;
  FullView: ComponentType<WidgetViewProps>;
  MiniBadge?: ComponentType<{ theme: ResolvedTheme }>;
}
