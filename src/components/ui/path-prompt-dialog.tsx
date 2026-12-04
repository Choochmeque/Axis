import { FolderOpen } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  Button,
  Dialog,
  DialogBody,
  DialogClose,
  DialogContent,
  DialogFooter,
  DialogTitle,
  FormField,
  Input,
} from '@/components/ui';
import { usePathPromptStore } from '@/store/pathPromptStore';

/** Asks for a typed path where the native picker cannot help (Android). */
export function PathPromptDialog() {
  const { t } = useTranslation();
  const prompt = usePathPromptStore((state) => state.prompt);
  const close = usePathPromptStore((state) => state.close);

  return (
    <Dialog open={prompt !== null} onOpenChange={(open) => !open && close(null)}>
      <DialogContent className="max-w-105">
        <DialogTitle icon={FolderOpen}>
          {prompt?.title ?? t('dialogs.pathPrompt.title')}
        </DialogTitle>
        {prompt && <PathForm key={prompt.id} defaultPath={prompt.defaultPath} onSubmit={close} />}
      </DialogContent>
    </Dialog>
  );
}

interface PathFormProps {
  defaultPath: string;
  onSubmit: (path: string) => void;
}

function PathForm({ defaultPath, onSubmit }: PathFormProps) {
  const { t } = useTranslation();
  const [path, setPath] = useState(defaultPath);

  const submit = () => {
    if (path.trim()) {
      onSubmit(path);
    }
  };

  return (
    <>
      <DialogBody>
        <FormField
          label={t('common.path')}
          htmlFor="path-prompt-input"
          hint={t('dialogs.pathPrompt.hint')}
        >
          <Input
            id="path-prompt-input"
            type="text"
            value={path}
            onChange={(e) => setPath(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                submit();
              }
            }}
            autoFocus
          />
        </FormField>
      </DialogBody>
      <DialogFooter>
        <DialogClose asChild>
          <Button variant="secondary">{t('common.cancel')}</Button>
        </DialogClose>
        <Button variant="primary" onClick={submit} disabled={!path.trim()}>
          {t('common.open')}
        </Button>
      </DialogFooter>
    </>
  );
}
