import { useLayoutEffect, useRef, useState } from 'react'
import { useInk } from './ink'
import { cx } from './kit/kit'
import { base } from './kit/more'
import { Foot, No, sizeOf } from './see'
import { shownName } from './shown'
import { grab, useZoom, ZoomBar } from './zoom'
import './answerpic.css'

/// A picture of the task beside the chat. `stamp` changes when the file did.
export default function Picture({ src, path, size, stamp, add }: { src: string; path: string; size: number | null; stamp: string; add: () => void }) {
  const [wh, setWh] = useState<[number, number] | null>(null), [lost, setLost] = useState(false), [room, setRoom] = useState<[number, number]>([0, 0]), box = useRef<HTMLDivElement>(null), v = useRef({ stamp, n: 0 })
  // The file changed, so it needs another address, or else the old picture stays. One that was only half written can be whole now.
  if (v.current.stamp !== stamp) { v.current = { stamp, n: v.current.n + 1 }; if (lost) setLost(false) }
  useLayoutEffect(() => { const f = () => { if (box.current) setRoom([box.current.clientWidth - 48, box.current.clientHeight - 48]) }, ro = new ResizeObserver(f); ro.observe(box.current!); f(); return () => ro.disconnect() }, [])
  // As large as fits, but never larger than it is.
  const z = useZoom(box, wh ? Math.min(1, Math.max(0.01, Math.min(room[0] / wh[0], room[1] / wh[1]))) : 1), { k } = z
  const ink = useInk(lost ? null : src, path), big = !!wh && (wh[0] * k > room[0] + 49 || wh[1] * k > room[1] + 49)
  return <>
    <div className="fp-p"><div ref={box} className={cx('fp-s fp-pic scroll', big && 'big', ink)} tabIndex={0} onPointerDown={big ? grab : undefined} onDoubleClick={(e) => (z.whole ? z.to(1, [e.clientX, e.clientY]) : z.fit())}
      onKeyDown={(e) => { if (z.key(e)) { e.preventDefault(); e.stopPropagation() } }}>
      {lost ? <No path={path}>{size === 0 ? 'This file is empty.' : size && size > 25 << 20 ? 'This picture is too large to show here.' : 'This picture is damaged, or of a kind that can’t be shown here.'}</No>
        : <img src={src.startsWith('http') && v.current.n ? `${src}?v=${v.current.n}` : src} alt={shownName(base(path))} draggable={false} style={wh ? { width: wh[0] * k, height: wh[1] * k } : { opacity: 0 }} onLoad={(e) => setWh([e.currentTarget.naturalWidth, e.currentTarget.naturalHeight])} onError={() => setLost(true)} />}
    </div>{!lost && <ZoomBar z={z} />}</div>
    <Foot path={path} add={add} facts={[wh && `${wh[0]} by ${wh[1]}`, sizeOf(size)]} />
  </>
}
