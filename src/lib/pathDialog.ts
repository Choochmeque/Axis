import { type OpenDialogOptions, open as pluginOpen } from '@tauri-apps/plugin-dialog';

import { isAndroid } from '@/lib/platform';
import { usePathPromptStore } from '@/store/pathPromptStore';

// shortcut: Termux's home for Android's primary user only; have the agent report $HOME to support other users.
const TERMUX_HOME = '/data/data/com.termux/files/home';

function expandHome(path: string): string {
  return path === '~' || path.startsWith('~/') ? TERMUX_HOME + path.slice(1) : path;
}

async function promptOpen(options: OpenDialogOptions = {}): Promise<string | string[] | null> {
  const typed = await usePathPromptStore.getState().ask({
    title: options.title,
    defaultPath: options.defaultPath ?? '~/',
  });
  const path = typed?.trim();
  if (!path) {
    return null;
  }
  const expanded = expandHome(path);
  return options.multiple ? [expanded] : expanded;
}

/** The dialog plugin's `open`; on Android, whose files are in Termux out of the picker's reach, a text field. */
export const open = ((options?: OpenDialogOptions) =>
  isAndroid ? promptOpen(options) : pluginOpen(options)) as typeof pluginOpen;
