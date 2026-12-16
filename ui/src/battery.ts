import { Signal } from './store'

/// Does this computer run on its battery now? Null until the browser has said it. One without a battery is never on it.
export const battery = { on: null as boolean | null, s: new Signal() }
type Info = EventTarget & { charging: boolean }
void (navigator as { getBattery?: () => Promise<Info> }).getBattery?.().then((x) => {
  const look = () => { if (battery.on !== !x.charging) { battery.on = !x.charging; battery.s.fire() } }
  x.addEventListener('chargingchange', look); look()
}, () => {})
