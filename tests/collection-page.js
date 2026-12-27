// Run only on the offline blank page, with the collector already subscribed.
(() => {
  if (location.href !== 'about:blank') throw new Error('offline fixture only')
  function render() {
    if (globalThis.liveRoom || globalThis.takeLiveEvents || globalThis.addRow) return
    globalThis.pageOnly = true
    const feed = document.querySelector('#chatroom .webcast-chatroom___list')
    feed.dataset.pageScript = 'ready'
    setTimeout(() => {
      const row = feed.firstElementChild
      row.dataset.msgId = 'reused'
      row.firstChild.textContent = 'T：'
      row.lastChild.firstChild.data = '第一条'
      const duplicate = row.cloneNode(true)
      duplicate.lastChild.textContent = '重复渲染'
      feed.append(duplicate)
      const next = row.cloneNode(true)
      next.dataset.msgId = 'added'
      next.firstChild.textContent = 'N：'
      next.lastChild.textContent = ''
      feed.append(next)
      queueMicrotask(() => { next.lastChild.textContent = '第二条 🎙️' })
    }, 0)
  }
  const script = document.createElement('script')
  script.textContent = '(' + render.toString() + ')()'
  document.head.append(script)
  script.remove()
  return !globalThis.pageOnly && !!globalThis.takeLiveEvents &&
    document.querySelector('#chatroom .webcast-chatroom___list').dataset.pageScript === 'ready'
})()
