const $ = id => document.getElementById(id)
const audio = $('audio')
const PATHS = {
  play: 'M8,5v14l11,-7z', pause: 'M6,19h4V5H6zM14,5v14h4V5z', next: 'M6,18l8.5,-6L6,6zM16,6v12h2V6z',
  prev: 'M6,6h2v12H6zM9.5,12l8.5,6V6z', close: 'M19,6.41L17.59,5 12,10.59 6.41,5 5,6.41 10.59,12 5,17.59 6.41,19 12,13.41 17.59,19 19,17.59 13.41,12z',
  heart: 'M12,21.35l-1.45,-1.32C5.4,15.36 2,12.28 2,8.5 2,5.42 4.42,3 7.5,3c1.74,0 3.41,0.81 4.5,2.09C13.09,3.81 14.76,3 16.5,3 19.58,3 22,5.42 22,8.5c0,3.78 -3.4,6.86 -8.55,11.54z',
  more: 'M3,12a2,2 0,1 0,4 0a2,2 0,1 0,-4 0M10,12a2,2 0,1 0,4 0a2,2 0,1 0,-4 0M17,12a2,2 0,1 0,4 0a2,2 0,1 0,-4 0',
  shuffle: 'M10.59,9.17L5.41,4 4,5.41l5.17,5.17zM14.5,4l2.04,2.04L4,18.59 5.41,20 17.96,7.46 20,9.5V4zM14.83,13.41l-1.41,1.41 3.13,3.13L14.5,20H20v-5.5l-2.04,2.04z',
  repeat: 'M7,7h10v3l4,-4 -4,-4v3H5v6h2zM17,17H7v-3l-4,4 4,4v-3h12v-6h-2z',
  down: 'M7.41,8.59L12,13.17l4.59,-4.58L18,10l-6,6 -6,-6z',
  home: 'M10,20v-6h4v6h5v-8h3L12,3 2,12h3v8z',
  clock: 'M13,3a9,9 0,0 0,-9 9H1l3.89,3.89 0.07,0.14L9,12H6a7,7 0,1 1,2.05 4.95l-1.41,1.41A9,9 0,1 0,13 3zM12,8v5l4.28,2.54 0.72,-1.21 -3.5,-2.08V8z'
}
const GENRES = ['Trending', 'Electronic', 'Hip-Hop/Rap', 'Pop', 'Lo-Fi']
const STYLES = ['Glow', 'Bounce', 'Wave', 'Rise', 'Typewriter']

let lib = { favorites: [], recent: [], playlists: [], queue: [], index: 0, shuffle: false, repeat: 0, volume: 1, style: 'Glow', offsets: {}, festive: false }
let tab = 'Browse', genre = 'Trending', open = null, online = [], status = '', searchRun = 0
let loaded = null, loadRun = 0, resumeAt = 0, failures = 0, retried = false, sleepAt = 0
let words = [], wordsFor = null, active = -2
let loading = false, queueRun = 0, fullOpen = false, closing = null

const current = () => lib.queue[lib.index]
const liked = t => lib.favorites.some(x => x.id === t.id)
const position = () => audio.currentTime || resumeAt
let saving = 0
/** Many changes in a row are written to disk once. */
const persist = () => { clearTimeout(saving); saving = setTimeout(flush, 400) }
function flush() { clearTimeout(saving); saving = 0; ice.save({ ...lib, at: position() }) }

function el(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props)
  node.append(...children.filter(x => x != null))
  return node
}
const svg = name => `<svg viewBox="0 0 24 24"><path d="${PATHS[name]}"/></svg>`
function icon(name, label, onclick, extra = '') {
  const b = el('button', { className: 'icon ' + extra, title: label, ariaLabel: label, type: 'button' })
  b.innerHTML = svg(name)
  b.onclick = e => { e.stopPropagation(); onclick(e) }
  return b
}
const pill = (text, onclick, on) => el('button', { className: 'pill' + (on ? ' on' : ''), textContent: text, type: 'button', onclick })
/** A cover that fades in over the gradient once it has loaded. */
function art(url, ...over) {
  const image = url ? el('img', { className: 'late', alt: '', loading: 'lazy', draggable: false }) : null
  if (image) { image.onload = () => image.classList.add('in'); image.src = url }
  return el('div', { className: 'art' }, image, ...over)
}
function artistLine(t) {
  const node = el('div', { className: 'artist' }, t.explicit ? el('span', { className: 'e', textContent: 'E', title: 'Explicit' }) : null)
  node.append(t.artist)
  return node
}
const names = t => el('div', { className: 'names' }, el('div', { className: 'title', textContent: t.title }), artistLine(t))
const bars = () => el('div', { className: 'bars' }, el('i'), el('i'), el('i'))

/** Rows are 54px wide, so they get by with a small picture. */
const thumb = url => (url || '').replace(/=w\d+-h\d+/, '=w120-h120').replace(/(i\.ytimg\.com\/vi\/[^/]+\/)hqdefault/, '$1mqdefault')

/** How sync() builds a song row; node.item and node.index always point at the current song. */
const rows = (onclick, isOn, ...actions) => ({
  key: t => t.id,
  make() {
    const node = el('div', { className: 'track', tabIndex: 0 })
    node.onclick = () => onclick(node.item, node.index)
    node.onkeydown = e => { if (e.key === 'Enter' && e.target === node) node.onclick() }
    node.fill = () => {
      if (node.firstChild) return
      node.append(art(thumb(node.item.art), bars()), names(node.item), ...actions.map(make => make(node)))
      const heart = node.querySelector('.heart')
      if (heart) setHeart(heart, liked(node.item))
    }
    node.empty = () => node.replaceChildren()
    return node
  },
  update(node, t, i, isNew) {
    if (isNew && i < 14) node.fill() // the rest follows when it comes into view
    node.classList.toggle('on', isOn(t, i))
    const heart = node.querySelector('.heart')
    if (heart) setHeart(heart, liked(t), !isNew)
  }
})
const heart = node => icon('heart', 'Favorite', () => toggle(node.item), 'heart')
function setHeart(button, on, animate) {
  const was = button.classList.toggle('on', on) !== button.wasOn && button.wasOn !== undefined
  button.wasOn = on
  button.title = button.ariaLabel = on ? 'Remove from favorites' : 'Add to favorites'
  if (!on || !was || !animate) return
  const grow = motion(button, [{ transform: 'none' }, { transform: 'scale(1.45)' }], { duration: 110 })
  if (grow) grow.onfinish = () => motion(button, [{ transform: 'scale(1.45)' }, { transform: 'none' }], spring(.35, 400))
}
function toast(text) {
  $('toast').textContent = text
  $('toast').classList.add('show')
  clearTimeout(toast.timer)
  toast.timer = setTimeout(() => $('toast').classList.remove('show'), 3000)
}
function modal(title, ...content) {
  const form = $('modal').firstElementChild
  form.replaceChildren(...[title && el('h2', { textContent: title }), ...content, pill('Close', () => $('modal').close())].filter(Boolean))
  $('modal').showModal()
}

function shown() {
  if ($('search').value.trim() || tab === 'Browse') return online
  if (tab === 'Favorites') return lib.favorites
  if (tab === 'Recent') return lib.recent
  return lib.playlists.find(p => p.name === open)?.tracks || []
}

function renderPlaces(searching) {
  if (!$('tabs').children.length) $('tabs').append(...[['Browse', 'home'], ['Favorites', 'heart'], ['Recent', 'clock']].map(([name, image]) => {
    const node = el('button', { className: 'tab', type: 'button', onclick: () => go(name) })
    node.innerHTML = svg(image)
    node.append(name); node.name = name
    return node
  }))
  for (const node of $('tabs').children) node.classList.toggle('on', !searching && tab === node.name)
  sync($('lists'), lib.playlists, 'lists', {
    key: p => p.name,
    make: () => { const node = el('button', { className: 'tab', type: 'button' }); node.onclick = () => go('Playlist', node.item.name); return node },
    update(node, p) {
      const cover = coverOf(p), count = songs(p.tracks.length)
      if (node.cover !== cover || node.count !== count) node.replaceChildren(art(thumb(cover)),
        el('span', { className: 'names' }, el('span', { textContent: p.name }), el('small', { textContent: count })))
      node.cover = cover; node.count = count
      node.classList.toggle('on', !searching && tab === 'Playlist' && open === p.name)
    }
  })
  moveDrop()
}
const coverOf = p => p.art || p.tracks.find(t => t.art)?.art || ''
const songs = n => `${n} ${n === 1 ? 'song' : 'songs'}`

/** The edge that leads the way is quicker, so the drop stretches while it travels. */
function moveDrop() {
  const drop = $('drop'), box = drop.parentElement, to = box.querySelector('.tab.on')
  if (!to) { drop.style.opacity = 0; drop.at = null; return }
  const top = to.offsetTop + (to.offsetParent === box ? 0 : to.offsetParent.offsetTop)
  drop.className = drop.at === null || drop.at === undefined || drop.to === to ? '' : top > drop.at ? 'down' : 'up'
  drop.at = top; drop.to = to
  Object.assign(drop.style, { height: 'auto', opacity: 1, top: `${top}px`, bottom: `${box.offsetHeight - top - to.offsetHeight}px` })
}

function renderTop(searching) {
  const chips = $('chips').firstElementChild
  if (!chips.children.length) chips.append(...GENRES.map(g => pill(g, () => { genre = g; find() })))
  for (const chip of chips.children) chip.classList.toggle('on', chip.textContent === genre)
  $('chips').classList.toggle('open', tab === 'Browse' && !searching)
  $('chips').inert = !$('chips').classList.contains('open')
  $('searchbar').classList.toggle('typed', !!$('search').value)
}
/** Large cover, name and buttons above favorites, recent songs and playlists. */
function renderHead(scene, browsing, list) {
  const head = $('head')
  if (browsing) { head.replaceChildren(); head.scene = null; return }
  const p = tab === 'Playlist' ? lib.playlists.find(x => x.name === open) : null
  if (head.scene !== scene) {
    const cover = art(p ? coverOf(p) : '')
    if (!p) cover.innerHTML = svg(tab === 'Favorites' ? 'heart' : 'clock')
    head.count = el('p')
    head.buttons = el('div', { className: 'row' })
    head.buttons.append(pill('Play', () => shown().length && play(shown(), 0, false), true),
      pill('Shuffle', () => shown().length && play(shown(), Math.floor(Math.random() * shown().length), true)),
      ...(p ? [pill('Delete playlist', removeList)] : []))
    const text = el('div', { className: 'names' }, el('h2', { textContent: p ? p.name : tab }), head.count, head.buttons)
    head.replaceChildren(el('div', { className: 'hero' }, cover, text))
    motion(cover, [{ opacity: 0, transform: 'scale(.8) rotate(-4deg)' }, { opacity: 1, transform: 'none' }], SPRINGS.art)
    motion(text, [{ opacity: 0, transform: 'translateX(-24px)' }, { opacity: 1, transform: 'none' }], { ...SPRINGS.slide, delay: 60, fill: 'backwards' })
    head.scene = scene
  }
  head.count.textContent = songs(list.length)
  for (const button of [...head.buttons.children].slice(0, 2)) button.hidden = !list.length
}

function render() {
  const query = $('search').value.trim(), searching = !!query
  const browsing = searching || tab === 'Browse'
  const scene = searching ? `search ${query}` : `${tab} ${browsing ? genre : open}`
  const list = browsing && status ? [] : shown()
  if ($('view').scene !== scene) { $('view').scene = scene; $('view').scrollTop = 0 }
  renderPlaces(searching)
  renderTop(searching)
  renderHead(scene, browsing, list)
  const remove = node => icon('close', 'Remove from playlist', () => {
    const p = lib.playlists.find(x => x.name === open)
    p.tracks = p.tracks.filter(x => x.id !== node.item.id); persist(); render()
  })
  sync($('tracks'), list, scene, rows((t, i) => play(shown(), i), t => t.id === current()?.id, heart,
    node => icon('more', 'More options', () => menu(node.item)), ...(!searching && tab === 'Playlist' ? [remove] : [])))
  renderNote(list.length ? '' : browsing ? status || 'No songs found'
    : tab === 'Playlist' ? 'Add songs with the three dots' : 'Songs you like and play show up here')
  renderPlayer()
}
function renderNote(text) {
  const note = $('note')
  if (note.text === text) return
  note.text = text
  if (!text) return note.replaceChildren()
  if (text === LOADING) return note.replaceChildren(...Array.from({ length: 9 }, (_, i) => {
    const ghost = el('div', { className: 'ghost' }, el('b'), el('i'))
    ghost.style.setProperty('--i', i)
    ghost.style.setProperty('--w', `${i * 37 % 30}%`)
    return ghost
  }))
  note.replaceChildren(el('div', { className: 'empty' }, el('div', { textContent: text }),
    text === OFFLINE ? pill('Try again', find, true) : null))
}
const LOADING = 'Loading…', OFFLINE = "Couldn't load songs. Check your connection."

function renderPlayer() {
  const t = current(), body = document.body.classList
  body.toggle('idle', !t)
  body.toggle('playing', !audio.paused)
  body.toggle('loading', loading)
  aurora.wake()
  for (const id of ['npTitle', 'fullTitle']) marquee($(id), t?.title || '')
  $('miniTitle').textContent = t?.title || ''
  $('miniArtist').textContent = t?.artist || ''
  for (const id of ['npArtist', 'fullArtist']) $(id).replaceChildren(...(t ? [artistLine(t)] : []))
  for (const id of ['cover', 'miniArt', 'fullCover']) swap($(id), t?.art)
  aurora.cover(t?.art)
  for (const id of ['npHeart', 'fullHeart']) setHeart($(id), !!t && liked(t), $(id).song === t?.id), $(id).song = t?.id
  sync($('queue'), lib.queue, queueRun, rows((_, i) => { lib.index = i; start() }, (_, i) => i === lib.index,
    node => icon('close', 'Remove from queue', () => dequeue(node.index))))
  followQueue()
  for (const box of document.querySelectorAll('.transport')) {
    const button = box.querySelector('.play')
    button.title = button.ariaLabel = audio.paused ? 'Play' : 'Pause'
    box.querySelector('.shuffle').classList.toggle('lit', lib.shuffle)
    const repeat = box.querySelector('.repeat')
    repeat.classList.toggle('lit', lib.repeat > 0)
    repeat.classList.toggle('one', lib.repeat === 2)
    repeat.title = ['Repeat off', 'Repeat all', 'Repeat one'][lib.repeat]
  }
}
/** Keeps the playing song in sight when it changes. */
function followQueue() {
  const box = $('queue').parentElement, node = $('queue').children[lib.index]
  const at = `${queueRun} ${lib.index}`
  if (!node || box.at === at) return
  box.at = at
  glide(box, node.offsetTop - Math.max(0, Math.min(box.clientHeight * .2, (box.clientHeight - node.offsetHeight) / 2)))
}
function setLoading(on) { loading = on; document.body.classList.toggle('loading', on) }

/** Scrolls with an ease in and out; any wheel or touch takes over. */
function glide(box, to, duration = 500) {
  const from = box.scrollTop, start = performance.now(), run = box.glide = {}
  if (calm.matches) { box.scrollTop = to; return }
  box.onwheel = box.onpointerdown = () => { box.glide = null }
  const step = now => {
    if (box.glide !== run) return
    const t = Math.min(1, Math.max(0, (now - start) / duration))
    box.scrollTop = from + (to - from) * (t < .5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2)
    if (t < 1) requestAnimationFrame(step)
  }
  requestAnimationFrame(step)
}

function playButton() {
  const b = icon('play', 'Play', toggle_play, 'play')
  b.innerHTML = svg('play') + svg('pause')
  return b
}
function buildTransport(box) {
  const seek = el('input', { type: 'range', min: 0, max: 1000, value: 0, ariaLabel: 'Seek' })
  seek.oninput = () => { seek.dragging = true; paintSeek(box, seek.value / 1000 * (audio.duration || 0)) }
  seek.onchange = () => { seek.dragging = false; if (audio.duration) audio.currentTime = seek.value / 1000 * audio.duration }
  box.append(el('div', { className: 'buttons' },
    icon('shuffle', 'Shuffle', () => { lib.shuffle = !lib.shuffle; persist(); renderPlayer() }, 'shuffle'),
    icon('prev', 'Previous song', previous, 'prev'), playButton(), icon('next', 'Next song', () => next(true), 'next'),
    icon('repeat', 'Repeat', () => { lib.repeat = (lib.repeat + 1) % 3; persist(); renderPlayer() }, 'repeat')),
    el('div', { className: 'seek' }, el('span', { textContent: '0:00' }), seek, el('span', { textContent: '0:00' })))
}

function paintSeek(box, at) {
  const time = s => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`
  const [from, seek, to] = box.querySelector('.seek').children
  seek.style.setProperty('--p', `${seek.value / 10}%`)
  from.textContent = time(at); to.textContent = time(audio.duration || 0)
}

function go(name, list = null) { tab = name; open = list; $('search').value = ''; status = ''; name === 'Browse' ? find() : render() }

async function find() {
  const run = ++searchRun
  const query = $('search').value.trim()
  online = []; status = LOADING; render()
  try {
    const found = await ice.search(query || (genre === 'Trending' ? 'top hits' : `${genre} hits`))
    if (run !== searchRun) return
    online = found; status = ''
  } catch {
    if (run !== searchRun) return
    status = OFFLINE
  }
  render()
}

function play(list, i, shuffle) {
  if (shuffle !== undefined) lib.shuffle = shuffle
  lib.queue = list.slice(); lib.index = i; queueRun++; failures = 0; start()
}

async function start(at = 0, fresh = false) {
  const t = current()
  if (!t) return
  const run = ++loadRun
  audio.pause(); audio.removeAttribute('src'); audio.load(); loaded = null; resumeAt = at
  setLoading(true)
  if (!fresh) retried = false
  lib.recent = [t, ...lib.recent.filter(x => x.id !== t.id)].slice(0, 30)
  render(); persist(); metadata(t); loadLyrics()
  try {
    const url = await ice.stream(t, fresh)
    if (run !== loadRun) return
    audio.src = url; loaded = t.id; audio.currentTime = at
    await audio.play()
  } catch (e) {
    if (run === loadRun && e.name !== 'AbortError') failed()
  }
}

// Stream links can expire: fetch a fresh one once, then move on
function failed() {
  if (!retried) { retried = true; return start(audio.currentTime || resumeAt, true) }
  toast("Couldn't play this song")
  if (++failures < 3 && lib.index < lib.queue.length - 1) { lib.index++; start() }
  else setLoading(false)
}

function toggle_play() {
  if (!current()) { const list = shown(); if (list.length) play(list, 0); return }
  if (loaded !== current().id) start(resumeAt)
  else if (audio.paused) audio.play().catch(() => {}) // paused again before it started
  else { audio.pause(); setLoading(false) }
}
function next(asked) {
  if (!lib.queue.length) return
  if (!asked && lib.repeat === 2) return start()
  if (lib.shuffle && lib.queue.length > 1) {
    let i; do i = Math.floor(Math.random() * lib.queue.length); while (i === lib.index)
    lib.index = i
  } else if (lib.index < lib.queue.length - 1) lib.index++
  else if (lib.repeat === 1 || asked) lib.index = 0
  else return
  start()
}
function previous() {
  if (audio.currentTime > 3 || lib.index === 0) audio.currentTime = 0
  else { lib.index--; start() }
}
function dequeue(i) {
  const was = i === lib.index
  lib.queue.splice(i, 1)
  if (i < lib.index || lib.index >= lib.queue.length) lib.index = Math.max(0, lib.index - 1)
  if (was) { loadRun++; setLoading(false); audio.pause(); audio.removeAttribute('src'); audio.load(); loaded = null; resumeAt = 0; if (current()) start() }
  persist(); render()
}

function toggle(t) {
  lib.favorites = liked(t) ? lib.favorites.filter(x => x.id !== t.id) : [t, ...lib.favorites]
  persist(); render()
}
function addTo(name, t) {
  let p = lib.playlists.find(x => x.name === name)
  if (!p) lib.playlists.push(p = { name, art: '', tracks: [] })
  if (!p.tracks.some(x => x.id === t.id)) p.tracks.push(t)
  persist(); $('modal').close(); render(); toast(`Added to ${name}`)
}
function menu(t) {
  const name = el('input', { placeholder: 'New playlist', ariaLabel: 'New playlist name' })
  const create = () => name.value.trim() && addTo(name.value.trim(), t)
  name.onkeydown = e => { if (e.key === 'Enter') { e.preventDefault(); create() } }
  const act = (label, fn) => el('button', { className: 'action', type: 'button', textContent: label, onclick: () => { $('modal').close(); fn() } })
  modal(null, el('div', { className: 'track' }, art(thumb(t.art)), names(t)),
    el('div', { className: 'actions' },
      act('Play next', () => { lib.queue.splice(lib.queue.length ? lib.index + 1 : 0, 0, t); persist(); render() }),
      act('Add to queue', () => { lib.queue.push(t); persist(); render() }),
      act(`More from ${t.artist}`, () => { $('search').value = t.artist; find() })),
    lib.playlists.length ? el('div', { className: 'actions' }, ...lib.playlists.map(p => act(`Add to ${p.name}`, () => addTo(p.name, t)))) : null,
    name, pill('Create and add', create, true))
}
function removeList() {
  modal(`Delete ${open}?`, pill('Delete', () => {
    lib.playlists = lib.playlists.filter(p => p.name !== open); persist(); $('modal').close(); go('Browse')
  }, true))
}
function importDialog() {
  const link = el('input', { placeholder: 'Spotify or YouTube link', ariaLabel: 'Playlist link' })
  const note = el('div', { className: 'note', textContent: 'The playlist must be public or unlisted. Spotify gives about the first 100 songs.' })
  const submit = pill('Import', async () => {
    if (!link.value.trim() || submit.disabled) return
    submit.disabled = true; submit.textContent = 'Importing…'
    try {
      const found = await ice.importPlaylist(link.value.trim())
      if (!found.tracks.length) throw new Error('No songs found')
      let name = found.name, n = 2
      while (lib.playlists.some(p => p.name === name)) name = `${found.name} (${n++})`
      lib.playlists.push({ name, art: found.art, tracks: [...new Map(found.tracks.map(t => [t.id, t])).values()] })
      persist(); $('modal').close(); go('Playlist', name)
    } catch (e) {
      note.textContent = e.message.includes('Paste a') ? 'Paste a Spotify or YouTube playlist link' : "Couldn't import that playlist"
      submit.disabled = false; submit.textContent = 'Import'
    }
  }, true)
  link.onkeydown = e => { if (e.key === 'Enter') { e.preventDefault(); submit.click() } }
  modal('Import playlist', link, note, submit)
}

function openFull() {
  if (fullOpen || !current()) return
  closing?.cancel(); closing = null
  const from = $('cover').getBoundingClientRect()
  fullOpen = true
  $('full').hidden = false
  document.body.classList.add('full')
  // The cover flies over from the sidebar while the rest rises
  const to = $('fullArt').getBoundingClientRect()
  const x = from.x + from.width / 2 - to.x - to.width / 2, y = from.y + from.height / 2 - to.y - to.height / 2
  motion($('full'), [{ opacity: 0 }, { opacity: 1 }], { duration: 260 })
  motion($('fullArt'), [{ transform: `translate(${x}px, ${y}px) scale(${from.width / to.width})` }, { transform: 'none' }], SPRINGS.slide)
  for (const [id, delay] of [['panel', 40], ['words', 110]])
    motion($(id), [{ transform: 'translateY(90px)' }, { transform: 'none' }], { ...SPRINGS.slide, delay, fill: 'backwards' })
  active = -2
  measure($('fullTitle')); renderStyles(); loadLyrics(); animateLyrics()
}
function closeFull() {
  if (!fullOpen) return
  fullOpen = false
  document.body.classList.remove('full')
  aurora.wake()
  closing = motion($('full'), [{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'translateY(100%)' }],
    { duration: 280, easing: 'cubic-bezier(.4,0,1,1)', fill: 'forwards' })
  closing.onfinish = () => { $('full').hidden = true; closing.cancel(); closing = null }
}
/** Drag the artwork sideways to skip. */
function swipeCover() {
  const box = $('fullArt')
  let from = null, by = 0
  const place = () => { box.style.transform = by ? `translateX(${by}px) rotate(${by / 80}deg)` : '' }
  box.onpointerdown = e => { from = e.clientX; box.setPointerCapture(e.pointerId) }
  box.onpointermove = e => { if (from !== null) { by = e.clientX - from; place() } }
  box.onpointerup = box.onpointercancel = e => {
    if (from === null) return
    const was = box.style.transform, far = e.type === 'pointerup' && Math.abs(by) > box.offsetWidth / 4
    const forward = by < 0
    from = null; by = 0; place()
    if (was) motion(box, [{ transform: was }, { transform: 'none' }], spring(.65, 400))
    if (far) forward ? next(true) : previous()
  }
}

const say = (text, onclick) => $('lines').replaceChildren(el('div', { className: 'empty', textContent: text, onclick }))
async function loadLyrics() {
  const t = current()
  if (!fullOpen || !t || wordsFor === t.id) return
  wordsFor = t.id; words = []; active = -2
  say('Loading lyrics…')
  // The length is only known once the stream has loaded
  for (let i = 0; i < 50 && loading; i++) await new Promise(r => setTimeout(r, 100))
  if (wordsFor !== t.id) return
  try {
    const found = await ice.lyrics(t, loaded === t.id && audio.duration || 0)
    if (wordsFor !== t.id) return
    words = found
    drawLyrics()
  } catch {
    if (wordsFor !== t.id) return
    wordsFor = null
    say("Couldn't load lyrics. Click to retry.", loadLyrics)
  }
}
function drawLyrics() {
  active = -2
  if (!words.length) return say('No lyrics for this one')
  const synced = words[0].time >= 0
  $('lines').classList.toggle('plain', !synced)
  $('lines').scrollTop = 0
  $('lines').replaceChildren(...words.map(line => el('div', { className: 'line', onclick: () => {
    if (synced && loaded) audio.currentTime = Math.max(0, line.time - offset())
  } }, ...(line.text || !synced ? line.text.split(' ').map(w => el('span', { textContent: w + ' ' }))
    // Instrumental break: three dots that fill up and breathe
    : [1, 2, 3].map(() => el('span', { className: 'dot' }))))))
  motion($('lines'), [{ opacity: 0 }, { opacity: 1 }], { duration: 400 })
  animateLyrics()
}
/** Let the listener scroll around, then glide back after a moment. */
function browseLyrics() {
  $('lines').classList.add('browsing')
  clearTimeout(browseLyrics.timer)
  browseLyrics.timer = setTimeout(() => { $('lines').classList.remove('browsing'); active = -2; animateLyrics() }, 3000)
}
const offset = () => lib.offsets[current()?.id] || 0
function shift(by) { if (current()) { lib.offsets[current().id] = by === 0 ? 0 : offset() + by; persist(); renderStyles(); animateLyrics() } }
function renderStyles() {
  $('styles').replaceChildren(...STYLES.map(s => pill(s, () => { lib.style = s; persist(); renderStyles(); drawLyrics() }, s === lib.style)),
    pill('Earlier', () => shift(.5)), pill('Later', () => shift(-.5)), ...(offset() ? [pill(`Reset ${offset()}s`, () => shift(0))] : []))
}

/** Runs only while lyrics are on screen and moving. */
function animateLyrics() {
  if (!animateLyrics.frame) animateLyrics.frame = requestAnimationFrame(stepLyrics)
}
/** Colour alone looks the same at half the frame rate; words that move get every frame. */
function nextLyrics() {
  if (['Bounce', 'Wave', 'Rise'].includes(lib.style)) return animateLyrics()
  clearTimeout(nextLyrics.timer)
  nextLyrics.timer = setTimeout(animateLyrics, 24)
}
function stepLyrics() {
  animateLyrics.frame = 0
  if (!fullOpen || !(words[0]?.time >= 0) || wordsFor !== current()?.id) return
  if (!audio.paused) nextLyrics()
  const now = (loaded ? audio.currentTime : resumeAt) + offset() + .15
  const at = words.findLastIndex(l => l.time <= now)
  const nodes = $('lines').children
  if (at !== active) {
    active = at
    for (let i = 0; i < nodes.length; i++) {
      const away = at < 0 ? 1 : Math.abs(i - at), node = nodes[i]
      node.classList.toggle('on', i === at)
      node.style.setProperty('--o', Math.max(.22, .55 - away * .07))
      node.style.setProperty('--b', `${Math.min(4, away)}px`)
      node.style.removeProperty('--fade')
      if (i !== at) for (const span of node.children) if (span.css !== '') span.style.cssText = span.css = ''
    }
    if (nodes[at] && !$('lines').classList.contains('browsing'))
      glide($('lines'), nodes[at].offsetTop - $('lines').clientHeight * .28, 650)
  }
  // The line that is typed next steps aside first
  if (lib.style === 'Typewriter' && words[at + 1]?.text)
    nodes[at + 1].style.setProperty('--fade', Math.min(1, Math.max(0, (words[at + 1].time - now) / .6)))
  if (at < 0) return
  // Words light up one by one, paced by the line's length
  const line = words[at]
  const end = words[at + 1]?.time ?? line.time + 5
  const length = Math.max(.001, Math.min(end - line.time, line.text.length * .09 + .5))
  const lit = line.text ? (now - line.time) / length * line.text.length : (now - line.time) / (end - line.time) * 6
  let from = 0
  Array.from(nodes[at].children).forEach((span, i) => {
    const size = span.textContent.trim().length || 1
    const fill = Math.min(1, Math.max(0, (lit - from) / size))
    from += size + 1
    const arc = Math.sin(fill * Math.PI)
    let color = .33 + .67 * fill, move = '', glow = ''
    if (!line.text) { span.style.color = span.css = `rgba(255,255,255,${color})`; return }
    if (lib.style === 'Glow') glow = `0 0 24px rgba(155,216,255,${fill * .8})`
    if (lib.style === 'Bounce') move = `translateY(${-arc * 12}px) scale(${1 + arc * .12})`
    if (lib.style === 'Wave') move = `translateY(${Math.sin(now * 5.5 - i * .8) * 4}px)`
    if (lib.style === 'Rise') { move = `translateY(${(1 - fill) * 14}px)`; color = .15 + .85 * fill }
    if (lib.style === 'Typewriter') color = fill > 0 ? 1 : 0
    const css = `color:rgba(255,255,255,${color});transform:${move};text-shadow:${glow}`
    if (span.css !== css) span.style.cssText = span.css = css
  })
}

function metadata(t) {
  navigator.mediaSession.metadata = new MediaMetadata({ title: t.title, artist: t.artist, artwork: t.art ? [{ src: t.art }] : [] })
}
function christmas() {
  aurora.festive(lib.festive)
  $('logo').lastElementChild.textContent = lib.festive ? 'Icetify 🎄' : 'Icetify'
  document.querySelectorAll('.flake').forEach(f => f.remove())
  if (lib.festive) for (let i = 0; i < 70; i++) {
    const flake = el('i', { className: 'flake' }), size = 3 + Math.random() * 5
    Object.assign(flake.style, { left: `${Math.random() * 100}vw`, width: `${size}px`, height: `${size}px`, opacity: .35 + Math.random() * .5,
      animationDuration: `${8 + Math.random() * 14}s`, animationDelay: `${-Math.random() * 20}s` })
    document.body.append(flake)
  }
}

document.querySelectorAll('.transport').forEach(buildTransport)
for (const [id, artist] of [['npHeart', 'npArtist'], ['fullHeart', 'fullArtist']])
  $(artist).parentElement.after(Object.assign(icon('heart', 'Favorite', () => current() && toggle(current()), 'heart'), { id }))
$('searchbar').append(icon('close', 'Clear search', () => {
  $('search').value = ''; searchRun++; $('search').focus()
  tab === 'Browse' ? find() : render()
}))
$('styles').after(icon('down', 'Close player', closeFull, 'down'))
$('lines').addEventListener('wheel', browseLyrics, { passive: true })
$('lines').addEventListener('pointerdown', e => { if (e.offsetX > $('lines').clientWidth) browseLyrics() })
swipeCover()
lens($('searchbar'), 99)
lens(document.querySelector('footer'), 32)
audio.onseeked = animateLyrics
audio.ontimeupdate = () => {
  if (document.hidden) return
  const length = audio.duration || 0
  for (const box of document.querySelectorAll('.transport')) {
    const seek = box.querySelector('input')
    if (seek.dragging) continue
    seek.value = length ? audio.currentTime / length * 1000 : 0
    paintSeek(box, audio.currentTime)
  }
}
audio.onplay = audio.onpause = () => { renderPlayer(); animateLyrics() }
audio.onwaiting = () => { if (!audio.paused) setLoading(true) }
audio.onplaying = () => { failures = 0; setLoading(false) }
audio.onended = () => next(false)
audio.onerror = () => { if (loaded) failed() }
navigator.mediaSession.setActionHandler('play', toggle_play)
navigator.mediaSession.setActionHandler('pause', () => audio.pause())
navigator.mediaSession.setActionHandler('nexttrack', () => next(true))
navigator.mediaSession.setActionHandler('previoustrack', previous)

let typing
$('search').oninput = () => {
  clearTimeout(typing); searchRun++; renderTop(!!$('search').value.trim())
  typing = setTimeout(() => $('search').value.trim() || tab === 'Browse' ? find() : render(), 400)
}
$('import').onclick = importDialog
$('lyricsBtn').onclick = $('cover').onclick = $('mini').onclick = openFull
$('modal').onclick = e => {
  const box = $('modal').getBoundingClientRect()
  if (e.target === $('modal') && (e.clientX < box.left || e.clientX > box.right || e.clientY < box.top || e.clientY > box.bottom)) $('modal').close()
}
$('volume').oninput = () => { audio.volume = lib.volume = +$('volume').value; $('volume').style.setProperty('--p', `${lib.volume * 100}%`); persist() }
$('sleep').onclick = () => {
  const left = sleepAt ? Math.ceil((sleepAt - Date.now()) / 60000) : 0
  const choice = [15, 30, 45, 60].find(m => m > left)
  sleepAt = choice ? Date.now() + choice * 60000 : 0
  tick()
}
function tick() {
  if (sleepAt && Date.now() >= sleepAt) { sleepAt = 0; audio.pause() }
  $('sleep').textContent = sleepAt ? `Sleep in ${Math.ceil((sleepAt - Date.now()) / 60000)} min` : 'Sleep timer'
  $('sleep').classList.toggle('on', !!sleepAt)
}
setInterval(tick, 5000)
setInterval(() => { if (!audio.paused) ice.saveAt(position()) }, 5000)
addEventListener('pagehide', () => saving ? flush() : ice.saveAt(position()))
for (const event of ['focus', 'blur']) addEventListener(event, () => document.body.classList.toggle('away', event === 'blur'))
let taps = 0, tapTimer
$('logo').onclick = () => {
  clearTimeout(tapTimer); tapTimer = setTimeout(() => taps = 0, 500)
  if (++taps === 3) { taps = 0; lib.festive = !lib.festive; persist(); christmas(); toast(lib.festive ? 'Merry Christmas! 🎄' : 'Christmas mode off') }
}
document.onkeydown = e => {
  if (e.key === 'Escape' && !$('modal').open) closeFull()
  if (e.target.matches('input, button') || $('modal').open) return
  if (e.code === 'Space') { e.preventDefault(); toggle_play() }
  if (e.ctrlKey && e.key === 'ArrowRight') next(true)
  if (e.ctrlKey && e.key === 'ArrowLeft') previous()
}

ice.load().then(saved => {
  Object.assign(lib, saved)
  resumeAt = saved.at || 0
  audio.volume = $('volume').value = lib.volume
  $('volume').style.setProperty('--p', `${lib.volume * 100}%`)
  christmas(); find()
})
