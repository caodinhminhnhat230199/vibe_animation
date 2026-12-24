// @vitest-environment jsdom
import { cleanup, render, screen } from '@testing-library/react';
import { createRef } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { AgentComposer, type AttachedReference } from '../src/panels/AgentComposer';

afterEach(cleanup);

function renderComposer(references: AttachedReference[]) {
  return render(
    <AgentComposer
      id="prompt"
      promptRef={createRef<HTMLTextAreaElement>()}
      prompt=""
      onPromptChange={vi.fn()}
      model="deepseek-flash"
      onModelChange={vi.fn()}
      localModels={{}}
      localAgents={null}
      references={references}
      onAttach={vi.fn()}
      onRemoveReference={vi.fn()}
      onViewReference={vi.fn()}
      referenceOverlay={null}
      selectedNodes={[]}
      scopeSelection={false}
      onScopeSelectionChange={vi.fn()}
      autoApply={false}
      onAutoApplyChange={vi.fn()}
      active={false}
      asking={false}
      awaitingReview={false}
      preparing={false}
      dragging={false}
      onDraggingChange={vi.fn()}
      onDrop={vi.fn()}
      canGenerate={false}
      notice=""
      onSubmit={vi.fn()}
      onCancel={vi.fn()}
      settingsSummary=""
      onOpenSettings={vi.fn()}
    />,
  );
}

describe('AgentComposer flat-art hint', () => {
  it('shows the SVG hint only for attached flat raster references', () => {
    renderComposer([{ id: 1, name: 'lock.png', frames: [{ image: 'data:image/jpeg;base64,/9j/AA==', kind: 'flat' }] }]);
    expect(screen.getByText('Have the SVG? Attach it for a sharp result.')).toBeTruthy();

    cleanup();
    renderComposer([{ id: 2, name: 'photo.png', frames: [{ image: 'data:image/jpeg;base64,/9j/AA==' }] }]);
    expect(screen.queryByText('Have the SVG? Attach it for a sharp result.')).toBeNull();

    cleanup();
    renderComposer([{ id: 3, name: 'icon.svg', frames: [{ image: 'data:image/jpeg;base64,/9j/AA==', format: 'svg', kind: 'flat' }] }]);
    expect(screen.queryByText('Have the SVG? Attach it for a sharp result.')).toBeNull();

    cleanup();
    renderComposer([{ id: 4, name: 'clip.mp4', frames: [{ image: 'data:image/jpeg;base64,/9j/AA==', time: 0, kind: 'flat' }] }]);
    expect(screen.queryByText('Have the SVG? Attach it for a sharp result.')).toBeNull();
  });

  it('warns only when an attached still raster subject is smaller than 512 px', () => {
    renderComposer([{ id: 1, name: 'tiny.png', frames: [{ image: 'data:image/jpeg;base64,/9j/AA==', subjectSize: [300, 400] }] }]);
    expect(screen.getByText('Small reference (under 512 px): scaling it up may look blurry.')).toBeTruthy();

    cleanup();
    renderComposer([{ id: 2, name: 'big.png', frames: [{ image: 'data:image/jpeg;base64,/9j/AA==', subjectSize: [512, 300] }] }]);
    expect(screen.queryByText('Small reference (under 512 px): scaling it up may look blurry.')).toBeNull();

    cleanup();
    renderComposer([{ id: 3, name: 'tiny.svg', frames: [{ image: 'data:image/jpeg;base64,/9j/AA==', format: 'svg', subjectSize: [24, 24] }] }]);
    expect(screen.queryByText('Small reference (under 512 px): scaling it up may look blurry.')).toBeNull();

    cleanup();
    renderComposer([{ id: 4, name: 'clip.mp4', frames: [{ image: 'data:image/jpeg;base64,/9j/AA==', time: 0, subjectSize: [24, 24] }] }]);
    expect(screen.queryByText('Small reference (under 512 px): scaling it up may look blurry.')).toBeNull();

    cleanup();
    renderComposer([{ id: 5, name: 'unknown.png', frames: [{ image: 'data:image/jpeg;base64,/9j/AA==' }] }]);
    expect(screen.queryByText('Small reference (under 512 px): scaling it up may look blurry.')).toBeNull();
  });
});
