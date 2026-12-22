import { engine, type Msg } from './tiles-draw'

const take = engine((id) => postMessage(id))
onmessage = (e: MessageEvent<Msg>) => take(e.data)
