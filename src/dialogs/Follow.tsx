import { useEffect, useMemo, useRef, useState } from 'react';
import { useText } from '../i18n';
import { complain, runTask } from '../lib/actions';
import { formatSize } from '../lib/format';
import { closeDialog, useStore, type Target } from '../lib/store';
import { Modal } from './Modal';

/** More lines would slow the window down, and nobody reads them. */
const MOST = 5000;

/** The end of a file that grows, as it is written. */
export function FollowDialog({ target }: { target: Target }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const [text, setText] = useState<string | null>(null);
  const [size, setSize] = useState(0);
  const [again, setAgain] = useState(false);
  const [wanted, setWanted] = useState('');
  const [stick, setStick] = useState(true);
  const box = useRef<HTMLDivElement>(null);
  const { tab, path, entry } = target;

  useEffect(() => {
    let stop = () => {};
    let here = true;
    runTask(
      'task.follow',
      { session: tab, path },
      (news) => {
        if (news.again) {
          setText('');
          setAgain(true);
        }
        if (news.text === undefined) return;
        const more = news.text;
        setSize(news.size ?? 0);
        setText((before) => (before ?? '') + more);
      },
      (cancel) => (stop = cancel),
    ).catch((error) => {
      if (!here) return;
      complain(error);
      closeDialog();
    });
    return () => {
      here = false;
      stop();
    };
  }, [tab, path]);

  const lines = useMemo(() => {
    const all = (text ?? '').split('\n').slice(-MOST);
    const word = wanted.toLowerCase();
    return word ? all.filter((line) => line.toLowerCase().includes(word)) : all;
  }, [text, wanted]);
  useEffect(() => {
    if (stick) box.current?.scrollTo({ top: box.current.scrollHeight });
  }, [lines, stick]);

  return (
    <Modal title={entry.name} size="sheet">
      <div className="line">
        <input
          data-focus
          type="search"
          aria-label={t('followFilter')}
          placeholder={t('followFilter')}
          value={wanted}
          spellCheck={false}
          onChange={(event) => setWanted(event.target.value)}
        />
        <button type="button" className="soft" aria-pressed={!stick} onClick={() => setStick(!stick)}>
          {t(stick ? 'followPause' : 'followGo')}
        </button>
      </div>
      <div className="follow" ref={box} tabIndex={0} onWheel={(event) => event.deltaY < 0 && setStick(false)}>
        {text === null && <progress aria-label={t('follow')} />}
        {text === '' && <p className="hint">{t('followEmpty')}</p>}
        {lines.map((line, index) => (
          <div key={index}>{line || ' '}</div>
        ))}
      </div>
      <p className="hint">
        {again && `${t('followAgain')} `}
        {text !== null && t('followWait', { size: formatSize(size, lang) })}
      </p>
    </Modal>
  );
}
