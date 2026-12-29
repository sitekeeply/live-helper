// Run inside a disposable about:blank context with no accounts or live data.
;(() => {
  if (location.href !== 'about:blank') throw new Error('Offline only')
  const host=document.createElement('div')
  host.id='live'
  host.style.height='620px'
  document.body.append(host)
  const q=s=>host.shadowRoot.querySelector(s)
  const click=s=>q(s).click()
  const enter=(s,value)=>{
    q(s).value=value
    q(s).dispatchEvent(new Event('input'))
  }
  const check=(ok,label)=>{if(!ok)throw new Error(label)}
  const wait=(ms=35)=>new Promise(resolve=>setTimeout(resolve,ms))
  const prefs={revision:'p',default_role:{name:'小满',prompt:'你是主播的宠物搭档。\n用短句回应。'},settings:{room_id:'',voice_id:'',role:null,obs:false,tab:'all',feedback:{walk:true,speak:true,bubble:true,animate:true},feedback_weights:{walk:50,animate:30,speak:10,bubble:10}}}
  const live={canvas:{walk_area:{width:1920,height:1080}},revision:'first',provider:'codex',name:'Codex',model:'default',rows:[],active:null,gap_ms:3000}
  const pet={revision:'1',selected:'builtin',pets:[{id:'builtin',name:'耳机猫'}],
    timing:{interval:12,gap_ms:3000},manifest:{name:'耳机猫',columns:6,rows:1,anchor:[50,100],bubble:[50,8],actions:[
      {id:'idle',label:'待机',frames:[0],frame_ms:2000},
      {id:'wave',label:'挥手',frames:[1],frame_ms:1500}
    ]}}
  pet.canvas_default={width:1920,height:1080,x:1584,y:744,size:288,color:'green',fps:15}
  pet.fps_options=[5,10,12,15,20,24,25,30]
  pet.canvas={...pet.canvas_default}
  pet.stream_id='landscape'
  pet.portrait_default={...pet.canvas,width:1080,height:1920,x:744,y:1584}
  pet.portrait={canvas:{...pet.portrait_default},captions:[],stream_id:'portrait',stream_enabled:false}
  // Keep media local to this blank test page. Actual HLS is tested with
  // Chromium and the isolated loopback service.
  Object.defineProperty(HTMLMediaElement.prototype,'src',{set(url){this.dataset.source=url}})
  HTMLMediaElement.prototype.canPlayType=()=> 'probably'
  HTMLMediaElement.prototype.play=async function(){this.dispatchEvent(new Event('playing'))}
  let writes=0,played=[]
  let frameRequest
  const changePet=id=>{
    const select=q('#petSelect')
    select.value=id
    select.dispatchEvent(new Event('change'))
  }
  globalThis.fetch=async (url,options)=>{
    const response=x=>new Response(JSON.stringify(x))
    if(url==='/api/models/preferences'){
      if(options.body){
        const {revision,...patch}=JSON.parse(options.body)
        if(revision!==prefs.revision)throw new Error('stale preferences')
        Object.assign(prefs.settings,patch)
        prefs.revision+='a'
      }
      return response(prefs)
    }
    if(url==='/api/collection/status')return response(null)
    if(url==='/api/models/pets')return response(pet)
    if(url.startsWith('/api/models/pets/strips/'+pet.selected+'/'))return frameRequest(options.signal,Number(url.split('/').pop()))
    check(options.headers['X-Live-Helper']==='models'&&options.method==='POST','missing write header')
    const cmd=JSON.parse(options.body)
    check(cmd.revision===pet.revision,'stale revision')
    if(url==='/api/models/pets/play'){
      check(cmd.id===pet.selected&&(pet.stream_enabled||pet.portrait.stream_enabled),'play while off or stale')
      played.push(cmd.action)
      return response({action:cmd.action,duration_ms:1600})
    }
    const view=cmd.view==='portrait'?pet.portrait:pet
    if(url==='/api/models/pets/timing')pet.timing={interval:cmd.interval,gap_ms:cmd.gap_ms}
    else if(url==='/api/models/pets/canvas')Object.assign(view,{canvas:cmd.canvas,captions:cmd.captions,stream_id:cmd.stream_id})
    else if(url==='/api/models/pets/stream')view.stream_enabled=cmd.enabled
    else if(url==='/api/models/pets/actions')pet.manifest.actions=cmd.actions
    else if(url==='/api/models/pets/select')pet.selected=cmd.id
    else throw new Error('unexpected network request')
    writes++
    pet.revision=String(writes+1)
    return response(pet)
  }
  let line=null
  const sent=[]
  globalThis.liveAssistantRequest=async(path,body)=>{
    if(path==='/speak'){
      sent.push(body)
      line={id:'line-'+sent.length,state:'queued'}
      return {id:line.id}
    }
    if(path==='/speak/stop'){
      check(body.id===line.id,'cancel only the current line')
      line.state='cancelled'
      return {manual_speech:line}
    }
    const output=data=>{
      const on=!!data.stream_enabled,id=data.stream_id==='landscape'?'':'streamid='+data.stream_id
      return {stream_id:data.stream_id,enabled:on,encoding:on,connected:on,hls_connected:false,status:on?'running':'off',
        url:'/stream.m3u8'+(id?'?'+id:''),
        srt:{url:'srt://192.168.1.30:7860?mode=caller&latency=200000'+(id?'&'+id:''),
          connected:on,status:on?'connected':'off'}}
    }
    const landscape=output(pet),portrait=output(pet.portrait)
    return structuredClone({...live,portrait_canvas:pet.portrait.canvas,pet_revision:pet.revision,
      obs:{...(landscape.enabled?landscape:portrait),landscape,portrait,manual_speech:line,supported:true}})
  }
  const show=async item=>{
    if(item){
      live.rows.unshift({pet_id:'builtin',at:100,order:live.rows.length+1,...item})
      live.active={id:'mock',display:{order:live.rows.length,elapsed_ms:0},remaining:3}
    } else live.active=null
    if(q('#assistantTab').getAttribute('aria-pressed')==='true')click('.filters button')
    click('#assistantTab')
    await wait()
  }
  globalThis.petCheck='running'
  globalThis.checkPets=async()=>{
    await wait()
    const v=q('#streamVideo')
    check(q('#petSelect').value==='builtin'&&v.muted&&!v.controls&&!q('#streamOpen').hidden&&!v.dataset.source,'initial state')
    check(q('#streamPreview').offsetHeight<=222&&!q('.preview #petFigure'),'small stream preview')
    const tall=q('#portraitVideo')
    check(tall.muted&&!q('#portraitOpen').hidden&&
      q('#portraitPreview').getBoundingClientRect().top>=q('#streamPreview').getBoundingClientRect().bottom,'stacked portrait preview')
    check(q('.actions button').disabled&&q('#expand').hidden,'off state')
    check(q('#roomSettings').nextElementSibling.dataset.open==='model'&&!q('.controls #room'),'room button order')
    enter('#petSpeechText','模拟发言')
    check(q('#petSpeak').disabled&&q('#petSpeechStatus').textContent.includes('OBS'),'speech blocked with stream off')
    click('#roomSettings')
    check(q('#roomDialog').open&&q('#roomDialog #room')&&q('#toggle').disabled,'room dialog')
    click('#roomDone')
    await wait()
    click('[data-open=role]')
    const initial=q('#fields textarea').value
    check(q('#nameText').textContent==='小满'&&q('#fields input').value==='小满'&&initial.includes('宠物搭档')&&initial.split('\n').length>1,'default role')
    enter('#fields input','   ')
    check(!q('#settings').checkValidity(),'blank role rejected')
    enter('#fields input','一团')
    enter('#fields textarea','先听大家聊天。')
    click('#apply')
    await wait()
    check(q('#nameText').textContent==='一团'&&prefs.settings.role.name==='一团','persist edited role')
    click('[data-open=role]')
    click('#roleDefault')
    check(q('#fields input').value==='小满'&&q('#fields textarea').value===initial,'restore preset')
    click('#close')
    click('[data-open=role]')
    check(q('#fields input').value==='小满'&&q('#fields textarea').value===initial,'reset updates preference')
    click('#roleDefault')
    click('#apply')
    await wait()
    check(q('#nameText').textContent==='小满'&&prefs.settings.role.name==='小满'&&writes===0,'restore role')
    click('#petMake')
    await wait()
    check(q('#petMaker').open&&q('#petPrompt').scrollTop<2,'prompt opens at start')
    const text=q('#petPrompt').value
    const example=JSON.parse(text.slice(text.indexOf('{'),text.lastIndexOf('}')+1))
    check(example.actions.some(a=>a.id==='idle')&&text.includes('sprites.png'),'example manifest')
    check(example.actions.some(a=>a.id==='walk'&&a.frames.length>1)&&example.actions.every(a=>a.frames.every(f=>f<example.rows*example.columns)),'walk in prompt')
    enter('#petPrompt','本页草稿')
    await wait(470)
    q('#petMaker').close()
    click('#petMake')
    check(q('#petPrompt').value==='本页草稿'&&prefs.settings.pet_prompt==='本页草稿'&&writes===0,'stored draft')
    click('#petPromptReset')
    check(q('#petPrompt').value===text,'reset prompt')
    q('#petMaker').close()
    click('#petRate')
    check(q('#speechMotion').value==='auto'&&!q('#speechMotion').disabled,'old settings default to assistant')
    for(const mode of ['repeat','sequence']){
      q('#speechMotion').value=mode
      q('#speechMotion').dispatchEvent(new Event('change'))
      await wait()
      check(prefs.settings.speech_motion===mode,'save speech motion mode')
    }
    const values=()=>[...host.shadowRoot.querySelectorAll('#feedbackWeights output')].map(o=>o.textContent).join(',')
    const sliders=[...host.shadowRoot.querySelectorAll('#feedbackWeights input[type=range]')]
    check(sliders.length===4&&sliders.every(s=>s.min==='0'&&s.max==='100'&&s.step==='1'),'weight sliders')
    check(values()==='50,30,10,10'&&!q('#feedbackWeights').textContent.includes('%'),'raw values only')
    check(sliders[0].getAttribute('aria-label')==='行走几率'&&sliders[0].getAttribute('aria-valuetext')==='50%'&&
      sliders.slice(1).every(s=>s.getAttribute('aria-label').endsWith('权重')),'independent walk and relative primary weights')
    click('#feedbackWeights [name=walk]')
    check(q('#weight-walk').hasAttribute('data-off')&&values()==='50,30,10,10','retain disabled raw weight')
    click('#feedbackWeights [name=bubble]')
    click('#feedbackWeights [name=walk]')
    enter('#weight-walk',0)
    check(q('#petTimingForm').checkValidity()&&values()==='0,30,10,10','zero accepted')
    enter('#weight-walk',100)
    check(values()==='100,30,10,10'&&sliders[0].getAttribute('aria-valuetext')==='100%','maximum walk chance')
    enter('#weight-walk',90)
    check(values()==='90,30,10,10','edited weight')
    enter('#petGap',0)
    check(!q('#petTimingForm').checkValidity(),'bad gap rejected')
    enter('#petInterval',6)
    enter('#petGap',1.5)
    click('#petTimingSave')
    await wait()
    check(pet.timing.interval===6&&pet.timing.gap_ms===1500,'timing saved')
    check(prefs.settings.feedback_weights.walk===90&&!prefs.settings.feedback.bubble&&prefs.settings.feedback.walk,'saved weights and flags')
    click('#petRate')
    check(values()==='90,30,10,10'&&q('#weight-walk').value==='90'&&q('#speechMotion').value==='sequence','reopened values')
    q('#petTiming').close()
    click('#petEdit')
    click('#petAdd')
    enter('#petId','cheer')
    enter('#petLabel','加油')
    enter('#petFrames','6')
    click('#petEditSave')
    check(q('#petEditError').textContent&&writes===1,'out-of-range frame')
    enter('#petFrames','3,5,4')
    enter('#petFrameMs',400)
    click('#petTry')
    check(q('.stage').dataset.frame==='3','preview draft')
    click('#petEditSave')
    for(let i=0;i<20&&q('#petEditor').open;i++)await wait(20)
    check(writes===2&&!q('#petEditor').open,'saved action request')
    check(q('#streamVideo')===v&&q('#petEditor #petFigure')&&!played.length,'editor remains local')
    check(q('.actions [data-action="cheer"]'),'new action in sidebar')
    await show({type:'animate',action:'cheer',label:'加油'})
    check(!q('.preview #petFigure')&&!v.dataset.source,'assistant cannot turn on OBS')
    check(q('#petEdit').disabled&&!q('#petRate').disabled&&!q('#petSelect').disabled&&!q('#petImport').disabled,'active edits')
    check(q('#feedbackRows').textContent.includes('加油'),'action label')
    await show({type:'speak',text:'欢迎！',motions:[{id:'wave'},{id:'happy'}],label:'挥手 → 开心'})
    check(q('#feedbackRows').textContent.includes('挥手 → 开心 · 欢迎！'),'one row for the explicit sequence')
    await show({type:'bubble',text:'<img src=x>'})
    check(q('#feedbackRows').textContent.includes('<img src=x>')&&!q('#feedbackRows img'),'plain text feedback')
    await show({type:'bubble',text:'这是多行文字'.repeat(20)})
    await show(null)
    check(q('#streamVideo')===v&&!q('#petEdit').disabled&&!played.length,'stop keeps preview independent')
    check(q('#feedbackRows').rows.length===4,'stop keeps history')

    click('[data-open=obs]')
    await wait()
    check(q('#panel').open&&!q('#obsControls').disabled&&q('#obsUrl').value.endsWith('/stream.m3u8'),'OBS editor')
    check(q('#obsSrtUrl').readOnly&&q('#obsSrtUrl').value==='srt://192.168.1.30:7860?mode=caller&latency=200000'&&
      !q('#obsSrtAddress').hidden&&!q('#obsSrtCopy').disabled,'SRT uses the advertised LAN endpoint')
    check(q('#obsPetArt').shadowRoot.querySelector('svg')&&q('#obsWidth').value==='1920','builtin in editor')
    const change=(id,val)=>{q(id).value=val;q(id).dispatchEvent(new Event('change'))}
    change('#obsPreset','1080x1920')
    change('#obsColor','blue')
    check(!q('#obsEnabled').disabled&&!q('#obsEnabled').checked,'stream default off')
    click('#obsEnabled')
    await wait()
    check(pet.stream_enabled&&q('#obsEnabled').checked&&q('#panel').open&&pet.canvas.color==='green','power is separate from canvas')
    check(q('#obsColor').value==='blue'&&q('#obsWidth').value==='1080','unsaved canvas preserved')
    check(q('#obsFps').value==='15'&&q('#obsFps').options.length===8,'rate options')
    change('#obsFps','10')
    enter('#obsScale',320)
    click('#obsCenter')
    q('#obsPet').dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowLeft',shiftKey:true}))
    check(q('#obsX').value==='370'&&q('#obsY').value==='800'&&q('#obsSize').value==='320','center and nudge')
    click('#apply')
    await wait()
    check(!q('#panel').open&&pet.canvas.x===370&&pet.canvas.color==='blue'&&pet.canvas.height===1920&&pet.canvas.fps===10,'canvas saved')
    click('[data-open=obs]')
    await wait()
    check(q('#obsColor').value==='blue'&&q('#obsX').value==='370'&&q('#obsFps').value==='10','persistent position and rate')
    check(q('#obsEnabled').checked,'power persists')
    check(q('#obsSrtState').hasAttribute('data-online')&&q('#obsState').textContent.includes('未检测到播放器'),'SRT and HLS have independent reader indicators')
    check(v.dataset.source==='/stream.m3u8?preview=1'&&q('#streamOpen').hidden&&!q('.actions button').disabled,'player uses marked stream')
    check(!q('#streamSound').hidden&&!v.muted,'preview audio enabled')
    check(q('#petSpeak').disabled,'a saved voice is required')
    host.setVoices([{id:'demo',name:'模拟音色'}])
    change('#assistantVoice','demo')
    enter('#petSpeechText','文'.repeat(121))
    check(q('#petSpeak').disabled,'reject long messages')
    enter('#petSpeechText','  模拟发言  ')
    const submit=opts=>q('#petSpeechText').dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',...opts}))
    submit({isComposing:true})
    submit({repeat:true})
    await wait()
    check(!sent.length&&!q('#petSpeak').disabled,'ignore IME and auto-repeat')
    submit()
    click('#petSpeak')
    await wait()
    check(sent.length===1&&sent[0].text==='模拟发言'&&sent[0].voice_id==='demo','only one trimmed manual line')
    check(!q('#petSpeechText').value&&!q('#petSpeechStop').hidden&&q('#petSpeak').hidden,'waiting to speak')
    click('#petSpeechStop')
    await wait()
    check(q('#petSpeechText').value==='模拟发言'&&!q('#petSpeak').disabled,'restore after cancellation')
    click('#petSpeak')
    await wait()
    enter('#petSpeechText','新草稿')
    click('#petSpeechStop')
    await wait()
    check(q('#petSpeechText').value==='新草稿'&&sent.length===2&&!JSON.stringify(prefs).includes('模拟发言'),'keep newer draft private')
    click('#streamMute')
    await wait()
    check(v.muted&&prefs.settings.preview_muted,'mute preview only')
    enter('#streamVolume',43)
    await wait(245)
    check(!v.muted&&v.volume===.43&&prefs.settings.preview_volume===43,'stored volume')
    click('#obsModeWalk')
    click('#obsFreeWalk')
    check(q('#obsAllowWalk').checked&&q('#walkWidth').value==='1080','free walk enables whole canvas')
    click('#obsAllowWalk')
    check(!q('#obsFreeWalk').checked,'disabling movement clears roaming')
    click('#obsModeLayout')
    click('.actions [data-action="cheer"]')
    await wait()
    check(played.join(',')==='cheer','one manual pose sent to active stream')
    click('#expand')
    check(q('#streamPreview').classList.contains('expanded')&&!document.fullscreenElement&&q('#streamVideo')===v,'inline expansion')
    click('#expand')
    check(!q('#streamPreview').classList.contains('expanded')&&!q('.controls').inert,'inline collapse')
    click('#obsViews [data-view=portrait]')
    await wait()
    check(q('#obsWidth').value==='1080'&&q('#obsHeight').value==='1920'&&!q('#obsEnabled').checked,'separate portrait layout')
    enter('#obsStreamId','landscape')
    check(q('#obsError').textContent.includes('不能相同'),'no duplicate stream names')
    enter('#obsStreamId','phone')
    check(q('#obsSrtCopy').disabled&&q('#obsCopy').disabled&&!q('#obsSrtUrl').value,'old address unavailable during rename')
    change('#obsPreset','720x1280')
    change('#obsFps','12')
    click('#obsModeCaptions')
    click('#obsCaptionAdd')
    enter('#capText','模拟标题')
    click('#capVertical')
    check(q('#capTextAlign [data-align=left]').title.includes('靠上'),'vertical alignment controls')
    click('#obsViews [data-view=landscape]')
    await wait()
    check(pet.portrait.canvas.width===720&&pet.portrait.canvas.fps===12&&pet.canvas.fps===10&&
      q('#obsEnabled').checked,'switch flushes just the selected layout')
    click('#obsViews [data-view=portrait]')
    await wait()
    click('#obsModeCaptions')
    check(q('#capVertical').checked&&pet.portrait.captions[0].vertical,'column saved on portrait only')
    click('#capVertical')
    check(q('#capTextAlign [data-align=left]').title.includes('靠左'),'horizontal alignment restored')
    click('#obsModeLayout')
    check(q('#obsSrtUrl').value.endsWith('&streamid=phone')&&q('#obsUrl').value.endsWith('?streamid=phone'),'portrait links')
    click('#obsEnabled')
    await wait()
    check(tall.dataset.source==='/stream.m3u8?streamid=phone&preview=1'&&tall.muted&&!v.muted,'two streams, one monitor')
    click('#portraitMute')
    await wait()
    check(!tall.muted&&v.muted,'select portrait audio')
    click('#portraitExpand')
    check(q('#portraitPreview').classList.contains('expanded')&&q('#streamPreview').inert,'portrait expands inside page')
    click('#portraitExpand')
    click('#obsViews [data-view=landscape]')
    await wait()
    click('#obsEnabled')
    await wait()
    check(!pet.stream_enabled&&pet.portrait.stream_enabled&&!q('.actions button').disabled,'portrait alone receives actions')
    click('#obsViews [data-view=portrait]')
    await wait()
    click('#obsEnabled')
    await wait()
    click('#obsViews [data-view=landscape]')
    await wait()
    check(!pet.stream_enabled&&!q('#obsEnabled').checked,'power off')
    click('#obsReset')
    check(q('#obsWidth').value==='1920'&&q('#obsSize').value==='288'&&q('#obsFps').value==='15','reset')
    click('#close')
    await wait()
    check(pet.canvas.x===1584,'auto-save reset layout')

    // The first atlas stalls. Keep the selector usable and prove that
    // switching away cancels the old request without replacing the new pet.
    const atlas=document.createElement('canvas')
    atlas.width=96
    atlas.height=16
    atlas.getContext('2d').fillRect(3,3,10,10)
    const blob=await new Promise(resolve=>atlas.toBlob(resolve))
    let pending,late
    frameRequest=signal=>new Promise(resolve=>{pending=signal;late=resolve})
    pet.pets.push({id:'custom',name:'模拟宠物'})
    pet.selected='custom'
    pet.revision='custom'
    await show(null)
    check(!pending&&q('#petSelect').value==='custom','watching a stream must not download sprite sheets')
    click('#petEdit')
    await wait()
    check(pending&&!pending.aborted,'atlas started on edit')
    check(!q('#petSelect').disabled&&!q('#petRate').disabled&&!q('#petImport').disabled,'slow image locked controls')
    await wait(260)
    check(!q('#petLoad').hidden&&q('#petEdit').disabled&&q('.actions button').disabled,'missing atlas gates frame actions')
    changePet('builtin')
    await wait()
    check(pending.aborted,'stale request cancelled')
    late(new Response(blob))
    await wait()
    check(!q('#pet').hasAttribute('hidden')&&q('#petCanvas').hidden&&q('#petLoad').hidden,'old image replaced new selection')
    frameRequest=async()=>new Response(null,{status:503})
    changePet('custom')
    await wait()
    click('#petEdit')
    await wait()
    check(!q('#petRetry').hidden&&!q('#petSelect').disabled,'failed image can recover')
    frameRequest=async()=>new Response(blob)
    click('#petRetry')
    for(let i=0;i<20&&q('#petCanvas').hidden;i++)await wait(20)
    check(!q('#petCanvas').hidden&&q('#petCanvas').width===16&&q('#petLoad').hidden,'decoded custom atlas')
    check(!q('#petEdit').disabled&&q('#petEditor').open&&q('.actions button').disabled,'retry unlocks local editor only')
    check(q('#petCanvas').getContext('2d').getImageData(5,5,1,1).data[3]===255,'image rendered')

    q('#petEditor').close()
    await wait()
    // The editor needs both rows. The second row stalls, fails,
    // then resumes without fetching the first row again.
    pet.pets.push({id:'multi',name:'两行动作'})
    pet.manifest.rows=2
    const rows=[]
    let finish
    frameRequest=async(_,row)=>{
      rows.push(row)
      if(row===0)return new Response(blob)
      return new Promise(resolve=>{finish=resolve})
    }
    changePet('multi')
    await wait()
    click('#petEdit')
    await wait(280)
    check(q('#petCanvas').hidden&&q('#petEdit').disabled&&q('#petLoad').textContent.includes('50%'),'first row progress')
    document.dispatchEvent(new Event('visibilitychange'))
    finish(new Response(null,{status:503}))
    await wait()
    check(!q('#petRetry').hidden&&q('#petCanvas').hidden,'partial sheet stays private')
    click('#petRetry')
    await wait(260)
    finish(new Response(blob))
    for(let i=0;i<30&&q('#petEdit').disabled;i++)await wait(20)
    check(!q('#petEdit').disabled&&q('#petLoad').textContent.includes('100%'),'completion visible')
    q('#petEditor').close()
    await wait()
    pet.revision='same-image'
    await show(null)
    check(rows.join(',')==='0,1,1','unnecessary row request or reload')
  }
})()
