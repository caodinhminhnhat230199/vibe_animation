import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { EditorCore } from '../core/editor-core';
import { displayName } from '../io/files';
import { createStore, useStore, type Store } from '../store/store';
import { initialUi, type UiState } from '../store/ui';
import { App } from './App';

interface Project { id: number; core: EditorCore; ui: Store<UiState> }

const isDirty = ({ core, ui }: Project) => {
  const saved = ui.get().savedRevision;
  return saved !== undefined && core.docRevision !== saved;
};

function ProjectTab({ project, active, onSelect, onClose }: {
  project: Project; active: boolean; onSelect: () => void; onClose: () => void;
}) {
  const name = displayName(useStore(project.ui, (s) => s.fileName));
  const saved = useStore(project.ui, (s) => s.savedRevision);
  const revision = useSyncExternalStore((l) => project.core.subscribe(l), () => project.core.docRevision);
  const dirty = saved !== undefined && revision !== saved;
  return (
    <div className="project-tab" data-active={active || undefined}>
      <button type="button" role="tab" aria-selected={active} title={name} onClick={onSelect}>
        <span className="project-name">{name}</span>
        {dirty && <span className="project-dirty" title="Unsaved changes">•</span>}
      </button>
      <button type="button" className="project-close" aria-label={`Close ${name}`} title="Close project" onClick={onClose}>
        <svg viewBox="0 0 12 12" width="10" height="10" aria-hidden="true">
          <path d="M3 3l6 6M9 3l-6 6" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
        </svg>
      </button>
    </div>
  );
}

/**
 * Open projects as tabs. Each project owns its EditorCore (document and undo history) and UI store; only the
 * active one is mounted, so switching tabs cancels a running AI draft like opening another file does.
 */
export function Workspace({ first }: { first: EditorCore }) {
  const nextId = useRef(2);
  const [projects, setProjects] = useState<Project[]>(() => [{ id: 1, core: first, ui: createStore(initialUi) }]);
  const [activeId, setActiveId] = useState(1);
  const projectsRef = useRef(projects);
  projectsRef.current = projects;

  // The active App guards its own document; this covers the projects in background tabs.
  useEffect(() => {
    const onBeforeUnload = (e: BeforeUnloadEvent) => {
      if (projectsRef.current.some(isDirty)) {
        e.preventDefault();
        e.returnValue = '';
      }
    };
    window.addEventListener('beforeunload', onBeforeUnload);
    return () => window.removeEventListener('beforeunload', onBeforeUnload);
  }, []);

  const untitled = (list: Project[]) => {
    const names = new Set(list.map((p) => p.ui.get().fileName));
    let n = 1;
    while (names.has(n === 1 ? 'Untitled' : `Untitled ${n}`)) n++;
    return n === 1 ? 'Untitled' : `Untitled ${n}`;
  };
  const newProject = async () => {
    const core = await EditorCore.create();
    const id = nextId.current++;
    setProjects((list) => [...list, { id, core, ui: createStore({ ...initialUi, fileName: untitled(list) }) }]);
    setActiveId(id);
  };
  const close = (id: number) => {
    const list = projectsRef.current;
    const project = list.find((p) => p.id === id);
    if (!project) return;
    if (isDirty(project) && !window.confirm(`Close ${displayName(project.ui.get().fileName)} without saving?`)) return;
    const rest = list.filter((p) => p.id !== id);
    if (rest.length === 0) {
      void newProject().then(() => setProjects((current) => current.filter((p) => p.id !== id)));
    } else {
      if (activeId === id) {
        const index = list.indexOf(project);
        setActiveId((rest[index] ?? rest[index - 1] ?? rest[0]!).id);
      }
      setProjects(rest);
    }
  };

  // Free a closed project's document once the App rendering it has unmounted.
  const live = useRef(new Set<EditorCore>([first]));
  useEffect(() => {
    const open = new Set(projects.map((p) => p.core));
    for (const core of live.current) if (!open.has(core)) core.free();
    live.current = open;
  }, [projects]);

  const active = projects.find((p) => p.id === activeId) ?? projects[0]!;
  const tabs = (
    <div className="project-tabs" role="tablist" aria-label="Projects">
      {projects.map((project) => (
        <ProjectTab
          key={project.id}
          project={project}
          active={project.id === active.id}
          onSelect={() => setActiveId(project.id)}
          onClose={() => close(project.id)}
        />
      ))}
      <button type="button" className="project-new" aria-label="New project" title="New project" onClick={() => void newProject()}>
        <svg viewBox="0 0 12 12" width="11" height="11" aria-hidden="true">
          <path d="M6 2v8M2 6h8" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
        </svg>
      </button>
    </div>
  );
  return (
    <App
      key={active.id}
      core={active.core}
      ui={active.ui}
      project={{ tabs, onNew: () => void newProject(), onClose: () => close(active.id) }}
    />
  );
}
