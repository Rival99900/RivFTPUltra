import '@fontsource-variable/bricolage-grotesque';
import '@fontsource-variable/hanken-grotesk';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import { complain, start } from './lib/actions';
import './style/index.css';

// The right-click menu of the web view has no meaning here, except in text fields.
window.addEventListener('contextmenu', (event) => {
  if (!(event.target as Element).closest('input, textarea, .cm-editor, pre, code')) event.preventDefault();
});

start()
  .catch(complain)
  .finally(() => createRoot(document.getElementById('root')!).render(<App />));
