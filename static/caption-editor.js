// Scoped to the OBS console. The encoder loads only captions.js.
;(() => {
window.liveCaptionFields=`
<style>
#obsControls #obsCaptionPage{gap:8px;min-width:0;display:flex;flex-direction:column}
#obsControls #obsCaptionPage .row{gap:8px;margin-top:0}
#obsControls #obsCaptionPage label{line-height:18px;min-width:0}
#obsControls #obsCaptionPage :is(input:not([type=checkbox]),select){height:32px;padding:3px 7px;margin:3px 0 0}
#obsControls #obsCaptionPage button{height:32px;padding:3px 9px}
#obsControls #obsCaptionPick{margin:0;flex:1}
#obsControls #obsCaptionAdd{flex:none;color:var(--purple)}
#obsControls #captionTools{padding:0;margin:0;min-width:0;border:0;display:flex;flex-direction:column;gap:6px}
#obsControls #captionTools [type=color]{padding:2px 3px;cursor:pointer}
#obsControls #obsCaptionPage #capDelete{color:#ac2947;flex:none}
#obsControls #captionTools .cap-align{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));align-items:center;font-size:13px}
#obsControls #captionTools .cap-align button{height:28px;padding:2px 4px;border-radius:0;font-weight:500}
#obsControls #captionTools .cap-align button+button{margin-left:-1px}
#obsControls #captionTools .cap-align button:first-of-type{border-radius:6px 0 0 6px}
#obsControls #captionTools .cap-align button:last-child{border-radius:0 6px 6px 0}
#obsControls #captionTools .cap-align button[aria-pressed=true]{z-index:1;color:#5935cf;background:var(--soft);border-color:#a994f6;font-weight:600}
#obsControls #captionTools .cap-align button:focus-visible{z-index:2}
#obsControls #captionTools #capText{margin:0}
#obsControls #capTextAlign[data-vertical] svg{transform:rotate(90deg)}
#obsControls #captionTools :is(#capVisible,#capWriting){display:flex;align-items:center;gap:6px;flex:none}
#obsControls #obsCaptionUndo{font-size:13px;color:var(--purple);border:none;background:none}
#obsControls #capBlank{display:grid;flex:1;place-content:center;text-align:center;color:var(--muted);font-size:13px}
#obsCanvas[data-caption-edit] :is(#obsPet,#obsWalkBox){pointer-events:none;outline:none;background:none;visibility:visible;box-shadow:none}
#obsCanvas[data-caption-edit] :is(#obsPet i,#obsWalkBox){display:none}
#obsCanvas[data-caption-edit] .fixed-caption{pointer-events:auto;cursor:move;touch-action:none}
#obsCanvas[data-caption-edit] .fixed-caption span{pointer-events:none}
#obsCanvas[data-caption-edit] .fixed-caption:hover{box-shadow:inset 0 0 0 3px #baaaff}
#obsCapOutline{position:absolute;z-index:4;box-shadow:0 0 0 1.5px #c2b6ff,0 0 0 2.5px #4e35b1;pointer-events:none;touch-action:none}
#obsCapOutline i{pointer-events:auto}
#obsCapOutline[data-invalid]{box-shadow:0 0 0 2px #ff6168}
#obsCapOutline:focus-visible{outline:2px solid white;outline-offset:3px}
#obsFixedText{z-index:3}
#obsControls #obsModeCaptions[data-set]:after{content:"";width:5px;height:5px;border-radius:50%;background:#1a996e}
#obsCanvas:not([data-caption-edit]) .fixed-caption[data-muted]{display:none!important}
#obsCapHint{margin-left:auto;min-width:0;font-size:12px;font-weight:400;color:var(--muted)}
@media(min-width:791px){#panel[data-obs] #obsEditor{grid-template-columns:minmax(0,1fr) 276px;gap:16px}}
@media(max-height:740px){#obsControls #captionTools,#obsControls #obsCaptionPage{gap:4px}}
#obsControls #captionTools .cap-align span{grid-column:1/-1;margin-bottom:3px}
#obsControls #captionTools .cap-align svg{width:17px;height:17px;stroke-width:1.9}
#obsControls #captionTools :is(#capCoords,#capStyle,#capEdge,#capMotion){display:grid;gap:7px}
#obsControls #capCoords{grid-template-columns:repeat(4,minmax(0,1fr))}
#obsControls #capStyle{grid-template-columns:1fr 1.27fr 38px 38px 1.27fr}
#obsControls #capEdge{grid-template-columns:44px 1fr 96px}
#obsControls #capMotion{grid-template-columns:1fr 82px 96px}
#obsControls #captionTools #capWeight{display:block;cursor:pointer;margin:3px 0 0;padding:0}
#obsControls #capThickness{float:right;color:var(--muted);font-variant-numeric:tabular-nums}
#obsControls #captionTools :is(input,select):disabled{opacity:.46;cursor:default}
#obsControls #captionTools select{padding-right:25px!important;background-position:right 5px center;background-size:16px 16px}
#obsControls #captionTools input[type=number]{padding:2px 4px}
#capPresets{margin-top:10px}
#capPresetBar{display:flex;align-items:center;gap:10px;margin-bottom:6px;font-weight:600;font-size:13px}
#capPresetBar button{font-weight:500;color:var(--purple);height:24px;border:0;padding:2px 4px;font-size:13px}
#capPresetBar button:disabled{color:var(--muted)}
#capPresetBar #capRevert{margin-left:auto}
#capPresetGrid{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:7px}
#capPresetGrid button{position:relative;overflow:hidden;height:51px;background:#191c30;border:0;padding:0;border-radius:7px}
#capPresetGrid button:hover{background:#282d48;box-shadow:0 0 0 2px #b4a5f3}
#capPresetGrid button[aria-pressed=true]{box-shadow:0 0 0 2px var(--purple)}
#capPresetGrid button[aria-pressed=true]::after{content:"✓";position:absolute;right:0;top:0;color:white;background:var(--purple);border-radius:0 0 0 6px;font:600 11px/16px system-ui;width:17px}
#capPresetGrid .cap-swatch{width:min(100%,158px);height:48px;display:block;position:relative;pointer-events:none}
@media(min-width:791px){
 #panel[data-obs]:has(#obsCaptionPage:not([hidden])){width:min(1120px,97vw)}
 #panel[data-obs] #obsEditor:has(#obsCaptionPage:not([hidden])){grid-template-columns:minmax(0,1fr) 322px}
 #obsEditor:has(#capPresets:not([hidden])) #obsWell{height:clamp(208px,calc(75dvh - 296px),406px)}
}
@media(max-height:740px){
 #capPresets{margin-top:4px}
 #capPresetGrid button{height:43px}
 #obsControls #obsCaptionPage :is(input:not([type=checkbox]),select){height:29px;margin-top:1px}
}
@media(max-width:940px){#capPresetGrid{gap:5px}}
@media(max-width:540px){#capPresetGrid{grid-template-columns:repeat(2,minmax(0,1fr))}}
</style>
<div class="row"><select id="obsCaptionPick" aria-label="字幕列表"></select><button type="button" id="obsCaptionAdd">＋ 新增</button>
 <button type="button" id="capDelete" aria-label="移除选中字幕">移除</button></div>
<div id="capBlank">暂无固定字幕</div>
<fieldset id="captionTools" hidden disabled>
 <div class="row">
   <input id="capText" type="text" placeholder="输入字幕文字" aria-label="字幕文字" autocomplete="off" spellcheck="false">
   <label class="walk-option" id="capWriting"><input type="checkbox" id="capVertical">竖排</label>
   <label class="walk-option" id="capVisible"><input type="checkbox" id="capEnabled">显示</label>
 </div>
 <div class="row">
   <div class="cap-align" role="group" aria-label="文字对齐" id="capTextAlign">
     <span>文字对齐</span>
     <button type="button" data-align="left" title="文字在字幕框内靠左" aria-label="文字在字幕框内靠左"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 4h18M3 9h11M3 14h18M3 19h13"/></svg></button>
     <button type="button" data-align="center" title="文字在字幕框内居中" aria-label="文字在字幕框内居中"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 4h18M7 9h10M3 14h18M6 19h12"/></svg></button>
     <button type="button" data-align="right" title="文字在字幕框内靠右" aria-label="文字在字幕框内靠右"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 4h18M10 9h11M3 14h18M8 19h13"/></svg></button>
   </div>
   <div class="cap-align" role="group" aria-label="字幕框位置" id="capBoxAlign">
     <span>字幕框位置</span>
     <button type="button" data-align="left" title="字幕框贴画布左边" aria-label="字幕框贴画布左边"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 3v18M7 5h14v5H7zM7 14h9v5H7z"/></svg></button>
     <button type="button" data-align="center" id="capCenter" title="字幕框在画布内水平居中" aria-label="字幕框在画布内水平居中"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2v3m0 5v4m0 5v3M3 5h18v5H3zM6 14h12v5H6z"/></svg></button>
     <button type="button" data-align="right" title="字幕框贴画布右边" aria-label="字幕框贴画布右边"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M21 3v18M3 5h14v5H3zM8 14h9v5H8z"/></svg></button>
   </div>
 </div>
 <div id="capCoords">
   <label>左侧 X<input type="number" id="capX" min="0" required></label>
   <label>顶部 Y<input type="number" id="capY" min="0" required></label>
   <label>框宽<input type="number" id="capWidth" min="48" required></label>
   <label>框高<input type="number" id="capHeight" min="24" required></label>
 </div>
 <div id="capStyle">
   <label>字号<input type="number" id="capFont" min="12" max="200" required></label>
   <label>填充<select id="capFill"><option value="solid">实色</option><option value="gradient">渐变</option><option value="hollow">镂空</option></select></label>
   <label>字色<input type="color" id="capColor"></label>
   <label>末色<input type="color" id="capEnd" title="渐变结束颜色"></label>
   <label>方向<select id="capDirection"><option value="horizontal">横向</option><option value="vertical">纵向</option><option value="diagonal">斜向</option></select></label>
 </div>
 <div id="capEdge">
   <label>描边<input type="color" id="capStroke"></label>
   <label>粗细 <span id="capThickness"></span><input type="range" id="capWeight" min="0" max="16" step="1" title="占字号的百分比，拉至 0 关闭描边"></label>
   <label>字效<select id="capShade"><option value="none">无</option><option value="shadow">投影</option><option value="glow">光晕</option><option value="depth">立体</option><option value="split">色差</option></select></label>
 </div>
 <div id="capMotion">
   <label>文字动效<select id="capEffect"><option value="still">常驻</option><option value="scroll">向左滚动</option><option value="typing">逐字出现</option><option value="shine">流光扫过</option><option value="flow">流动渐变</option><option value="glitch">故障抖动</option><option value="sparkle">星光闪耀</option><option value="fade">呼吸渐变</option><option value="float">上下浮动</option><option value="pulse">弹性缩放</option></select></label>
   <label>周期 (秒)<input type="number" id="capSeconds" min="1" max="30" required></label>
   <label>底色<select id="capBackground"><option value="none">透明</option><option value="dark">深色</option><option value="light">浅色</option></select></label>
 </div>
</fieldset>
<button type="button" id="obsCaptionUndo" hidden>撤销移除</button>`

// Presets are editing shortcuts. The persisted line contains explicit values
// so a later adjustment or an updated library cannot silently restyle a stream.
const plain={color:'#ffffff',background:'none',effect:'still',seconds:5}
const preset=(name,color,end_color,stroke,width,shade,effect,seconds,fill='gradient',direction='vertical')=>
  ({name,look:{color,background:'none',effect,seconds,style:{fill,end_color,direction,stroke,width,shade}}})
const presets=[
  preset('霓虹镂空','#94faff','#ff73fa','#5cf5ff',3,'glow','flow',5,'hollow'),
  preset('漫画描边','#fff67a','#ff9933','#4b2294',15,'depth','pulse',3),
  preset('极光渐变','#28fff1','#ff71ed','#361e77',5,'shadow','flow',4,'gradient','diagonal'),
  preset('鎏金流光','#ffffe0','#ed930f','#8f4009',8,'depth','shine',4),
  preset('电音故障','#ffffff','#8aeaff','#15142b',2,'split','glitch',3,'solid'),
  preset('烈焰光晕','#fffed3','#ff7634','#ff3511',5,'glow','float',3),
  preset('冰晶闪耀','#ffffff','#62caff','#2457c4',9,'depth','sparkle',3),
  preset('蜜桃立体','#fff4fd','#ff91ba','#bf285f',10,'depth','float',4)
]
const defaults=window.createCaptionLayer.defaults
const snapshot=({style,color,background,effect,seconds})=>({style,color,background,effect,seconds})
const sameLook=(a,b)=>Object.keys(plain).every(k=>a[k]===b[k])&&
  (!!a.style===!!b.style)&&(!a.style||Object.keys(a.style).every(k=>a.style[k]===b.style[k]))

function installLooks($,current,changed){
  $('#obsHint').insertAdjacentHTML('afterend',`
   <section id="capPresets" aria-label="一键样式" hidden>
     <div id="capPresetBar">一键样式
       <button type="button" id="capRevert" disabled>撤销样式</button>
       <button type="button" id="capDefault">恢复默认</button>
     </div>
     <div id="capPresetGrid"></div>
   </section>`)
  const section=$('#capPresets'),grid=$('#capPresetGrid')
  const undo=$('#capRevert'),reset=$('#capDefault'),history=new WeakMap()
  const keys={fill:$('#capFill'),end_color:$('#capEnd'),direction:$('#capDirection'),
    stroke:$('#capStroke'),width:$('#capWeight'),shade:$('#capShade')}
  const samples=[]
  function apply(look,remember=true){
    const item=current()
    if(!item||!look||$('#obsControls').disabled||sameLook(item,look))return
    if(remember){
      const stack=history.get(item)||[]
      stack.push(snapshot(item))
      if(stack.length>24)stack.shift()
      history.set(item,stack)
    }
    Object.assign(item,look)
    if(!look.style)delete item.style
    changed()
  }
  undo.onclick=()=>{
    const item=current()
    if(!item||$('#obsControls').disabled)return
    const stack=history.get(item)
    while(stack?.length&&sameLook(item,stack.at(-1)))stack.pop()
    if(stack?.length)apply(stack.pop(),false)
    else undo.disabled=true
  }
  reset.onclick=()=>apply(plain)
  function makeGrid(){
    const reduced=matchMedia('(prefers-reduced-motion: reduce)').matches
    for(const {name,look} of presets){
      const button=document.createElement('button')
      button.type='button'
      button.title=name
      button.setAttribute('aria-label',name)
      button.onclick=()=>apply(look)
      const sample=document.createElement('span'),host=document.createElement('span')
      sample.className='cap-swatch'
      sample.setAttribute('aria-hidden','true')
      sample.append(host)
      button.append(sample)
      grid.append(button)
      const layer=window.createCaptionLayer(host)
      layer.update([{...look,text:name,font_size:25,enabled:true,rect:{x:0,y:0,width:148,height:48}}])
      if(reduced)host.getAnimations({subtree:true}).forEach(a=>a.pause())
      samples.push({button,host,look})
    }
  }
  function fit(){
    if(!samples.length||section.hidden)return
    const scale=Math.min(1,samples[0].button.clientWidth/148)
    for(const {host} of samples)Object.assign(host.style,{left:'50%',top:'50%',width:'148px',height:'48px',
      transform:'scale('+scale+') translate(-50%,-50%)'})
  }
  function sync(item,editing){
    section.hidden=!editing||!item
    if(section.hidden)return
    if(!samples.length)makeGrid()
    const style=item.style||defaults(item)
    keys.width.min=style.fill==='hollow'?1:0
    for(const [key,node] of Object.entries(keys)){
      if(node.value!==String(style[key]))node.value=style[key]
    }
    $('#capThickness').textContent=style.width+'%'
    $('#capColor').disabled=style.fill==='hollow'
    keys.end_color.disabled=style.fill!=='gradient'&&item.effect!=='flow'
    keys.direction.disabled=style.fill!=='gradient'
    undo.disabled=!history.get(item)?.length
    reset.disabled=sameLook(item,plain)
    for(const {button,look} of samples)button.setAttribute('aria-pressed',String(sameLook(item,look)))
  }
  for(const [key,node] of Object.entries(keys)){
    const change=()=>{
      const item=current()
      if(!item)return
      const style={...(item.style||defaults(item)),[key]:node.type==='range'?node.valueAsNumber:node.value}
      if(key==='fill'&&style.fill==='hollow'){
        if(!item.style||!style.width||style.stroke==='#101120')style.stroke=item.color
        style.width=Math.max(1,Math.min(4,style.width||3))
      }
      if(key==='fill'&&style.fill==='solid'&&item.effect==='flow')item.effect='still'
      item.style=style
      changed()
    }
    node.onchange=change
    if(node.type==='color'||node.type==='range')node.oninput=change
  }
  return {sync,fit}
}

window.installCaptionEditor=($,box,clamp,changed)=>{
 const host=$('#obsFixedText'),outline=$('#obsCapOutline'),page=$('#obsCaptionPage')
 const picker=$('#obsCaptionPick'),add=$('#obsCaptionAdd'),undo=$('#obsCaptionUndo')
 const tools=$('#captionTools'),input=$('#capText')
 const layer=window.createCaptionLayer(host,true)
 const coords={x:$('#capX'),y:$('#capY'),width:$('#capWidth'),height:$('#capHeight')}
 const fields={font_size:$('#capFont'),effect:$('#capEffect'),color:$('#capColor'),
   seconds:$('#capSeconds'),background:$('#capBackground'),enabled:$('#capEnabled'),vertical:$('#capVertical')}
 const textButtons=$('#capTextAlign').querySelectorAll('button')
 const boxButtons=$('#capBoxAlign').querySelectorAll('button')
 const anchors=r=>({left:0,center:Math.round((canvas.width-r.width)/2),right:canvas.width-r.width})
 const max=12
 let canvas,lines=[],selected=-1,removed=null,drag=null,composing=false,editing=false,labels=''
 const current=()=>lines[selected]
 const looks=installLooks($,current,changed)
 const values=()=>lines.filter(v=>v.text.trim())
 const load=list=>{lines=structuredClone(list||[]);selected=lines.length?0:-1;removed=null;labels=''}
 const home=()=>({x:canvas.x,y:canvas.y,width:canvas.size,height:canvas.size})
 const crosses=(r,b)=>r.x<b.x+b.width+4&&r.x+r.width+4>b.x&&r.y<b.y+b.height+4&&r.y+r.height+4>b.y
 function problem(){
    for(const [i,line] of lines.entries()){
      if(!line.text.trim())continue
      if([...line.text].length>120||/[\u0000-\u001f\u007f-\u009f\u2028-\u202e\u2066-\u2069]/u.test(line.text))
        return '第 '+(i+1)+' 条字幕只能输入一行，最多 120 字'
      if(line.enabled&&crosses(line.rect,home()))return '第 '+(i+1)+' 条字幕与宠物起点太近，请留出 4 像素'
    }
    return ''
 }
 function fit(){
   if(!canvas)return
   looks.fit()
   host.style.width=canvas.width+'px'
   host.style.height=canvas.height+'px'
   host.style.transform='scale('+(box.getBoundingClientRect().width/canvas.width)+')'
 }
 function position(){
   const item=current()
   outline.hidden=!item||!editing
   if(outline.hidden)return
   const r=item.rect
   Object.assign(outline.style,{left:r.x*100/canvas.width+'%',top:r.y*100/canvas.height+'%',
     width:r.width*100/canvas.width+'%',height:r.height*100/canvas.height+'%'})
   outline.toggleAttribute('data-invalid',item.enabled&&crosses(r,home()))
 }
 function update(layout,active){
   canvas=layout
   editing=active
   const item=current()
   page.hidden=page.disabled=!editing
   box.toggleAttribute('data-caption-edit',editing)
   $('#obsModeCaptions').setAttribute('aria-pressed',String(editing))
   $('#obsModeCaptions').toggleAttribute('data-set',lines.some(v=>v.enabled&&v.text.trim()))
   const names=lines.map((v,i)=>(i+1)+' · '+(v.enabled?'':'[隐藏] ')+(v.text.trim()||'新字幕'))
   if(!names.length)names.push('字幕列表')
   const version=JSON.stringify(names)
   if(labels!==version){
     labels=version
     picker.replaceChildren(...names.map((v,i)=>new Option(v,String(i))))
   }
   picker.disabled=$('#capDelete').disabled=!item
   picker.selectedIndex=Math.max(0,selected)
   add.disabled=lines.length>=max
   undo.hidden=!removed||lines.length>=max
   $('#capBlank').hidden=!!item
   tools.hidden=tools.disabled=!item
   looks.sync(item,editing)
   if(item){
     const r=item.rect
     const limits={x:canvas.width-r.width,y:canvas.height-r.height,width:canvas.width-r.x,height:canvas.height-r.y}
     if(!composing&&input.value!==item.text)input.value=item.text
     for(const [key,node] of Object.entries(coords)){
       node.max=limits[key]
       if(node.value!==String(r[key]))node.value=r[key]
     }
     for(const [key,node] of Object.entries(fields)){
       if(node.type==='checkbox')node.checked=item[key]
       else if(node.value!==String(item[key]))node.value=item[key]
     }
     fields.seconds.disabled=item.effect==='still'
     const positions=anchors(r)
     $('#capTextAlign').toggleAttribute('data-vertical',!!item.vertical)
     const direction=item.vertical?{left:'靠上',center:'居中',right:'靠下'}:{left:'靠左',center:'居中',right:'靠右'}
     const scroll=fields.effect.querySelector('[value=scroll]')
     const label=item.vertical?'向上滚动':'向左滚动'
     if(scroll.textContent!==label)scroll.textContent=label
     for(const b of textButtons){
       b.title='文字在字幕框内'+direction[b.dataset.align]
       b.setAttribute('aria-label',b.title)
       b.setAttribute('aria-pressed',String(b.dataset.align===(item.align||'center')))
     }
     for(const b of boxButtons){
       b.disabled=r.width===canvas.width
       b.setAttribute('aria-pressed',String(!b.disabled&&r.x===positions[b.dataset.align]))
     }
   }
   // Limit all effects to the very same box used for collision detection.
   layer.update(lines)
   for(const node of host.children){
      const line=lines[Number(node.dataset.index)]
      node.toggleAttribute('data-muted',!line.enabled)
      node.style.pointerEvents=editing?'auto':'none'
      node.style.zIndex=editing&&Number(node.dataset.index)===selected?'1':''
   }
   position()
   fit()
 }
 function resize(before,after){
   const fx=after.width/before.width,fy=after.height/before.height
   for(const item of lines){
     const r=item.rect
     r.width=clamp(r.width*fx,48,after.width)
     r.height=clamp(r.height*fy,24,after.height)
     r.x=clamp(r.x*fx,0,after.width-r.width)
     r.y=clamp(r.y*fy,0,after.height-r.height)
     item.font_size=clamp(item.font_size*Math.min(fx,fy),12,200)
   }
   removed=null
 }
 function newRect(){
   const {width:w,height:h}=canvas
   const short=Math.min(w,h)
   const height=clamp(short*.082,34,120)
   const pad=clamp(short*.055,8,80)
   const occupied=lines.filter(v=>v.enabled).map(v=>v.rect)
   let fallback
   for(const scale of [.56,.38,.25]){
     const width=clamp(w*scale,48,w-2*pad)
     for(let y=pad;y+height<=h;y+=height+Math.ceil(pad/4)){
       for(const x of [Math.round((w-width)/2),pad,w-width-pad]){
         const r={x,y,width,height}
         if(crosses(r,home()))continue
         if(!occupied.some(b=>crosses(r,b)))return r
         fallback??=r
       }
     }
   }
   return fallback||{x:0,y:0,width:Math.round(w/2),height}
 }
 picker.onchange=()=>{selected=Number(picker.value);changed()}
 add.onclick=()=>{
   if(!canvas||lines.length>=max)return
   selected=lines.findIndex(v=>!v.text.trim())
   if(selected===-1){
      const rect=newRect()
      selected=lines.length
      lines.push({rect,text:'',enabled:true,font_size:clamp(rect.height*.6,16,96),
         ...plain})
   }
   changed()
   input.focus()
 }
 $('#capDelete').onclick=()=>{
   if(!current())return
   removed={at:selected,item:lines.splice(selected,1)[0]}
   selected=Math.min(selected,lines.length-1)
   changed()
   undo.focus()
 }
 undo.onclick=()=>{
   if(!removed||lines.length>=max)return
   selected=removed.at
   lines.splice(selected,0,removed.item)
   removed=null
   changed()
   input.focus()
 }
 for(const button of textButtons)button.onclick=()=>{
   const item=current()
   if(button.dataset.align==='center')delete item.align
   else item.align=button.dataset.align
   changed()
 }
 for(const button of boxButtons)button.onclick=()=>{
   const r=current().rect
   r.x=anchors(r)[button.dataset.align]
   changed()
 }
 input.oncompositionstart=()=>{composing=true}
 input.oncompositionend=()=>{composing=false;input.oninput()}
 input.oninput=()=>{if(current()&&!composing){current().text=input.value;changed()}}
 input.onkeydown=e=>{if(e.key==='Enter'&&!e.isComposing){e.preventDefault();input.blur()}}
 for(const [key,node] of Object.entries(coords)){
   node.onchange=()=>{
     const r=current().rect
     if(node.value)r[key]=clamp(node.valueAsNumber,+node.min,+node.max)
     changed()
   }
 }
 for(const [key,node] of Object.entries(fields)){
   const change=()=>{
      const item=current()
      if(key==='vertical'&&!node.checked)delete item.vertical
      else if(node.type==='checkbox')item[key]=node.checked
      else if(node.type==='number'){if(node.value)item[key]=clamp(node.valueAsNumber,+node.min,+node.max)}
      else item[key]=node.value
      if(key==='effect'&&item.effect==='flow'){
         const style=item.style||defaults(item)
         item.style={...style,fill:style.fill==='solid'?'gradient':style.fill}
      }
      changed()
   }
   node.onchange=change
   if(node.type==='color')node.oninput=change
 }
 function move(r,dx,dy){
   current().rect={...r,x:clamp(r.x+dx,0,canvas.width-r.width),y:clamp(r.y+dy,0,canvas.height-r.height)}
 }
 outline.onkeydown=e=>{
   const delta={ArrowUp:[0,-1],ArrowDown:[0,1],ArrowLeft:[-1,0],ArrowRight:[1,0]}[e.key]
   if(!delta||!current()||!editing)return
   e.preventDefault()
   const step=e.shiftKey?10:1
   move(current().rect,delta[0]*step,delta[1]*step)
   changed()
 }
 host.onpointerdown=outline.onpointerdown=e=>{
   if(!editing||e.button!==0||drag||$('#obsControls').disabled)return
   const node=e.target.closest('.fixed-caption')
   if(node)selected=Number(node.dataset.index)
   if(!current())return
   e.preventDefault()
   drag={id:e.pointerId,handle:e.target.dataset.handle,x:e.clientX,y:e.clientY,rect:{...current().rect}}
   outline.setPointerCapture(e.pointerId)
   outline.focus({preventScroll:true})
   changed()
 }
 outline.onpointermove=e=>{
   if(!drag||drag.id!==e.pointerId)return
   const r=drag.rect,h=drag.handle,b=box.getBoundingClientRect()
   const dx=(e.clientX-drag.x)*canvas.width/b.width,dy=(e.clientY-drag.y)*canvas.height/b.height
   if(h){
     const west=h.endsWith('w'),north=h.startsWith('n')
     const x=west?clamp(r.x+dx,0,r.x+r.width-48):r.x
     const y=north?clamp(r.y+dy,0,r.y+r.height-24):r.y
     const right=west?r.x+r.width:clamp(r.x+r.width+dx,x+48,canvas.width)
     const bottom=north?r.y+r.height:clamp(r.y+r.height+dy,y+24,canvas.height)
     current().rect={x,y,width:right-x,height:bottom-y}
   }else move(r,dx,dy)
   changed()
 }
 outline.onpointerup=outline.onlostpointercapture=outline.onpointercancel=e=>{
    if(!drag||drag.id!==e.pointerId)return
    drag=null
    changed()
 }
 return {load,values,update,resize,fit,problem,editing:()=>!!drag||composing}
}
})()
