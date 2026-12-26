import { useEffect, useRef, type ReactNode } from 'react';
import { useText } from '../i18n';
import { closeDialog } from '../lib/store';
import { Icon } from '../parts/Icon';

interface Props {
  title: string;
  children: ReactNode;
  /** `sheet` is for the tools and the editor, which need room. */
  size?: 'small' | 'medium' | 'sheet';
  onClose?: () => void;
  onSubmit?: () => void;
}

export function Modal({ title, children, size = 'small', onClose = closeDialog, onSubmit }: Props) {
  const t = useText();
  const box = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    box.current?.showModal();
    // Left alone, the browser would pick the close button.
    const first = box.current?.querySelector<HTMLElement>('[data-focus], input, select, .main');
    first?.focus();
    return () => before?.focus?.();
  }, []);
  return (
    <dialog
      ref={box}
      className={`modal ${size}`}
      aria-label={title}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
    >
      <form
        onSubmit={(event) => {
          event.preventDefault();
          onSubmit?.();
        }}
      >
        <header>
          <h2>{title}</h2>
          <button
            type="button"
            className="round"
            aria-label={t('close')}
            title={t('close')}
            onClick={onClose}
          >
            <Icon name="close" />
          </button>
        </header>
        {children}
      </form>
    </dialog>
  );
}
