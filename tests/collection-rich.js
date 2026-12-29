// Fictional viewers. Exercise what the room actually renders, not an API
// response or an HTML string supplied by a viewer.
(() => {
  if (location.href !== 'about:blank') throw new Error('offline fixture only')
  const {add, make, prefix, announce} = virtual
  const icon = attrs => {
    const img = make('img')
    for (const [attr, value] of Object.entries(attrs)) img.setAttribute(attr, value)
    return img
  }
  // An author medal must not become part of a chat, even without a body.
  const alone = add(50, '纯表情', '')
  alone.nick.before(icon({alt:'奖牌'}))
  const emoji = make('span', prefix + 'content-with-emoji-emoji')
  emoji.append(icon({'aria-label':'鼓掌'}))
  alone.content.replaceChildren(emoji)
  const mixed = add(51, '图文', '🎙️开始')
  mixed.content.append(icon({title:'加油'}),make('span',prefix+'content-with-emoji-text','中间'),
    emoji.cloneNode(true),make('span',prefix+'content-with-emoji-text','结束'))
  mixed.body.append(icon({alt:'[笑]'}))
  const hidden = icon({alt:'不可见'})
  hidden.hidden = true
  mixed.body.append(hidden)
  const sticker = add(52, '大表情', '')
  sticker.content.replaceChildren(icon({}))
  const wrapped = add(53, '标签', '')
  const titled = make('span', prefix+'content-with-emoji-emoji')
  titled.title = '比心'
  titled.append(icon({alt:'emoji'}))
  wrapped.content.replaceChildren(titled)
  add(54, '文字', '送出了玫瑰 ×8')
  const banner = announce('通知', '送出了小心心 ×3')
  banner.dataset.msgId = 'banner-1'
  const card = add(55, '礼物甲', '')
  card.nick.textContent = '礼物甲'
  card.content.replaceChildren('送出',icon({alt:'玫瑰'}),make('span','count',' ×2'))
  const notice = addRow('gift-2','display-text','送出了')
  notice.firstChild.textContent = '礼物乙'
  notice.lastChild.append(icon({title:'小心心'}),' ×5')
  const nested = make('div', prefix+'item')
  nested.dataset.messageId = 'gift-3'
  const action = make('span',prefix+'display-text')
  action.append(make('span', prefix+'badge', '12'), make('span','','礼物丙'),
    make('span','','赠送了'), make('span','','鲜花 ×1'))
  nested.append(action)
  virtual.list.append(nested)
  virtual.list.append(nested.cloneNode(true))
  // Decorative and ambiguous rows must not be treated as financial events.
  announce('围观', '点赞了')
  announce('围观', '关注了主播')
  const badge = add(56,'勋章','')
  badge.content.replaceChildren()
  const medal = make('span',prefix+'badge')
  medal.append(icon({alt:'等级'}))
  badge.nick.before(medal)
  const plain = add(57,'普通文字','')
  plain.content.textContent = '送出了一个火箭'
  const single = make('div',prefix+'item')
  single.append(make('span',prefix+'display-text','匿名送出了礼物'))
  virtual.list.append(single)
  // A genuinely loaded image can be previewed without exposing its URL.
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = 32
  const ctx = canvas.getContext('2d')
  ctx.fillStyle = '#d55'
  ctx.fillRect(0,0,32,32)
  const local = add(58,'图片','✨ ')
  local.body.append(icon({alt:'[红方块]',src:canvas.toDataURL()}),' 好')
  const delayed = add(59,'后到的表情','')
  const lazy = icon({})
  delayed.content.replaceChildren('左',lazy,'右')
  setTimeout(() => lazy.title = '加油', 145)
  const gift = make('div',prefix+'gift-message')
  gift.append(make('span',prefix+'nickname','独立提醒'), '送出了', icon({'data-gift-name':'气球'}))
  virtual.list.parentElement.append(gift)
  setTimeout(() => gift.append(' ×6'), 135)
  // Synthetic variants: a dedicated card can reuse normal text spans.
  // A notice may also have a separate verb and a rich gift name.
  const text = value => make('span', prefix+'content-with-emoji-text', value)
  const name = value => make('span', prefix+'nickname', value)
  const item = (parent, id, ...parts) => {
    const row = make('div', prefix+'item')
    row.dataset.msgId = id
    const label = make('span', prefix+'display-text')
    label.append(...parts)
    row.append(label)
    parent.append(row)
    return row
  }
  const rich = make('span', prefix+'gift-message')
  rich.append(name('混排'), text('送出了'), icon({alt:'鲜花'}), text(' ×1'))
  item(virtual.list, 'mixed', rich)
  setTimeout(() => rich.lastChild.textContent = ' ×9', 130)
  item(virtual.list, 'split', name('分段'), make('span','','送出'), text('星星 ×2'))
  const side = make('div', prefix+'list')
  virtual.list.parentElement.append(side)
  const author = make('a', 'dynamic')
  author.append(make('span','','副列表'))
  item(side, 'side', author, make('span','','送出了花束 ×5'))
  const brief = make('span', prefix+'gift-message')
  brief.append(name('短提示'), text('送出'), icon({alt:'气球'}))
  const flash = item(virtual.list, 'brief', brief)
  const bottom = announce('浮条', '赠送了星星 ×3')
  bottom.classList.remove(prefix+'item')
  item(virtual.list, 'typed', name('无冒号聊天'), text('送出了花束 ×1'))
  const missing = make('span', prefix+'gift-message')
  missing.append(name('缺少礼物'), text('送出'))
  const incomplete = item(virtual.list, 'incomplete', missing)
  setTimeout(() => {
    flash.remove()
    bottom.remove()
    incomplete.remove()
  }, 180)
  return true
})()
