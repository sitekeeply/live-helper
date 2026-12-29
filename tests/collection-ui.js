// Loaded only in the isolated Chromium blank-page test, before static/live.js.
(() => {
  if (location.href !== 'about:blank') throw new Error('offline fixture only')
  const host = document.createElement('div')
  host.id = 'live'
  // The standalone tab uses the same bounded grid as the app below the nav.
  document.body.style.margin = '0'
  if (!document.getElementById('appHeader')) host.style.height = '620px'
  document.body.append(host)
  const view = selector => host.shadowRoot.querySelector(selector)
  const text = selector => view(selector).textContent
  const status = {
    room_id:'1', viewer_count:23456, run_id:'test', stopped_at:null, browser:true, phase:'waiting',
    last_contact_at:1, event_count:0, events:[],
    page:{empty_polls:0, polls_with_body:0, candidate_rows:0, dom_changes:0, text_changes:0, visible_rows:0}
  }
  const message = '<img src=x>\n中文和表情 🎙️'
  const firstVisible = () => {
    const top = view('#events th').getBoundingClientRect().bottom
    return [...view('#eventRows').rows].find(row => row.getBoundingClientRect().bottom > top)
      ?.querySelector('.message')?.textContent
  }
  let anchor, initialHeight, initialBottom
  const table = () => view('#eventRows').querySelectorAll('.event')
  const fitsPanel = () => {
    const bounds = host.getBoundingClientRect()
    const log = view('.log').getBoundingClientRect()
    const preview = view('.preview').getBoundingClientRect()
    return host.scrollHeight === host.clientHeight && host.scrollWidth === host.clientWidth &&
      log.left === bounds.left && preview.right === bounds.right &&
      Math.max(log.bottom, preview.bottom) === bounds.bottom
  }
  const hasDiagnostics = () => !!view('#diagnostics,#browserStats,#received') ||
    /可测请求|累计候选|空响应|连接诊断/.test(host.shadowRoot.textContent)
  let poll, feedbackAnchor
  const prefs={revision:'p',default_role:{name:'小满',prompt:'你是主播的宠物搭档。'},settings:{room_id:'',voice_id:'',role:null,obs:false,tab:'all',feedback:{speak:true,bubble:true,animate:true,walk:true}}}
  const assistant={name:'Codex',model:'default',provider:'codex',revision:'first',ready:true,
    interval:12,max_events:24,rows:[],active:null,obs:{supported:true,status:'idle',encoding:false,connected:false}}
  const feedbackTop=()=>{
    const top=view('#feedbackTable th').getBoundingClientRect().bottom
    return [...view('#feedbackRows').rows].find(r=>r.getBoundingClientRect().bottom>top)?.dataset.order
  }
  // Wait for the mock response body, not just the fetch callback. The CDP
  // round trip may otherwise see the previous row on fast headless hosts.
  let reading=0
  const reply=body=>{
    const r=new Response(body)
    const read=r.json.bind(r)
    reading++
    r.json=async()=>{try{return await read()}finally{reading--}}
    return r
  }
  globalThis.snapshotRead=()=>reading===0
  globalThis.fetch = async (url,options) => {
    if(url==='/api/models/preferences'){
      if(options.body){
        const {revision,...patch}=JSON.parse(options.body)
        if(revision!==prefs.revision)throw new Error('stale preferences')
        Object.assign(prefs.settings,patch)
        prefs.revision+='a'
      }
      return reply(JSON.stringify(prefs))
    }
    if(url==='/api/models/assistant/start'){
      const body=JSON.parse(options.body)
      if(body.run_id!==status.run_id||!body.consent||'rounds' in body||'continuous' in body||
         body.obs&&body.voice_id!=='demo'||body.provider!=='codex'||body.events)throw new Error('bad subscription')
      if(!body.role?.startsWith('你叫小满。\n')||!body.role.includes('宠物搭档'))throw new Error('missing default role')
      assistant.active={id:'offline',run_id:status.run_id,timer_in_ms:2100,obs:!!body.obs,voice_id:body.voice_id,voice_version:0,feedback:body.feedback,feedback_version:0}
      assistant.rows=Array.from({length:60},(_,i)=>({order:100-i,at:100,type:'speak',text:'item-'+i}))
      assistant.rows[0]={type:'animate',action:'wave',order:100,at:109.5,name:'小满'}
      assistant.rows[1].text='欢迎小安！'
      assistant.rows[2]={type:'bubble',text:'<img src=x>',order:98,at:100}
      return reply(JSON.stringify(assistant))
    }
    if(url==='/api/models/assistant/voice'){
      const body=JSON.parse(options.body)
      if(body.id!==assistant.active.id||body.version!==assistant.active.voice_version||
         body.voice_id!=='second')throw new Error('invalid voice change')
      assistant.active.voice_id=body.voice_id
      assistant.active.voice_version++
      Object.assign(assistant.active,{pending:true,timer_turn:false})
      return reply(JSON.stringify(assistant))
    }
    if(url==='/api/models/assistant/feedback'){
      const body=JSON.parse(options.body)
      if(body.id!==assistant.active.id||body.version!==assistant.active.feedback_version)throw new Error('stale settings')
      assistant.active.feedback=body.feedback
      assistant.active.feedback_version++
      Object.assign(assistant.active,{pending:true,timer_turn:true})
      return reply(JSON.stringify(assistant))
    }
    if(url==='/api/models/assistant/stop'){
      if(JSON.parse(options.body).id!=='offline')throw new Error('not this task')
      assistant.active=null
      return reply(JSON.stringify(assistant))
    }
    if(url==='/api/models/assistant')return reply(JSON.stringify(assistant))
    if (url === '/api/models') return reply(JSON.stringify({providers:[{
      id:'codex', name:'Codex', base:null, available:false, model:'default', report:{state:'unknown'},
      models:[{id:'default', fields:[]}]
    }]}))
    if (url === '/api/collection/room') return reply('null')
    if (url !== '/api/collection/status') throw new Error('unexpected request')
    return reply(JSON.stringify(status))
  }
  // Only the collection timer drives this fixture, not the independent
  // assistant or OBS panel timers.
  globalThis.setTimeout = (callback,delay) => { if(delay===900||delay===4000)poll=callback }
  // The integration test supplies a serialized Rust Run from the offline DOM.
  globalThis.useSnapshot = snapshot => Object.assign(status, snapshot)
  globalThis.displayedRows = () => [...view('#eventRows').querySelectorAll('.event')].map(row =>
    [row.querySelector('b').textContent, row.querySelector('.message').textContent])
  globalThis.guestStopped = () => Object.assign(status, {
    stopped_at:41000, stop_reason:'login_required', phase:'stopped',
    last_contact_at:40000, last_received_at:30000, gap_since:40000, event_count:1, events:[]
  })
  globalThis.verifyGuestStop = () =>
    view('#room').value === status.room_id && text('#live') === '需要登录' &&
    text('#liveStatus') === '采集已停止' && view('#toggle').disabled && !view('#check').disabled &&
    view('#live').title.includes('最近收到互动') && view('#live').title.includes('可能缺失') &&
    text('#events').includes('登录') && !view('.event') && !hasDiagnostics()
  globalThis.editStoppedRoom = () => {
    const input = view('#room')
    input.value = ''
    input.dispatchEvent(new Event('input'))
    poll()
  }
  globalThis.editedRoomPreserved = () => !view('#room').value && !view('#live').title.includes('要求登录')
  globalThis.verifyStep = step => {
    if (step === 'waiting') {
      if (!fitsPanel() || !text('#events').includes('等待') || hasDiagnostics()) return false
      if (text('#events thead') !== '时间类型昵称互动内容') return false
      const headers = view('#events thead tr').cells
      if (headers[3].offsetWidth <= headers[2].offsetWidth) return false
      if (text('.filters') !== '全部进场聊天礼物助理') return false
      const buttons = [...view('.toolbar').querySelectorAll('button')]
      if (buttons.map(b => b.textContent).join('|') !== '房间设置|模型接入|OBS|停止采集') return false
      if (buttons.some(b => b.offsetTop !== buttons[0].offsetTop)) return false
      if (view('.sourceHint,#problem,.controls #room') || !buttons[1].hasAttribute('data-online') || buttons[2].hasAttribute('data-online'))return false
      if (text('#live')!=='直播中'||text('#viewerCount')!=='23,456 人在线')return false
      buttons[0].click()
      if(!view('#roomDialog').open||!view('#roomDialog #room').disabled)return false
      view('#roomDialog').close()
      assistant.obs={supported:true,status:'running',encoding:true,connected:false}
      buttons[1].click()
      if (!view('#modelPanel')?.open || text('#modelHeading') !== '模型接入') return false
      view('#modelPanel .m-close').click()
      buttons[2].click()
      if (!view('#panel').open || !text('#heading').startsWith('OBS')) return false
      view('#close').click()
      initialHeight = view('#events').clientHeight
      initialBottom = view('.log').getBoundingClientRect().bottom
      status.phase = 'empty_responses'
      status.page.empty_polls = 35
    } else if (step === 'empty') {
      if(!view('[data-open=obs]').hasAttribute('data-online'))return false
      if (hasDiagnostics() || !text('#events').includes('等待') || view('.event')) return false
      status.phase = 'unrecognized'
      Object.assign(status.page, {dom_changes:5, text_changes:3, visible_rows:1})
    } else if (step === 'changes') {
      if (hasDiagnostics() || view('.event') || view('#live').title.includes('变化')) return false
      status.phase = 'receiving'
      status.event_count = 2
      status.last_received_at = 3
    } else if (step === 'countOnly') {
      if (!text('#events').includes('同步') || view('.event')) return false
      status.events = [
        {kind:'join', nickname:'A', received_at:2, text:null},
        {kind:'chat', nickname:'B', received_at:3, text:null}
      ]
    } else if (step === 'pendingBody') {
      if (text('.message') !== '未收到发言正文') return false
      // Neither total, timestamps nor number of rows change when the text arrives.
      status.events[1].text = message
    } else if (step === 'messages') {
      if (text('.message') !== message || view('.message img') || text('.event b') !== 'B') return false
      if (table().length !== 2 || view('.event').cells.length !== 4 || !view('.message').getClientRects().length) return false
      view('.filters button:nth-child(2)').click()
      if (text('.message') !== '进入了直播间' || table().length !== 1) return false
      view('.filters button:nth-child(3)').click()
      if (text('.message') !== message || table().length !== 1) return false
      view('.filters button:first-child').click()
      status.event_count = 53
      status.events.push(...Array.from({length:51},(_,i)=>({
        kind:'gift', nickname:'G'+i, received_at:i+5, text:'送出了小心心 ×'+(i+1)
      })))
      status.events[52].icons=[{start:0,length:2,webp:'https://invalid.example/should-not-load'}]
    } else if (step === 'giftTab') {
      if(table().length!==50 || text('.message')!=='送出了小心心 ×51' || view('.message img'))return false
      view('#giftTab').click()
      if(table().length!==50 || text('.tag')!=='礼物' || text('.event b')!=='G50' || displayedRows()[49][0]!=='G1')return false
      view('.filters button:nth-child(3)').click()
      if (text('.message')!==message || table().length!==1) return false
      view('.filters button:first-child').click()
      status.event_count = 50
      status.events = Array.from({length:50}, (_,i) => ({
        kind:i%2?'chat':'join', nickname:'N'+i, received_at:i+10, text:String(i)
      }))
    } else if (step === 'filters') {
      if (table().length !== 50 || text('.message') !== '49' || view('#events').scrollTop !== 0) return false
      status.event_count = 100
      // Even when the combined window is all chat, keep 50 recent arrivals.
      status.events = Array.from({length:100}, (_,i) => ({
        kind:i<50?'join':'chat', nickname:'N'+i, received_at:i+10, text:String(i)
      }))
    } else if (step === 'assistantTab') {
      view('#assistantTab').click()
      if(!view('#interactionTable').hidden || view('#feedbackTable').hidden || view('#feedbackRows .feedback'))return false
    } else if (step === 'assistantConsent') {
      view('#assistantToggle').click()
      if(!text('#assistantConsent').includes('无新消息时也会按间隔调用模型'))return false
      if(!view('#assistantConfirm').open || assistant.active||!view('#startChoices [name=speak]').disabled)return false
      view('#assistantDismiss').click()
      if(assistant.active)return false
      view('#assistantToggle').click()
      if(view('#assistantRounds,#assistantContinuous,#assistantInterval,#assistantOutput'))return false
      if(!view('.preview #assistantToggle')||view('#assistantToggle').getBoundingClientRect().top<view('#assistantVoice').getBoundingClientRect().bottom)return false
      view('#assistantConsent button[type=submit]').click()
    } else if (step === 'assistantResponses') {
      const rows=view('#feedbackRows').rows
      if(!fitsPanel()||rows.length!==50 || text('#assistantToggle')!=='停止助理')return false
      if(!text('#assistantLabel').includes('下次思考 3 秒'))return false
      if(rows[0].cells[1].textContent!=='动作'||rows[0].cells[3].textContent!=='挥手'||rows[1].cells[1].textContent!=='语音'||rows[1].cells[3].textContent!=='欢迎小安！')return false
      if(rows[2].cells.length!==4||rows[2].cells[1].textContent!=='气泡'||rows[2].cells[2].textContent!=='小满助理'||
         rows[2].cells[3].textContent!=='<img src=x>'||view('#feedbackRows img'))return false
      view('#events').scrollTop=500
      feedbackAnchor=feedbackTop()
      if(!feedbackAnchor||feedbackAnchor==='100'||!view('#liveChoices [name=speak]').disabled)return false
      if(!view('#liveChoices [name=walk]').checked)return false
      view('#liveChoices [name=walk]').click()
      assistant.rows.unshift({order:101,at:101,type:'animate',action:'happy'})
    } else if (step === 'assistantAnchor') {
      if(!text('#assistantLabel').includes('定时思考中'))return false
      if(assistant.active.feedback.walk||!assistant.active.feedback.animate||assistant.active.feedback_version!==1)return false
      if(feedbackTop()!==feedbackAnchor || text('#feedbackRows .message')!=='开心')return false
      view('#expandEvents').click()
      if(!view('#eventDialog').open||feedbackTop()!==feedbackAnchor)return false
      view('#expandEvents').click()
      if(view('#eventDialog').open||feedbackTop()!==feedbackAnchor)return false
      view('#assistantToggle').click()
    } else if (step === 'continuousStart') {
      if(assistant.active)return false
      host.setVoices([{id:'demo',name:'模拟音色'},{id:'second',name:'第二音色'}])
      view('#assistantVoice').value='demo'
      view('[data-open=obs]').click()
      if(!view('#panel').open||!view('#obsUrl').readOnly||!view('#obsUrl').value.endsWith('/stream.m3u8'))return false
      view('#close').click()
      view('#assistantToggle').click()
      if(view('#assistantRounds,#assistantContinuous')||view('#assistantObs').checked)return false
      view('#assistantObs').click()
      if(!view('#startChoices [name=speak]').checked)return false
      view('#startChoices [name=bubble]').click()
      view('#startChoices [name=animate]').click()
      if(!view('#startChoices [name=speak]').checked||!view('#startChoices [name=walk]').checked||view('#startChoices [name=animate]').checked)return false
      view('#assistantConsent button[type=submit]').click()
    } else if (step === 'changeVoice') {
      if(!assistant.active?.obs||view('#assistantVoice').disabled)return false
      view('#assistantVoice').value='second'
      view('#assistantVoice').dispatchEvent(new Event('change'))
    } else if (step === 'continuousStop') {
      if(!text('#assistantLabel').includes('处理新互动'))return false
      if(assistant.active?.voice_id!=='second'||view('#assistantVoice').value!=='second')return false
      if(!assistant.active?.feedback.walk||!assistant.active.feedback.speak||assistant.active.feedback.bubble||assistant.active.feedback.animate||
          view('#liveChoices').hidden||view('#liveChoices [name=bubble]').checked||!view('#liveChoices [name=speak]').checked)return false
      if(!assistant.active?.obs||view('#assistantVoice').disabled||
         text('#assistantLabel').includes('剩余')||text('#assistantLabel').includes('null'))return false
      view('#assistantToggle').click()
    } else if (step === 'assistantReturn') {
      if(assistant.active||view('#feedbackRows').rows.length!==50)return false
      view('.filters button:first-child').click()
      if(view('#interactionTable').hidden||!view('#feedbackTable').hidden)return false
    } else if (step === 'reading') {
      const rows = displayedRows()
      const box = view('#events')
      if(rows.length!==50||rows[0][0]!=='小满助理'||rows[0][1]!=='挥手'||!view('#eventRows .feedback'))return false
      if (!fitsPanel() || box.clientHeight !== initialHeight || box.scrollHeight <= box.clientHeight ||
          view('.log').getBoundingClientRect().bottom !== initialBottom) return false
      view('.filters button:nth-child(2)').click()
      if(table().length!==50||text('.event b')!=='N49'||table()[49].cells[2].textContent!=='N0')return false
      view('.filters button:nth-child(3)').click()
      if (table().length !== 50 || text('.message') !== '99') return false
      box.scrollTop = 800
      anchor = firstVisible()
      if (!anchor || anchor === '99') return false
      status.events.splice(50,1)
      status.events.push({kind:'chat', nickname:'N', received_at:110, text:'100'})
      status.event_count++
    } else if (step === 'newRow') {
      if (firstVisible() !== anchor || text('.message') !== '100' || table().length !== 50) return false
      if (displayedRows()[49][1] !== '51') return false
      view('#expandEvents').click()
      if (!view('#eventDialog').open || firstVisible() !== anchor || table().length !== 50) return false
      view('#expandEvents').click()
      if (view('#eventDialog').open || firstVisible() !== anchor) return false
      status.stopped_at = 111
      status.stop_reason = 'manual'
      status.phase = 'stopped'
      status.events = []
    } else if (step === 'stopped') {
      if (view('.event') || hasDiagnostics() || !text('#events').includes('清空') ||
          text('#events').includes(message)) return false
      status.run_id = 'next'
      guestStopped()
    } else if (step === 'guestStop') {
      return verifyGuestStop()
    }
    poll()
    return true
  }
  return true
})()
