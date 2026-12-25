import { create } from 'zustand';

export interface PathPromptOptions {
  title?: string;
  defaultPath: string;
}

interface PathPrompt extends PathPromptOptions {
  id: number;
  resolve: (path: string | null) => void;
}

interface PathPromptState {
  prompt: PathPrompt | null;
  /** Opens the prompt; resolves to the typed path, or `null` on cancel. */
  ask: (options: PathPromptOptions) => Promise<string | null>;
  close: (path: string | null) => void;
}

let nextId = 0;

export const usePathPromptStore = create<PathPromptState>((set, get) => ({
  prompt: null,

  ask: (options) =>
    new Promise((resolve) => {
      // A new prompt cancels one still open.
      get().prompt?.resolve(null);
      set({ prompt: { ...options, id: nextId++, resolve } });
    }),

  close: (path) => {
    get().prompt?.resolve(path);
    set({ prompt: null });
  },
}));
