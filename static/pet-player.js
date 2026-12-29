// Single renderer for the muted workbench, action editor and server-side
// OBS renderer. Only this built-in artwork is markup. User assets are PNGs.
;(() => {
// One path for both the muted preview and the server renderer. Coordinates
// are in source pixels. Absolute time prevents a late frame or a reopened
// page from replaying a walk or leaving the pet halfway to the target.
window.petWalkAt=(layout,walk,extra=0)=>{
 const a=layout?.walk_area
 if(!a||!walk)return null
 // Only the local editor trial needs a clock and a path calculation.
 if(walk.position)return {x:walk.position[0],y:walk.position[1],left:walk.left??(walk.to[0]<walk.from[0]),
   moving:walk.elapsed_ms<walk.duration_ms,elapsed:walk.elapsed_ms,manual:!!walk.manual}
 if(!(walk.duration_ms>0))return null
 const elapsed=Math.max(0,walk.elapsed_ms+extra)
 const t=Math.min(1,elapsed/walk.duration_ms)
 // Ramp up and down briefly. Most of the motion is constant speed.
 const k=.14
 const progress=(t<k?t*t/(2*k):t>1-k?1-k-(1-t)*(1-t)/(2*k):t-k/2)/(1-k)
 if(walk.points?.length>2){
   const points=walk.points, lengths=points.slice(1).map(([x,y],i)=>Math.hypot(x-points[i][0],y-points[i][1]))
   let remaining=progress*lengths.reduce((a,b)=>a+b,0)
   let i=0
   while(i<lengths.length-1&&remaining>lengths[i])remaining-=lengths[i++]
   const start=points[i],end=points[i+1]
   const pos=start.map((v,j)=>Math.round(v+(end[j]-v)*remaining/lengths[i]))
   return {x:pos[0],y:pos[1],left:end[0]<start[0],moving:t<1,elapsed}
 }
 const axis=(i,lo,length)=>Math.max(lo,Math.min(lo+length-layout.size,
    Math.round(walk.from[i]+(walk.to[i]-walk.from[i])*progress)))
 return {x:axis(0,a.x,a.width),y:axis(1,a.y,a.height),left:walk.to[0]<walk.from[0],
   moving:t<1,elapsed}
}
window.createPetPlayer=(stage,current,bitmap,onMotion)=>{
 const figure=stage.querySelector('#petFigure')
 figure.innerHTML=`<style>
#body{transform-origin:120px 210px;animation:breathe 3s ease-in-out infinite}
#wave{transform-origin:183px 165px}
#petFigure[data-left] :is(#pet,#petCanvas){scale:-1 1}
#petFigure[data-walking] #body{animation:pet-step .32s ease-in-out infinite}
#petFigure[data-walking] .foot-a,#petFigure[data-walking] .foot-b{animation:pet-foot .64s ease-in-out infinite}
#petFigure[data-walking] .foot-b{animation-delay:-.32s}
@keyframes pet-foot{0%,100%{transform:translate(-6px,0)}25%{transform:translate(0,-10px)}50%{transform:translate(6px,0)}}
@keyframes pet-step{50%{transform:translateY(-5px)}}
#petFigure[data-step] #petCanvas{transform-origin:50% 100%;animation:pet-stride .32s ease-in-out infinite}
@keyframes pet-stride{0%,100%{transform:scale(.995,.961)}50%{transform:translateY(-2.6%) scale(.975,.974)}}
.happy #eyes,.happy #mouth{display:none}
#smile{display:none}.happy #smile{display:block}
@keyframes breathe{50%{transform:scale(1.012,.978)}}
@keyframes wave{from{transform:rotate(-20deg)}to{transform:rotate(30deg)}}
@keyframes jump{50%{transform:translateY(-13px) rotate(-4deg)}}
#petFigure .wave #wave{animation:wave calc(var(--period) / 4) ease-in-out var(--delay) 4 alternate}
#petFigure .happy #body{animation:jump calc(var(--period) / 2) ease-in-out var(--delay) 2}
#petFigure .nod #face{animation:pet-nod calc(var(--period) / 2) ease-in-out var(--delay) 2;transform-origin:120px 141px}
#petFigure .bow #body{animation:pet-bow var(--period) ease-in-out var(--delay)}
#petFigure .shake #face{animation:pet-shake var(--period) ease-in-out var(--delay);transform-origin:120px 123px}
.bow #eyes{transform-origin:120px 94px;transform:scaleY(.1)}
@keyframes pet-nod{50%{transform:translateY(9px) scale(1.01,.93)}}
@keyframes pet-bow{35%,65%{transform:scale(1.05,.76) skewX(-5deg)}}
@keyframes pet-shake{15%,55%{transform:translateX(-9px) rotate(-6deg)}35%,75%{transform:translateX(9px) rotate(6deg)}}
</style><canvas id="petCanvas" role="img" hidden></canvas>
<svg id="pet" viewBox="0 0 240 222" aria-label="戴着紫色耳机的白猫" role="img" stroke="#433950" stroke-width="3.4">
<defs>
<linearGradient id="fur" x2=".15" y2="1"><stop stop-color="#fff"/><stop offset=".72" stop-color="#fffcf8"/><stop offset="1" stop-color="#e6dcf3"/></linearGradient>
<linearGradient id="band" x2=".6" y2="1"><stop stop-color="#cabaff"/><stop offset="1" stop-color="#8260ee"/></linearGradient>
<g id="eye" fill="#42334b" stroke="none"><ellipse rx="8" ry="11"/><circle cx="-2" cy="-4" r="3" fill="white"/><circle cx="3" cy="5" r="1.6" fill="#ba94e8"/></g>
<path id="star" d="M0-12Q1-1 10 0Q1 2 0 12Q-2 2-10 0Q-1-2 0-12Z"/>
</defs>
<ellipse cx="120" cy="207" rx="79" ry="9" fill="#c9b9eb" opacity=".6" stroke="none"/>
<g stroke-width="2"><use href="#star" x="24" y="79" fill="#ffd86c" stroke="#efaf45"/><use href="#star" x="216" y="48" fill="#b299ff" stroke="#956ee7"/><use href="#star" transform="translate(206 87) scale(.55)" fill="#ffcb6e" stroke="#eda345"/></g>
<g id="body">
<path fill="url(#fur)" d="M81 179Q37 201 39 166C40 145 18 146 18 167Q21 213 87 200Z"/>
<path fill="url(#fur)" d="M80 132Q54 175 78 196Q113 210 164 196Q188 170 156 129Z"/>
<ellipse class="foot-a" fill="url(#fur)" cx="88" cy="194" rx="20" ry="14"/><ellipse class="foot-b" fill="url(#fur)" cx="152" cy="194" rx="20" ry="14"/>
<path fill="url(#band)" d="M77 137L165 137Q152 157 121 164Q88 158 77 137Z"/>
<circle fill="#ffcf60" cx="120" cy="162" r="9"/><path d="M117 164h6" stroke-width="2"/>
<g id="face"><path fill="url(#band)" d="M42 99C31-13 208-14 198 99L186 98C190 3 48 4 55 98Z"/>
<path fill="url(#fur)" d="M54 72Q51 25 62 19Q72 14 99 43Q120 38 141 43Q173 13 180 21Q190 28 185 75C221 131 168 150 120 150C64 150 22 125 54 72Z"/>
<path fill="#ffb7be" stroke="none" d="M64 60Q61 34 67 32L86 49ZM176 60Q179 34 173 32L154 49Z"/>
<path d="M107 44l3 10m10-12v14m13-12-3 10" stroke="#e5daf1" stroke-width="6"/>
<g fill="url(#band)"><rect x="32" y="82" width="26" height="48" rx="13" transform="rotate(-8 45 106)"/><rect x="182" y="82" width="26" height="48" rx="13" transform="rotate(8 195 106)"/></g>
<path d="M40 94l2 13m157-13-2 13" stroke="#ecdeff" stroke-width="4"/>
<g stroke="none" fill="#ffb7c1"><ellipse cx="78" cy="112" rx="12" ry="6"/><ellipse cx="162" cy="112" rx="12" ry="6"/></g>
<g id="eyes"><use href="#eye" x="90" y="94"/><use href="#eye" x="150" y="94"/></g>
<path id="mouth" d="M109 111q5 9 11 0q6 9 11 0"/>
<g id="smile"><path d="M82 96q8-13 16 0m44 0q8-13 16 0"/><path fill="#fd98a5" d="M109 110h22q-11 26-22 0Z"/></g>
<path d="M197 125Q194 142 154 139"/><rect x="141" y="133" width="22" height="11" rx="5" fill="#8061c9"/>
</g><path fill="url(#fur)" d="M76 151Q52 182 81 184Q95 182 92 162"/>
<g id="wave"><path fill="url(#fur)" d="M150 169Q154 187 178 175Q204 154 187 141Q172 130 158 152"/><g fill="#ffaeb7" stroke="none"><ellipse cx="175" cy="158" rx="7" ry="5"/><circle cx="171" cy="149" r="2"/><circle cx="178" cy="147" r="2"/><circle cx="184" cy="151" r="2"/></g></g>
</g></svg>`
 const cat=figure.querySelector('#pet'), canvas=figure.querySelector('#petCanvas')
 const poses=['idle','wave','happy','nod','bow','shake']
 function standby(revision,anchor){
    figure.style.backgroundImage=revision?"url('/api/models/pets/idle/"+encodeURIComponent(revision)+"')":''
    figure.style.backgroundPosition=anchor?anchor.join('% ')+'%':''
 }
 let frameTimer, request
 // An immutable URL per row lets a reloaded or discarded tab reuse each
 // completed strip. Keep a partial sheet in memory across transport retries.
 let partial
 function cancelImage(){
    request?.abort()
    request=null
 }
 function releaseImage(){
    cancelImage()
    partial=null
 }
 async function loadImage(asset,onProgress,onIdle){
    cancelImage()
    const controller=new AbortController()
    request=controller
    const {signal}=controller
    const {rows,columns,actions}=current()
    const idle=new Set(actions.find(m=>m.id==='idle').frames.map(i=>Math.floor(i/columns)))
    if(!partial||partial.id!==asset){
       partial={id:asset,ready:new Set(),sheet:document.createElement('canvas')}
    }
    const {ready,sheet}=partial
    const queue=[...new Set([...idle,...Array.from({length:rows},(_,i)=>i)])].filter(r=>!ready.has(r))
    const fractions=Array.from({length:rows},(_,i)=>ready.has(i)?1:0)
    let displayed=false
    const update=()=>{
       if(signal.aborted)return
       if(!displayed&&Array.from(idle).every(r=>ready.has(r))){
          displayed=true
          onIdle?.(sheet)
       }
       onProgress?.(Math.floor(fractions.reduce((a,b)=>a+b,0)*100/rows))
    }
    const read=async row=>{
       let timer
       // Hidden tabs may suspend both network events and timers. Give a
       // returning page a fresh stall window without cancelling its work.
       const arm=()=>{
          clearTimeout(timer)
          if(!document.hidden)timer=setTimeout(()=>{if(!document.hidden)controller.abort()},30000)
       }
       signal.addEventListener('abort',()=>clearTimeout(timer),{once:true})
       document.addEventListener('visibilitychange',arm)
       arm()
       try{
          const url='/api/models/pets/strips/'+encodeURIComponent(asset)+'/'+row
          const res=await fetch(url,{signal,cache:'force-cache',redirect:'error',credentials:'omit',
             priority:idle.has(row)?'high':'low'})
          if(!res.ok||!res.body)throw new Error('image unavailable')
          const reader=res.body.getReader(),chunks=[]
          const total=Number(res.headers.get('Content-Length'))
          let size=0
          for(;;){
             const {done,value}=await reader.read()
             if(signal.aborted)throw new Error('cancelled')
             arm()
             if(done)break
             size+=value.byteLength
             if(size>16*1024*1024)throw new Error('image too large')
             chunks.push(value)
             if(total>0){fractions[row]=Math.min(.98,size/total);update()}
          }
          const source=await createImageBitmap(new Blob(chunks,{type:'image/png'}))
          try{
             if(signal.aborted)throw new Error('cancelled')
             const {width:w,height:h}=source
             if(w>4096||h*rows>4096||w%columns!==0||w<columns*8||h<8)throw new Error('invalid image')
             if(!ready.size){sheet.width=w;sheet.height=h*rows}
             if(w!==sheet.width||h*rows!==sheet.height)throw new Error('inconsistent image')
             sheet.getContext('2d').drawImage(source,0,row*h)
             ready.add(row)
             fractions[row]=1
             update()
          }finally{source.close()}
       }finally{
          clearTimeout(timer)
          document.removeEventListener('visibilitychange',arm)
       }
    }
    const worker=async()=>{
       while(queue.length&&!signal.aborted)await read(queue.shift())
    }
    const cancelled=new Promise((_,reject)=>{
       signal.addEventListener('abort',()=>reject(new Error('image interrupted')),{once:true})
    })
    try{
       update()
       await Promise.race([Promise.all([worker(),worker()]),cancelled])
       if(signal.aborted||ready.size!==rows)throw new Error('incomplete pet')
       return sheet
    }finally{
       if(!signal.aborted&&ready.size!==rows)controller.abort()
       if(request===controller)request=null
    }
 }
 // When resuming a visible page, jump to the current frame. Never replay
 // earlier actions just because several rows arrived between two polls.
 function draw(target,index,thumbnail=false){
    const {columns,rows}=current(), image=bitmap()
    const w=image.width/columns,h=image.height/rows
    const scale=thumbnail?Math.min(1,88/w,80/h):1
    const tw=Math.max(1,Math.round(w*scale)),th=Math.max(1,Math.round(h*scale))
    if(target.width!==tw||target.height!==th){target.width=tw;target.height=th}
    const ctx=target.getContext('2d')
    ctx.clearRect(0,0,tw,th)
    ctx.drawImage(image,(index%columns)*w,Math.floor(index/columns)*h,w,h,0,0,tw,th)
 }
 function frame(index,ms,elapsed){
    stage.dataset.frame=index
    if(bitmap()){draw(canvas,index);return}
    cat.removeAttribute('class')
    cat.style.setProperty('--period',ms+'ms')
    cat.style.setProperty('--delay',-elapsed+'ms')
    void cat.getBoundingClientRect()
    cat.setAttribute('class',poses[index])
 }
 function walk(pose){
    const motions=current().actions
    const cycle=motions.find(a=>a.id==='walk')
    const idle=motions.find(a=>a.id==='idle')
    figure.toggleAttribute('data-left',pose.left)
    figure.toggleAttribute('data-step',!cycle)
    figure.setAttribute('data-walking','')
    play(cycle||{...idle,id:'walk',label:'行走'},pose.elapsed,true,true)
 }
 function play(motion,elapsed=0,preview=false,loop=false,synced=false){
    if(!loop||motion?.id!=='walk'){
       figure.removeAttribute('data-left')
       figure.removeAttribute('data-step')
       figure.removeAttribute('data-walking')
    }
    clearTimeout(frameTimer)
    if(!motion||!current()||cat.hasAttribute('hidden')&&!bitmap())return
    const idle=loop||motion.id==='idle'&&!preview
    stage.dataset.action=motion.id
    onMotion?.(motion,idle&&motion.id!=='walk')
    const ms=motion.frame_ms,total=motion.frames.length*ms,start=performance.now()-elapsed
    // For voiced gestures the encoder supplies the exact offset of each
    // frame. A browser timer must never jump to idle between two loops.
    if(synced){
       frame(motion.frames[Math.floor(elapsed/ms)%motion.frames.length],ms,elapsed%ms)
       return
    }
    const step=()=>{
       const passed=Math.max(0,Math.floor(performance.now()-start))
       if(!idle&&passed>=total){play(current().actions.find(m=>m.id==='idle'));return}
       const n=Math.floor(passed/ms)%motion.frames.length
       frame(motion.frames[n],ms,passed%ms)
       if(!idle||motion.frames.length>1)frameTimer=setTimeout(step,ms-passed%ms)
    }
    step()
 }
 return {cat,canvas,play,walk,draw,standby,loadImage,cancelImage,releaseImage,stop:()=>clearTimeout(frameTimer)}
}
})()
