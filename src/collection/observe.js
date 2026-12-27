// Install only after the operator has pressed Start and the server has
// matched the current session. This runs in Chromium's isolated JS world.
(() => {
  const page = globalThis.liveRoom
  const initial = page.probe()
  if (initial.state === 'blocked' || initial.state === 'login_required') return initial
  const {root, feed} = page.controls()
  if (initial.state !== 'live' || !initial.session || !feed) return {state:'changed'}
  const item = '.webcast-chatroom___item'
  const tray = '.webcast-chatroom___bottom-message'
  const bottom = '.webcast-chatroom___bottom_message'
  const banner = tray + ',' + bottom
  const rows = item + ',' + banner
  const nickname = '.webcast-chatroom___nickname'
  const wrapper = '.webcast-chatroom___item-wrapper'
  const body = '.webcast-chatroom___content-with-emoji-text'
  const notice = '.webcast-chatroom___display-text'
  const metrics = {
    dom_changes:0, text_changes:0, new_nodes:0, candidate_rows:0, unmatched_rows:0,
    empty_polls:0, polls_with_body:0, chat_rows:0, slot_reuses:0, slot_redraws:0
  }
  // Count only completed, measurable responses to the page's own interaction
  // polls. Never fetch, replay or read a response. Opaque timings, cache hits
  // and unsupported browsers are unknown, not proof of an empty response.
  let timings
  try {
    timings = new PerformanceObserver(entries => {
      for (const entry of entries.getEntries()) {
        if (entry.initiatorType !== 'xmlhttprequest' && entry.initiatorType !== 'fetch') continue
        if (entry.responseStatus !== 200 || !(entry.responseStart > 0) || !(entry.transferSize > 0)) continue
        let url
        try { url = new URL(entry.name) } catch { continue }
        if (url.origin !== location.origin || !/^\/webcast\/im\/fetch\/?$/.test(url.pathname)) continue
        if (entry.decodedBodySize > 0) metrics.polls_with_body++
        else if (entry.decodedBodySize === 0 && entry.encodedBodySize === 0) metrics.empty_polls++
      }
    })
    timings.observe({entryTypes:['resource']})
  } catch { /* Optional diagnostic. DOM observation works without resource timings. */ }
  const handled = new WeakMap()
  const original = new WeakSet(root.querySelectorAll('*'))
  const initialIds = new Set()
  // Positions can wrap after a long stream. Only the most recent occupants
  // are needed to distinguish a remount from a new message at the same index.
  const initialSlots = new Map()
  const usedSlots = new Set()
  const recentSlots = new Map()
  const pending = new Map()
  let queue = [], sequence = 0, bytes = 0, failure = null
  let timer = null
  let lastCheck = 0
  const encoder = new TextEncoder()
  const size = value => encoder.encode(value).length

  function rowKey(row) {
    const id = row.getAttribute('data-msg-id') || row.getAttribute('data-message-id')
    if (id && /^[a-zA-Z0-9:_-]{1,100}$/.test(id)) return 'msg:' + id
    // A virtual position is a rendering hint, never an event or viewer ID.
    if (!row.matches(item) || !feed.contains(row)) return null
    const index = row.parentElement?.getAttribute('data-index')
    return index && /^(0|[1-9][0-9]{0,14})$/.test(index) ? 'slot:' + index : null
  }

  function chatName(row, part) {
    // New room builds give the name a generated CSS class. Only accept a
    // colon-terminated sibling before the body in the same message wrapper.
    // Do not split the entire row: badges, links and the text may contain ':'.
    const wrap = part?.closest(wrapper)
    if (!wrap || wrap.closest(item) !== row) return null
    for (const container of [part, part.parentElement]) {
      if (!container || container === wrap || !wrap.contains(container)) break
      const name = container.previousElementSibling
      if (name?.matches('span') && !name.childElementCount && page.visible(name) &&
          !name.matches(body) && /[:：]\s*$/.test(name.innerText)) return name
    }
    return null
  }

  function joinParts(row) {
    // A banner can contain several animated rows at once. Read the name
    // and the separate action from one row. Do not use data-id as identity.
    if (!row.matches(bottom) || !row.parentElement?.matches(tray) || !row.hasAttribute('data-id')) return
    const label = row.querySelector(':scope > div > span:last-child')
    const name = label?.previousElementSibling
    if (!name?.matches('span') || name.childElementCount || label.childElementCount ||
        !page.visible(name) || !page.visible(label) || /[:：]\s*$/.test(name.innerText)) return
    return {name, label}
  }

  function bodyText(part) {
    // innerText leaves out inline emoji images. Keep their accessible text
    // in DOM order without ever reading an image URL or an author's badges.
    if (!part.querySelector('img[alt]')) return part.innerText
    const walker = document.createTreeWalker(part, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT)
    let text = ''
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      if (node.nodeType === Node.TEXT_NODE) {
        if (page.visible(node.parentElement)) text += node.data
      } else if (node.matches('img[alt], br') && page.visible(node)) {
        text += node.tagName === 'BR' ? '\n' : node.alt
      }
      if (text.length > 8192) break
    }
    return text
  }

  // Inspect only the presence of text, without accessing its contents.
  function* textNodes(node) {
    if (node.nodeType === Node.TEXT_NODE) {
      if (node.length) yield node
      return
    }
    const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT)
    for (let text = walker.nextNode(); text; text = walker.nextNode()) {
      if (text.length) yield text
    }
  }
  // Remember identity only. A completely empty, unassigned slot may receive
  // its first message later. Never read the text of pre-existing messages.
  for (const el of root.querySelectorAll(rows + ',[data-msg-id],[data-message-id]')) {
    const id = rowKey(el)
    if (id?.startsWith('msg:') || !textNodes(el).next().done) {
      handled.set(el, id)
      if (id?.startsWith('msg:')) initialIds.add(id)
      if (id?.startsWith('slot:')) {
        initialSlots.set(id, {row:new WeakRef(el)})
        usedSlots.add(id)
      }
    }
  }

  // At the list cap, existing items can move down one index before the
  // next append. Move all their snapshots together, so a later full repaint
  // does not replay the window. A position change alone never emits an event.
  function reindex(slots) {
    const moves = []
    for (const [id, entry] of slots) {
      const row = entry.row.deref()
      if (!row || !feed.contains(row)) continue
      const next = rowKey(row)
      if (next === id || !next?.startsWith('slot:')) continue
      slots.delete(id)
      moves.push([next, entry])
    }
    for (const [id, entry] of moves) slots.set(id, entry)
  }

  function slotRedraw(row, id, message) {
    const last = recentSlots.get(id)
    const sameNode = handled.get(row) === id
    // Keep a same-position edit out of the feed, including a later clone of
    // the edit. An in-place replacement must change both author and body.
    if (sameNode && !last) return true
    const sameAuthor = last?.nickname === message.nickname
    const sameBody = last?.kind === message.kind && last.text === message.text
    const redraw = sameNode ? sameAuthor || sameBody : sameAuthor && sameBody
    recentSlots.delete(id)
    recentSlots.set(id, {row:new WeakRef(row), nickname:message.nickname, kind:message.kind, text:message.text})
    if (recentSlots.size > 100) recentSlots.delete(recentSlots.keys().next().value)
    if (!redraw) {
      if (usedSlots.has(id)) metrics.slot_reuses++
      usedSlots.add(id)
    }
    return redraw
  }

  function read(row, {at, id, updated}) {
    if (!root.contains(row) || !page.visible(row)) return
    if (id !== rowKey(row)) return
    if (id && initialIds.has(id)) { handled.set(row, id); return true }
    const virtual = id?.startsWith('slot:')
    if (virtual && initialSlots.has(id)) {
      // Exclude a copy of a pre-start row without reading its text or
      // retaining a detached DOM tree. Never reserve the index for the run.
      const old = initialSlots.get(id).row.deref()
      if (old && old !== row && (old.isEqualNode(row) || (feed.contains(old) && rowKey(old) === id))) {
        initialSlots.set(id, {row:new WeakRef(row)})
        handled.set(row, id)
        metrics.slot_redraws++
        return true
      }
      initialSlots.delete(id)
    }
    const inFeed = feed.contains(row) && row.matches(item)
    const parts = [...row.querySelectorAll(body)].filter(el => !el.closest(nickname) && page.visible(el))
    const join = !parts.length && joinParts(row)
    const name = row.querySelector(nickname) || (inFeed ? chatName(row, parts[0]) : join?.name)
    if (!page.visible(name)) return
    const nick = name.innerText.trim().replace(/[:：]\s*$/, '').trim()
    if (!nick || size(nick) > 512) return
    const message = {nickname:nick, occurred_at:at}
    if (parts.length && inFeed) {
      if (updated && !parts.includes(updated)) return
      const text = parts.map(bodyText).join('').trim()
      if (!text || size(text) > 8192) return
      message.kind = 'chat'
      message.text = text
    } else {
      // Require a dedicated notice node. Never infer entry from counts,
      // free-form chat, likes, gifts, badges or a bare nickname.
      const label = row.querySelector(notice) || join?.label
      if (parts.length || !label && !row.matches(banner)) return
      if (updated && updated !== label) return
      if (label && !page.visible(label)) return
      let text = (label || row).innerText.trim()
      if (!join && text.startsWith(nick)) text = text.slice(nick.length).trim()
      if (!/^(?:进入了?直播间|加入了?直播间|来了)[!！]?$/.test(text)) return
      message.kind = 'join'
    }
    if (virtual && slotRedraw(row, id, message)) {
      handled.set(row, id)
      metrics.slot_redraws++
      return true
    }
    // Rust deduplicates event IDs for the entire run. Only real message
    // IDs may be reused here, even if the page reuses an index or element.
    message.event_id = id?.startsWith('msg:') ? id : 'node:' + (++sequence)
    bytes += size(JSON.stringify(message))
    if (bytes > 192 * 1024 || queue.length >= 256) { failure = 'limit'; return }
    queue.push(message)
    if (message.kind === 'chat') metrics.chat_rows++
    handled.set(row, id)
    return true
  }

  function updatedPart(mutation) {
    if (!mutation || mutation.type === 'attributes') return
    const selector = body + ',' + notice
    const changed = mutation.type === 'characterData' ? [mutation.target] : mutation.addedNodes
    for (const node of changed) {
      if (node.nodeType === Node.ELEMENT_NODE) {
        const image = node.matches('img[alt]') ? node : node.querySelector('img[alt]')
        const part = image?.closest(body)
        if (part && !image.closest(nickname)) return part
      }
      for (const text of textNodes(node)) {
        const el = text.parentElement
        const part = el?.closest(selector)
        if (part && !el.closest(nickname)) return part
      }
    }
  }

  function consider(row, mutation) {
    if (!row || !root.contains(row)) return
    // A tray is a container, not a single message. Otherwise keep the
    // outer item when a renderer nests a notice inside the item.
    if (row.matches(tray) && row.querySelector(item)) return
    const parent = row.parentElement?.closest(rows)
    if (parent && root.contains(parent) && !(parent.matches(tray) && row.matches(item))) {
      return consider(parent, mutation)
    }
    const id = rowKey(row)
    const previous = handled.get(row)
    let updated
    if (previous !== undefined) {
      // A virtualized list can reuse an element. Reordering, anonymous
      // edits, key-only updates and nickname changes cannot prove a new chat.
      if (!previous || !id || initialIds.has(id)) return
      if (id === previous && (!id.startsWith('slot:') || !recentSlots.has(id))) return
      updated = updatedPart(mutation)
      if (!updated) return
    }
    const entry = pending.get(row)
    if (entry?.id === id) {
      if (updated) entry.updated = updated
      // A renderer can insert the message body in a later turn.
      if (mutation?.type !== 'attributes') entry.ready = Date.now() + 80
      scheduleRead(80)
      return
    }
    if (pending.size >= 512) { failure = 'limit'; return }
    metrics.candidate_rows++
    const at = Date.now()
    pending.set(row, {at, ready:at + 80, id, updated})
    scheduleRead(80)
  }
  const observer = new MutationObserver(records => {
    if (failure) return
    let shifted = false
    for (const mutation of records) {
      if (mutation.attributeName === 'data-index') {
        if (feed.contains(mutation.target)) shifted = true
        continue
      }
      // Some renderers attach the item class after inserting a complete row.
      // Ignore animation classes and never rediscover pre-subscription rows.
      if (mutation.attributeName === 'class') {
        const el = mutation.target
        if (!el.matches(rows) || handled.has(el) || pending.has(el) || original.has(el)) continue
      }
      const inList = feed.contains(mutation.target)
      if (inList) {
        metrics.dom_changes++
        // textContent replaces child nodes; Text.data updates characterData.
        if (mutation.type === 'characterData' ||
            [...mutation.addedNodes, ...mutation.removedNodes].some(n => n.nodeType === Node.TEXT_NODE)) {
          metrics.text_changes++
        }
      }
      const target = mutation.target.nodeType === Node.ELEMENT_NODE ? mutation.target : mutation.target.parentElement
      consider(target?.closest(rows), mutation)
      for (const node of mutation.addedNodes) {
        if (node.nodeType !== Node.ELEMENT_NODE) continue
        if (inList) metrics.new_nodes++
        if (node.matches(rows)) {
          if (inList && handled.has(node)) shifted = true
          consider(node)
        }
        for (const row of node.querySelectorAll(rows)) consider(row)
      }
    }
    if (shifted) {
      reindex(initialSlots)
      reindex(recentSlots)
    }
  })
  observer.observe(root,{
    childList:true, subtree:true, characterData:true,
    attributeFilter:['data-msg-id','data-message-id','data-index','class']
  })

  function finish(state) {
    failure = state
    if (timer !== null) clearTimeout(timer)
    timer = null
    observer.disconnect()
    timings?.disconnect()
    pending.clear()
    initialSlots.clear()
    usedSlots.clear()
    recentSlots.clear()
    queue = []
    return {state}
  }
  // A visible row may disappear before the next Rust poll. Snapshot settled
  // rows inside the isolated world, using a single timer for the whole batch.
  function scheduleRead(delay) {
    if (timer === null) timer = setTimeout(() => {
      timer = null
      drain()
    }, delay)
  }
  let viewers = initial.viewer_count
  function drain() {
    if (failure) return finish(failure)
    if (!page.onTarget()) return finish('changed')
    const restriction = page.blockReason()
    if (restriction) return finish(restriction)
    if (!navigator.onLine) return finish('disconnected')
    const now = Date.now()
    if (now - lastCheck >= 2000 || !feed.isConnected) {
      lastCheck = now
      if (page.notice() === 'ended') return finish('ended')
      const info = page.metadata()
      if (info?.id !== initial.session || info.status !== 2) return finish('changed')
      viewers = info.viewer_count
      if (!root.isConnected || !feed.isConnected || !page.visible(feed)) return finish('disconnected')
    }
    let delay = Infinity
    for (const [row, entry] of pending) {
      if (now < entry.ready && now - entry.at < 2000) {
        delay = Math.min(delay, entry.ready - now)
        continue
      }
      const done = read(row, entry)
      if (failure) return finish(failure)
      if (done || !row.isConnected || now - entry.at >= 2000) {
        if (!done) metrics.unmatched_rows++
        pending.delete(row)
      }
    }
    if (delay < Infinity) scheduleRead(delay)
  }
  globalThis.takeLiveEvents = () => {
    const stopped = drain()
    if (stopped) return stopped
    const events = queue
    queue = []
    bytes = 0
    const stats = {
      ...metrics,
      viewer_count:viewers,
      visible_rows:[...feed.querySelectorAll(item)].filter(page.visible).length,
      input_present:!!root.querySelector('#chatInput,[data-e2e="live-chatting"],[contenteditable=true],textarea')
    }
    return {state:'live',session:initial.session, events, stats}
  }
  return {state:'live',session:initial.session}
})()
