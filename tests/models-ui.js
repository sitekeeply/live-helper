// Used only in the private about:blank Chromium test. All fetches are stubbed.
;(() => {
  if(location.href!=='about:blank')throw new Error('Offline only')
  const host=document.body.appendChild(document.createElement('div'))
  const root=host.attachShadow({mode:'open'})
  root.innerHTML='<style>[hidden]{display:none!important}</style>'
  const q=s=>root.querySelector(s), role=k=>q('[data-role="'+k+'"]')
  const random=()=>crypto.getRandomValues(new Uint32Array(4)).join('')
  const tick=globalThis.setTimeout.bind(globalThis)
  const flush=()=>new Promise(resolve=>tick(resolve,15))
  const check=(ok,what)=>{if(!ok)throw new Error(what)}
  let accept=false, timer, privateReads=0, calls=0
  const ticket=random(), code=random().slice(0,8), key=random()
  const agent={id:'codex',name:'Codex',base:null,available:true,model:'default',models:[{id:'default',fields:[]}],report:{state:'unknown'}}
  const api={id:'openai',name:'OpenAI',base:'https://api.openai.com/v1',available:true,model:'m1',report:{state:'unconfigured'},
    models:[{id:'m1',fields:[{label:'温度',key:'temperature',min:0,max:1,step:.01,choices:[],default:.5}]},{id:'m2',fields:[]}]}
  const state={providers:[agent,api],revision:random(),job:null}
  globalThis.setTimeout=callback=>{timer=callback}
  globalThis.confirm=()=>accept
  globalThis.fetch=async (url, options)=>{
    calls++
    check(options.cache==='no-store'&&options.redirect==='error','unsafe fetch')
    const respond=obj=>new Response(JSON.stringify(obj))
    if(url==='/api/models')return respond(state)
    check(options.method==='POST'&&options.headers['X-Live-Helper']==='models','missing header')
    const payload=JSON.parse(options.body)
    if(url==='/api/models/action'&&payload.operation==='login'){
      state.job={id:random(),provider:'codex',operation:'login',cancelling:false,has_code:true}
      return respond({...state,ticket})
    }
    if(url==='/api/models/device'){
      check(payload.job===state.job.id&&payload.ticket===ticket,'invalid ticket')
      privateReads++
      return respond({device:{code,url:'https://auth.openai.com/'}})
    }
    if(url==='/api/models/cancel'){
      check(payload.job===state.job.id,'wrong cancel target')
      state.job=null
      agent.report={state:'cancelled'}
      return respond(state)
    }
    if(url==='/api/models/configure'&&payload.parameters_only){
      check(!('key' in payload)&&payload.provider===api.id&&payload.model==='m1'&&[.49,.5].includes(payload.params.temperature),'parameters only')
      api.params.m1=payload.params
      return respond(state)
    }
    if(url==='/api/models/configure'){
      check(payload.provider===api.id&&payload.model===api.model&&payload.key===key,'save failed')
      check(payload.revision===state.revision&&payload.params.temperature===.36,'wrong fields')
      api.has_key=true
      api.params={m1:payload.params}
      api.report={state:'configured'}
      state.selected=api.id
      return respond(state)
    }
    throw new Error('unexpected operation')
  }
  async function run(){
    openModelPanel(root)
    await flush()
    role('login').click()
    await flush()
    await timer()
    check(q('output').textContent===code&&privateReads===1,'device visibility')
    check(q('a').rel.includes('noreferrer')&&q('a').target==='_blank','device link')
    check(!root.innerHTML.includes(ticket),'ticket rendered')
    role('cancel').click()
    await flush()
    check(!q('output').textContent&&!q('a').hasAttribute('href')&&!state.job,'device cancellation')
    // A later flow opened elsewhere must not be able to reuse this ticket.
    role('login').click()
    await flush()
    state.job.id=random()
    await timer()
    await timer()
    check(privateReads===1&&!q('output').textContent,'stale login ticket')
    role('cancel').click()
    await flush()
    q('nav button:last-child').click()
    check(role('save').disabled&&role('test').disabled,'empty key')
    const pw=q('#modelKey'), temp=q('[data-field=temperature]')
    pw.value=key
    pw.dispatchEvent(new Event('input'))
    temp.value='.36'
    temp.dispatchEvent(new Event('input',{bubbles:true}))
    accept=true
    role('save').click()
    await flush()
    check(pw.type==='password'&&!pw.value&&!root.innerHTML.includes(key),'key leaked')
    check(!role('test').disabled&&role('current').textContent.includes('OpenAI'),'save selection')
    const before=calls
    accept=false
    role('test').click()
    role('remove').click()
    check(before===calls,'fee or disconnect without confirmation')
    const choice=q('#modelChoice')
    q('[data-field=temperature]').value='.49'
    q('[data-field=temperature]').dispatchEvent(new Event('input',{bubbles:true}))
    choice.value='m2'
    choice.dispatchEvent(new Event('change'))
    await flush()
    check(api.params.m1.temperature===.49,'model switch dropped pending changes')
    check(!q('[data-field=temperature]')&&role('test').disabled,'mixed fields')
    choice.value='m1'
    choice.dispatchEvent(new Event('change'))
    check(q('[data-field=temperature]').valueAsNumber===.49,'lost parameters')
    role('defaults').click()
    check(q('[data-field=temperature]').valueAsNumber===.5&&role('test').disabled,'reset defaults')
    role('close').click()
    await flush()
    check(!q('dialog').open&&api.params.m1.temperature===.5,'close saves parameters')
  }
  globalThis.modelCheck='running'
  run().then(()=>{globalThis.modelCheck='ok'},error=>{globalThis.modelCheck=error.message})
  return true
})()
