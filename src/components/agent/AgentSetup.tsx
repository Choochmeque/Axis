import { listen } from '@tauri-apps/api/event';
import { Copy } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Alert, Button } from '@/components/ui';
import { toast } from '@/hooks';
import { copyToClipboard } from '@/lib/actions';
import { getErrorMessage } from '@/lib/errorUtils';
import { agentApi } from '@/services/api';
import type { AgentSetup as Setup, AgentStatus } from '@/types';

/** The page the termux-app README cites on Android 12+ killing background processes. */
const PHANTOM_PROCESSES_URL =
  'https://github.com/agnostic-apollo/Android-Docs/blob/master/en/docs/apps/processes/phantom-cached-and-empty-processes.md';

interface AgentSetupProps {
  status: Exclude<AgentStatus, 'Connected'>;
  onRetry: () => Promise<void>;
}

/** What to paste into Termux to install, update or start the agent. */
export function AgentSetup({ status, onRetry }: AgentSetupProps) {
  const { t } = useTranslation();
  const [setup, setSetup] = useState<Setup | null>(null);
  const [reused, setReused] = useState(false);
  const [checking, setChecking] = useState(false);

  useEffect(() => {
    // Each call replaces the script; a stale answer (StrictMode's double mount) shows a dead one.
    let active = true;
    const load = () =>
      agentApi.setup().then(
        (next) => active && setSetup(next),
        (err) => {
          console.error('Failed to prepare the agent setup:', err);
          toast.error(t('agent.setupFailed'), getErrorMessage(err));
        }
      );
    load();
    // Something fetched the token twice, so the app discarded it with the script.
    const unlisten = listen('agent-setup-reused', () => {
      setReused(true);
      load();
    });
    return () => {
      active = false;
      unlisten.then((stop) => stop());
    };
  }, [t]);

  const retry = async () => {
    setChecking(true);
    await onRetry();
    setChecking(false);
  };

  return (
    <div className="flex flex-col h-screen overflow-auto items-center bg-(--bg-primary) text-(--text-primary)">
      <div className="flex flex-col gap-4 w-full max-w-md p-6">
        <h1 className="text-2xl font-semibold">{t(`agent.${status}.title`)}</h1>
        <p className="text-(--text-secondary)">{t(`agent.${status}.intro`)}</p>
        {reused && <Alert variant="warning">{t('agent.reused')}</Alert>}
        {setup && status === 'NotRunning' && (
          <>
            <Command text={setup.startCommand} />
            <p className="text-(--text-secondary)">{t('agent.repair')}</p>
          </>
        )}
        {setup && <Command text={setup.script} />}
        <Button variant="primary" onClick={retry} disabled={checking}>
          {t('agent.tryAgain')}
        </Button>
        <a
          href={PHANTOM_PROCESSES_URL}
          target="_blank"
          rel="noopener noreferrer"
          className="text-sm text-(--accent-color) hover:underline"
        >
          {t('agent.keepsStopping')}
        </a>
      </div>
    </div>
  );
}

function Command({ text }: { text: string }) {
  const { t } = useTranslation();

  return (
    <div className="flex flex-col gap-2">
      <pre className="p-3 rounded text-xs whitespace-pre-wrap break-all bg-(--bg-secondary)">
        {text}
      </pre>
      <Button hasIcon onClick={() => copyToClipboard(text, undefined, t('agent.copyFailed'))}>
        <Copy size={14} />
        {t('agent.copy')}
      </Button>
    </div>
  );
}
