// Synthetic guest page only. No credentials, external pages or network.
(() => {
  if (location.href !== 'about:blank') throw new Error('offline fixture only')
  const header = document.createElement('button')
  header.textContent = '登录'
  const hint = document.createElement('div')
  hint.textContent = '登录后才能发言'
  const gate = document.createElement('div')
  gate.setAttribute('role', 'dialog')
  gate.innerHTML = '<span>请登录后</span><strong>继续观看直播</strong>'
  gate.hidden = true
  document.body.append(header, hint, gate)
  const chat = addRow('ordinary', 'content-with-emoji-text', '登录后继续观看直播')
  chat.lastChild.setAttribute('role', 'dialog')

  globalThis.showLogin = () => { gate.hidden = false }
  globalThis.hideLogin = () => { gate.hidden = true }
  globalThis.showCover = () => {
    gate.removeAttribute('role')
    gate.style.cssText = 'position:fixed;inset:0;background:white;z-index:10'
    gate.hidden = false
  }
  globalThis.delayLogin = () => {
    addRow('buffered', 'content-with-emoji-text', '模拟待接收')
    // Appear after the observer's settle timer but before the next Rust poll.
    setTimeout(showLogin, 180)
    return true
  }
  return true
})()
