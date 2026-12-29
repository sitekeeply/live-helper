// Loaded only in the isolated server renderer. No control page, URLs or playback.
;(() => {
const stage=document.querySelector('.stage')
const caption=stage.querySelector('#caption'),bubble=stage.querySelector('#petBubble')
const fixedHost=document.createElement('div')
fixedHost.id='fixedCaptions'
fixedHost.style.zIndex='2'
stage.append(fixedHost)
const fixedText=window.createCaptionLayer(fixedHost)
let fixedAreas=[],textFrame=0
let pet=null,image=null,shown='',posed=''
const player=window.createPetPlayer(stage,()=>pet,()=>image)
player.cat.setAttribute('hidden','')
const motion=id=>pet?.actions.find(item=>item.id===id)
const idle=()=>player.play(motion('idle'))


// Position in source pixels, fitting the canvas into the OBS viewport without stretching.
const figure=stage.querySelector('#petFigure')
let canvas=null
function arrange(rect){
  if(!rect)return
  canvas=rect
  const {width:w,height:h,x,y,size:s}=rect
  const scale=Math.min(innerWidth/w,innerHeight/h)
  const px=v=>v+'px'
  stage.dataset.positioned=''
  Object.assign(stage.style,{width:px(w),height:px(h),
    left:px((innerWidth-w*scale)/2),top:px((innerHeight-h*scale)/2),
    transform:'scale('+scale+')'})
  Object.assign(figure.style,{left:px(x),top:px(y),width:px(s),height:px(s)})
  // Keep captions on the canvas, also at the edges and on portrait streams.
  const center=x+s/2
  const cw=Math.min(w-16,Math.round(Math.max(s*1.75,Math.min(w*.50,460))))
  const cx=Math.max(8,Math.min(w-cw-8,center-cw/2))
  const ch=Math.min(h*.32,Math.max(104,s*.58))
  let below=y<ch+8&&h-y-s>y
  let cy=below?Math.min(h-ch-8,y+s):Math.max(8,y-ch)
  let height=ch
  if(fixedAreas.length){
    // Prefer the side of the pet where the bubble also clears fixed titles.
    let top=y-8,bottom=h-y-s-8
    for(const a of fixedAreas){
      if(a.x>=cx+cw||a.x+a.width<=cx)continue
      if(a.y<y)top=Math.min(top,y-a.y-a.height-4)
      if(a.y+a.height>y+s)bottom=Math.min(bottom,a.y-y-s-4)
    }
    if((below?bottom:top)<ch&&Math.max(bottom,top)>=50){
      below=bottom>top
      height=Math.min(ch,Math.max(bottom,top))
      cy=below?y+s:y-height
    }
  }
  Object.assign(caption.style,{width:px(cw),height:px(height),left:px(cx),top:px(cy)})
  caption.toggleAttribute('data-below',below)
  fit()
}

function fit() {
  if(bubble.hidden||stage.hidden)return
  // The pet always owns the same rectangle. Fit even an unbroken caption
  // without a visible scrollbar or moving the pet.
  const limit=caption.clientHeight-(canvas?12:innerHeight*.013)
  let lo=1,hi=canvas?Math.round(Math.min(54,Math.max(20,canvas.size*.108))):
    Math.max(1,Math.floor(Math.min(innerWidth,innerHeight)*.06))
  while(lo<hi){
    const mid=Math.ceil((lo+hi)/2)
    bubble.style.fontSize=mid+'px'
    if(bubble.offsetHeight<=limit&&bubble.scrollWidth<=bubble.clientWidth)lo=mid
    else hi=mid-1
  }
  bubble.style.fontSize=lo+'px'
  if(canvas)bubble.style.setProperty('--point',
    canvas.x+canvas.size*(pet?.bubble[0]??50)/100-caption.offsetLeft-bubble.offsetLeft+'px')
}

// A manual click overrides only the pose. Caption layout, walking coordinates
// and the server's audio clock keep following the original assistant cue.
function paint(frame,pose,manual){
  const talking=!!frame?.audio
  const key=frame?frame.id+(talking?'/talk':'')+(frame.caption===false?'/hidden':'')+(frame.motion===false?'/still':''):''
  if(shown!==key){
    shown=key
    const captioned=!!frame&&['speak','bubble'].includes(frame.type)&&frame.caption!==false
    bubble.hidden=!captioned
    bubble.textContent=captioned?frame.text:''
    if(captioned){
      bubble.dataset.kind=frame.type
      fit()
    }
  }
  const walking=pose?.moving&&(!frame||frame.type==='walk'||pose.manual)
  const gesture=frame?.motion!==false&&frame?.gesture
  const next=manual?'manual/'+manual.id:walking?'walk/'+pose.left:
    gesture?key+'/gesture/'+(frame.gesture_index??0)+'/'+gesture:key
  const synced=!!(talking&&gesture&&!manual&&!walking)
  if(posed===next&&!synced)return
  posed=next
  const speak=!manual&&!walking&&!gesture&&talking&&frame.motion!==false
  stage.toggleAttribute('data-talking',speak)
  if(!manual&&walking){
    player.walk(pose)
    return
  }
  if(manual||gesture||frame?.type==='animate'){
    const cue=manual||frame
    const animation=motion(manual?.action||gesture||cue.action)
    const elapsed=cue.gesture_elapsed_ms??cue.elapsed_ms
    if(animation&&elapsed<animation.frames.length*animation.frame_ms){
      player.play(animation,elapsed,false,false,synced)
    }else idle()
    return
  }
  const voice=speak&&(motion('speak')||motion('talk')||motion('speaking'))
  if(voice)player.play(voice,0,false,true)
  else idle()
}

window.setStreamPet=(manifest,atlas)=>{
  shown=posed=''
  bubble.hidden=true
  bubble.textContent=''
  stage.removeAttribute('data-talking')
  player.stop()
  pet=manifest
  image=atlas
  player.cat.toggleAttribute('hidden',!pet.builtin)
  player.canvas.hidden=!image
  player.canvas.style.objectPosition=pet.anchor.join('% ')+'%'
  bubble.style.setProperty('--point',pet.bubble[0]+'%')
  idle()
  return true
}
window.streamFrame=(rect,cue,walk,manual,fixed)=>{
  if(fixed!=null){
    fixedAreas=fixed.filter(line=>line.enabled).map(line=>line.rect)
    fixedText.update(fixed)
    figure.style.overflow=fixedAreas.length?'hidden':''
    canvas=null
    textFrame++
  }
  const pose=window.petWalkAt(rect,walk)
  if(pose)rect={...rect,x:pose.x,y:pose.y}
  if(!canvas||['x','y','size','width','height','color'].some(k=>rect[k]!==canvas[k])){
    document.body.style.background=rect.color==='blue'?'#0000ff':'#00ff00'
    arrange(rect)
  }
  if(cue?.type==='walk'&&!pose?.moving)cue=null
  paint(cue,pose,manual)
  // Movement or a caption toggle can change pixels without changing the
  // current spritesheet cell. Include both in the frame reuse key.
  // A custom pet can hold an idle cell for seconds. Animated text still
  // needs a fresh capture at the configured stream rate.
  if(fixedText.animated())textFrame++
  return [stage.dataset.frame||'0',rect.x,rect.y,shown,posed,textFrame]
}

})()
