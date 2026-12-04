import { QueryClientProvider } from '@tanstack/react-query';
import React from 'react';
import ReactDOM from 'react-dom/client';

import '@/i18n';
import { PathPromptDialog } from '@/components/ui/path-prompt-dialog';
import { ToastContainer } from '@/components/ui/toast';
import { queryClient } from '@/lib/queryClient';
import App from './App';

ReactDOM.createRoot(document.getElementById('root') as HTMLElement).render(
  <React.StrictMode>
    <QueryClientProvider client={queryClient}>
      <App />
      <ToastContainer />
      <PathPromptDialog />
    </QueryClientProvider>
  </React.StrictMode>
);
