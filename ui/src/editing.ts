import { draftOf } from './drafts'
import { Signal } from './store'
import type { Tree } from './tree'

/// What the header of an open file knows of the editor below it.
export class Editing {
  /// The text is another one than in the file.
  dirty = false; saving = false; saved = 0
  save?: () => Promise<boolean>
  sig = new Signal()
  set(o: Partial<Pick<Editing, 'dirty' | 'saving' | 'saved'>>) { let c = false; for (const k in o) { const x = k as 'saved'; if (this[x] !== o[x]) { this[x] = o[x]!; c = true } } if (c) this.sig.fire() }
}
/// A file with text that isn't saved opens where you were: in the editor.
export const isEditing = (t: Tree, path: string) => t.edits.has(path) || !!draftOf(t.task, path)
