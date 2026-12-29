// The room directory is independent of the two 50-row event windows.
;(() => {
const host = document.getElementById('visitors')
const root = host.attachShadow({mode:'open'})
const $ = selector => root.querySelector(selector)
const icon = path => '<svg aria-hidden="true" viewBox="0 0 24 24"><path d="'+path+'"/></svg>'
const editIcon = icon('M13 5H6a3 3 0 0 0-3 3v10a3 3 0 0 0 3 3h10a3 3 0 0 0 3-3v-7M10 12l9-9 3 3-9 9-4 1z')
root.innerHTML = `<style>
:host{display:block;min-width:0;min-height:0;background:white;--muted:#676b80;font-size:14px}
*{box-sizing:border-box}
[hidden]{display:none!important}
h2,p{margin:0}
h2{font-size:17px;letter-spacing:-.3px;font-weight:650}
button,input{font:inherit;color:inherit;min-width:0}
button,input[type=checkbox],label{cursor:pointer}
button{padding:0;border:0;background:none;display:inline-flex;align-items:center;justify-content:center;gap:5px;white-space:nowrap}
button:disabled,input:disabled{cursor:default;opacity:.46}
:is(button,input):focus-visible{outline:2px solid var(--purple);outline-offset:2px}
svg{display:block;width:17px;height:17px;fill:none;stroke:currentColor;stroke-width:1.8;stroke-linejoin:round;stroke-linecap:round;flex:none}
main{display:grid;grid-template-rows:auto auto minmax(0,1fr) auto;height:100%;padding:0 16px;font-variant-numeric:tabular-nums}
header,footer,.actions,.search,.person,.identity,.choice,.fields{display:flex;align-items:center;gap:10px}
header{min-height:64px;justify-content:space-between;gap:16px}
#filters{display:flex;gap:4px;align-items:center;overflow:auto;scrollbar-width:thin}
#filters button{color:var(--muted);padding:6px 11px;border-radius:6px;font-weight:550;gap:7px}
#filters button:hover{background:#f6f6fa}
#filters button[aria-pressed=true]{color:var(--purple);background:var(--tint)}
#filters span{font-size:12px;font-weight:500;min-width:8px}
.actions{gap:9px;flex:none}
.actions label{white-space:nowrap}
.actions .choice{gap:7px;font-size:13px;margin-right:9px}
.search{padding:0 10px;gap:7px;width:clamp(185px,19vw,305px);height:34px;border:1px solid var(--border);border-radius:7px;color:var(--muted)}
.search:focus-within,#alias:focus{border-color:#997aed;box-shadow:0 0 0 3px #784de512}
.search input{border:0;background:none;outline:none;color:var(--ink);width:100%;padding:0}
input::placeholder{color:#84879b}
.square,.outline,.primary{height:34px;border:1px solid var(--border);border-radius:7px}
.square{width:34px;color:var(--muted)}
.outline,.primary{padding:5px 15px;font-weight:550}
.primary{background:var(--purple);color:white;border-color:var(--purple)}
.primary:hover{background:#5c37dc}
button:is(.outline,.square):enabled:hover{border-color:#d2c6f7;color:var(--purple);background:var(--tint)}
input[type=checkbox]{margin:0;accent-color:var(--purple)}
input[role=switch]{appearance:none;position:relative;display:block;margin:0 auto;background:#c8ccda;width:34px;height:20px;border:0;border-radius:10px;transition:background .13s;flex:none}
input[role=switch]:before{position:absolute;content:'';left:3px;top:3px;width:14px;height:14px;border-radius:50%;background:white;box-shadow:0 1px 2px #13143436;transition:transform .13s}
input[role=switch]:checked{background:var(--purple)}
input[role=switch]:checked:before{transform:translateX(14px)}
input[data-field=ignored]:checked,#ignore:checked{background:#b46722}
#status:empty,#editError:empty{display:none}
#status{grid-row:2}
#status,#editError{color:var(--danger);font-size:13px;padding-bottom:9px}
#viewport{grid-row:3;overflow:auto;overscroll-behavior:contain;scrollbar-width:thin;min-height:0;min-width:0;position:relative}
table{width:100%;table-layout:fixed;min-width:825px;border-spacing:0;font-size:14px;text-align:left}
th,td{padding:7px 10px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
th{position:sticky;top:0;z-index:1;background:#f5f6fb;color:#61657a;font-weight:550;height:37px;font-size:13px}
th:first-child{border-radius:7px 0 0 7px}
th:last-child{border-radius:0 7px 7px 0}
td{height:50px;border-bottom:1px solid #f0f0f6}
tr:hover>td,tr:focus-within>td{background:#faf9ff}
#rows[inert]{opacity:.5}
.num,.flag,.edit{text-align:center}
.num{width:7%}
.flag{width:9%}
.edit{width:7%}
.last{width:15%}
.name{width:23%}
.nick,.alias{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;display:block;text-align:left}
.nick{font-weight:550}
.letter{width:31px;height:31px;background:#f0ebff;color:#6d4dc8;border-radius:50%;display:grid;place-items:center;flex:none;font-weight:600;font-size:14px;user-select:none}
.letter[data-tone="1"]{background:#e6f5f2;color:#227165}
.letter[data-tone="2"]{background:#e8efff;color:#4164b4}
.letter[data-tone="3"]{background:#fcefe5;color:#96532a}
.letter[data-tone="4"]{background:#faeaf4;color:#a24977}
#who .letter{height:40px;width:40px;font-size:17px}
#who .nick{font-size:16px}
.person{width:100%}
.person .meta{min-width:0}
.meta small{display:block;font-size:12px;line-height:1.35;color:var(--muted)}
.meta bdi{unicode-bidi:isolate}
td.last{font-size:13px;color:var(--muted)}
.edit button,.alias{color:var(--purple);font-size:13px}
.alias{max-width:100%;font-size:14px;color:var(--ink)}
.alias.missing{color:#787b90;font-size:13px}
:is(.edit button,.nick,.alias):hover{color:var(--purple);text-decoration:underline;text-underline-offset:3px}
.edit svg{width:15px;height:15px}
#empty{display:grid;place-items:center;align-content:center;min-height:135px;height:calc(100% - 50px);color:var(--muted);gap:13px}
#empty svg{width:37px;height:37px;color:#a5a6bd;stroke-width:1.35}
footer{grid-row:4;min-height:49px;gap:10px;border-top:1px solid var(--line);font-size:13px;color:var(--muted)}
footer .square{height:28px;width:28px}
#result{margin-right:auto}
#saved{color:#237462;margin-right:8px}
#saved:empty{display:none}
dialog{color:var(--ink);width:min(448px,calc(100vw - 36px));max-height:calc(100dvh - 40px);padding:20px 22px;border:none;border-radius:13px;box-shadow:0 16px 80px #15143532}
dialog::backdrop{background:#19182f59}
dialog header{min-height:auto;margin-bottom:17px}
#close{padding:4px;color:var(--muted)}
#who{margin-bottom:14px}
.stats{display:flex;gap:18px;padding:10px 0;border-block:1px solid var(--line);font-size:13px;color:var(--muted)}
.stats strong{color:var(--ink);font-weight:600;margin-left:5px}
label[for=alias]{display:block;font-weight:550;margin-top:17px}
#alias{display:block;width:100%;border:1px solid var(--border);border-radius:7px;margin-top:6px;outline:none;padding:8px 10px}
#who small,#match,.hint,dialog .choice small{font-size:12px;color:var(--muted);line-height:1.5}
.hint{margin:5px 0 7px}
dialog .choice{justify-content:space-between;border-bottom:1px solid #f1f1f6;min-height:55px;gap:14px;padding:10px 0}
dialog .choice input{margin:0}
dialog .choice small{display:block;margin-top:2px}
#match{margin:9px 0}
dialog footer{margin-top:17px;padding-top:14px;justify-content:flex-end;border:0;font-size:14px;min-height:0}
:host(:lang(en)) .flag{width:11%}
:host(:lang(en)) table{min-width:950px}
@media(max-width:1120px){header{gap:7px;flex-wrap:wrap;padding-block:9px}.actions{margin-left:auto}#filters button{padding-inline:7px}td,th{padding-inline:6px}main{padding-inline:10px}}
@media(max-width:720px){.actions{width:100%;justify-content:flex-end}.actions .choice{margin-right:auto}.search{min-width:115px;width:auto;flex:1}#filters{width:100%}.actions .choice{margin-right:0}}
@media(prefers-reduced-motion:reduce){*{transition:none!important}}
</style>
<main aria-label="访客管理">
 <header>
  <div id="filters" role="group" aria-label="筛选访客">
   <button data-filter="all" aria-pressed="true">全部<span></span></button>
   <button data-filter="joined" aria-pressed="false">进场过<span></span></button>
   <button data-filter="spoke" aria-pressed="false">发言过<span></span></button>
   <button data-filter="hosts" aria-pressed="false">主播本人<span></span></button>
   <button data-filter="ignored" aria-pressed="false">已忽略<span></span></button>
  </div>
  <div class="actions">
   <label class="choice"><input id="current" type="checkbox">仅看本场</label>
   <label class="search">
    ${icon('M17 17l4 4M18 10.5a7.5 7.5 0 1 1-15 0 7.5 7.5 0 1 1 15 0')}
    <input type="search" id="search" maxlength="100" placeholder="搜索昵称或别名" aria-label="搜索昵称或别名" autocomplete="off">
   </label>
   <button id="refresh" class="square" aria-label="刷新访客" title="刷新访客">${icon('M21 4v6h-6M3 20v-6h6M4 9a8 8 0 0 1 14-3l3 4M3 14l3 4a8 8 0 0 0 14-3')}</button>
  </div>
 </header>
 <div id="status" role="alert"></div>
 <div id="viewport" tabindex="0" role="region" aria-label="访客列表">
  <table aria-label="访客列表"><thead><tr>
    <th class="name">昵称</th><th>别名</th>
    <th class="num">进场</th><th class="num">发言</th><th class="num">总场次</th>
    <th class="last">最近互动</th><th class="flag">主播本人</th><th class="flag">忽略反馈</th><th class="edit">操作</th>
   </tr></thead><tbody id="rows"></tbody></table>
  <div id="empty">${icon('M14 20v-2a5 5 0 0 0-5-5H7a5 5 0 0 0-5 5v2M12 6.5a3.5 3.5 0 1 1-7 0 3.5 3.5 0 1 1 7 0M16 3a3.5 3.5 0 0 1 0 7M18 13a5 5 0 0 1 4 5v2')}<p></p></div>
 </div>
 <footer>
  <span id="result"></span><span id="saved" role="status"></span>
  <button class="square" id="prev" aria-label="上一页" disabled>${icon('m15 6-6 6 6 6')}</button>
  <span id="page">1 / 1</span>
  <button class="square" id="next" aria-label="下一页" disabled>${icon('m9 6 6 6-6 6')}</button>
 </footer>
</main>
<dialog id="editor" aria-labelledby="title">
 <form>
  <header><h2 id="title">编辑访客</h2><button type="button" id="close" aria-label="关闭">${icon('M6 6l12 12M18 6 6 18')}</button></header>
  <div id="who" class="person"></div>
  <div class="stats"><span>进场<strong id="joins"></strong></span><span>发言<strong id="chats"></strong></span><span>总场次<strong id="sessions"></strong></span></div>
  <label for="alias">别名</label><input id="alias" placeholder="留空使用原昵称" maxlength="24" autocomplete="off" dir="auto" aria-describedby="aliasHint">
  <p id="aliasHint" class="hint">助理和点名欢迎会使用这个称呼。</p>
  <label class="choice"><span>主播本人<small>进场不欢迎，发言时标明主播身份。</small></span><input id="isHost" type="checkbox" role="switch"></label>
  <label class="choice"><span>忽略反馈<small>保留记录，不向助理发送，也不触发即时欢迎。</small></span><input id="ignore" type="checkbox" role="switch"></label>
  <label class="choice" id="scope"><span>跨场按昵称匹配<small>同一房间中，没有账号标识且昵称相同的访客都会使用这些设置。</small></span><input id="shared" type="checkbox" role="switch"></label>
  <p id="match"></p><div id="editError" role="alert"></div>
  <footer><button class="outline" id="cancel" type="button">取消</button><button class="primary" id="save" type="submit">保存设置</button></footer>
 </form>
</dialog>`
localizeElements(root)

const filters = [...root.querySelectorAll('[data-filter]')]
const rows = $('#rows'), viewport = $('#viewport'), editor = $('#editor')
const clock = new Intl.DateTimeFormat(locale,{month:'2-digit',day:'2-digit',hour:'2-digit',minute:'2-digit',hourCycle:'h23'})
let filter='all', page=1, active=false, editing=null, saving=false
let generation=0, timer, savedTimer, last='', room='', listError=false
const name = row => row.nickname || t('未显示昵称')
const date = at => clock.format(at)
const mode = row => row.stable ? t('账号') : row.shared ? t('同名规则') : row.nickname ? t('本场昵称') : t('单次记录')
const detail = row => mode(row) + ' · #' + row.id
const element = (tag, text='', cls='') => {
 const el=document.createElement(tag)
 el.textContent=text
 el.className=cls
 return el
}
async function request(path,body) {
 const response=await fetch('/api/models/visitors'+path,{
  method:'POST',redirect:'error',cache:'no-store',signal:AbortSignal.timeout(8000),
  headers:{'Content-Type':'application/json','X-Live-Helper':'models'},body:JSON.stringify(body)
 })
 const data=await response.json().catch(()=>null)
 if(!response.ok||!data) {
  const error=new Error(t(data?.detail || '无法读取访客，请重试'))
  error.stale=response.status===409
  throw error
 }
 return data
}
function person(box,row,link){
 const initial=Array.from(name(row))[0]
 const letter=element('span',initial,'letter')
 letter.dataset.tone=row.id%5
 letter.setAttribute('aria-hidden','true')
 const meta=element('div','','meta')
 const nick=element(link?'button':'bdi',name(row),'nick')
 nick.dir='auto'
 nick.title=name(row)
 if(link){
  nick.setAttribute('aria-label',t('编辑 {0}',name(row)))
  nick.onclick=()=>openEditor(row)
 }
 const desc=link?detail(row):detail(row)+' · '+t('首次记录 {0}',date(row.first_at))
 meta.append(nick,element('small',desc))
 box.replaceChildren(letter,meta)
}
function tableRow(row){
 const tr=document.createElement('tr')
 tr.dataset.id=row.id
 const who=element('div','','person')
 person(who,row,true)
 tr.insertCell().append(who)
 const alias=element('button',row.alias||t('设置别名'),'alias'+(row.alias?'':' missing'))
 alias.dir='auto'
 alias.onclick=()=>openEditor(row)
 alias.title=row.alias||t('设置别名')
 alias.setAttribute('aria-label',t('设置 {0} 的别名',name(row)))
 tr.insertCell().append(alias)
 for(const key of ['joins','chats','sessions']){
  const cell=tr.insertCell()
  cell.className='num'
  cell.textContent=row[key].toLocaleString(locale)
 }
 const when=tr.insertCell()
 when.className='last'
 when.textContent=date(row.last_at)
 when.title=new Date(row.last_at).toLocaleString(locale)
 for(const [key,title] of [['is_host',t('主播本人')],['ignored',t('忽略反馈')]]){
  const flag=element('input')
  flag.type='checkbox'
  flag.setAttribute('role','switch')
  flag.setAttribute('aria-label',name(row)+' · '+title)
  flag.title=title+' · '+mode(row)
  flag.checked=row[key]
  flag.dataset.field=key
  flag.onchange=()=>{
   const value=flag.checked
   flag.checked=row[key]
   if(row.shared)openEditor({...row,[key]:value})
   else commit({...row,[key]:value},flag)
  }
  const cell=tr.insertCell()
  cell.className='flag'
  cell.append(flag)
 }
 const edit=element('button')
 edit.innerHTML=editIcon
 edit.append(t('编辑'))
 edit.setAttribute('aria-label',t('编辑访客')+' '+name(row))
 edit.onclick=()=>openEditor(row)
 const action=tr.insertCell()
 action.className='edit'
 action.append(edit)
 return tr
}
function render(data,reset){
 room=data.room_id
 page=data.page
 filters.forEach(b=>{
  b.setAttribute('aria-pressed',String(filter===b.dataset.filter))
  b.querySelector('span').textContent=data.totals[b.dataset.filter].toLocaleString(locale)
 })
 $('#page').textContent=page+' / '+data.pages
 $('#prev').disabled=page===1
 $('#next').disabled=page===data.pages
 $('#result').textContent=t('共 {0} 条记录',data.totals[filter].toLocaleString(locale))
 const empty=$('#empty')
 empty.hidden=!!data.rows.length
 if(!empty.hidden){
  $('#empty p').textContent=!room?t('请先在直播助理中设置房间'):
    $('#current').checked&&!data.active?t('当前未采集，取消仅看本场可查看历史记录'):
    $('#search').value.trim()||filter!=='all'?t('没有符合条件的访客'):t('还没有进场或发言记录')
 }
 const signature=JSON.stringify(data.rows)
 if(last!==signature||reset){
  last=signature
  const target=root.activeElement
  const previous=target?.closest('tr')
  const index=previous?[...previous.querySelectorAll('button,input')].indexOf(target):-1
  const top=viewport.scrollTop
  rows.replaceChildren(...data.rows.map(tableRow))
  viewport.scrollTop=reset?0:top
  if(previous&&index>=0){
   const found=[...rows.rows].find(r=>r.dataset.id===previous.dataset.id)
   ;(found?.querySelectorAll('button,input')[index]||viewport).focus({preventScroll:true})
  }
 }
}
function schedule(){
 clearTimeout(timer)
 if(active&&!document.hidden&&!editing&&!saving)timer=setTimeout(()=>{
  if(page===1&&viewport.scrollTop===0&&!rows.matches(':focus-within'))refresh()
  else schedule()
 },4000)
}
async function refresh(reset=false){
 clearTimeout(timer)
 if(!active||editing||saving)return
 const current=++generation
 const params={filter,search:$('#search').value.trim(),current:$('#current').checked,page:reset?1:page}
 if(reset)rows.inert=true
 if(!last)$('#empty p').textContent=t('加载中')
 viewport.setAttribute('aria-busy','true')
 try{
  const data=await request('',params)
  if(current!==generation)return
  if(listError){$('#status').textContent='';listError=false}
  render(data,reset)
  rows.inert=false
 }catch(error){
  if(current!==generation)return
  rows.inert=true
  listError=true
  $('#status').textContent=error.message
  if(!last)$('#empty p').textContent=t('加载失败')
 }finally{
  if(current===generation){
   viewport.removeAttribute('aria-busy')
   schedule()
  }
 }
}

function openEditor(row){
 if(!active||saving||editing)return
 clearTimeout(timer)
 ++generation
 editing=row
 person($('#who'),row,false)
 for(const key of ['joins','chats','sessions'])$('#'+key).textContent=row[key]
 $('#alias').value=row.alias
 $('#isHost').checked=row.is_host
 $('#ignore').checked=row.ignored
 $('#scope').hidden=row.stable||!row.nickname
 $('#shared').checked=row.shared
 $('#match').textContent=row.stable?t('按账号匹配，改名后仍生效。'):
   row.nickname?t('未获得账号标识，默认只匹配该场次的同名记录。'):t('没有昵称或账号标识，只能修改这条记录。')
 $('#editError').textContent=''
 $('#save').disabled=false
 editor.showModal()
 $('#alias').focus()
}
function close(){
 if(!saving)editor.close()
}
$('#cancel').onclick=$('#close').onclick=close
editor.oncancel=e=>{if(saving)e.preventDefault()}
editor.onclose=()=>{editing=null;refresh()}
$('form').onsubmit=e=>{
 e.preventDefault()
 if(editing)commit({...editing,alias:$('#alias').value.trim(),is_host:$('#isHost').checked,
  ignored:$('#ignore').checked,shared:$('#shared').checked})
}
async function commit(row,toggle){
 if(saving||!room)return
 saving=true
 clearTimeout(timer)
 ++generation
 const {id,revision,alias,is_host,ignored,shared}=row
 const errorBox=editing?$('#editError'):$('#status')
 errorBox.textContent=''
 $('#save').disabled=true
 if(toggle)toggle.disabled=true
 let done=false, stale=false
 try{
  await request('/edit',{room_id:room,id,revision,alias,is_host,ignored,shared})
  done=true
  $('#status').textContent=''
  $('#saved').textContent=t('设置已保存')
  clearTimeout(savedTimer)
  savedTimer=setTimeout(()=>{$('#saved').textContent=''},2300)
 }catch(error){
  errorBox.textContent=error.message||t('保存失败，请重试')
  stale=error.stale
 }finally{
  saving=false
  if(toggle)toggle.disabled=false
  $('#save').disabled=!!stale
  if(done&&editing)editor.close()
  else if(!editing)await refresh()
 }
}
filters.forEach(button=>button.onclick=()=>{
 if(saving)return
 filter=button.dataset.filter
 refresh(true)
})
$('#current').onchange=()=>refresh(true)
$('#refresh').onclick=()=>{$('#status').textContent='';refresh()}
$('#search').oninput=()=>{
 rows.inert=true
 ++generation
 clearTimeout(timer)
 timer=setTimeout(()=>refresh(true),150)
}
$('#prev').onclick=()=>{if(!saving){page--;viewport.scrollTop=0;refresh()}}
$('#next').onclick=()=>{if(!saving){page++;viewport.scrollTop=0;refresh()}}
host.setActive=value=>{
 active=value
 ++generation
 clearTimeout(timer)
 if(active)refresh()
}
host.openVisitor=async id=>{
 const current=++generation
 clearTimeout(timer)
 try{
  const data=await request('',{id})
  if(!active||current!==generation)return
  room=data.room_id
  if(!data.rows.length)throw new Error(t('这条访客记录已不可用'))
  openEditor(data.rows[0])
 }catch(error){
  if(current===generation)$('#status').textContent=error.message
  schedule()
 }
}
document.addEventListener('visibilitychange',()=>{
 if(!document.hidden&&active&&!editing)refresh()
 else clearTimeout(timer)
})
})()
