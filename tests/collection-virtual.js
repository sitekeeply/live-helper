// Synthetic data only. Model the room's virtual list without its generated CSS classes.
(() => {
  if (location.href !== 'about:blank') throw new Error('offline fixture only')
  const list = slot.parentElement
  const panel = list.parentElement
  const make = (name, cls = '', text = '') => {
    const el = document.createElement(name)
    el.className = cls
    el.textContent = text
    return el
  }
  const prefix = 'webcast-chatroom___'
  const add = (index, author, message) => {
    const pos = make('div')
    pos.dataset.index = index
    const row = make('div', prefix + 'item ' + prefix + 'item_new')
    const wrap = make('div', prefix + 'item-wrapper')
    const group = make('div', 'layout')
    const badge = make('span', 'decoration', '12')
    const nick = make('span', 'dynamic-' + index, author)
    nick.append('：')
    const content = make('span', 'message-' + index)
    const body = make('span', prefix + 'content-with-emoji-text', message)
    content.append(body)
    group.append(badge, nick, content)
    wrap.append(group)
    row.append(wrap)
    pos.append(row)
    list.append(pos)
    return {pos, row, nick, body, content}
  }
  const bannerList = make('div', prefix + 'list')
  const banner = make('div', prefix + 'bottom-message')
  bannerList.append(banner)
  panel.prepend(bannerList)
  const announce = (author, action) => {
    const row = make('div', prefix + 'item ' + prefix + 'bottom_message')
    row.dataset.id = 'not-a-message-id'
    const line = make('div')
    line.append(make('span', '', '12'), make('span', '', author), make('span', '', action))
    row.append(line)
    banner.append(row)
    return row
  }
  announce('旧通知', '来了')
  const initial = add(40, '旧行', '启动前')
  // The main list can itself contain a nested, empty notice tray.
  list.append(make('div'))
  list.lastChild.append(make('div', prefix + 'bottom-message'))
  globalThis.virtual = {list, banner, initial, add, announce, make, prefix}
  return true
})()
