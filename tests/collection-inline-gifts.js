// Reproduce the viewer's virtual list without account names, external URLs
// or stable generated class names. Gift names can consist entirely of digits.
(() => {
  if (location.href !== 'about:blank') throw new Error('offline fixture only')
  const {make, list} = virtual
  const windowRows = make('div')
  windowRows.style.cssText = 'position:absolute;top:0;left:0;width:100%;transform:translateY(0px)'
  const notice = make('div')
  notice.dataset.index = '0'
  notice.innerHTML = '<div class="webcast-chatroom___item webcast-chatroom___item_new"><div class="mock webcast-chatroom___item-wrapper"><div class="webcast-chatroom__room-message">模拟系统提示</div></div></div>'
  windowRows.append(notice)
  const card = (index, gift, count = '1') => {
    const position = make('div')
    position.dataset.index = String(index)
    position.innerHTML =
      '<div class="webcast-chatroom___item webcast-chatroom___item_new">' +
      '<div class="mock-wrap webcast-chatroom___item-wrapper"><div class="mock-group">' +
      '<span style="cursor:pointer;display:inline-block;height:20px;vertical-align:middle">' +
      '<span><span><img alt="" height="18"></span><span><img height="18"></span></span></span>' +
      '<span class="dynamic-user">模拟观众：</span><span class="dynamic-detail">' +
      '<span><span class="dynamic-line">送出了<img alt="" class="dynamic-icon">' +
      '<span>&nbsp;</span><span class="dynamic-total">&nbsp;×&nbsp;</span></span></span></span>' +
      '</div></div></div>'
    const line = position.querySelector('.dynamic-line')
    line.children[1].append(gift)
    line.children[2].append(count)
    return {position, line, icon:line.children[0], label:line.children[1], amount:line.children[2]}
  }
  const rows = [card(1,'小心心'),card(2,'小心心'),card(3,'666')]
  windowRows.append(...rows.map(row=>row.position))
  list.append(windowRows)
  const variants = () => {
    const named = card(4, '玫瑰', '12')
    named.icon.alt = '不使用图片名称'
    named.line.firstChild.data = '赠送了'
    named.position.querySelector('.dynamic-user').className = virtual.prefix + 'nickname'
    const numeric = card(5, '520')
    numeric.amount.textContent = 'x 88'
    numeric.position.querySelector('.dynamic-user').textContent = '模拟观众: '
    const mixed = card(6, '限定 星河🚀')
    mixed.amount.textContent = ' X99 '
    mixed.icon.removeAttribute('alt')
    for (const el of mixed.position.querySelectorAll('[class^="dynamic-"]')) el.removeAttribute('class')
    const multi = card(7, '人气票', '1000')
    setTimeout(() => { multi.amount.textContent = ' × 1200' }, 135)
    // An explicit chat body always wins, even with the same visual layout.
    const typed = card(8, '花束')
    typed.line.className = virtual.prefix + 'content-with-emoji-text'
    const hidden = card(9, '不可见')
    hidden.label.hidden = true
    const malformed = card(10, '无效', '0')
    const suffix = card(11, '无效', '1段话')
    const extra = card(16, '带尾注')
    extra.line.append('不是送礼行')
    windowRows.append(...[named,numeric,mixed,multi,typed,hidden,malformed,suffix,extra].map(x=>x.position))
    virtual.add(12, '模拟聊天', '送出了礼物 ×123')
  }
  const split = () => {
    const brief = card(13, '短暂提示', '3')
    const late = card(14, '稍后加载', '21')
    late.amount.remove()
    const missing = card(15, '未完成')
    missing.label.textContent = ''
    windowRows.append(brief.position, late.position, missing.position)
    setTimeout(() => brief.position.remove(), 180)
    return () => late.line.append(late.amount)
  }
  globalThis.giftList = {windowRows, variants, split}
  return true
})()
