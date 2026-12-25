import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { toast } from '@/hooks';
import { agentApi } from '@/services/api';
import { AgentGate } from './AgentGate';

const events = vi.hoisted(() => new Map<string, () => void>());
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (name: string, handler: () => void) => {
    events.set(name, handler);
    return () => events.delete(name);
  }),
}));

vi.mock('@/services/api', () => ({
  agentApi: { connect: vi.fn() },
}));

vi.mock('@/hooks', () => ({
  toast: { error: vi.fn() },
}));

vi.mock('./AgentSetup', () => ({
  AgentSetup: ({ status, onRetry }: { status: string; onRetry: () => void }) => (
    <button onClick={onRetry}>setup {status}</button>
  ),
}));

function renderGate() {
  return render(
    <AgentGate>
      <p>app</p>
    </AgentGate>
  );
}

function setVisibility(state: DocumentVisibilityState) {
  Object.defineProperty(document, 'visibilityState', { configurable: true, value: state });
  fireEvent(document, new Event('visibilitychange'));
}

describe('AgentGate', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    Reflect.deleteProperty(document, 'visibilityState');
  });

  it('shows the app once the agent is connected', async () => {
    vi.mocked(agentApi.connect).mockResolvedValue('Connected');

    renderGate();

    expect(await screen.findByText('app')).toBeInTheDocument();
  });

  it('shows the setup until a retry connects', async () => {
    vi.mocked(agentApi.connect)
      .mockResolvedValueOnce('NotSetUp')
      .mockResolvedValueOnce('Connected');

    renderGate();
    fireEvent.click(await screen.findByText('setup NotSetUp'));

    expect(await screen.findByText('app')).toBeInTheDocument();
  });

  it('checks again when the user comes back from Termux', async () => {
    vi.mocked(agentApi.connect)
      .mockResolvedValueOnce('NotRunning')
      .mockResolvedValueOnce('Connected');

    renderGate();
    await screen.findByText('setup NotRunning');
    setVisibility('hidden');
    expect(agentApi.connect).toHaveBeenCalledTimes(1);
    setVisibility('visible');

    expect(await screen.findByText('app')).toBeInTheDocument();
  });

  it('reloads when the agent disconnects', async () => {
    const reload = vi.fn();
    vi.stubGlobal('location', { ...window.location, reload });
    vi.mocked(agentApi.connect).mockResolvedValue('Connected');

    renderGate();
    await screen.findByText('app');
    events.get('agent-disconnected')?.();

    expect(reload).toHaveBeenCalled();
  });

  it('shows an error when the check itself fails', async () => {
    vi.mocked(agentApi.connect).mockRejectedValue(new Error('no proxy'));

    renderGate();

    await waitFor(() => {
      expect(toast.error).toHaveBeenCalledWith("Couldn't check the agent in Termux", 'no proxy');
    });
    expect(screen.queryByText('app')).not.toBeInTheDocument();
  });
});
