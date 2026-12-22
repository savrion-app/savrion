import type { Task } from './types'

/// Files can be changed here now: the task has a folder and isn't deleted.
export const canWork = (task: Task) => task.deleted === null && task.state !== 'merging' && !(task.works === 'alone' && !task.folder)
