import { QueryClientProvider } from '@tanstack/react-query';
import React from 'react';
import ReactDOM from 'react-dom/client';

import '@/i18n';
import { AgentGate } from '@/components/agent/AgentGate';
import { PathPromptDialog } from '@/components/ui/path-prompt-dialog';
import { ToastContainer } from '@/components/ui/toast';
import { isAndroid } from '@/lib/platform';
import { queryClient } from '@/lib/queryClient';
import App from './App';

ReactDOM.createRoot(document.getElementById('root') as HTMLElement).render(
  <React.StrictMode>
    <QueryClientProvider client={queryClient}>
      {isAndroid ? (
        <AgentGate>
          <App />
        </AgentGate>
      ) : (
        <App />
      )}
      <ToastContainer />
      <PathPromptDialog />
    </QueryClientProvider>
  </React.StrictMode>
);
