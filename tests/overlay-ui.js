// The encoder's blank page has no HTTP access, credentials or audio sink.
if(location.href!=='about:blank')throw Error('offline only')
document.documentElement.innerHTML=overlayPage
globalThis.overlayResult=''
globalThis.checkOverlay=async()=>{
  const check=(ok,what)=>{if(!ok)throw Error(what)}
  const stage=document.querySelector('.stage'),figure=stage.querySelector('#petFigure')
  const bubble=stage.querySelector('#petBubble')
  const layout={width:1366,height:768,x:1070,y:492,size:256,color:'green'}
  const box=()=>figure.getBoundingClientRect()
  const pet={builtin:true,anchor:[50,100],bubble:[50,0],columns:6,rows:1,
     actions:[{id:'idle',frames:[0],frame_ms:1500},{id:'wave',frames:[1],frame_ms:700},{id:'happy',frames:[2],frame_ms:800}]}
  window.setStreamPet(pet,null)
  window.streamFrame(layout,null)
  check(!stage.querySelector('#pet').hasAttribute('hidden'),'builtin')
  check(box().width===layout.size&&box().x===layout.x&&box().y===layout.y,'source pixels')
  const text='<img onerror=1> 你好 '+'观众'.repeat(50)
  window.streamFrame(layout,{type:'bubble',text,id:'one'})
  check(!bubble.hidden&&bubble.textContent===text&&!bubble.children.length,'escaped text')
  check(bubble.scrollWidth<=bubble.clientWidth&&bubble.getBoundingClientRect().bottom<=box().top,'long caption')
  check(box().height===layout.size&&box().top===layout.y,'unmoved')
  window.streamFrame(layout,{type:'animate',action:'wave',elapsed_ms:30,id:'two'})
  check(bubble.hidden&&stage.dataset.action==='wave','motion')
  window.streamFrame(layout,{type:'animate',action:'wave',elapsed_ms:2000,id:'three'})
  check(stage.dataset.action==='idle','no replay')
  const moved={...layout,x:0,y:0,color:'blue',size:192}
  window.streamFrame(moved,{type:'speak',audio:true,text:'模拟播报',id:'four'})
  check(box().x===0&&box().y===0&&box().width===192,'move')
  check(bubble.getBoundingClientRect().top>=box().bottom&&stage.hasAttribute('data-talking'),'below pet')
  check(document.body.style.backgroundColor==='rgb(0, 0, 255)','key color')
  const speaking={type:'speak',audio:true,text:'模拟播报',id:'four'}
  window.streamFrame(moved,{...speaking,gesture:'wave',elapsed_ms:50},null)
  check(stage.dataset.action==='wave'&&!bubble.hidden&&bubble.textContent==='模拟播报','speech with simultaneous gesture')
  window.streamFrame(moved,{...speaking,gesture:'wave',caption:false,elapsed_ms:120},null)
  check(stage.dataset.action==='wave'&&bubble.hidden,'speech with gesture without captions')
  window.streamFrame(moved,{type:'bubble',text:'模拟气泡',id:'pair',gesture:'happy',elapsed_ms:100},null)
  check(stage.dataset.action==='happy'&&!bubble.hidden&&bubble.textContent==='模拟气泡','bubble with simultaneous gesture')
  window.streamFrame(moved,{...speaking,gesture:'wave',gesture_index:0,gesture_elapsed_ms:650,elapsed_ms:650},null)
  check(stage.dataset.action==='wave'&&!bubble.hidden,'first pose of spoken group')
  await new Promise(resolve=>setTimeout(resolve,100))
  check(stage.dataset.action==='wave','no timer-driven gap before the next audio frame')
  pet.actions.push({id:'cheer',frames:[1,2],frame_ms:80})
  for(const [clock,cell] of [[0,1],[100,2],[160,1],[280,2],[320,1]]){
    window.streamFrame(moved,{...speaking,gesture:'cheer',gesture_index:0,gesture_elapsed_ms:clock%160,elapsed_ms:clock})
    check(+stage.dataset.frame===cell&&stage.dataset.action==='cheer','seeking repeated gesture by audio clock')
  }
  window.streamFrame(moved,{...speaking,gesture:'happy',gesture_index:1,gesture_elapsed_ms:200,elapsed_ms:900},null)
  check(stage.dataset.action==='happy'&&bubble.textContent==='模拟播报','pose uses its own clock with one caption')
  window.streamFrame(moved,speaking,null,{id:'tap1',action:'wave',elapsed_ms:0})
  check(stage.dataset.action==='wave'&&!bubble.hidden&&bubble.textContent==='模拟播报','manual pose keeps speech caption')
  window.streamFrame(moved,speaking,null,{id:'tap2',action:'happy',elapsed_ms:0})
  check(stage.dataset.action==='happy'&&!stage.hasAttribute('data-talking'),'new manual replaces old')
  window.streamFrame(moved,speaking,null,null)
  check(stage.hasAttribute('data-talking')&&!bubble.hidden,'voice pose resumes')
  window.streamFrame(moved,null)
  window.streamFrame(moved,null,null,{id:'tap3',action:'wave',elapsed_ms:0})
  check(stage.dataset.action==='wave'&&bubble.hidden,'manual while idle')
  window.streamFrame(moved,null)
  check(bubble.hidden&&!stage.hasAttribute('data-talking'),'return to idle')
  const walk={from:[1070,492],to:[300,320],duration_ms:1900,elapsed_ms:0}
  const area={...layout,walk_area:{x:300,y:320,width:1026,height:428}}
  window.streamFrame(area,null,{...walk,position:[700,340],elapsed_ms:800})
  check(box().x===700&&box().y===340&&stage.dataset.action==='walk','idle walk without assistant')
  window.streamFrame(area,null,{...walk,position:[700,340],elapsed_ms:0,duration_ms:0})
  check(box().x===700&&box().y===340&&stage.dataset.action==='idle','stop at current position')
  const marker={type:'walk',id:'five'}
  const positions=[]
  for(let elapsed=0;elapsed<1900;elapsed+=100){
    window.streamFrame(area,marker,{...walk,elapsed_ms:elapsed})
    const r=box()
    check(r.x>=300&&r.right<=1326&&r.y>=320&&r.bottom<=748,'walk exceeded bounds')
    check(stage.dataset.action==='walk'&&figure.hasAttribute('data-left'),'direction and fallback')
    positions.push(r.x)
  }
  check(new Set(positions).size>=17&&positions.every((x,i)=>i===0||positions[i-1]>=x),'smooth and monotone')
  walk.elapsed_ms=1900
  window.streamFrame(area,marker,walk)
  check(stage.dataset.action==='idle'&&box().x===300&&box().y===320,'arrived')
  window.streamFrame(area,{type:'speak',audio:true,caption:false,motion:false,id:'six'},walk)
  check(bubble.hidden&&!stage.hasAttribute('data-talking')&&box().x===300,'voice only')
  window.streamFrame(area,{type:'speak',audio:true,caption:true,motion:false,text:'有字幕',id:'six'},walk)
  check(!bubble.hidden&&bubble.textContent==='有字幕'&&box().x===300,'caption changed')
  window.streamFrame(area,null,null)
  check(box().x===1070&&box().y===492,'manual stop resets home')
  const title={text:'模拟字幕',enabled:true,rect:{x:6,y:10,width:400,height:60},
    color:'#ffffff',font_size:26,effect:'still',background:'none',seconds:4}
  for(const align of [undefined,'left','right','center']){
    window.streamFrame(layout,null,null,null,[{...title,align}])
    const frame=stage.querySelector('.fixed-caption'),run=frame.firstElementChild
    const left=run.offsetLeft,right=frame.clientWidth-run.offsetWidth-left
    check(align==='left'?left===5:align==='right'?right===5:Math.abs(left-right)<=1,'title alignment '+align)
    check(frame.offsetLeft===6,'alignment leaves the box in place')
  }
  {
    const column={...title,vertical:true,rect:{x:0,y:0,width:66,height:320},font_size:44}
    for(const align of ['left','center','right']){
      window.streamFrame(layout,null,null,null,[{...column,align}])
      const frame=stage.querySelector('.fixed-caption'),run=frame.firstElementChild
      const top=run.offsetTop,bottom=frame.clientHeight-run.offsetHeight-top
      check(frame.style.writingMode==='vertical-rl'&&run.offsetWidth<=66,'vertical title fits')
      check(align==='left'?top===5:align==='right'?bottom===5:Math.abs(top-bottom)<=1,'vertical alignment '+align)
    }
    const long={...column,text:'模拟竖排文字'.repeat(3)}
    window.streamFrame(layout,null,null,null,[long])
    const frame=stage.querySelector('.fixed-caption')
    check(frame.firstChild.offsetHeight<=311&&frame.firstChild.offsetHeight>300,'fit by column height')
    window.streamFrame(layout,null,null,null,[{...long,vertical:false}])
    check(frame.style.writingMode==='horizontal-tb'&&frame.firstChild.offsetWidth<=57,'reset writing mode')
  }
  {
    const style={fill:'hollow',width:3,stroke:'#00fded',direction:'diagonal',end_color:'#ff71ed',shade:'glow'}
    const text='<img src=unsafe> 模拟字幕'
    const draw=(s,effect='still')=>{
      window.streamFrame(layout,null,null,null,[{...title,text,style:s,effect}])
      return stage.querySelector('.fixed-caption').firstElementChild
    }
    const hollow=draw(style)
    check(hollow.children.length===1&&hollow.textContent===text&&!hollow.querySelector('img'),'plain text hollow')
    const ink=hollow.firstElementChild
    check(ink.style.webkitTextFillColor==='transparent'&&ink.style.webkitTextStrokeWidth==='0.03em',
      'only the hollow stroke is painted')
    check(ink.style.filter.includes('drop-shadow')&&!ink.style.textShadow,'glow follows outline')
    const gradient={...style,fill:'gradient',width:12,shade:'depth'}
    const painted=draw(gradient)
    check(painted!==hollow&&painted.children.length===2&&painted.firstChild.getAttribute('aria-hidden')==='true',
      'changing only the style rebuilds the line with an outline')
    check(painted.lastChild.style.backgroundImage.includes('linear-gradient')&&
      painted.lastChild.style.backgroundClip==='text','gradient clipped to glyphs')
    const plain=draw({...gradient,width:0,shade:'none',fill:'solid'})
    check(plain.children.length===1&&!plain.firstChild.style.backgroundImage,'turn off stroke')
    for(const effect of ['glitch','flow','sparkle','shine']){
      const animated=draw(gradient,effect)
      check(animated.getAnimations({subtree:true}).length>0,'running '+effect)
      check(animated.parentNode.style.overflow==='hidden','clip effects to pet exclusion zone')
    }
    window.streamFrame(layout,null,null,null,[])
    check(!stage.querySelector('.fixed-caption'),'remove all lines and effects')
  }
  check(!document.querySelector('button, audio, script, video'),'offline renderer only')
}
