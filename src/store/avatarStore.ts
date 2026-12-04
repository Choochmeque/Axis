import { convertFileSrc } from '@tauri-apps/api/core';
import { create } from 'zustand';

import { isAndroid } from '@/lib/platform';
import { avatarApi } from '@/services/api';
import type { AvatarResponse } from '@/types';

interface AvatarState {
  avatars: Map<string, AvatarResponse>;

  getAvatar: (email: string, sha?: string) => Promise<AvatarResponse | null>;
  clearCache: () => Promise<void>;
  getAvatarUrl: (email: string) => string | null;
}

export const useAvatarStore = create<AvatarState>((set, get) => ({
  avatars: new Map(),

  getAvatar: async (email: string, sha?: string) => {
    const key = email.toLowerCase().trim();

    // Check in-memory cache first
    const cached = get().avatars.get(key);
    if (cached) {
      return cached;
    }

    try {
      const response = await loadAvatar(email, sha);
      set((state) => {
        const newAvatars = new Map(state.avatars);
        newAvatars.set(key, response);
        return { avatars: newAvatars };
      });
      return response;
    } catch (error) {
      console.error('Failed to get avatar:', error);
      return null;
    }
  },

  clearCache: async () => {
    try {
      await avatarApi.clearCache();
      set({ avatars: new Map() });
    } catch (error) {
      console.error('Failed to clear avatar cache:', error);
    }
  },

  getAvatarUrl: (email: string) => {
    const key = email.toLowerCase().trim();
    const cached = get().avatars.get(key);

    if (cached?.path) {
      return toSrc(cached.path);
    }

    return null;
  },
}));

// Helper function to get avatar URL for a cached avatar
export function getAvatarSrcUrl(response: AvatarResponse | null): string | null {
  if (!response?.path) {
    return null;
  }
  return toSrc(response.path);
}

// On Android the files are in Termux, out of the webview's reach, so `path` holds a data URL.
async function loadAvatar(email: string, sha?: string): Promise<AvatarResponse> {
  const response = await avatarApi.get(email, sha);
  if (!isAndroid || !response.path) {
    return response;
  }
  return { ...response, path: await avatarApi.getDataUrl(response.path) };
}

function toSrc(path: string): string {
  return isAndroid ? path : convertFileSrc(path);
}
