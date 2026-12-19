import { createRoot } from 'react-dom/client';
import { restoreProjects, Workspace } from './app/Workspace';
import './app/theme.css';
import { EditorCore } from './core/editor-core';
import { browserSession } from './io/session';

const core = await EditorCore.create();
const initial = await restoreProjects(core, await browserSession.load());
createRoot(document.getElementById('root')!).render(<Workspace first={core} initial={initial} session={browserSession} />);
