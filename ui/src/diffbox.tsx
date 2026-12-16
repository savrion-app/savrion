import { useState } from 'react'
import { Diff, Lines } from './diff'

/// What one step changed in a file, unfolded in the chat.
export function DiffBox({ raw, name }: { raw: string; name: string }) {
  const [d] = useState(() => new Diff(raw, name))
  return <div className="out diff" tabIndex={0}><Lines d={d} /></div>
}
