import { listen } from '@tauri-apps/api/event';
import { type ReactNode, useCallback, useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from '@/hooks';
import { getErrorMessage } from '@/lib/errorUtils';
import { agentApi } from '@/services/api';
import type { AgentStatus } from '@/types';
import { AgentSetup } from './AgentSetup';

/** On Android: shows the app once the agent in Termux answers, and how to set it up until then. */
export function AgentGate({ children }: { children: ReactNode }) {
  const { t } = useTranslation();
  const [status, setStatus] = useState<AgentStatus | null>(null);

  const connect = useCallback(
    () =>
      agentApi.connect().then(setStatus, (err) => {
        console.error('Failed to check the agent:', err);
        toast.error(t('agent.connectFailed'), getErrorMessage(err));
      }),
    [t]
  );

  useEffect(() => {
    connect();
    // The user comes back from Termux after running the script or the start command.
    const onVisible = () => {
      if (document.visibilityState === 'visible') connect();
    };
    document.addEventListener('visibilitychange', onVisible);
    return () => document.removeEventListener('visibilitychange', onVisible);
  }, [connect]);

  useEffect(() => {
    // Every store holds state from the lost agent, so start over.
    const unlisten = listen('agent-disconnected', () => window.location.reload());
    return () => {
      unlisten.then((stop) => stop());
    };
  }, []);

  if (status === 'Connected') return children;
  if (!status) return null;
  return <AgentSetup status={status} onRetry={connect} />;
}
