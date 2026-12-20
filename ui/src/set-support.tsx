import { Pic } from './colour'
import { openFeedback, repo } from './feedback-open'
import { B, Savrion } from './kit/kit'
import { Block, Line } from './setkit'
import { shell } from './store'
import './set-support.css'

export function Support() {
  return <div className="set-in support-page">
    <div className="support-head">
      <Savrion z={44} />
      <div><h2>Savrion is free and open source</h2>
        <p>Help us improve it if you like. Everyone gets the same features.</p></div>
    </div>
    {repo && <Block t="How you can help">
      <Line r={{icon:'star',t:'Star Savrion on GitHub',note:'Help more people find the project.',
        ui:<B k="gho" data-support-repo icon="external-link" onClick={()=>shell()?.openUrl('https://github.com/'+repo)}>Open GitHub</B>}} />
      <Line r={{icon:'bug',t:'Report a problem',note:'Review the details before sharing them.',
        ui:<B k="gho" data-support-report onClick={openFeedback}>Report</B>}} />
    </Block>}
    <section className="support-gift" aria-label="Donations">
      <div><Pic n="heart" /><h2>Donations</h2></div>
      <p>Donations aren’t available yet. We plan to offer one-time and monthly support through GitHub Sponsors.</p>
    </section>
    <Block t="What support would pay for">
      <Line r={{icon:'shield',t:'Signing the app',note:'Help Windows and macOS verify who published Savrion.'}} />
      <Line r={{icon:'laptop',t:'Test computers',note:'Test new versions on Windows, Mac and Linux.'}} />
      <Line r={{icon:'people',t:'Development time',note:'Fix bugs, answer questions and build new features.'}} />
    </Block>
  </div>
}
