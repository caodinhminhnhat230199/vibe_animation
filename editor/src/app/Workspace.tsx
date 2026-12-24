import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { EditorCore } from '../core/editor-core';
import { clearChatHistory, loadChatHistory } from '../core/agent-history';
import { displayName } from '../io/files';
import type { Session, SessionStore } from '../io/session';
import { savedView, viewBlock } from '../io/view';
import { createStore, useStore, type Store } from '../store/store';
import { initialUi, type UiState } from '../store/ui';
import { TemplateDialog } from '../panels/TemplateDialog';
import { loadTemplate, type Template } from '../templates';
import { App } from './App';

/** `chatKey` names the tab's own AI chat; the first tab of a fresh start keeps the chat saved before tabs had one. */
export interface Project { id: number; core: EditorCore; ui: Store<UiState>; chatKey: string }

const newChatKey = () => crypto.randomUUID();
export interface OpenProjects { projects: Project[]; active: number }

const SAVE_DELAY_MS = 800;

/** Reopens the tabs of a stored session; a project whose document no longer opens is dropped. */
export async function restoreProjects(first: EditorCore, session: Session | null): Promise<OpenProjects | null> {
  if (!session) return null;
  const projects: Project[] = [];
  let active = 0;
  for (const [index, stored] of session.projects.entries()) {
    const core = projects.length === 0 ? first : await EditorCore.create();
    try {
      core.open(new TextEncoder().encode(stored.json));
    } catch {
      if (core !== first) core.free();
      continue;
    }
    const view = savedView(core);
    if (index === session.active) active = projects.length;
    projects.push({ id: projects.length + 1, core, chatKey: stored.chatKey ?? (index === 0 ? '' : newChatKey()), ui: createStore({
      ...initialUi,
      fileName: stored.fileName,
      // Unsaved work comes back unsaved: no revision of the new document matches -1.
      savedRevision: stored.dirty ? -1 : core.docRevision,
      ...(view && { selection: view.selection, locked: view.locked, hiddenOpacity: view.hiddenOpacity ?? {}, camera: view.camera }),
    }) });
  }
  return projects.length > 0 ? { projects, active: projects[active]!.id } : null;
}

function snapshot(projects: Project[], activeId: number): Session | null {
  try {
    return {
      active: Math.max(0, projects.findIndex((p) => p.id === activeId)),
      projects: projects.map((p) => {
        const s = p.ui.get();
        return {
          fileName: s.fileName,
          json: p.core.saveJson(viewBlock(s)),
          dirty: isDirty(p),
          chatKey: p.chatKey,
        };
      }),
    };
  } catch {
    return null; // a document mid-transaction is caught by the next change
  }
}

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
export function Workspace({ first, initial, session }: { first: EditorCore; initial?: OpenProjects | null; session?: SessionStore }) {
  const [projects, setProjects] = useState<Project[]>(() => initial?.projects ?? [{ id: 1, core: first, chatKey: '', ui: createStore(initialUi) }]);
  const [activeId, setActiveId] = useState(initial?.active ?? 1);
  const nextId = useRef(Math.max(...projects.map((p) => p.id)) + 1);
  const projectsRef = useRef(projects);
  projectsRef.current = projects;
  const activeRef = useRef(activeId);
  activeRef.current = activeId;

  // Snapshot the tabs a moment after a document, name or saved state changes (not on every pose tick), and when
  // the page is hidden.
  useEffect(() => {
    if (!session) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let lastKey = '';
    const key = () => `${activeRef.current}|${projectsRef.current.map((p) => {
      const s = p.ui.get();
      return `${p.id}:${p.core.docRevision}:${s.savedRevision}:${s.fileName}`;
    }).join(',')}`;
    const flush = () => {
      clearTimeout(timer);
      timer = undefined;
      const next = snapshot(projectsRef.current, activeRef.current);
      if (next) void session.save(next);
    };
    const changed = () => {
      const k = key();
      if (k === lastKey) return;
      lastKey = k;
      clearTimeout(timer);
      timer = setTimeout(flush, SAVE_DELAY_MS);
    };
    const unsubscribe = projects.flatMap((p) => [p.core.subscribe(changed), p.ui.subscribe(changed)]);
    changed();
    const onHide = () => { if (document.visibilityState === 'hidden' && timer !== undefined) flush(); };
    document.addEventListener('visibilitychange', onHide);
    window.addEventListener('pagehide', flush);
    return () => {
      unsubscribe.forEach((off) => off());
      document.removeEventListener('visibilitychange', onHide);
      window.removeEventListener('pagehide', flush);
      if (timer !== undefined) flush();
    };
  }, [projects, activeId, session]);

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
    setProjects((list) => [...list, { id, core, chatKey: newChatKey(), ui: createStore({ ...initialUi, fileName: untitled(list) }) }]);
    setActiveId(id);
  };
  const [choosing, setChoosing] = useState(false);
  /** Changes with every pick and when the picker closes; a template that loads for an older one is dropped. */
  const picking = useRef(0);
  const showTemplates = (open: boolean) => {
    picking.current++;
    setChoosing(open);
  };
  /** Opens a template in a tab of its own; a blank tab that was never touched makes way for it. */
  const openTemplate = async (template: Template) => {
    const pick = ++picking.current;
    const bytes = await loadTemplate(template.id);
    const core = await EditorCore.create();
    if (pick !== picking.current) return core.free();
    const untouched = core.exportBinary().join();
    try {
      core.open(bytes);
    } catch (e) {
      core.free();
      throw e;
    }
    const id = nextId.current++;
    const current = projectsRef.current.find((p) => p.id === activeRef.current);
    const blank = current && !isDirty(current) && !current.ui.get().fileHandle && loadChatHistory(current.chatKey).length === 0
      && current.core.exportBinary().join() === untouched;
    setProjects((list) => [
      ...list.filter((p) => !blank || p !== current),
      { id, core, chatKey: newChatKey(), ui: createStore({ ...initialUi, fileName: template.title }) },
    ]);
    setActiveId(id);
    showTemplates(false);
  };
  const close = (id: number) => {
    const list = projectsRef.current;
    const project = list.find((p) => p.id === id);
    if (!project) return;
    if (isDirty(project) && !window.confirm(`Close ${displayName(project.ui.get().fileName)} without saving?`)) return;
    clearChatHistory(project.chatKey);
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
    <>
      <App
        key={active.id}
        core={active.core}
        ui={active.ui}
        project={{
          tabs, chatKey: active.chatKey, onNew: () => void newProject(), onClose: () => close(active.id), onTemplates: () => showTemplates(true),
        }}
      />
      {choosing && <TemplateDialog onPick={openTemplate} onClose={() => showTemplates(false)} />}
    </>
  );
}
