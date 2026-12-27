// Pure display code shared by the OBS layout editor and the isolated HLS
// renderer. The caption frame is the complete painted and reserved area.
;(() => {
const px=n=>n+'px'
// A filled glyph is drawn over its outline. A hollow glyph has no fill
// layer at all, so the OBS key colour remains visible inside the letter.
const decorate=(run,ink,line,opts)=>{
  const {style:s,color,effect}=line
  const hollow=s.fill==='hollow'
  const gradient=s.fill==='gradient'
  const edge=s.width/100+'em '+s.stroke
  const flow=effect==='flow',shine=effect==='shine'
  const shadows={
    none:'none',
    shadow:'0 .055em .075em rgba(0,0,0,.76)',
    glow:'0 0 .055em '+s.stroke+',0 0 .15em '+s.stroke+',0 0 .28em '+s.stroke,
    depth:'.015em .04em '+s.stroke+',.03em .08em '+s.stroke+',.045em .12em '+s.stroke+',.055em .16em .03em #09071992',
    split:'-.075em .01em #ff285d,.075em -.01em #00eaff'
  }
  run.style.position='relative'
  if(hollow){
    // text-shadow paints a solid silhouette, even for transparent text.
    // Apply shadows to the alpha of the painted stroke instead.
    const filters={
      none:'none',shadow:'drop-shadow(0 .06em .045em #000b)',
      glow:'drop-shadow(0 0 .07em '+s.stroke+')',
      depth:'drop-shadow(.025em .05em 0 '+s.stroke+') drop-shadow(.025em .055em 0 '+s.stroke+')',
      split:'drop-shadow(-.055em 0 0 #ff285d) drop-shadow(.11em 0 0 #00eaff)'
    }
    Object.assign(ink.style,{color:'transparent',webkitTextFillColor:'transparent',
      webkitTextStroke:edge,filter:filters[s.shade]})
    if(shine||flow)ink.animate({webkitTextStrokeColor:[s.stroke,shine?'#ffffff':s.end_color,s.stroke]},opts)
    return
  }
  if(s.width||s.shade!=='none'){
    const rim=ink.cloneNode(true)
    rim.setAttribute('aria-hidden','true')
    Object.assign(rim.style,{position:'absolute',inset:'0',color:'transparent',
      webkitTextStroke:edge,textShadow:shadows[s.shade],pointerEvents:'none'})
    run.prepend(rim)
    ink.style.position='relative'
  }
  if(!gradient&&!shine&&!flow)return
  const angle={horizontal:'90deg',vertical:'180deg',diagonal:'125deg'}[s.direction]
  const end=gradient||flow?s.end_color:color
  const paint='linear-gradient('+angle+','+color+','+end+')'
  const sweep='linear-gradient(110deg,transparent 39%,'+
    (color.toLowerCase()==='#ffffff'&&end===color?'#ffcc56':'#fff')+' 50%,transparent 61%)'
  const travel=angle==='180deg'?'0% 100%':angle==='90deg'?'100% 0%':'100% 100%'
  Object.assign(ink.style,{backgroundImage:shine?sweep+','+paint:
      flow?'linear-gradient('+angle+','+[color,end,color,end,color].join(',')+')':paint,
    backgroundSize:shine?'300% 100%,100% 100%':flow?'200% 200%':'100% 100%',
    backgroundClip:'text',webkitBackgroundClip:'text',color:'transparent'})
  if(shine)ink.animate({backgroundPosition:['100% 0%,0% 0%','0% 0%,0% 0%','0% 0%,0% 0%']},{...opts,easing:'linear'})
  if(flow)ink.animate({backgroundPosition:[travel,'0% 0%']},{...opts,easing:'linear'})
}
function sparkle(run,opts){
  for(const [x,y,delay] of [[13,31,.12],[78,24,.5],[52,75,.83]]){
    const spark=document.createElement('span')
    spark.setAttribute('aria-hidden','true')
    Object.assign(spark.style,{position:'absolute',left:x+'%',top:y+'%',width:'.64em',
      height:'.64em',background:'#fff',pointerEvents:'none',
      clipPath:'polygon(50% 0,59% 41%,100% 50%,59% 59%,50% 100%,41% 59%,0 50%,41% 41%)'})
    run.append(spark)
    spark.animate([{transform:'translate(-50%,-50%) scale(0)',opacity:0},
      {transform:'translate(-50%,-50%) scale(1) rotate(70deg)',opacity:1,offset:.16},
      {transform:'translate(-50%,-50%) scale(0) rotate(140deg)',opacity:0,offset:.34},
      {transform:'translate(-50%,-50%) scale(0)',opacity:0}],{...opts,delay:-opts.duration*delay})
  }
}
const paint=(frame,line)=>{
  const {width:w,height:h}=line.rect
  const run=document.createElement('span')
  const ink=document.createElement('span')
  const dark=line.background==='dark'
  const light=line.background==='light'
  const align=line.align||'center'
  const marquee=line.effect==='scroll'
  const floating=line.effect==='float'
  const pulse=line.effect==='pulse'
  const string=line.text.trim()
  const size=Math.min(line.font_size,Math.max(1,(h-5)/(floating?1.7:pulse?1.5:1.31)))
  const color=line.color
  const opts={duration:line.seconds*1000,iterations:Infinity,easing:'ease-in-out'}
  const inset=line.style?Math.min(w*.12,Math.max(5,size*(line.style.width/200+
    (line.effect==='glitch'?0.17:line.style.shade==='depth'?0.1:0.05)))):5
  Object.assign(frame.style,{width:px(w),height:px(h),overflow:'hidden',boxSizing:'border-box',
    display:'flex',alignItems:'center',paddingInline:marquee?'0':px(inset),
    justifyContent:marquee||align==='left'?'flex-start':align==='right'?'flex-end':'center',
    background:dark?'rgba(16,17,32,.94)':light?'rgba(255,255,255,.96)':'transparent',
    borderRadius:line.background==='none'?'0':px(Math.min(12,h*.16))})
  Object.assign(run.style,{flex:'none',display:'block',maxWidth:'none',lineHeight:1.22,
    fontFamily:'"Noto Sans CJK SC","PingFang SC","Microsoft YaHei",sans-serif',
    fontWeight:'700',fontSize:px(size),letterSpacing:'.02em',whiteSpace:'pre',color,
    textAlign:align,transformOrigin:align+' center',textRendering:'geometricPrecision'})
  Object.assign(ink.style,{display:'block',color:'inherit',font:'inherit',letterSpacing:'inherit'})
  if(!line.style&&line.effect!=='flow'&&!light&&!dark){
    ink.style.webkitTextStroke='0.065em rgba(16,17,32,.9)'
    ink.style.paintOrder='stroke fill'
    ink.style.textShadow='0 .04em .075em rgba(0,0,0,.65)'
  }
  ink.textContent=string
  ink.dir='auto'
  run.append(ink)
  if(line.style)decorate(run,ink,line,opts)
  else if(line.effect==='flow'){
    // Direct clients may supply the motion alone.
    decorate(run,ink,{...line,style:window.createCaptionLayer.defaults(line)},opts)
  }
  if(line.effect==='sparkle'){
    run.style.position='relative'
    sparkle(run,opts)
  }
  frame.replaceChildren(run)
  // Measure in native canvas pixels, not in the editor's scaled viewport.
  const natural=run.offsetWidth
  const room=(w-2*inset)/(pulse?1.12:1)
  if(!marquee&&natural>room)run.style.fontSize=px(size*room/natural)
  const motion=frames=>run.animate(frames,opts)
  if(line.effect==='glitch')motion([
    {transform:'translateX(0)'},{transform:'translateX(0)',offset:.13},
    {transform:'translateX(-.085em)',offset:.16},{transform:'translateX(.085em)',offset:.19},
    {transform:'translateX(0)',offset:.22},{transform:'translateX(0)'}])
  if(line.effect==='fade')motion({opacity:[1,.35,1]})
  if(floating)motion({transform:['translateY(.14em)','translateY(-.14em)','translateY(.14em)']})
  if(pulse)motion({transform:['scale(.96)','scale(1.09)','scale(.96)']})
  if(marquee){
    const gap=Math.min(w*.15,Math.max(18,size))
    const distance=w+natural+gap
    // Alignment sets the starting point. The full run then crosses the frame.
    const start=align==='left'?5:align==='right'?w-natural-5:(w-natural)/2
    run.animate({transform:['translateX('+px(w+gap)+')','translateX('+px(-natural)+')']},
      {...opts,easing:'linear',delay:-opts.duration*(w+gap-start)/distance})
  }
  if(line.effect==='typing'){
    const n=globalThis.Intl?.Segmenter?[...new Intl.Segmenter('zh').segment(string)].length:[...string].length
    run.animate([
      {clipPath:'inset(-10% 100% -10% -10%)',easing:'steps('+Math.max(1,n)+',end)'},
      {clipPath:'inset(-10% 0% -10% -10%)',offset:.7},
      {clipPath:'inset(-10% 0% -10% -10%)'}
    ],{...opts,easing:'linear'})
  }
  if(line.effect==='shine'&&!line.style){
    const tint=color.toLowerCase()==='#ffffff'?'#ffcc56':'#ffffff'
    Object.assign(ink.style,{backgroundImage:'linear-gradient(110deg,'+color+' 35%,'+tint+' 50%,'+color+' 65%)',
      backgroundSize:'300% 100%',backgroundClip:'text',webkitBackgroundClip:'text',color:'transparent',
      textShadow:'none'})
    ink.animate({backgroundPosition:['100% 0%','0% 0%','0% 0%']},{...opts,easing:'linear'})
  }
}
window.createCaptionLayer=(host,editing=false)=>{
  const frames=[]
  let animated=false
  Object.assign(host.style,{position:'absolute',left:'0',top:'0',width:'100%',height:'100%',
      transformOrigin:'0 0',pointerEvents:'none',userSelect:'none'})
  function update(lines){
    animated=false
    while(frames.length>lines.length)frames.pop().node.remove()
    lines.forEach((line,index)=>{
      const {x,y,width,height}=line.rect
      if(!frames[index]){
        const node=document.createElement('div')
        node.className='fixed-caption'
        node.dataset.index=index
        node.style.position='absolute'
        frames.push({node})
        host.append(node)
      }
      const item=frames[index],node=item.node
      node.hidden=!editing&&!line.enabled
      if(node.hidden){
        if(item.stamp){node.replaceChildren();item.stamp=null}
        return
      }
      node.style.left=px(x)
      node.style.top=px(y)
      node.style.opacity=line.enabled?'1':'.38'
      if(line.enabled&&line.effect!=='still')animated=true
      const stamp=JSON.stringify([line.text,width,height,line.font_size,line.color,line.background,line.effect,line.seconds,line.align,line.style])
      if(item.stamp!==stamp){paint(node,line);item.stamp=stamp}
    })
  }
  return {update,animated:()=>animated}
}
window.createCaptionLayer.defaults=item=>({fill:item.effect==='flow'?'gradient':'solid',
  end_color:'#70b8ff',direction:'horizontal',stroke:'#101120',width:item.background==='none'?7:0,
  shade:item.background==='none'?'shadow':'none'})
})()
