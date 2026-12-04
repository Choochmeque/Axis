import { open as pluginOpen } from '@tauri-apps/plugin-dialog';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { usePathPromptStore } from '@/store/pathPromptStore';
import { open } from './pathDialog';

const platform = vi.hoisted(() => ({ isAndroid: false }));
vi.mock('@/lib/platform', () => ({
  get isAndroid() {
    return platform.isAndroid;
  },
}));

const home = '/data/data/com.termux/files/home';

/** Calls `open`, answers the prompt it shows with `typed`, and returns the prompt and the result. */
async function answer(options: Parameters<typeof open>[0], typed: string | null) {
  const result = open(options);
  const prompt = usePathPromptStore.getState().prompt;
  usePathPromptStore.getState().close(typed);
  return { prompt, result: await result };
}

describe('open', () => {
  afterEach(() => {
    platform.isAndroid = false;
    vi.clearAllMocks();
  });

  it('is the dialog plugin on desktop', async () => {
    vi.mocked(pluginOpen).mockResolvedValue('/repo');

    await expect(open({ directory: true })).resolves.toBe('/repo');

    expect(pluginOpen).toHaveBeenCalledWith({ directory: true });
    expect(usePathPromptStore.getState().prompt).toBeNull();
  });

  describe('on Android', () => {
    beforeEach(() => {
      platform.isAndroid = true;
    });

    it('asks for a path and expands ~ to the Termux home', async () => {
      const { prompt, result } = await answer({ title: 'Open', directory: true }, ' ~/repos/a ');

      expect(prompt).toMatchObject({ title: 'Open', defaultPath: '~/' });
      expect(result).toBe(`${home}/repos/a`);
      expect(pluginOpen).not.toHaveBeenCalled();
    });

    it('starts at the default path and keeps other paths as typed', async () => {
      const { prompt, result } = await answer({ defaultPath: 'a.zip' }, '/sdcard/~a.zip');

      expect(prompt?.defaultPath).toBe('a.zip');
      expect(result).toBe('/sdcard/~a.zip');
    });

    it('resolves null on cancel or an empty path', async () => {
      expect((await answer({}, null)).result).toBeNull();
      expect((await answer({}, '  ')).result).toBeNull();
    });

    it('returns an array when multiple is set', async () => {
      expect((await answer({ multiple: true }, '~')).result).toEqual([home]);
    });

    it('cancels a prompt still open when another one opens', async () => {
      const first = open({});
      const second = answer({}, '/b');

      await expect(first).resolves.toBeNull();
      expect((await second).result).toBe('/b');
    });
  });
});
