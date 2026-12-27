// Loaded by the live tab. Only the initiating page can retrieve a device code.
// No API keys, device codes, or login tickets go into URL or browser storage.
;(() => {
  const markup = `
  <style>
    #modelPanel{padding:0;width:min(830px,96vw);height:min(618px,94dvh);max-height:94dvh;overflow:hidden}
    #modelPanel[open]{display:flex;flex-direction:column;box-shadow:0 24px 72px #241c5030}
    #modelPanel header{display:flex;align-items:center;padding:11px 17px;gap:18px;border-bottom:1px solid var(--line)}
    #modelPanel header h2{font-size:17px}
    #modelPanel .m-current{font-size:13px;color:var(--muted);min-width:0;overflow:hidden;white-space:nowrap;text-overflow:ellipsis}
    #modelPanel .m-close{margin-left:auto;width:30px;height:30px;font-size:21px;flex:none}
    #modelPanel .m-layout{display:grid;grid-template-columns:200px minmax(0,1fr);flex:1;min-height:0}
    #modelPanel nav,#modelPanel .m-scroll{overflow:auto;overscroll-behavior:contain;min-height:0}
    #modelPanel nav{border-right:1px solid var(--line);padding:10px 9px;background:#fafafd}
    #modelPanel nav h3{margin:4px 8px 6px;font-size:12px;font-weight:550;color:var(--muted)}
    #modelPanel nav button+h3{margin-top:15px}
    #modelPanel nav button{width:100%;text-align:left;background:transparent;justify-content:flex-start;
      font-weight:500;height:36px;padding:0 9px;border:none;margin:1px 0;gap:8px;font-size:13px}
    #modelPanel nav button:hover{background:#efeff7}
    #modelPanel nav button[aria-pressed=true]{background:#ebe6ff;color:#5632ce;font-weight:650}
    #modelPanel nav button .m-label{min-width:0;overflow:hidden;text-overflow:ellipsis}
    #modelPanel nav button .m-dot{margin-left:auto;border-radius:50%;width:7px;height:7px;flex:none;background:#c6c7d3}
    #modelPanel nav button[data-saved] .m-dot{background:#8771dc}
    #modelPanel nav button[data-ok] .m-dot{background:#1baf81}
    #modelPanel nav button[data-selected] .m-dot{width:14px;height:14px;background:none;color:var(--purple);line-height:14px}
    #modelPanel form{margin:0;display:flex;flex-direction:column;min-height:0;min-width:0}
    #modelPanel .m-scroll{padding:18px 22px;flex:1}
    #modelPanel .m-summary{display:flex;align-items:center;flex-wrap:wrap;gap:6px 12px}
    #modelPanel .m-summary h3{font-size:19px;margin:0;line-height:1.35}
    #modelPanel .m-summary .state{margin-left:auto}
    #modelPanel .m-help{color:var(--muted);font-size:13px;margin:5px 0;overflow-wrap:anywhere}
    #modelPanel .m-section{margin-top:17px;min-width:0}
    #modelPanel label{display:block;font-size:13px;font-weight:550;margin:0;min-width:0}
    #modelPanel input,#modelPanel select{height:36px;margin-top:5px;font-weight:400;font-size:14px;width:100%;padding:6px 10px}
    #modelPanel input[type=password]{font-family:system-ui,sans-serif}
    #modelPanel .m-labelRow{display:flex;align-items:center;justify-content:space-between;min-height:23px;gap:8px}
    #modelPanel .m-labelRow button{padding:1px 3px;background:none;border:0;font-size:12px;color:var(--purple)}
    #modelPanel .m-labelRow .m-remove{color:#b23049}
    #modelPanel .m-fields{display:grid;grid-template-columns:repeat(auto-fit,minmax(122px,1fr));gap:12px;margin-top:12px}
    #modelPanel .m-fields:empty{display:none}
    #modelPanel .m-fields label{font-size:13px}
    #modelPanel .m-actions{display:flex;flex-wrap:wrap;gap:8px;margin-top:9px}
    #modelPanel .m-actions button{font-size:13px;min-height:32px}
    #modelPanel .m-actions button:first-child{background:var(--soft);color:var(--purple);border-color:transparent}
    #modelPanel .m-actions .m-remove{margin-left:auto;color:#b23049}
    #modelPanel .m-report{margin-top:16px;border-top:1px solid var(--line);padding-top:12px;font-size:13px;overflow-wrap:anywhere}
    #modelPanel .m-report p{margin:3px 0}
    #modelPanel .m-error{color:#b23049}
    #modelPanel .m-device{background:#f6f4ff;border-radius:8px;margin-top:12px;padding:12px 14px;font-size:13px}
    #modelPanel .m-device p{margin:0 0 8px}
    #modelPanel .m-device output{font:600 19px ui-monospace,monospace;letter-spacing:1.2px;user-select:all;overflow-wrap:anywhere}
    #modelPanel .m-device a{color:var(--purple);text-underline-offset:3px;margin-left:auto}
    #modelPanel .m-device .row{flex-wrap:wrap}
    #modelPanel .m-device button{font-size:12px;padding:4px 8px}
    #modelPanel footer{margin:0;display:flex;align-items:center;flex-wrap:wrap;gap:8px;justify-content:flex-end;padding:12px 20px;border-top:1px solid var(--line)}
    #modelPanel footer button{min-height:35px;font-size:13px;padding-inline:14px}
    #modelPanel footer .m-note{flex:1;min-width:100px;font-size:12px;color:var(--muted);overflow-wrap:anywhere}
    #modelPanel .m-retry{display:flex;align-items:center;justify-content:center;flex-wrap:wrap;gap:14px;flex:1;padding:20px}
    #modelPanel [data-role=provider-state][data-failed]{color:#b23049}
    @media(max-width:660px){
      #modelPanel .m-layout{grid-template-columns:139px minmax(0,1fr)}
      #modelPanel .m-scroll{padding:12px}
      #modelPanel nav{padding:7px 4px}
      #modelPanel nav button{padding-inline:6px}
      #modelPanel footer{padding:8px}
      #modelPanel footer button{padding:5px 8px}
      #modelPanel .m-summary .state{margin-left:0}
      #modelPanel footer .m-note{flex-basis:100%}
    }
    @media(max-width:480px){
      #modelPanel .m-layout{grid-template-columns:minmax(0,1fr);grid-template-rows:auto minmax(0,1fr)}
      #modelPanel nav{display:flex;overflow-x:auto;gap:4px;padding:5px;border-bottom:1px solid var(--line)}
      #modelPanel nav button{width:auto;flex:none;height:30px}
      #modelPanel nav h3{display:none}
    }
  </style>
  <header>
    <h2 id="modelHeading">模型接入</h2><span class="m-current" data-role="current"></span>
    <button type="button" class="bare m-close" data-role="close" aria-label="关闭模型接入">×</button>
  </header>
  <div class="m-retry" data-role="retry"><span role="status"></span><button type="button" hidden>重新加载</button></div>
  <div class="m-layout" hidden>
    <nav aria-label="选择接入方式"></nav>
    <form autocomplete="off">
      <div class="m-scroll">
        <div class="m-summary"><h3 data-role="provider"></h3><span class="state" data-role="provider-state"></span></div>
        <p class="m-help" data-role="endpoint"></p>
        <div data-role="cli" class="m-section">
          <div class="m-actions">
            <button type="button" data-role="login">设备码授权</button>
            <button type="button" data-role="refresh">检查授权</button>
            <button type="button" class="m-remove" data-role="logout">退出授权</button>
          </div>
          <div class="m-device" hidden>
            <p>打开官方授权页，核对并输入下方设备码。请勿转发或截图。</p>
            <div class="row"><output></output><button type="button" data-role="copy">复制</button>
            <a target="_blank" rel="noopener noreferrer" referrerpolicy="no-referrer">打开官方授权页 ↗</a></div>
          </div>
        </div>
        <div data-role="api" class="m-section">
          <div class="m-labelRow"><label for="modelKey">API Key</label>
          <button type="button" class="m-remove" data-role="remove">移除密钥</button></div>
          <input type="password" id="modelKey" autocomplete="new-password" maxlength="4096" spellcheck="false">
        </div>
        <div class="m-section">
          <div class="m-labelRow"><label for="modelChoice">模型</label>
          <button data-role="defaults" type="button">恢复参数默认值</button></div>
          <select id="modelChoice"></select>
          <div class="m-fields"></div>
        </div>
        <div class="m-report" role="status" aria-live="polite">
          <p data-role="report"></p><p class="m-help" data-role="detail"></p>
          <p data-role="error" class="m-error" role="alert"></p>
        </div>
      </div>
      <footer>
        <span class="m-note" data-role="note"></span>
        <button type="button" data-role="cancel" hidden>取消操作</button>
        <button type="button" data-role="test">测试连接</button>
        <button type="submit" class="primary" data-role="save">保存并选用</button>
      </footer>
    </form>
  </div>`

  const labels = {
    unknown:'待检查', unavailable:'不可用', signed_out:'未授权', authorized:'已授权',
    configured:'已保存 · 待测试', unconfigured:'未配置', connected:'已验证',
    expired:'凭据已失效', limited:'额度或频率受限', denied:'权限受限',
    timeout:'已超时', cancelled:'已取消', invalid:'输出格式不符',
    rejected:'配置被拒绝', missing_session:'会话失效'
  }
  const pending = {login:'等待授权', refresh:'检查授权中', disconnect:'正在断开', test:'测试连接中'}
  const actionText = {animate:'动作',bubble:'气泡',speak:'语音'}
  const node = (tag, text, cls) => {
    const el = document.createElement(tag)
    if (text !== undefined) el.textContent = text
    if (cls) el.className = cls
    return el
  }
  async function api(path='', payload) {
    let response
    try {
      response = await fetch('/api/models' + path, {
        keepalive:!!payload?.parameters_only, method: payload ? 'POST' : 'GET', cache:'no-store', redirect:'error', signal:AbortSignal.timeout(8000),
        headers: payload ? {'Content-Type':'application/json','X-Live-Helper':'models'} : {},
        body:payload ? JSON.stringify(payload) : undefined
      })
    } catch {
      throw new Error('无法连接部署机，请检查服务后重试。')
    }
    const data = await response.json().catch(() => null)
    if (!response.ok || !data) throw new Error(data?.detail || '当前服务无法处理模型请求，请刷新重试。')
    if (data.blocked) throw new Error('模型配置文件无法读取。请在部署机检查文件格式和访问权限，原文件未被覆盖。')
    return data
  }

  function create(root) {
    const dialog = node('dialog')
    dialog.id = 'modelPanel'
    dialog.setAttribute('aria-labelledby','modelHeading')
    dialog.innerHTML = markup
    root.append(dialog)
    const q = s => dialog.querySelector(s)
    const el = id => q('[data-role="'+id+'"]')
    const layout=q('.m-layout'), form=q('form'), nav=q('nav')
    const key=q('#modelKey'), choice=q('#modelChoice'), fields=q('.m-fields')
    const device=q('.m-device')
    let data, current, ticket, poll, cycle=0, busy=false, parameterTimer, savingParams
    const pick = () => current.models.find(m=>m.id===choice.value)
    const extract = () => Object.fromEntries([...fields.querySelectorAll('[data-field]')].map(input=>[
      input.dataset.field, input.type==='number' ? input.valueAsNumber : input.value
    ]))
    const dirty = () => {
      const params=extract()
      return !!key.value || choice.value!==current.model ||
        pick().fields.some(field=>params[field.key] !== (current.params?.[choice.value]?.[field.key] ?? field.default))
    }
    // Valid model parameters can be saved without submitting an API key,
    // switching providers, calling a model, or starting a device login.
    function saveParameters(){
      clearTimeout(parameterTimer)
      if(savingParams)return savingParams
      if(!current||busy||data.job||data.assistant_active||!layout.isConnected||layout.hidden||
         !current.available||!choice.value||![...fields.querySelectorAll('[data-field]')].every(input=>input.validity.valid))return
      const model=choice.value, params=extract()
      if(model===current.model && pick().fields.every(f=>params[f.key]===(current.params?.[model]?.[f.key]??f.default)))return
      const request={model,params,provider:current.id,revision:data.revision,parameters_only:true}
      const token=cycle
      busy=true
      buttons()
      savingParams=api('/configure',request).then(snapshot=>{
        if(token!==cycle)return
        data=snapshot
        current=data.providers.find(p=>p.id===request.provider)
        if(data.selected===current.id)el('current').textContent='当前选用 · '+current.name+' / '+(model==='default'?'客户端默认':model)
        el('error').textContent=''
        el('report').textContent=''
        el('detail').textContent=''
        el('provider-state').classList.remove('good')
        el('provider-state').textContent=labels[current.report.state]||'待检查'
        root.dispatchEvent(new Event('model-state-changed'))
      }).catch(error=>{
        if(token===cycle)el('error').textContent=error.message
      }).finally(()=>{
        savingParams=null
        if(token===cycle){busy=false;buttons()}
      })
      return savingParams
    }
    function queueParameters(){
      buttons()
      clearTimeout(parameterTimer)
      parameterTimer=setTimeout(saveParameters,380)
    }
    function hideDevice(){
      device.hidden=true
      q('output').textContent=''
      q('.m-device a').removeAttribute('href')
      el('copy').textContent='复制'
    }
    function close(){
      clearTimeout(poll)
      cycle++
      key.value=''
      busy=false
      hideDevice()
      layout.hidden=true
    }
    function buildFields(reset=false){
      const model=pick()
      fields.dataset.model=model.id
      fields.replaceChildren()
      el('defaults').hidden=!model.fields.length
      for(const f of model.fields){
        const label=node('label',f.label)
        const input=node(f.choices.length ? 'select':'input')
        if (f.choices.length){
          for(const v of f.choices) input.add(new Option(({low:'低',medium:'中',high:'高'})[v] || v,v))
        } else {
          input.type='number'
          input.min=f.min
          input.max=f.max
          input.step=f.step
        }
        input.dataset.field=f.key
        input.required=true
        input.value=reset ? f.default : current.params?.[model.id]?.[f.key] ?? f.default
        label.append(input)
        fields.append(label)
      }
    }
    function buttons(){
      const locked=busy || !!data.job || data.assistant_active===true
      const needsLogin=!current.base && ['signed_out','expired'].includes(current.report.state)
      const configured=!!current.params?.[choice.value] && (!current.base || current.has_key)
      for(const control of dialog.querySelectorAll('nav button,form button,form input,form select'))control.disabled=locked
      el('copy').disabled=false
      el('cancel').hidden=!data.job || data.job.operation==='disconnect'
      el('cancel').disabled=busy || !!data.job?.cancelling
      el('test').disabled=locked || !current.available || needsLogin || !configured || dirty()
      el('test').hidden=!!data.job
      el('save').hidden=!!data.job
      el('save').disabled=locked || !current.available || (current.base && !current.has_key && !key.value.trim())
      for (const name of ['login','logout','refresh']) el(name).disabled=locked || !current.available
      el('login').disabled ||= dirty()
      el('refresh').disabled ||= dirty()
      el('remove').disabled ||= dirty()
      el('logout').disabled ||= dirty()
      el('note').textContent=data.assistant_active?'助理运行中':data.job?'处理中':!current.available?'客户端不可用':needsLogin?'未授权':''
    }
    function render(){
      const selected=data.providers.find(p=>p.id===data.selected)
      el('current').textContent=selected?'当前选用 · '+selected.name+' / '+(selected.model==='default'?'客户端默认':selected.model):'未选用模型'
      nav.replaceChildren()
      for (const p of data.providers){
        if (p===data.providers[0])nav.append(node('h3','部署机 Agent'))
        if (p===data.providers.find(item=>item.base))nav.append(node('h3','API 厂商'))
        const button=node('button')
        button.type='button'
        button.setAttribute('aria-pressed',String(p===current))
        const dot=node('span',p===selected?'✓':'','m-dot')
        dot.setAttribute('aria-hidden','true')
        button.append(node('span',p.name,'m-label'),dot)
        button.toggleAttribute('data-selected',p===selected)
        button.toggleAttribute('data-ok',['connected','authorized'].includes(p.report.state))
        button.toggleAttribute('data-saved',p.has_key)
        button.title=p.name+' · '+(labels[p.report.state]||'待检查')
        button.onclick=async()=>{
          if(p.id===current.id)return
          if(key.value&&!confirm('切换后会清空未提交的密钥，继续吗？'))return
          const updating=saveParameters()
          if(updating){
            await updating
            if(!dialog.open||el('error').textContent)return
          }
          current=data.providers.find(item=>item.id===p.id)
          render()
          nav.querySelector('[aria-pressed=true]').focus({preventScroll:true})
        }
        nav.append(button)
      }
      const apiMode=!!current.base
      el('cli').hidden=apiMode
      el('api').hidden=!apiMode
      el('provider').textContent=current.name
      el('endpoint').textContent=current.base || ''
      key.value=''
      key.required=apiMode&&!current.has_key
      key.placeholder=current.has_key?'已保存，留空沿用原密钥':'输入此厂商的 API Key'
      el('remove').hidden=!current.has_key
      el('logout').hidden=['unknown','signed_out','unavailable'].includes(current.report.state)
      el('login').textContent=['connected','authorized'].includes(current.report.state)?'重新授权':'设备码授权'
      choice.replaceChildren()
      for (const m of current.models) choice.add(new Option(m.id==='default'?'客户端默认模型':m.id,m.id))
      choice.value=current.model
      buildFields()
      el('error').textContent=''
      hideDevice()
      const report=current.report, status=el('provider-state')
      status.textContent=data.job ? (data.job.cancelling?'取消中':pending[data.job.operation]) : labels[report.state]||'待检查'
      status.classList.toggle('good',!data.job&&['authorized','connected'].includes(report.state))
      status.toggleAttribute('data-failed',!data.job&&['expired','timeout','unavailable','limited','invalid','denied','rejected'].includes(report.state))
      el('report').textContent=data.job?.cancelling ? '操作正在取消，迟到的结果不会被采用。' : data.job ? ({
        login:ticket?'正在向官方客户端申请设备码。':'请回到发起授权的页面，或取消后重新申请设备码。',
        test:'正在用一条模拟进场和一条模拟聊天验证模型。',refresh:'正在检查部署机上的授权。',disconnect:'正在断开客户端授权。'
      })[data.job.operation] : ['unknown','configured','unconfigured','authorized','connected'].includes(report.state)?'':report.message
      const details=[]
      if(!data.job&&report.state==='connected'){
        if(report.actual)details.push('返回模型 '+report.actual)
        details.push('模拟会话第 '+current.test_turns+' 轮')
        if(current.test_turns>1)details.push(report.resumed?'已续接':'已用摘要续接')
        details.push(report.actions.length ? report.actions.map(a=>actionText[a]).join('、'):'保持沉默')
      }
      el('detail').textContent=details.join(' · ')
      q('.m-scroll').scrollTop=0
      buttons()
    }

    function schedule(){
      clearTimeout(poll)
      if(data?.job && dialog.open) poll=setTimeout(check,1000)
    }
    function apply(snapshot, preferred){
      if(!snapshot.job || snapshot.job.id!==ticket?.job || snapshot.job.cancelling)ticket=null
      if(snapshot.ticket && snapshot.job?.operation==='login') {
        ticket={job:snapshot.job.id,value:snapshot.ticket}
        delete snapshot.ticket
      }
      const refresh=!data||data.revision!==snapshot.revision||!!data.job!==!!snapshot.job
      data=snapshot
      if(refresh)root.dispatchEvent(new Event('model-state-changed'))
      const which=data.job?.provider || preferred || data.selected
      current=data.providers.find(p=>p.id===which) || data.providers[0]
      q('.m-retry').hidden=true
      layout.hidden=false
      render()
      schedule()
    }
    async function check(){
      const token=cycle
      const job=data.job
      if(!job||!dialog.open||busy)return
      try{
        const next=await api()
        if(token!==cycle || busy)return
        if(next.job?.id!==job.id || next.job?.cancelling!==job.cancelling){
          apply(next,current.id)
          return
        }
        el('error').textContent=''
        if(next.job.has_code && ticket?.job===job.id && device.hidden){
          const response=await api('/device',{job:job.id,ticket:ticket.value})
          if(token!==cycle || busy || !response.device)return
          q('output').textContent=response.device.code
          q('.m-device a').href=response.device.url
          el('report').textContent='等待官方授权结果。设备码失效后请重新申请。'
          device.hidden=false
        }
      }catch{
        if(token===cycle&&!busy) el('error').textContent='正在重新同步连接状态。'
      }finally{if(token===cycle&&!busy)schedule()}
    }
    async function load(){
      const token=++cycle
      layout.hidden=true
      q('.m-retry').hidden=false
      q('.m-retry button').hidden=true
      q('.m-retry span').textContent='正在加载连接配置…'
      try{
        const snapshot=await api()
        if(token!==cycle)return
        apply(snapshot)
        nav.querySelector('[aria-pressed=true]').scrollIntoView({block:'nearest',inline:'nearest'})
      } catch(error) {
        if(token!==cycle)return
        q('.m-retry span').textContent=error.message
        q('.m-retry button').hidden=false
      }
    }
    async function send(path,body){
      if(busy)return
      clearTimeout(poll)
      const token=++cycle
      const provider=current.id
      busy=true
      el('error').textContent=''
      buttons()
      try{
        const snapshot=await api(path,body)
        if(token!==cycle)return
        apply(snapshot,provider)
      }catch(error){
        if(token!==cycle)return
        el('error').textContent=error.message
        el('error').scrollIntoView({block:'nearest'})
      }finally{
        if(token===cycle){busy=false;buttons();schedule()}
      }
    }
    function action(operation){
      const label=current.name
      if(operation==='test'&&!confirm('使用 '+label+' 发送一条模拟进场和一条模拟聊天，可能消耗额度。不会发送直播记录或播报。继续吗？'))return
      if(operation==='disconnect'&&!confirm((current.base?'移除 '+label+' 的 API Key':'退出 Live Helper 的 '+label+' 授权')+' 并清除本地测试会话引用？'))return
      if(operation==='login'&&current.test_turns&&!confirm('重新授权会清除原账户的测试会话引用，继续吗？'))return
      send('/action',{operation,provider:current.id,model:choice.value,revision:data.revision})
    }
    form.onsubmit=event=>{
      event.preventDefault()
      if (busy || data.job || el('save').disabled)return
      clearTimeout(parameterTimer)
      const payload={provider:current.id,model:choice.value,params:extract(),revision:data.revision}
      if (current.base && key.value.trim()){
        if (!window.isSecureContext && !confirm('当前连接未使用 HTTPS，密钥可能被网络中的其他设备读取。确认这是可信局域网并继续吗？'))return
        payload.key=key.value.trim()
        key.value=''
      }
      send('/configure',payload)
    }
    key.oninput=buttons
    fields.oninput=queueParameters
    choice.onchange=async()=>{
      const next=choice.value, previous=fields.dataset.model, token=cycle
      // A quick switch can beat the debounce. Save the old controls with
      // the old model's schema before replacing them.
      choice.value=previous
      if(pick().fields.length){
        const updating=saveParameters()
        if(updating){
          await updating
          if(token!==cycle||el('error').textContent)return
        }
      }
      choice.value=next
      buildFields()
      queueParameters()
    }
    el('defaults').onclick=()=>{buildFields(true);queueParameters()}
    el('login').onclick=()=>action('login')
    el('refresh').onclick=()=>action('refresh')
    el('test').onclick=()=>action('test')
    el('logout').onclick=el('remove').onclick=()=>action('disconnect')
    el('cancel').onclick=()=>send('/cancel',{job:data.job.id})
    el('copy').onclick=async()=>{
      try{
        await navigator.clipboard.writeText(q('output').textContent)
        el('copy').textContent='已复制'
      }catch{el('copy').textContent='请手动复制'}
    }
    q('.m-retry button').onclick=load
    el('close').onclick=async()=>{
      const updating=saveParameters()
      if(updating){
        await updating
        if(el('error').textContent&&dirty())return
      }
      dialog.close()
    }
    dialog.addEventListener('cancel',()=>saveParameters())
    window.addEventListener('pagehide',()=>{if(dialog.open)saveParameters()})
    dialog.onclose=close
    return ()=>{dialog.showModal();load()}
  }
  let open
  window.liveAssistantRequest = (path,body)=>api('/assistant'+path,body)
  window.openModelPanel = root => {
    if(!open)open=create(root)
    open()
  }
})()
