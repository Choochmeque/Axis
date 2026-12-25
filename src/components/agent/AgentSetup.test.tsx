import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import { StrictMode } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { toast } from '@/hooks/useToast';
import { agentApi } from '@/services/api';
import type { AgentSetup as Setup } from '@/types';
import { AgentSetup } from './AgentSetup';

const events = vi.hoisted(() => new Map<string, () => void>());
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (name: string, handler: () => void) => {
    events.set(name, handler);
    return () => events.delete(name);
  }),
}));

vi.mock('@tauri-apps/plugin-clipboard-manager', () => ({ writeText: vi.fn() }));

vi.mock('@/hooks/useToast', () => ({
  toast: { success: vi.fn(), error: vi.fn() },
}));

vi.mock('@/services/api', () => ({
  agentApi: { setup: vi.fn() },
}));

const setup = (script: string): Setup => ({ script, startCommand: 'start it' });

describe('AgentSetup', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(agentApi.setup).mockResolvedValue(setup('the script'));
  });

  it('shows the script to copy into Termux', async () => {
    render(<AgentSetup status="NotSetUp" onRetry={vi.fn()} />);

    expect(screen.getByText('Set up Axis in Termux')).toBeInTheDocument();
    expect(await screen.findByText('the script')).toBeInTheDocument();
    expect(screen.queryByText('start it')).not.toBeInTheDocument();
    expect(screen.getByRole('link', { name: /keeps stopping/ })).toHaveAttribute(
      'href',
      expect.stringContaining('phantom-cached-and-empty-processes')
    );

    fireEvent.click(screen.getByRole('button', { name: 'Copy' }));

    await waitFor(() => expect(writeText).toHaveBeenCalledWith('the script'));
  });

  it('says to long-press when copying fails', async () => {
    vi.mocked(writeText).mockRejectedValue(new Error('denied'));
    render(<AgentSetup status="Outdated" onRetry={vi.fn()} />);

    fireEvent.click(await screen.findByRole('button', { name: 'Copy' }));

    await waitFor(() => {
      expect(toast.error).toHaveBeenCalledWith(
        "Couldn't copy. Long-press the text to select and copy it.",
        'denied'
      );
    });
  });

  it('leads with the start command when the agent is not running', async () => {
    render(<AgentSetup status="NotRunning" onRetry={vi.fn()} />);

    const start = await screen.findByText('start it');
    const script = screen.getByText('the script');

    expect(screen.getByText('Start Axis in Termux')).toBeInTheDocument();
    expect(start.compareDocumentPosition(script) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(screen.getAllByRole('button', { name: 'Copy' })).toHaveLength(2);
  });

  it('warns and shows a new script when the old one was used twice', async () => {
    vi.mocked(agentApi.setup)
      .mockResolvedValueOnce(setup('first'))
      .mockResolvedValueOnce(setup('second'));
    render(<AgentSetup status="NotSetUp" onRetry={vi.fn()} />);
    await screen.findByText('first');

    act(() => events.get('agent-setup-reused')?.());

    expect(await screen.findByText('second')).toBeInTheDocument();
    expect(screen.getByText(/was used twice/)).toBeInTheDocument();
  });

  it('ignores the script of an unmounted setup', async () => {
    let first!: (value: Setup) => void;
    vi.mocked(agentApi.setup)
      .mockReturnValueOnce(new Promise((resolve) => (first = resolve)))
      .mockResolvedValueOnce(setup('second'));

    render(
      <StrictMode>
        <AgentSetup status="NotSetUp" onRetry={vi.fn()} />
      </StrictMode>
    );
    await screen.findByText('second');
    await act(async () => first(setup('first')));

    expect(screen.queryByText('first')).not.toBeInTheDocument();
  });

  it('shows an error when the script cannot be prepared', async () => {
    vi.mocked(agentApi.setup).mockRejectedValue(new Error('no port'));

    render(<AgentSetup status="Rejected" onRetry={vi.fn()} />);

    await waitFor(() => {
      expect(toast.error).toHaveBeenCalledWith("Couldn't prepare the setup script", 'no port');
    });
  });

  it('disables Try again while checking', async () => {
    let done!: () => void;
    const onRetry = vi.fn(() => new Promise<void>((resolve) => (done = resolve)));
    render(<AgentSetup status="NotSetUp" onRetry={onRetry} />);
    const button = screen.getByRole('button', { name: 'Try again' });

    fireEvent.click(button);

    expect(onRetry).toHaveBeenCalled();
    expect(button).toBeDisabled();
    await act(async () => done());
    expect(button).toBeEnabled();
  });
});
