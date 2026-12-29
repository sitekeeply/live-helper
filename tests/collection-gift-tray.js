// Fictional cards. The room's tray shell is separate from the chat panel,
// its effects canvas and the controls used to purchase gifts.
(() => {
  if (location.href !== 'about:blank') throw new Error('offline fixture only')
  const el = (tag, cls = '', text = '') => {
    const node = document.createElement(tag)
    node.className = cls
    node.textContent = text
    return node
  }
  const shell = el('div')
  shell.id = 'GiftTrayLayout'
  const tray = el('div', 'GiftTrayPlugin')
  const group = el('div')
  const slots = [el('div'), el('div')]
  group.append(...slots)
  tray.append(group)
  const effect = el('div', 'GiftEffectPlugin')
  effect.append(el('canvas'))
  shell.append(tray, effect)
  const menu = el('div')
  menu.id = 'GiftMenuLayout'
  const make = (sender, verb, gift, id) => {
    const card = el('div')
    if (id) card.dataset.msgId = id
    const portrait = el('img', 'avatar')
    portrait.alt = '头像'
    const label = el('div')
    const author = el('div')
    author.append(el('span', 'level', '19'), el('span', 'dynamic', sender))
    const line = el('div')
    line.append(el('span', '', verb))
    if (typeof gift === 'string') line.append(el('span', '', gift))
    else if (gift) line.append(gift)
    label.append(author, line)
    card.append(portrait, label)
    return card
  }
  const setup = () => document.body.append(shell, menu)
  const first = () => {
    effect.append(make('动画', '送出', '火箭'))
    menu.append(make('工具栏', '送出', '火箭'))
    const offered = el('button')
    offered.append(make('按钮', '送出', '火箭'))
    slots[1].replaceChildren(offered)
    const row = make('模拟甲', '送出了', '花束', 'tray-a')
    slots[0].replaceChildren(row)
    setTimeout(() => row.append(el('span', 'count', ' ×3')), 115)
  }
  const next = () => {
    slots[0].firstChild.lastChild.textContent = ' ×4'
    const image = el('img')
    image.alt = '心形'
    const row = make('模拟乙', '送', image)
    slots[1].replaceChildren(row)
    setTimeout(() => slots[1].replaceChildren(), 145)
  }
  const duplicate = () => {
    const row = addRow('tray-a', 'display-text', '送出了花束 ×4')
    row.firstChild.textContent = '模拟甲'
    slots[0].replaceChildren(make('模拟甲','送出','花束 ×4','tray-a'))
    const hidden = make('隐藏', '送出', '星星')
    hidden.hidden = true
    slots[1].replaceChildren(hidden)
  }
  globalThis.trayDemo = {el, shell, tray, group, slots, effect, menu, make, setup, first, next, duplicate}
  return true
})()
