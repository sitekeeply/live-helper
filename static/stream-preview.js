// Both previews read the actual HLS outputs. Only one monitor can be audible at a time.
;(() => {
const library=document.currentScript?.dataset.hlsSrc||'/hls.light.min.js'
let loading
function loadLibrary(){
  if(window.Hls)return Promise.resolve(window.Hls)
  if(!loading)loading=new Promise((resolve,reject)=>{
    const tag=document.createElement('script')
    tag.src=library
    tag.onload=()=>window.Hls?resolve(window.Hls):reject(new Error('HLS unavailable'))
    tag.onerror=()=>reject(new Error('HLS unavailable'))
    document.head.append(tag)
  }).catch(error=>{loading=null;throw error})
  return loading
}

window.installStreamPreview=(root,icon,enable,remember)=>{
  let selected='landscape',muted=false,level=100,configured=false
  const players={landscape:monitor('landscape','stream'),portrait:monitor('portrait','portrait')}
  function refreshAudio(){
    // Silence the old monitor before enabling the other, even between play() promises.
    const other=selected==='landscape'?'portrait':'landscape'
    players[other].audio()
    players[selected].audio()
  }
  function audio(cfg){
    configured=true
    level=cfg.preview_volume??100
    muted=!!cfg.preview_muted
    refreshAudio()
  }
  function update(obs,landscape,portrait){
    if(!obs)return
    const feeds={landscape:obs.landscape||obs,portrait:obs.portrait||{enabled:false}}
    const old=selected
    if(!feeds[selected].enabled||feeds[selected].status==='failed'){
      selected=Object.keys(feeds).find(v=>feeds[v].enabled&&feeds[v].status!=='failed')||'landscape'
    }
    for(const [view,player] of Object.entries(players)){
      player.update({...feeds[view],supported:obs.supported},view==='portrait'?portrait:landscape)
    }
    if(old!==selected)refreshAudio()
  }
  return {update,audio}

  function monitor(view,prefix){
    const q=name=>root.querySelector('#'+prefix+name)
    const box=q('Preview'),video=q('Video'),expand=box.querySelector('.video-expand')
    const notice=q('Notice'),toggle=q('Toggle'),open=q('Open')
    let source
    let state='loading',format='',session,paused=false,expanded=false,attempt=0
    let retry,background,unavailable=false,opening=false
    const sound=q('Sound'),mute=q('Mute'),volume=q('Volume')
    let blocked=false
    // Browsers can reject audible autoplay. This transient block must never
    // overwrite the user's saved choice or mute the OBS mix.
    function applyAudio(){
      const quiet=selected!==view||muted||blocked||level===0
      const hidden=root.host.hidden||document.hidden
      video.volume=level/100
      video.muted=quiet||hidden||state!=='running'||!configured
      sound.toggleAttribute('data-blocked',selected===view&&blocked&&!muted)
      mute.title=quiet?'开启预览声音':'静音预览'
      mute.setAttribute('aria-label',mute.title)
      mute.innerHTML=icon(quiet?'mute':'volume')
      volume.value=String(level)
      volume.setAttribute('aria-valuetext',level+'%')
    }
    function audio(){
      applyAudio()
      if(session?.ready&&canRead()&&!video.muted)session.play()
    }
    function chooseAudio(delay=0){
      configured=true
      blocked=false
      selected=view
      refreshAudio()
      remember({preview_muted:muted,preview_volume:level},delay)
    }
    mute.onclick=()=>{
      muted=selected===view&&!(muted||blocked||level===0)
      if(!level)level=100
      chooseAudio()
    }
    volume.oninput=()=>{
      level=volume.valueAsNumber
      muted=level===0
      chooseAudio(200)
    }
    // Keep the same <video> mounted, including during expansion. Leave the
    // workspace tabs available and the controls behind the video unfocusable.
    function enlarge(value){
      if(expanded===value)return
      expanded=value
      box.classList.toggle('expanded',value)
      expand.setAttribute('aria-expanded',String(value))
      expand.title=value?'收起预览 (Esc)':'页内放大'
      expand.setAttribute('aria-label',expand.title)
      expand.innerHTML=icon(value?'shrink':'expand')
      for(let child=box;child.parentElement;child=child.parentElement){
        for(const sibling of child.parentElement.children){
          if(sibling===child||sibling.matches('dialog,style'))continue
          if(value&&!sibling.inert){sibling.inert=true;sibling.dataset.previewInert=''}
          if(!value&&sibling.hasAttribute('data-preview-inert')){
            sibling.inert=false
            delete sibling.dataset.previewInert
          }
        }
      }
      if(!root.host.hidden)expand.focus({preventScroll:true})
    }
    expand.onclick=()=>enlarge(!expanded)
    box.ondblclick=event=>{
      if(!expand.hidden&&!event.target.closest('button,input,.video-sound'))enlarge(!expanded)
    }
    document.addEventListener('keydown',event=>{
      if(event.key==='Escape'&&expanded&&!root.querySelector('dialog[open]')){
        event.preventDefault()
        enlarge(false)
      }
    })
    function message(text){
      if(notice.textContent!==text)notice.textContent=text
      notice.hidden=!text
    }
    function release(){
      clearTimeout(retry)
      retry=null
      const old=session
      session=null
      if(!old)return
      clearInterval(old.watch)
      old.events.abort()
      old.hls?.destroy()
      video.pause()
      video.removeAttribute('src')
      video.load()
      video.hidden=true
    }
    function canRead(){
      return state==='running'&&!paused&&!unavailable&&!root.host.hidden&&!document.hidden
    }
    function reconnect(s){
      if(s!==session)return
      release()
      if(!canRead())return
      message('正在重连视频流…')
      retry=setTimeout(()=>{retry=null;connect()},Math.min(1000*2**attempt++,10000))
    }
    function playbackButton(){
      const next=paused?'继续播放直播预览':'暂停预览'
      toggle.title=next
      toggle.setAttribute('aria-label',next)
      toggle.innerHTML=icon(paused?'play':'pause')
    }
    toggle.onclick=()=>{
      paused=!paused
      playbackButton()
      if(paused){
        clearTimeout(retry)
        retry=null
        session?.hls?.stopLoad()
        video.pause()
        message('预览已暂停')
      }else{
        release()
        connect()
      }
    }
    open.onclick=async()=>{
      if(opening||state!=='off')return
      opening=open.disabled=true
      try{
        await enable(view)
        if(state==='off')update({enabled:true,status:'starting'})
      }catch(error){
        message(error.message)
      }finally{opening=open.disabled=false}
    }
    async function connect(){
      if(session||retry||!canRead())return
      const s=session={events:new AbortController(),stamp:performance.now(),time:-1}
      const on=(name,fn)=>video.addEventListener(name,fn,{signal:s.events.signal})
      const play=s.play=async()=>{
        if(session!==s||!canRead())return
        s.ready=true
        applyAudio()
        try{await video.play()}
        catch(error){
          if(session!==s||!canRead())return
          if(error.name==='NotAllowedError'){
            if(!video.muted){
              blocked=true
              return play()
            }
            paused=true
            playbackButton()
            message('点击播放预览')
          }else if(error.name!=='AbortError')reconnect(s)
        }
      }
      message('正在连接视频流…')
      applyAudio()
      video.hidden=false
      on('playing',()=>{
        if(paused){video.pause();return}
        message('')
        attempt=0
        s.stamp=performance.now()
      })
      on('error',()=>reconnect(s))
      on('ended',()=>reconnect(s))
      // Restarts can briefly leave the final frame on screen without a fatal
      // media error. Reopen the live edge instead of replaying old segments.
      s.watch=setInterval(()=>{
        if(!canRead())return
        if(video.currentTime!==s.time){s.time=video.currentTime;s.stamp=performance.now()}
        else if(performance.now()-s.stamp>9000)reconnect(s)
      },1500)
      if(video.canPlayType('application/vnd.apple.mpegurl')){
        video.src=source
        play()
        return
      }
      try{
        const Hls=await loadLibrary()
        if(s!==session||!canRead())return
        if(!Hls.isSupported()){
          unavailable=true
          release()
          message('浏览器不支持此视频流')
          sound.hidden=toggle.hidden=true
          return
        }
        const hls=s.hls=new Hls({
          enableWorker:false,lowLatencyMode:false,liveSyncDurationCount:2,
          liveMaxLatencyDurationCount:4,backBufferLength:3,maxBufferLength:5
        })
        hls.on(Hls.Events.ERROR,(_,data)=>{if(data.fatal)reconnect(s)})
        hls.on(Hls.Events.MANIFEST_PARSED,play)
        hls.loadSource(source)
        hls.attachMedia(video)
      }catch{reconnect(s)}
    }
    function update(obs,canvas){
      if(!obs)return
      const next=obs.supported===false?'unsupported':obs.enabled===false?'off':
        obs.status==='failed'?'failed':obs.status==='running'?'running':'starting'
      const path=obs.url||'/stream.m3u8'
      const url=path+(path.includes('?')?'&':'?')+'preview=1'
      const dims=canvas?[canvas.width,canvas.height,canvas.fps].join('/'):format
      if(next===state&&dims===format&&url===source){
        if(canRead()&&!session&&!retry)connect()
        return
      }
      source=url
      state=next
      format=dims
      attempt=0
      release()
      box.dataset.state=state
      if(state==='off'||state==='unsupported'){
        enlarge(false)
        paused=false
        playbackButton()
      }
      open.hidden=state!=='off'
      sound.hidden=toggle.hidden=state!=='running'||unavailable
      expand.hidden=state==='off'||state==='unsupported'
      message(({off:'',unsupported:'当前服务器不支持 HLS',failed:'视频流异常，正在重试…',
        starting:'视频流启动中…',running:unavailable?'浏览器不支持此视频流':paused?'预览已暂停':''})[state])
      connect()
    }
    function visibility(){
      clearTimeout(background)
      applyAudio()
      if(root.host.hidden||document.hidden){
        if(root.host.hidden)enlarge(false)
        background=setTimeout(release,5000)
      }else if(canRead()){
        if(session){
          session.stamp=performance.now()
          if(session.ready&&video.paused)session.play()
        }
        else connect()
      }
    }
    new MutationObserver(visibility).observe(root.host,{attributes:true,attributeFilter:['hidden']})
    document.addEventListener('visibilitychange',visibility)
    window.addEventListener('pagehide',release)
    window.addEventListener('pageshow',visibility)
    playbackButton()
    return {update,audio}
  }
}
})()
