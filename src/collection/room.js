// Executed in a private Chromium world. Read only the requested room's
// published metadata. Neither page scripts nor text from the page are executed.
(room => {
  const panel = '#chatroom, [data-e2e="live-chat-room"]'
  const list = '.webcast-chatroom___list, #chatroom-list'
  const visible = el => !!el && el.getClientRects().length > 0 && getComputedStyle(el).visibility !== 'hidden'
  const shown = (scope, selector) => [...scope.querySelectorAll(selector)].find(visible)
  const digits = value => typeof value === 'string' && /^[1-9][0-9]{0,23}$/.test(value)
  const viewerContent = '.webcast-chatroom___item,.webcast-chatroom___bottom-message,[contenteditable=true],[data-e2e=live-chatting]'
  const modal = 'dialog[open],[role="dialog"],[role="alertdialog"],[aria-modal=true]'
  const loginPanel = '[id*=login-panel],#login-pannel,[class*=login-mask],[data-e2e=login-modal]'
  const loginCopy = /登录(?:抖音)?(?:成功)?(?:后)?(?:方可|即可|才能|才可|可以|可|以|并)?(?:继续|完整|正常)?(?:观看|看直播|收看|查看(?:直播间)?(?:聊天|消息|弹幕|评论|互动)|接收(?:直播间)?(?:聊天|消息|弹幕|评论|互动))/
  function isLoginGate(el) {
    if (!visible(el) || el.closest(viewerContent) || el.closest('[aria-hidden=true]') ||
        el.checkVisibility?.({checkOpacity:true, checkVisibilityCSS:true}) === false) return false
    if (el.matches(loginPanel)) return true
    // Never search the whole page for a phrase a viewer could have typed.
    if (el.querySelector(panel + ',' + viewerContent)) return false
    const text = (el.innerText || '').replace(/\s/g, '')
    if (loginCopy.test(text)) return true
    // A sign-in form inside a dialog also indicates a gate. A normal header
    // button and "sign in to comment" hints alone do not.
    return el.matches(modal) && (/扫码登录|登录抖音|手机号登录|验证码登录|密码登录/.test(text) ||
      /登录/.test(el.getAttribute('aria-label') || '') || !!el.querySelector('iframe[title*="登录"]'))
  }

  function blockReason() {
    if (/安全检查|验证/.test(document.title) ||
        shown(document, '[id*=captcha],[class*=captcha],iframe[src*=captcha]')) return 'blocked'
    if (/登录后观看/.test(document.title) ||
        [...document.querySelectorAll(loginPanel + ',' + modal)].some(isLoginGate)) return 'login_required'
    // Some delayed gates are plain overlays with generated class names.
    // Check only what covers the middle of the viewport or chat panel.
    const panelBox = shown(document, panel)?.getBoundingClientRect()
    const points = [[innerWidth / 2, innerHeight / 2]]
    if (panelBox) points.push([panelBox.x + panelBox.width / 2, panelBox.y + panelBox.height / 2])
    for (const [x, y] of points) {
      for (let el = document.elementFromPoint(x, y); el && el !== document.body; el = el.parentElement) {
        if (el.matches(viewerContent) || el.matches(panel)) break
        const position = getComputedStyle(el).position
        if ((position === 'fixed' || position === 'absolute') && isLoginGate(el)) return 'login_required'
      }
    }
    return null
  }
  const onTarget = () => location.origin === 'https://live.douyin.com' &&
    (location.pathname === '/' + room || location.pathname === '/' + room + '/')

  // The page publishes chunks containing a JSON roomStore. Extract the object
  // by balancing braces outside strings, even when the title contains braces.
  function storeFrom(chunk) {
    const key = /"roomStore"\s*:\s*(?=\{)/.exec(chunk)
    if (!key) return null
    const start = key.index + key[0].length
    let depth = 0, quoted = false
    for (let i = start; i < chunk.length; i++) {
      const ch = chunk[i]
      if (quoted && ch === '\\') { i++; continue }
      if (ch === '"') { quoted = !quoted; continue }
      if (quoted) continue
      if (ch === '{') depth++
      if (ch === '}' && --depth === 0) return JSON.parse(chunk.slice(start, i + 1)).roomInfo
    }
    return null
  }

  // Accept only a scoped online audience count. Never parse likes, total
  // visitors, free-form chat text or a rounded label such as "10万+".
  function onlineCount(info) {
    const stats = info.room_view_stats
    const raw = /在线|在看/.test(stats?.display_long || '') ? stats.display_value : null
    for (const n of [raw, info.user_count, info.user_count_str]) {
      if (/^\d{1,12}$/.test(String(n))) return Number(n)
    }
    return null
  }

  function metadata() {
    let match
    for (const script of document.scripts) {
      if (script.src) continue
      const text = script.textContent
      if (!text.includes('roomStore') || text.length > 8 * 1024 * 1024) continue
      const push = text.match(/__pace_f\.push\((\[.*\])\)\s*;?\s*$/s)
      if (!push) continue
      try {
        const chunks = JSON.parse(push[1])
        for (const chunk of chunks) {
          if (typeof chunk !== 'string') continue
          const info = storeFrom(chunk)
          if (!info || String(info.web_rid) !== room) continue
          const id = info.room?.id_str
          if (!digits(id) || (info.roomId && info.roomId !== id)) return { conflict: true }
          const status = info.room.status
          if (match && (match.id !== id || match.status !== status)) return { conflict: true }
          match = { id, status, viewer_count:onlineCount(info.room) ?? match?.viewer_count ?? null }
        }
      } catch { /* Ignore unrelated or incomplete application chunks. */ }
    }
    return match
  }

  // Don't classify a comment, nickname, recommendation or replay as a live
  // status. In particular, the video element may play after the room ended.
  function notice() {
    for (const el of document.querySelectorAll('div,span,p,h1,h2,h3')) {
      if (el.childElementCount || el.closest('#chatroom,.webcast-chatroom,[data-e2e="live-chat-room"],a,aside,nav,[data-e2e*="nickname"]')) continue
      const t = el.textContent.trim()
      if (t.length > 48 || !/直播已结束|主播已下播|暂未开播|还未开播/.test(t) || !visible(el)) continue
      if (/^(?:本场|本次|该)?直播已结束|^主播已下播/.test(t)) return 'ended'
      if (/^(?:主播)?(?:暂未开播|还未开播)/.test(t)) return 'offline'
    }
    return null
  }

  function controls() {
    // querySelectorAll returns document order, regardless of the order of
    // selectors. A generic status log can precede the actual chat list.
    const panels = [...document.querySelectorAll(panel)].filter(visible)
    for (const selector of [list, '[role="log"]']) {
      for (const root of panels) {
        // The transient bottom notice can be a sibling with the same list
        // class. It has no chat history and can be mounted first.
        const feed = [...root.querySelectorAll(selector)].find(el =>
          visible(el) && !el.querySelector(':scope > .webcast-chatroom___bottom-message'))
        if (feed) return {root, feed}
      }
    }
    return {root:panels[0]}
  }
  function probe() {
    if (!onTarget()) return {state:'moved'}
    const restriction = blockReason()
    if (restriction) return {state:restriction}
    const info = metadata()
    if (info?.conflict) return {state:'moved'}
    const {root, feed} = controls()
    const report = {
      player_visible:!!shown(document,'video'),
      chat_panel_visible:!!root, chat_list_visible:!!feed,
      chat_rows_visible:!!feed && !!shown(feed, '.webcast-chatroom___item:not(.webcast-chatroom___bottom_message)')
    }
    if (!info) return {...report,state:'unknown'}
    const message = notice()
    if (message === 'ended' && info.status === 4) return {...report,state:'ended'}
    if (message === 'offline' && info.status !== 2) return {...report,state:'offline'}
    if (info.status === 2 && !message) return {...report,state:'live',session:info.id,viewer_count:info.viewer_count}
    return {...report,state:'unknown'}
  }
  globalThis.liveRoom = {probe,controls,metadata,notice,blockReason,onTarget,visible}
  return true
})
