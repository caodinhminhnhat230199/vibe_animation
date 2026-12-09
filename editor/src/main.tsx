import { createRoot } from 'react-dom/client';
import { App } from './app/App';
import './app/theme.css';
import { EditorCore } from './core/editor-core';
import { createStore } from './store/store';
import { initialUi } from './store/ui';

const core = await EditorCore.create();
createRoot(document.getElementById('root')!).render(<App core={core} ui={createStore(initialUi)} />);
