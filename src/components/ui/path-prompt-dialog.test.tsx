import { act, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { usePathPromptStore } from '@/store/pathPromptStore';
import { PathPromptDialog } from './path-prompt-dialog';

function ask(options: { title?: string; defaultPath: string }) {
  let result!: Promise<string | null>;
  act(() => {
    result = usePathPromptStore.getState().ask(options);
  });
  return result;
}

describe('PathPromptDialog', () => {
  afterEach(() => {
    act(() => usePathPromptStore.getState().close(null));
  });

  it('renders nothing without a prompt', () => {
    render(<PathPromptDialog />);

    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('submits the typed path on Enter', async () => {
    render(<PathPromptDialog />);
    const result = ask({ title: 'Clone into', defaultPath: '~/' });

    expect(screen.getByText('Clone into')).toBeInTheDocument();
    const input = screen.getByLabelText('Path');
    expect(input).toHaveValue('~/');
    fireEvent.change(input, { target: { value: '~/repos' } });
    fireEvent.keyDown(input, { key: 'Enter' });

    await expect(result).resolves.toBe('~/repos');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('does not submit an empty path', () => {
    render(<PathPromptDialog />);
    ask({ defaultPath: '' });

    fireEvent.keyDown(screen.getByLabelText('Path'), { key: 'Enter' });

    expect(screen.getByRole('dialog')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Open' })).toBeDisabled();
  });

  it('resolves null on cancel', async () => {
    render(<PathPromptDialog />);
    const result = ask({ defaultPath: '~/' });

    expect(screen.getByText('Enter a path')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));

    await expect(result).resolves.toBeNull();
  });
});
