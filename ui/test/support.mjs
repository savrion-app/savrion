import assert from 'node:assert/strict'
import {writeFileSync} from 'node:fs'
import {withEdge,until,wait} from './edge.mjs'
// Settings, Support: help, the versions to paste, and donations only as something that is coming. No payment, nothing opens by itself.
await withEdge(async p=>{
  await p.size(1440,900)
  await p.open('?full&still&repo')
  await until(p,()=>document.querySelector('.side-b .nav'),'home')
  await p.run(()=>[...document.querySelectorAll('.side-b .nav')].at(-1).click())
  await until(p,()=>document.querySelector('.set-in'),'settings')
  const rows=await p.run(()=>[...document.querySelectorAll('.side-l .nav')].map(e=>e.innerText.trim()))
  assert.ok(rows.includes('Support'),'Support in Settings')
  await p.run(()=>[...document.querySelectorAll('.side-l .nav')].find(e=>e.innerText.trim()==='Support').click())
  await until(p,()=>document.querySelector('.support-page .sup-copy dd'),'Support opens')
  for(const [scheme,w,h] of [['dark',1440,900],['light',1440,900],['dark',900,820],['dark',420,760]]){
    await p.media({'prefers-color-scheme':scheme})
    await p.size(w,h)
    // The layout follows the size a moment later: check the narrow one, not the wide one at 420 px.
    await until(p, `innerWidth === ${w} && innerHeight === ${h} && (document.documentElement.dataset.w === 'narrow') === ${w===420}`, 'settings applied the window size')
    await p.run(async()=>{await document.fonts.ready;await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))));return true})
    await wait(350)
    const result=await p.run(()=>{const e=document.querySelector('.support-page'); return [e.innerText,e.scrollWidth-e.clientWidth,window.opened??[]]})
    assert.match(result[0],/free and open source/i)
    assert.match(result[0],/donations.*(not|aren’t|unavailable)/i)
    assert.match(result[0],/Coming/)
    assert.doesNotMatch(result[0],/\$\d/,'no amounts while donations don’t exist')
    for(const t of ['Report a problem','Ask a question','Read the guide','What’s new','This copy','Star Savrion on GitHub']) assert.ok(result[0].includes(t),t)
    assert.ok(result[1]<=1,`no overflow at ${scheme} ${w}, exceeded by ${result[1]}px`)
    assert.deepEqual(result[2],[])
    assert.ok(await p.run(()=>[...document.querySelectorAll('.support-page .ln')].every(row=>{
      const rect=el=>el.getBoundingClientRect()
      const name=rect(row.querySelector('b')), words=row.querySelector('.ln-t span'), detail=words&&rect(words)
      return name.left-rect(row).left < 55 && (!detail || name.bottom<=detail.top+2 && Math.abs(name.left-detail.left)<2)
    })),'descriptions under left-aligned names')
    // Shade, not outlines: no group on this page has a visible border.
    assert.deepEqual(await p.run(()=>[...document.querySelectorAll('.support-page *')].filter(e=>{const s=getComputedStyle(e);return ['Top','Right','Bottom','Left'].some(k=>parseFloat(s['border'+k+'Width'])>0&&s['border'+k+'Style']!=='none'&&s['border'+k+'Color']!=='rgba(0, 0, 0, 0)')&&!e.matches('.ln + .ln')}).map(e=>e.className)),[],'no outlined frames')
    // Every tile fits its text, and the tiles sit in a grid with equal widths.
    assert.ok(await p.run(()=>{const t=[...document.querySelectorAll('.sup-way')];return t.length===4&&t.every(x=>x.scrollWidth<=x.clientWidth+1)&&new Set(t.map(x=>Math.round(x.getBoundingClientRect().width))).size===1}),'help tiles')
    if(process.env.SHOT)writeFileSync(process.env.SHOT+'-'+scheme+'-'+w+'.png',await p.shot())
  }
  await p.size(1440,900)
  // The versions: Savrion, the system and each agent that is here. Nothing about the person.
  const copy=await p.run(()=>[...document.querySelectorAll('.sup-copy dl > div')].map(d=>d.innerText.replace(/\s+/g,' ')))
  assert.ok(copy[0].startsWith('Savrion ')&&copy.some(x=>/^Claude Code \d/.test(x))&&copy.some(x=>/^Codex \d/.test(x)),copy.join('|'))
  assert.doesNotMatch(copy.join(' '),/Users|\\|@/)
  // Each help tile opens its own GitHub page in the browser, and only when pressed.
  for(const [k,url] of [['discussions','/discussions'],['docs','/blob/main/docs/guide/start.md'],['releases','/releases']]){
    await p.run(k=>document.querySelector(`[data-support="${k}"]`).click(),k)
    assert.equal(await p.run(()=>window.opened.at(-1)),'https://github.com/savrion-example/savrion'+url)
  }
  await p.run(()=>document.querySelector('[data-support-repo]').click())
  assert.equal(await p.run(()=>window.opened.at(-1)),'https://github.com/savrion-example/savrion')
  // The tiles can be reached and used with the keyboard.
  await p.run(()=>document.querySelector('[data-support="discussions"]').focus())
  await p.key('Tab',{shift:true})
  assert.equal(await p.run(()=>document.activeElement.dataset.support),'report')
  await p.key('Enter')
  await until(p,()=>document.querySelector('[role=dialog]'),'feedback opens')
  assert.deepEqual(p.errors,[])
  console.log('ok Support: help tiles, versions to paste, donations coming, no payment or automatic navigation')
})
