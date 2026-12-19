import { createRoot } from 'react-dom/client';
import { Workspace } from './app/Workspace';
import './app/theme.css';
import { EditorCore } from './core/editor-core';

const core = await EditorCore.create();
createRoot(document.getElementById('root')!).render(<Workspace first={core} />);
