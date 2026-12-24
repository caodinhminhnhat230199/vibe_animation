import { createRoot } from 'react-dom/client';
import { restoreProjects, Workspace } from './app/Workspace';
import './app/theme.css';
import { EditorCore } from './core/editor-core';
import { loadStyleFont } from './core/my-style';
import { browserSession } from './io/session';

void loadStyleFont();
const core = await EditorCore.create();
const initial = await restoreProjects(core, await browserSession.load());
createRoot(document.getElementById('root')!).render(<Workspace first={core} initial={initial} session={browserSession} />);
