import assert from 'node:assert/strict'
import {writeFileSync} from 'node:fs'
import {withEdge,until,wait} from './edge.mjs'
await withEdge(async p=>{
  await p.size(1440,900)
  await p.open('?full&still&repo')
  await until(p,()=>document.querySelector('.side-b .nav'),'home')
  await p.run(()=>[...document.querySelectorAll('.side-b .nav')].at(-1).click())
  await until(p,()=>document.querySelector('.set-in'),'settings')
  const rows=await p.run(()=>[...document.querySelectorAll('.side-l .nav')].map(e=>e.innerText.trim()))
  assert.ok(rows.includes('Support'),'Support in Settings')
  await p.run(()=>[...document.querySelectorAll('.side-l .nav')].find(e=>e.innerText.trim()==='Support').click())
  await until(p,()=>document.querySelector('.support-page'),'Support opens')
  for(const [scheme,w,h] of [['dark',1440,900],['light',1440,900],['dark',420,760]]){
    await p.media({'prefers-color-scheme':scheme})
    await p.size(w,h)
    await until(p, `innerWidth === ${w} && innerHeight === ${h} && document.documentElement.dataset.w === '${w===420?'narrow':'wide'}'`, 'settings applied the window size')
    await p.run(async()=>{await document.fonts.ready;await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))));return true})
    await wait(350)
    const result=await p.run(()=>{const e=document.querySelector('.support-page'); return [e.innerText,e.scrollWidth-e.clientWidth,window.opened??[]]})
    assert.match(result[0],/free and open source/i)
    assert.match(result[0],/donations.*(not|aren’t|unavailable)/i)
    assert.ok(result[1]<=1,`no overflow at ${scheme} ${w}, exceeded by ${result[1]}px`)
    assert.deepEqual(result[2],[])
    assert.ok(await p.run(()=>[...document.querySelectorAll('.support-page .ln')].every(row=>{
      const rect=el=>el.getBoundingClientRect()
      const name=rect(row.querySelector('b')), detail=rect(row.querySelector('.ln-t span'))
      return name.left-rect(row).left < 55 && name.bottom<=detail.top+2 && Math.abs(name.left-detail.left)<2
    })),'descriptions under left-aligned names')
    if(process.env.SHOT)writeFileSync(process.env.SHOT+'-'+scheme+'-'+w+'.png',await p.shot())
  }
  await p.size(1440,900)
  await p.run(()=>document.querySelector('[data-support-repo]').click())
  assert.deepEqual(await p.run(()=>window.opened),['https://github.com/savrion-example/savrion'])
  await p.run(()=>document.querySelector('[data-support-report]').click())
  await until(p,()=>document.querySelector('[role=dialog]'),'feedback opens')
  assert.deepEqual(p.errors,[])
  console.log('ok Support, feedback, project URL, no payment or automatic navigation')
})