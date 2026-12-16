import { Savrion } from './kit/kit'
import { useSettings } from './theme'

/// The mark in the sidebar and on the start screen: ours, or the one you chose. The icon of the app itself stays Savrion.
export function Logo({ z = 18 }: { z?: number }) {
  const { logo } = useSettings()
  return logo ? <img className="i own-logo" src={logo} alt="" draggable={false} style={{ width: z + 'rem', height: z + 'rem' }} /> : <Savrion z={z} />
}
