// Only the server-validated action vocabulary and PNG atlas reach this renderer.
// No archive path, label or decision is used as HTML or executable code.
;(() => {
const promptText = `请制作一个能导入 Live Helper 的原创直播助理宠物包。请直接交付可下载的 ZIP 文件，根目录只有 pet.json 和 sprites.png。

角色与风格（可自由改写）
一只戴着薄荷色小耳机的橘猫，圆脸、短爪、奶白色肚皮。线条干净，轮廓清楚，小尺寸下也能看清表情。除行走外保持正面视角。各帧的角色比例、配饰、脚底基线和光线保持一致。不要文字、水印、边框、底板或画出来的棋盘格。

画面
制作一张真正透明背景的静态 RGBA PNG，1024 × 1280 像素，均分为 4 列 × 5 行，每格 256 × 256。每格只有一个完整角色，四周留足空隙，动作不得越格。帧号从 0 开始，从左到右、从上到下排列，格与格之间没有间隔。
第 1 行，帧 0–3，待机呼吸、眨眼，首尾平滑循环。
第 2 行，帧 4–7，抬起前爪向观众挥手。
第 3 行，帧 8–11，开心地眯眼、小跳、落地。
第 4 行，帧 12–15，双爪合拢比心，保持一拍再放下。
第 5 行，帧 16–19，朝右原地行走。依次画出右脚着地、重心前移、左脚着地、重心回升，前后肢交替摆动，首尾无缝循环。每格中心对齐，不要把水平位移画进帧图，向左走由播放器镜像完成。

配置
请把下面的 JSON 原样保存为 UTF-8 编码的 pet.json。如果更改了角色或动作，请同步更新名字、行列和动作帧号。
{
  "version": 1, "name": "薄荷橘", "columns": 4, "rows": 5,
  "anchor": [50, 100], "bubble": [50, 8],
  "actions": [
    {"id":"idle","label":"待机","frames":[0,1,2,3,2,1],"frame_ms":300},
    {"id":"walk","label":"行走","frames":[16,17,18,19],"frame_ms":150},
    {"id":"wave","label":"挥手","frames":[4,5,6,7,6,5,4,0],"frame_ms":160},
    {"id":"happy","label":"开心","frames":[8,9,10,11,0],"frame_ms":180},
    {"id":"heart","label":"比心","frames":[12,13,14,14,15,0],"frame_ms":240}
  ]
}

规则
必须保留 idle 待机和 walk 行走这两个固定 ID，其他动作可以自定义。2 至 64 个动作，id 用小写英文字母开头，只含小写字母、数字、短横线、下划线，最长 32 位。动作名称不重复，限 16 字，宠物名限 32 字，名称用中英文或数字。每个动作 1 至 120 帧，frame_ms 是每帧的毫秒数，40 至 3000 的整数，单个动作总长不超过 15 秒。
行和列各 1 至 32，合计最多 256 格。图片每边最多 4096 像素，宽高须可被列数和行数分别整除，每格宽高各 8 至 1024 像素。PNG 最大 16 MiB，JSON 最大 96 KiB。anchor 和 bubble 都是两个 0 至 100 的整数百分比，分别表示角色对齐和气泡位置。
交付前请逐格核对透明通道、动作连贯性和帧号。ZIP 使用标准存储或 Deflate 压缩，不带脚本、外部链接或其他文件。如果无法生成 ZIP，请提供这两个文件让我自行压缩。`

const layout = `<style>
.preview .pet-head button,.pet-picker button,.pet-picker select{font-size:13px;padding:4px 9px;height:30px}
.preview .pet-head{gap:6px}
#petMake{margin-left:auto}
#petImport{border-color:#ded6ff;color:var(--purple)}
.pet-picker{display:flex;gap:6px;min-width:0;flex:none;margin-top:9px}
#petSelect{flex:1;min-width:0;text-overflow:ellipsis}
#petMessage{position:absolute;top:7px;left:7px;right:40px;max-height:calc(100% - 18px);overflow:auto;width:fit-content;max-width:calc(100% - 48px);padding:4px 8px;background:#ffffffed;border-radius:6px;font-size:12px;color:#187554;line-height:1.5;overflow-wrap:anywhere}
#petMessage:empty{display:none}
#petLoad{position:absolute;bottom:5px;left:50%;transform:translateX(-50%);display:flex;align-items:center;justify-content:center;gap:8px;padding:3px 8px;border-radius:5px;background:#ffffffed;color:#685f80;font-size:12px;white-space:nowrap;pointer-events:none;z-index:1}
#petLoad[hidden],#petRetry[hidden]{display:none}
#petRetry{pointer-events:auto;padding:4px 12px;font-size:13px;color:var(--purple);background:#fff;border:1px solid #ded6ff}
#petMessage.error,.pet-error{color:#ae3049}
.preview .actions{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:6px;align-content:start;overflow:auto;overscroll-behavior:contain}
.preview .actions button{font-weight:500;min-width:0;padding:5px;gap:5px;height:32px}
.preview .actions span,.pet-motion-list button{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.preview .actions svg{width:15px;height:15px}
.preview .actions [aria-pressed=true]{font-weight:600}
.preview .setting{padding:9px 0}
#petRate .end{font-size:13px}
#petRate:hover .end{color:inherit}
.stage{position:relative;display:grid;place-items:center;overflow:hidden;isolation:isolate;background:radial-gradient(#ab97ed45 1px,transparent 1px) 0 0/17px 17px,linear-gradient(155deg,#faf9ff,#eeeaff);border-radius:10px}
#petFigure{width:80%;max-width:190px;display:flex;align-items:center;justify-content:center;min-height:0}
#petFigure #pet,#petFigure canvas{width:100%;height:100%;object-fit:contain}
#petState{position:absolute;bottom:7px;left:10px;font-size:12px;line-height:1.4;color:#584696;pointer-events:none;max-width:90%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.pet-dialog{width:min(620px,94vw);padding:20px 22px}
.pet-dialog h2{font-size:17px}
.pet-dialog header,.pet-dialog footer{display:flex;align-items:center;gap:9px}
.pet-dialog header{justify-content:space-between}
.pet-dialog footer{justify-content:flex-end;margin-top:16px}
.pet-dialog p{line-height:1.6;margin:10px 0}
.pet-dialog .pet-error{margin:8px 0 0;font-size:13px}
.pet-error:empty{display:none}
#petPrompt{resize:vertical;height:clamp(160px,50vh,510px);margin:3px 0 0;padding:12px 14px;font-size:14px;line-height:1.7;display:block}
#petPromptNote{flex:1;font-size:13px;color:#187554;overflow-wrap:anywhere}
#petTiming{width:min(438px,94vw);max-height:94vh;overflow:auto}
#petTimingForm>label{display:flex;align-items:center;gap:8px;margin:14px 0 6px;font-weight:550}
#petTimingForm>label input[type=number]{width:92px;margin:0 0 0 auto}
#petTimingForm>label[for=instantJoin]{cursor:pointer}
#petTimingForm #speechMotion{width:152px;margin:0 0 0 auto}
#petTimingForm #instantJoinStatus{margin-left:auto;font-size:12px;font-weight:400;color:var(--muted);white-space:nowrap}
#feedbackWeights{display:grid;grid-template-columns:82px minmax(0,1fr) 32px;gap:8px 12px;align-items:center;margin:16px 0 0;padding:13px 0 0;border-top:1px solid var(--line);font-variant-numeric:tabular-nums;font-size:13px}
#feedbackWeights .weight-head{color:var(--muted);font-size:12px;margin-top:6px}
#feedbackWeights .weight-head+.weight-head{grid-column:2/-1;text-align:right}
#feedbackWeights label{display:flex;align-items:center;gap:7px;margin:0;font-weight:500;cursor:pointer;white-space:nowrap}
#feedbackWeights input[type=checkbox]{width:16px;height:16px;accent-color:var(--purple);margin:0;cursor:pointer}
#feedbackWeights input[type=range]{width:100%;height:28px;padding:0;border:0;margin:0;background:transparent;accent-color:var(--purple);cursor:pointer;touch-action:pan-y}
#feedbackWeights input[type=range][data-off]{accent-color:#626078;opacity:.66}
#feedbackWeights input:disabled,#feedbackWeights label:has(:disabled){cursor:default}
#feedbackWeights output{font-weight:600;font-size:14px;text-align:right;color:#513595}
#feedbackWeights label:has(:disabled),#feedbackWeights [data-off]+output{color:var(--muted)}
#petTiming p{margin:0;font-size:13px;color:var(--muted)}
#petEditor{width:min(712px,95vw)}
.pet-editor-layout{display:grid;grid-template-columns:minmax(0,33%) minmax(0,1fr);gap:18px;margin-top:14px}
.pet-left{min-width:0;display:flex;flex-direction:column;gap:8px}
.pet-motion-list{display:flex;flex-direction:column;gap:2px;overflow:auto;overscroll-behavior:contain;flex:1;height:0;min-height:130px}
.pet-motion-list button{display:block;text-align:left;flex-shrink:0;border-color:transparent;padding:5px 9px}
.pet-motion-list button[aria-pressed=true]{background:var(--soft);color:var(--purple)}
#petEditor .stage{height:136px;min-height:136px;max-height:136px;margin:0;padding:5px}
#petEditor .stage .bare{display:none}
#petEditor .stage{grid-template-rows:1fr}
#petEditor #petFigure{grid-row:1;height:84%}
#petEditor label{font-weight:550;margin:0;min-width:0;font-size:13px}
#petEditor input{font-size:14px;font-weight:400}
#petEditor label+label{margin-top:10px}
#petEditor .pet-pair{display:grid;grid-template-columns:1fr 1fr;gap:12px;margin-bottom:10px}
#petEditor .pet-pair label{margin:0}
#petEditor .muted{font-size:12px;line-height:1.6}
#petEditor #petFramesGuide{display:flex;flex-wrap:wrap;gap:5px;max-height:111px;overflow:auto;overscroll-behavior:contain;margin-top:8px}
#petFramesGuide button{flex-direction:column;font-size:12px;line-height:1.1;gap:3px;padding:5px;font-weight:500}
#petFramesGuide canvas{width:44px;height:40px;object-fit:contain}
#petEditor .pet-duration{display:flex;align-items:end;gap:12px;margin-top:10px}
.pet-duration label{flex:1}
#petRemove{color:#ac3449}
#petEditor footer{flex-wrap:wrap}
@media(max-height:650px) and (min-width:736px){
 .preview .actions button{height:29px}
 .preview .setting{padding:6px 0}
 .preview .actions+.setting{margin-top:7px}
}
@media(max-width:1180px){
 #petRate{gap:5px}
 #petRate .end{font-size:12px}
 #petRate .arrow{display:none}
}
@media(max-width:880px){
 #petRate svg{display:none}
 .preview .setting{gap:5px}
}
@media(max-width:880px){.preview .pet-head button{padding-inline:7px}.preview .pet-head{gap:4px}.preview .pet-head h2{font-size:15px}}
@media(max-width:735px){
 .pet-picker{grid-column:2;min-width:0}
 .preview .actions{max-height:70px}
 .preview .pet-head h2 svg,.preview .setting svg{display:none}
 .preview .setting{font-size:13px;gap:5px}
 #petRate .end{font-size:12px}
}
@media(max-width:540px){
 .preview .pet-head,.pet-picker{gap:4px}
 .preview .pet-head h2{font-size:13px}
 .preview .pet-head button,.pet-picker button{font-size:12px;padding:3px 5px;height:28px}
 #petRate{flex-wrap:wrap}
 .pet-dialog{padding:13px}
 .pet-editor-layout{display:flex;flex-direction:column;gap:10px}
 .pet-left{display:grid;grid-template-columns:1fr 1fr}
 #petSample{grid-row:span 2}
 .pet-motion-list{height:96px;min-height:0}
 #petEditor footer{gap:6px}
 #petEditor footer button{padding-inline:8px}
 #petPromptNote{min-width:100%;order:2}
 #petMaker footer{flex-wrap:wrap}
}
</style>
<dialog id="petMaker" class="pet-dialog" aria-labelledby="petMakerTitle">
<header><h2 id="petMakerTitle">制作宠物包</h2><button class="bare" data-pet-close aria-label="关闭制作"></button></header>
<textarea id="petPrompt" aria-label="生成宠物包的提示词" maxlength="16000" spellcheck="false"></textarea>
<footer><button id="petPromptReset">恢复示例</button><span id="petPromptNote" role="status"></span><button id="petCopy" class="primary">复制提示词</button></footer>
</dialog>
<dialog id="petTiming" class="pet-dialog" aria-labelledby="petTimingTitle">
<form id="petTimingForm">
<header><h2 id="petTimingTitle">反馈频率与权重</h2><button type="button" class="bare" data-pet-close aria-label="关闭反馈设置"></button></header>
<label title="没有新互动时按此间隔思考，进场和聊天会提前触发">推理间隔<input type="number" id="petInterval" min="2" max="600" step="1" required>秒</label>
<label>反馈间隔<input type="number" id="petGap" min="1" max="30" step="0.5" required>秒</label>
<label for="speechMotion" title="配合语音的动作会按顺序循环到说完">语音配动作<select id="speechMotion" disabled><option value="auto">助理决定</option><option value="repeat">重复单个动作</option><option value="sequence">优先组合动作</option></select></label>
<label for="instantJoin" title="新观众进场时，招手和点名欢迎同步开始。昵称不适合朗读或合成超时时用通用欢迎语。5 秒内合并，关闭后交给助理判断。">进场即时响应<span id="instantJoinStatus" role="status"></span><input type="checkbox" role="switch" id="instantJoin" disabled></label>
<div id="feedbackWeights" role="group" aria-label="行走几率与主要反馈权重">
<span class="weight-head">主要反馈</span><span class="weight-head">权重</span>
</div>
<div id="petTimingError" class="pet-error" role="alert"></div>
<footer><button class="primary" id="petTimingSave">完成</button></footer>
</form>
</dialog>
<dialog id="petEditor" class="pet-dialog" aria-labelledby="petEditorTitle">
<form id="petEditForm">
<header><h2 id="petEditorTitle">动作设置</h2><button type="button" class="bare" data-pet-close aria-label="关闭动作设置"></button></header>
<div class="pet-editor-layout">
<div class="pet-left"><div class="stage" id="petSample"><div id="petFigure"></div><span id="petState"></span></div>
<div class="pet-motion-list" aria-label="选择要编辑的动作"></div>
<button id="petAdd" type="button">＋ 添加动作</button></div>
<div>
<div class="pet-pair">
<label>动作名称<input id="petLabel" maxlength="16" required></label>
<label>动作 ID<input id="petId" maxlength="32" spellcheck="false" required></label>
</div>
<label>帧序列<input id="petFrames" placeholder="0,1,2,1" spellcheck="false" required></label>
<div id="petFramesGuide"></div>
<div class="pet-duration"><label>每帧时长（毫秒）<input type="number" id="petFrameMs" min="40" max="3000" step="1" required></label>
<button type="button" id="petTry">预览动作</button></div>
<p class="muted" id="petDuration"></p>
</div>
</div>
<div class="pet-error" id="petEditError" role="alert"></div>
<footer><button id="petRemove" type="button">移除动作</button><button class="primary end" id="petEditSave">完成</button></footer>
</form>
</dialog>`

window.installLivePet = (root,icon,onChange,remember,savePreferences) => {
 const $ = selector=>root.querySelector(selector)
 const actions=$('.actions'), picker=$('#petSelect'), message=$('#petMessage')
 const loadStatus=$('#petLoad'),retry=$('#petRetry')
 function imageStatus(text='',failed=false){
   loadStatus.hidden=!text
   loadStatus.querySelector('span').textContent=text
   retry.hidden=!failed
 }
 const template=document.createElement('template')
 template.innerHTML=layout
 root.append(template.content)
 const maker=$('#petMaker'), timing=$('#petTiming'), editor=$('#petEditor')
 const stage=$('#petSample'),state=$('#petState')
 const prompt=$('#petPrompt'), notice=$('#petPromptNote')
 for(const button of root.querySelectorAll('[data-pet-close]')){
   if(button.classList.contains('bare'))button.innerHTML=icon('close')
   button.onclick=()=>button.closest('dialog').close()
 }
 for (const modal of [timing,editor,maker]){
   modal.addEventListener('cancel',e=>{if(saving)e.preventDefault()})
 }
 const poseLabels=['待机','挥手','开心','点头','鞠躬','摇头']
 let data=null, image=null, noticeTimer, imageTask=null, sending=false, sent='', sentTimer
 let running=false, saving=false, loading=false, lastState=null
 let gen=0, nextRefresh=0
 const current=()=>data?.manifest
 const lookup=id=>current()?.actions.find(a=>a.id===id)
 const hint=(text='',error=false)=>{
   clearTimeout(noticeTimer)
   message.textContent=text
   message.classList.toggle('error',error)
   if(text&&!error)noticeTimer=setTimeout(()=>hint(),2400)
 }
 const streamEnabled=()=>data?.stream_enabled||data?.portrait?.stream_enabled
 function controls(){
   const locked=!data || data.blocked || saving || loading
   for(const el of [picker,$('#petImport'),$('#petEdit')]){
     const editing=running&&el.id==='petEdit'
     el.disabled=locked||editing
     el.title=editing?'请先停止助理再编辑动作':el.dataset.help||''
   }
   if(imageTask)$('#petEdit').disabled=true
   $('#petRate').disabled=locked
   for(const el of [$('#petTimingSave'),$('#petEditSave'),...root.querySelectorAll('.pet-dialog [data-pet-close]')])el.disabled=saving
   const stream=lastState?.obs
   const ready=streamEnabled()&&stream?.status==='running'&&stream.enabled!==false
   const currentAction=sent||stream?.manual_action||(stream?.walking&&'walk')||
     (lastState?.active?.obs&&lastState.active.display&&lastState.active.feedback?.animate!==false&&
       lastState.active.display.gesture)||'idle'
   for(const button of actions.children){
     button.disabled=locked||sending||!ready
     const value=String(!!ready&&button.dataset.action===currentAction)
     if(button.getAttribute('aria-pressed')!==value)button.setAttribute('aria-pressed',value)
   }
 }
 async function api(path='',body,revision=data?.revision){
   const upload=body instanceof File
   let response
   try{
     response=await fetch('/api/models/pets'+path,{
       method:body?'POST':'GET',cache:'no-store',redirect:'error',keepalive:!!body&&!upload&&path!=='/play',
       signal:AbortSignal.timeout(upload?45000:8000),
       headers:body?{'X-Live-Helper':'models','Content-Type':upload?'application/zip':'application/json',
         ...(upload?{'X-Pet-Revision':revision}:{})}:{},
       body:upload?body:body?JSON.stringify({revision,...body}):undefined
     })
   }catch{throw new Error('未能连接部署机，请检查网络后重试。')}
   const value=await response.json().catch(()=>null)
   if(!response.ok||(path==='/play'?value?.action!==body.action:path==='/walk-preview'?!value?.points:!value?.manifest)){
     const error=new Error(value?.detail||(response.status===413?'宠物包超过上传大小限制。':'宠物配置读取失败，请检查文件或刷新页面。'))
     error.stale=response.status===409
     throw error
   }
   return value
 }
 // Only the editor uses the local renderer. A sidebar action must travel
 // through the same video pipeline as the picture seen by OBS.
 const player=window.createPetPlayer(stage,current,()=>image,(motion,idle)=>{
    state.textContent=idle?'':motion.label
 })
 const {cat,canvas,play,draw}=player
 async function sendMotion(motion){
   if(sending||!streamEnabled())return
   sending=true
   controls()
   hint()
   try{
     const id=data.selected
     const result=await api('/play',{id,action:motion.id})
     if(id!==data?.selected)return
     clearTimeout(sentTimer)
     sent=motion.id
     sentTimer=setTimeout(()=>{sent='';controls();onChange()},result.duration_ms)
     onChange()
   }catch(e){
     hint(e.message,true)
     if(e.stale)refresh()
     onChange()
   }finally{sending=false;controls()}
 }
 function renderActions(){
    const buttons=current().actions.map(m=>{
       const b=document.createElement('button'), name=document.createElement('span')
       b.dataset.action=m.id
       b.title=m.label+' · '+m.id
       name.textContent=m.label
       const symbol={idle:'coffee',wave:'hand',happy:'smile',nod:'nod',shake:'shake',bow:'bow'}[m.id]
       if(data.selected==='builtin'&&typeof symbol==='string')b.innerHTML=icon(symbol)
       b.append(name)
       b.onclick=()=>sendMotion(m)
       return b
    })
    actions.replaceChildren(...buttons)
 }

 // Do not download a full sprite sheet just to watch a video. Decode
 // it on demand for frame editing or an isolated walk trial.
 let progressTimer,doneTimer
 function ensureAtlas(asset){
    if(asset!==data?.selected)return false
    if(asset==='builtin'||image)return true
    if(imageTask)return imageTask
    const ticket=++gen
    let shown=0
    clearTimeout(doneTimer)
    imageStatus()
    progressTimer=setTimeout(()=>{
       if(ticket===gen)imageStatus('加载动作 '+shown+'%')
    },220)
    imageTask=player.loadImage(asset,n=>{
       if(ticket!==gen||n<=shown)return
       shown=n
       if(!loadStatus.hidden)imageStatus('加载动作 '+n+'%')
    }).then(source=>{
       if(ticket!==gen)return false
       image=source
       canvas.hidden=false
       if(!loadStatus.hidden){
         imageStatus('动作就绪 100%')
         doneTimer=setTimeout(()=>{if(ticket===gen)imageStatus()},950)
       }
       return true
    }).catch(()=>{
       if(ticket===gen)imageStatus('动作加载中断',true)
       return false
    }).finally(()=>{
       if(ticket!==gen)return
       clearTimeout(progressTimer)
       imageTask=null
       controls()
    })
    controls()
    return imageTask
 }
 retry.onclick=()=>{if(!data)refresh();else if(!running)$('#petEdit').click();else ensureAtlas(data.selected)}
 function install(value){
    const changed=data?.selected!==value.selected
    const reload=changed||
        JSON.stringify(current())!==JSON.stringify(value.manifest)
    data=value
    const t=data.timing
    $('#petRateValue').textContent='推理 '+t.interval+' 秒 · 展示 '+(t.gap_ms/1000)+' 秒'
    $('#petRate').title='空闲时每 '+t.interval+' 秒思考，新互动提前触发，反馈间隔 '+(t.gap_ms/1000)+' 秒'
    if(!reload)return
    gen++
    player.cancelImage()
    player.stop()
    clearTimeout(progressTimer);clearTimeout(doneTimer)
    imageTask=null
    clearTimeout(sentTimer)
    sent=''
    if(changed){player.releaseImage();image=null}
    imageStatus()
    state.textContent=''
    const names=data.pets.map(p=>p.name)
    picker.replaceChildren(...data.pets.map(p=>new Option(
       names.indexOf(p.name)===names.lastIndexOf(p.name)?p.name:p.name+' · '+p.id.slice(0,6),p.id)))
    picker.value=data.selected
    renderActions()
    const builtIn=data.selected==='builtin'
    cat.toggleAttribute('hidden',!builtIn)
    canvas.hidden=builtIn||!image
    const {anchor,name}=current()
    canvas.setAttribute('aria-label',name)
    canvas.style.objectPosition=anchor.join('% ')+'%'
    controls()
    if(value.blocked)hint('宠物配置不可读，请检查服务端存储。',true)
 }
 async function refresh(){
    if(loading||saving||editor.open||timing.open)return
    loading=true
    controls()
    try{
       if(!data){imageStatus();hint()}
       install(await api())
    }catch(e){
       if(!data)imageStatus('宠物列表加载失败',true)
       else hint(e.message,true)
       nextRefresh=Date.now()+5000
    }
    finally{loading=false;controls()}
 }
 async function save(path,body,success,dialog=null,revision=data.revision){
    if(saving||loading)return
    const error=dialog?.querySelector('.pet-error')
    if(error)error.textContent=''
    saving=true
    controls()
    hint()
    let stale=false
    try{
       const value=await api(path,body,revision)
       if(dialog)dialog.close()
       install(value)
       hint(success)
       onChange()
    }catch(e){
       stale=e.stale
       if(error&&dialog.open)error.textContent=e.message
       else hint(e.message,true)
       if(data)picker.value=data.selected
    }finally{
       saving=false
       controls()
       if(stale)refresh()
    }
 }
 picker.onchange=()=>save('/select',{id:picker.value},'已切换宠物')
 const upload=$('#petUpload')
 $('#petImport').onclick=()=>upload.click()
 upload.onchange=()=>{
    const file=upload.files[0]
    upload.value=''
    if(!file)return
    if(!/\.zip$/i.test(file.name)||file.size>16*1024*1024+256*1024){
       hint('请选择不超过 16.25 MiB 的 ZIP 宠物包。',true)
       return
    }
    save('/import',file,'已导入并选用这只宠物')
 }
 prompt.value=promptText
 prompt.setSelectionRange(0,0)
 $('#petMake').onclick=()=>{
    notice.textContent=''
    maker.showModal()
    prompt.focus()
 }
 prompt.oninput=()=>{notice.textContent='';remember({pet_prompt:prompt.value},400)}
 prompt.onchange=()=>remember({pet_prompt:prompt.value})
 $('#petPromptReset').onclick=()=>{
    prompt.value=promptText
    prompt.setSelectionRange(0,0)
    prompt.scrollTop=0
    notice.textContent=''
    remember({pet_prompt:prompt.value})
    prompt.focus()
 }
 $('#petCopy').onclick=async()=>{
    if(!prompt.value.trim()){notice.textContent='请先输入提示词';prompt.focus();return}
    try{
       await navigator.clipboard.writeText(prompt.value)
       notice.textContent='已复制'
    }catch{
       prompt.focus()
       prompt.select()
       let copied=false
       try{copied=document.execCommand('copy')}catch{}
       notice.textContent=copied?'已复制':'已选中，请按 Ctrl+C 或 ⌘C 复制'
    }
 }
 // Save only complete, valid edits. Use the existing optimistic pet
 // revision so an old dialog cannot overwrite changes from another tab.
 let saveTimer, editTask, editsPending=false
 const timingForm=$('#petTimingForm')
 function persistEdits(dialog,finish=false){
    clearTimeout(saveTimer)
    if(editTask){editsPending=true;return editTask.then(ok=>ok&&persistEdits(dialog,finish))}
    const isTiming=dialog===timing
    const error=dialog.querySelector('.pet-error')
    let body
    if(isTiming){
      if(!timingForm.checkValidity())return false
      body={interval:$('#petInterval').valueAsNumber,gap_ms:Math.round($('#petGap').valueAsNumber*1000)}
      if(body.interval===data.timing.interval&&body.gap_ms===data.timing.gap_ms){
        if(finish)dialog.close()
        return true
      }
    }else{
      const motions=[]
      for(let i=0;i<draft.length;i++){
        try{motions.push(readDraft(i))}
        catch(e){if(finish)choose(i,false);error.textContent=e.message;return false}
      }
      if(JSON.stringify(motions)===JSON.stringify(current().actions)){
        if(finish)dialog.close()
        return true
      }
      body={id:data.selected,actions:motions}
    }
    error.textContent=''
    editsPending=false
    editTask=api(isTiming?'/timing':'/actions',body,isTiming?timingRevision:editRevision).then(value=>{
      if(isTiming){timingRevision=value.revision;install(value)}
      else{
        editRevision=value.revision
        data=value
        renderActions()
        controls()
      }
      if(finish&&!editsPending)dialog.close()
      onChange()
      return true
    }).catch(e=>{
      if(dialog.open)error.textContent=e.message
      else hint(e.message,true)
      if(e.stale&&!dialog.open)refresh()
      return false
    }).finally(()=>{editTask=null})
    return editTask
 }
 function scheduleEdits(dialog){
    editsPending=true
    clearTimeout(saveTimer)
    saveTimer=setTimeout(()=>persistEdits(dialog),400)
 }
 function flushEdits(){
    if(!editsPending)return
    const dialog=editor.open?editor:timing.open?timing:null
    if(dialog)persistEdits(dialog)
 }
 for(const dialog of [timing,editor]){
    dialog.addEventListener('close',()=>{
       clearTimeout(saveTimer)
       if(editsPending)persistEdits(dialog)
       editsPending=false
    })
 }
 window.addEventListener('pagehide',flushEdits)
 timingForm.oninput=e=>{
    if(e.target.id==='petInterval'||e.target.id==='petGap')scheduleEdits(timing)
 }
 let timingRevision
 $('#petRate').onclick=()=>{
    timingRevision=data.revision
    $('#petInterval').value=data.timing.interval
    $('#petGap').value=data.timing.gap_ms/1000
    $('#petTimingError').textContent=''
    timing.showModal()
    $('#petInterval').focus()
 }
 timingForm.onsubmit=async e=>{
    e.preventDefault()
    if(savePreferences&&!await savePreferences())return
    persistEdits(timing,true)
 }
 // Editor previews use the same frame player in isolation.
 const fields={id:$('#petId'),label:$('#petLabel'),frames:$('#petFrames'),frame_ms:$('#petFrameMs')}
 const list=$('.pet-motion-list'), editError=$('#petEditError')
 let draft=[],selected=0,editRevision='',lockedMotion=false
 const framesOf=s=>s.trim().split(/[,\s，]+/).map(n=>/^\d+$/.test(n)?Number(n):NaN)
 function durationNote(){
    const frames=framesOf(fields.frames.value)
    const ms=Number(fields.frame_ms.value)
    $('#petDuration').textContent=(frames.every(Number.isInteger)&&ms>0?
       frames.length+' 帧 · '+Number((frames.length*ms/1000).toFixed(3))+' 秒':'')
 }
 function readDraft(i){
    const m=draft[i], id=m.id.trim(), label=m.label.trim(), frames=framesOf(m.frames), frame_ms=Number(m.frame_ms)
    if(!/^[a-z][a-z0-9_-]{0,31}$/.test(id))throw new Error('动作 ID 格式无效，请使用小写字母开头，最多 32 位。')
    if(!/^[\p{L}\p{N} _·-]{1,16}$/u.test(label))throw new Error('名称限 1 至 16 个字，可用中英文、数字、空格、短横线、下划线和间隔号。')
    if(draft.some((other,j)=>j!==i&&(other.id.trim()===id||other.label.trim()===label)))throw new Error('动作名称和 ID 均不能重复。')
    const count=current().rows*current().columns
    if(frames.length>120||!frames.every(n=>Number.isInteger(n)&&n>=0&&n<count))throw new Error('请输入 1 至 120 个帧号，范围为 0 至 '+(count-1)+'。')
    if(!Number.isInteger(frame_ms)||frame_ms<40||frame_ms>3000||frame_ms*frames.length>15000)throw new Error('请检查时长，每帧 40 至 3000 毫秒，整个动作最多 15 秒。')
    return {id,label,frames,frame_ms}
 }
 function choose(i,preview=true){
    selected=i
    editError.textContent=''
    const m=draft[i]
    for(const [key,field] of Object.entries(fields))field.value=m[key]
    lockedMotion=m.fixed
    fields.id.readOnly=lockedMotion
    $('#petRemove').disabled=lockedMotion
    $('#petAdd').disabled=draft.length>=64
    durationNote()
    list.replaceChildren(...draft.map((action,index)=>{
        const b=document.createElement('button')
        b.type='button'
        b.textContent=action.label||'未命名'
        b.title=action.id
        b.setAttribute('aria-pressed',index===i)
        b.onclick=()=>choose(index)
        return b
    }))
    list.children[i].scrollIntoView({block:'nearest'})
    if(preview)tryMotion()
 }
 function tryMotion(){
   try{play(readDraft(selected),0,true);editError.textContent=''}
   catch(error){editError.textContent=error.message}
 }
 for(const [key,field] of Object.entries(fields)){
   field.oninput=()=>{
      draft[selected][key]=field.value
      list.children[selected].textContent=fields.label.value||'未命名'
      editError.textContent=''
      durationNote()
      scheduleEdits(editor)
   }
 }
 $('#petTry').onclick=tryMotion
 $('#petAdd').onclick=()=>{
    let n=draft.length+1
    while(draft.some(a=>a.id==='motion_'+n||a.label==='动作 '+n))n++
    draft.push({id:'motion_'+n,label:'动作 '+n,frames:'0',frame_ms:'300',fixed:false})
    choose(draft.length-1,false)
    scheduleEdits(editor)
    fields.label.focus()
    fields.label.select()
 }
 $('#petRemove').onclick=()=>{
    if(lockedMotion||!confirm('移除当前动作？'))return
    draft.splice(selected,1)
    choose(Math.max(0,selected-1))
    persistEdits(editor)
 }
 function frameGuide(){
    const guide=$('#petFramesGuide')
    guide.replaceChildren()
    const cells=current().rows*current().columns
    for(let i=0;i<cells;i++){
       const button=document.createElement('button')
       button.type='button'
       if(image){
          const thumb=document.createElement('canvas')
          draw(thumb,i,true)
          button.append(thumb)
       }
       button.append(image?String(i):i+' '+poseLabels[i])
       button.title='追加第 '+i+' 帧'
       button.onclick=()=>{
          fields.frames.value+=(fields.frames.value.trim()?',':'')+i
          fields.frames.oninput()
          tryMotion()
       }
       guide.append(button)
    }
 }
 $('#petEdit').onclick=async()=>{
    if(!data||running)return
    const id=data.selected
    if(id!=='builtin'&&!await ensureAtlas(id))return
    if(id!==data?.selected||running||editor.open||saving||loading)return
    editRevision=data.revision
    draft=current().actions.map(m=>({...m,fixed:m.id==='idle'||m.id==='walk',frames:m.frames.join(','),frame_ms:String(m.frame_ms)}))
    frameGuide()
    editor.showModal()
    choose(0)
 }
 editor.onclose=()=>{
    $('#petFramesGuide').replaceChildren()
    player.stop()
 }
 $('#petEditForm').onsubmit=e=>{
    e.preventDefault()
    persistEdits(editor,true)
 }
 function sync(v){
    lastState=v
    const next=!!v?.active
    running=next
    if(v?.pet_revision&&data?.revision!==v.pet_revision&&Date.now()>=nextRefresh){
       refresh()
       return
    }
    controls()
 }
 refresh()
 async function setStream(enabled,revision,view='landscape'){
    const value=await api('/stream',{enabled,view},revision)
    install(value)
    onChange()
    return value
 }
 async function arrange(canvas,revision,captions,view,stream_id){
    const value=await api('/canvas',{canvas,captions,view,stream_id},revision)
    install(value)
    onChange()
    return value
 }
 // Use the already decoded sheet. Trial playback stays in the editor
 // and never publishes an assistant action or opens the media stream.
 function tryWalk(art,id,pose){
    if(id!==data?.selected||id!=='builtin'&&!image)return
    const original=art.firstElementChild
    const container=document.createElement('div')
    container.innerHTML='<style>#petFigure,#petFigure :is(canvas,svg){width:100%;height:100%;object-fit:contain}#petFigure [hidden]{display:none}</style><div id="petFigure"></div>'
    container.style.cssText='width:100%;height:100%'
    art.replaceChildren(container)
    const demo=window.createPetPlayer(container,current,()=>image)
    demo.cat.toggleAttribute('hidden',id!=='builtin')
    demo.canvas.hidden=id==='builtin'
    demo.canvas.style.objectPosition=current().anchor.join('% ')+'%'
    demo.walk(pose)
    return ()=>{demo.stop();art.replaceChildren(original)}
 }
 const previewWalk=(canvas,captions)=>api('/walk-preview',{canvas,captions})
 return {sync,ensureAtlas,arrange,setStream,tryWalk,previewWalk,readCanvas:()=>api()}
}
})()
