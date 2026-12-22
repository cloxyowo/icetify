const $ = id => document.getElementById(id)
const audio = $('audio')
const PATHS = {
  play: 'M8,5v14l11,-7z', pause: 'M6,19h4V5H6zM14,5v14h4V5z', next: 'M6,18l8.5,-6L6,6zM16,6v12h2V6z',
  prev: 'M6,6h2v12H6zM9.5,12l8.5,6V6z', close: 'M19,6.41L17.59,5 12,10.59 6.41,5 5,6.41 10.59,12 5,17.59 6.41,19 12,13.41 17.59,19 19,17.59 13.41,12z',
  heart: 'M12,21.35l-1.45,-1.32C5.4,15.36 2,12.28 2,8.5 2,5.42 4.42,3 7.5,3c1.74,0 3.41,0.81 4.5,2.09C13.09,3.81 14.76,3 16.5,3 19.58,3 22,5.42 22,8.5c0,3.78 -3.4,6.86 -8.55,11.54z',
  more: 'M3,12a2,2 0,1 0,4 0a2,2 0,1 0,-4 0M10,12a2,2 0,1 0,4 0a2,2 0,1 0,-4 0M17,12a2,2 0,1 0,4 0a2,2 0,1 0,-4 0',
  shuffle: 'M10.59,9.17L5.41,4 4,5.41l5.17,5.17zM14.5,4l2.04,2.04L4,18.59 5.41,20 17.96,7.46 20,9.5V4zM14.83,13.41l-1.41,1.41 3.13,3.13L14.5,20H20v-5.5l-2.04,2.04z',
  repeat: 'M7,7h10v3l4,-4 -4,-4v3H5v6h2zM17,17H7v-3l-4,4 4,4v-3h12v-6h-2z'
}
const GENRES = ['Trending', 'Electronic', 'Hip-Hop/Rap', 'Pop', 'Lo-Fi']
const STYLES = ['Glow', 'Bounce', 'Wave', 'Rise', 'Typewriter']

let lib = { favorites: [], recent: [], playlists: [], queue: [], index: 0, shuffle: false, repeat: 0, volume: 1, style: 'Glow', offsets: {}, festive: false }
let tab = 'Browse', genre = 'Trending', open = null, online = [], status = '', searchRun = 0
let loaded = null, loadRun = 0, resumeAt = 0, failures = 0, retried = false, sleepAt = 0
let words = [], wordsFor = null, active = -2

const current = () => lib.queue[lib.index]
const liked = t => lib.favorites.some(x => x.id === t.id)
const persist = () => ice.save({ ...lib, at: audio.currentTime || resumeAt })

function el(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props)
  node.append(...children.filter(x => x != null))
  return node
}
function icon(name, label, onclick, extra = '') {
  const b = el('button', { className: 'icon ' + extra, title: label, ariaLabel: label, type: 'button' })
  b.innerHTML = `<svg viewBox="0 0 24 24"><path d="${PATHS[name]}"/></svg>`
  b.onclick = e => { e.stopPropagation(); onclick(e) }
  return b
}
const pill = (text, onclick, on) => el('button', { className: 'pill' + (on ? ' on' : ''), textContent: text, type: 'button', onclick })
const picture = url => url ? `url("${url.replace(/["\\\n]/g, '')}")` : ''
function art(url, cls = 'art') {
  const node = el('div', { className: cls })
  node.style.backgroundImage = picture(url)
  return node
}
function artistLine(t) {
  const node = el('div', { className: 'artist' }, t.explicit ? el('span', { className: 'e', textContent: 'E', title: 'Explicit' }) : null)
  node.append(t.artist)
  return node
}
function row(t, onclick, ...actions) {
  const on = t.id === current()?.id
  const node = el('div', { className: 'track' + (on ? ' on' : ''), tabIndex: 0, onclick },
    art(t.art), el('div', { className: 'names' }, el('div', { className: 'title', textContent: t.title }), artistLine(t)), ...actions)
  node.onkeydown = e => { if (e.key === 'Enter' && e.target === node) onclick() }
  return node
}
function toast(text) {
  $('toast').textContent = text
  $('toast').classList.add('show')
  clearTimeout(toast.timer)
  toast.timer = setTimeout(() => $('toast').classList.remove('show'), 3000)
}
function modal(title, ...content) {
  const form = $('modal').firstElementChild
  form.replaceChildren(el('h2', { textContent: title }), ...content, pill('Close', () => $('modal').close()))
  $('modal').showModal()
}

function shown() {
  if ($('search').value.trim() || tab === 'Browse') return online
  if (tab === 'Favorites') return lib.favorites
  if (tab === 'Recent') return lib.recent
  return lib.playlists.find(p => p.name === open)?.tracks || []
}

function render() {
  const searching = !!$('search').value.trim()
  const browsing = searching || tab === 'Browse'
  $('tabs').replaceChildren(...['Browse', 'Favorites', 'Recent'].map(name => el('button', {
    className: 'tab' + (!searching && tab === name ? ' on' : ''), textContent: name, onclick: () => go(name) })))
  $('lists').replaceChildren(...lib.playlists.map(p => el('button', {
    className: 'tab' + (!searching && tab === 'Playlist' && open === p.name ? ' on' : ''), textContent: p.name,
    onclick: () => go('Playlist', p.name) })))
  $('chips').replaceChildren(...(tab === 'Browse' && !searching
    ? GENRES.map(g => pill(g, () => { genre = g; find() }, g === genre)) : []))
  const list = shown()
  $('head').replaceChildren(...(!browsing && list.length ? [pill('Play', () => play(list, 0, false), true),
    pill('Shuffle', () => play(list, Math.floor(Math.random() * list.length), true))] : []),
    ...(!searching && tab === 'Playlist' ? [pill('Delete playlist', removeList)] : []))
  const empty = browsing ? status || 'No songs found' : tab === 'Playlist' ? 'Add songs with the three dots' : 'Songs you like and play show up here'
  $('tracks').replaceChildren(...(list.length && !(browsing && status) ? list.map((t, i) => row(t, () => play(list, i),
    heart(t), icon('more', 'More options', () => menu(t)),
    !searching && tab === 'Playlist' ? icon('close', 'Remove from playlist', () => {
      const p = lib.playlists.find(x => x.name === open)
      p.tracks = p.tracks.filter(x => x.id !== t.id); persist(); render()
    }) : null)) : [el('div', { className: 'empty', textContent: empty })]))
  renderPlayer()
}
const heart = t => icon('heart', 'Favorite', () => toggle(t), 'heart' + (liked(t) ? ' on' : ''))

function renderPlayer() {
  const t = current()
  $('npTitle').textContent = t?.title || 'Nothing playing'
  $('npArtist').textContent = t?.artist || ''
  $('miniTitle').textContent = $('lTitle').textContent = t?.title || ''
  $('miniArtist').textContent = $('lArtist').textContent = t?.artist || ''
  for (const id of ['cover', 'miniArt', 'lArt', 'wash', 'lyricsArt']) $(id).style.backgroundImage = picture(t?.art)
  $('npHeart').className = 'icon heart' + (t && liked(t) ? ' on' : '')
  $('queue').replaceChildren(...lib.queue.map((q, i) => row(q, () => { lib.index = i; start() },
    icon('close', 'Remove from queue', () => dequeue(i)))))
  document.body.classList.toggle('playing', !audio.paused)
  for (const box of document.querySelectorAll('.transport')) {
    box.querySelector('.play').replaceWith(playButton())
    box.querySelector('.shuffle').classList.toggle('lit', lib.shuffle)
    const repeat = box.querySelector('.repeat')
    repeat.classList.toggle('lit', lib.repeat > 0)
    repeat.title = ['Repeat off', 'Repeat all', 'Repeat one'][lib.repeat]
    repeat.dataset.one = lib.repeat === 2 ? '1' : ''
    repeat.style.outline = lib.repeat === 2 ? '1px solid var(--ice)' : ''
  }
}

const playButton = () => icon(audio.paused ? 'play' : 'pause', audio.paused ? 'Play' : 'Pause', toggle_play, 'play')
function buildTransport(box) {
  const seek = el('input', { type: 'range', min: 0, max: 1000, value: 0, ariaLabel: 'Seek' })
  seek.oninput = () => { seek.dragging = true }
  seek.onchange = () => { seek.dragging = false; if (audio.duration) audio.currentTime = seek.value / 1000 * audio.duration }
  box.append(el('div', { className: 'buttons' },
    icon('shuffle', 'Shuffle', () => { lib.shuffle = !lib.shuffle; persist(); renderPlayer() }, 'shuffle'),
    icon('prev', 'Previous song', previous), playButton(), icon('next', 'Next song', () => next(true)),
    icon('repeat', 'Repeat', () => { lib.repeat = (lib.repeat + 1) % 3; persist(); renderPlayer() }, 'repeat')),
    el('div', { className: 'seek' }, el('span', { textContent: '0:00' }), seek, el('span', { textContent: '0:00' })))
}

function go(name, list = null) { tab = name; open = list; $('search').value = ''; status = ''; name === 'Browse' ? find() : render() }

async function find() {
  const run = ++searchRun
  const query = $('search').value.trim()
  online = []; status = 'Loading…'; render()
  try {
    const found = await ice.search(query || (genre === 'Trending' ? 'top hits' : `${genre} hits`))
    if (run !== searchRun) return
    online = found; status = ''
  } catch {
    if (run !== searchRun) return
    status = "Couldn't load songs. Check your connection."
  }
  render()
  if (status) $('head').append(pill('Try again', find, true))
}

function play(list, i, shuffle) {
  if (shuffle !== undefined) lib.shuffle = shuffle
  lib.queue = list.slice(); lib.index = i; failures = 0; start()
}

async function start(at = 0, fresh = false) {
  const t = current()
  if (!t) return
  const run = ++loadRun
  audio.pause(); audio.removeAttribute('src'); audio.load(); loaded = null; resumeAt = at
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
}

function toggle_play() {
  if (!current()) { const list = shown(); if (list.length) play(list, 0); return }
  if (loaded !== current().id) start(resumeAt)
  else audio.paused ? audio.play() : audio.pause()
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
  if (was) { loadRun++; audio.pause(); audio.removeAttribute('src'); audio.load(); loaded = null; resumeAt = 0; if (current()) start() }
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
  const act = (label, fn) => pill(label, () => { $('modal').close(); fn() })
  modal(t.title,
    act('Play next', () => { lib.queue.splice(lib.queue.length ? lib.index + 1 : 0, 0, t); persist(); render() }),
    act('Add to queue', () => { lib.queue.push(t); persist(); render() }),
    act(`More from ${t.artist}`, () => { $('search').value = t.artist; find() }),
    ...lib.playlists.map(p => pill(`Add to ${p.name}`, () => addTo(p.name, t))),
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

async function loadLyrics() {
  const t = current()
  if ($('lyrics').hidden || !t) return
  // The length is only known once the stream has loaded
  for (let i = 0; i < 50 && !(loaded === t.id && audio.duration); i++) await new Promise(r => setTimeout(r, 100))
  if (current()?.id !== t.id || wordsFor === t.id) return
  wordsFor = t.id; words = []; active = -2
  $('lines').replaceChildren(el('div', { className: 'empty', textContent: 'Loading lyrics…' }))
  try {
    const found = await ice.lyrics(t, audio.duration || 0)
    if (wordsFor !== t.id) return
    words = found
    drawLyrics()
  } catch {
    wordsFor = null
    $('lines').replaceChildren(el('div', { className: 'empty', textContent: "Couldn't load lyrics. Click to retry.", onclick: loadLyrics }))
  }
}
function drawLyrics() {
  active = -2
  const synced = words[0]?.time >= 0
  $('lines').classList.toggle('plain', !synced)
  $('lines').scrollTop = 0
  $('lines').replaceChildren(...(words.length ? words.map(line => el('div', { className: 'line', onclick: () => {
    if (synced && loaded) audio.currentTime = Math.max(0, line.time - offset())
  } }, ...(line.text || '• • •').split(' ').map(w => el('span', { textContent: w + ' ' })))) : [el('div', { className: 'empty', textContent: 'No lyrics for this one' })]))
}
const offset = () => lib.offsets[current()?.id] || 0
function shift(by) { if (current()) { lib.offsets[current().id] = by === 0 ? 0 : offset() + by; persist(); renderStyles() } }
function renderStyles() {
  $('styles').replaceChildren(...STYLES.map(s => pill(s, () => { lib.style = s; persist(); renderStyles(); drawLyrics() }, s === lib.style)),
    pill('Earlier', () => shift(.5)), pill('Later', () => shift(-.5)), ...(offset() ? [pill(`Reset ${offset()}s`, () => shift(0))] : []))
}

function animateLyrics() {
  requestAnimationFrame(animateLyrics)
  if ($('lyrics').hidden || !(words[0]?.time >= 0) || wordsFor !== current()?.id) return
  const now = (loaded ? audio.currentTime : 0) + offset() + .15
  const at = words.findLastIndex(l => l.time <= now)
  const nodes = $('lines').children
  if (at !== active) {
    active = at
    for (let i = 0; i < nodes.length; i++) {
      nodes[i].className = 'line' + (i === at ? ' on' : Math.abs(i - at) === 1 ? ' near' : '')
      for (const span of nodes[i].children) span.style.cssText = ''
    }
    nodes[at]?.scrollIntoView({ block: 'center', behavior: 'smooth' })
  }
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
    if (lib.style === 'Glow') glow = `0 0 24px rgba(155,216,255,${fill * .8})`
    if (lib.style === 'Bounce') move = `translateY(${-arc * 12}px) scale(${1 + arc * .12})`
    if (lib.style === 'Wave') move = `translateY(${Math.sin(now * 5.5 - i * .8) * 4}px)`
    if (lib.style === 'Rise') { move = `translateY(${(1 - fill) * 14}px)`; color = .15 + .85 * fill }
    if (lib.style === 'Typewriter') color = fill > 0 ? 1 : 0
    span.style.cssText = `color:rgba(255,255,255,${color});transform:${move};text-shadow:${glow}`
  })
}

function metadata(t) {
  navigator.mediaSession.metadata = new MediaMetadata({ title: t.title, artist: t.artist, artwork: t.art ? [{ src: t.art }] : [] })
}
function christmas() {
  document.body.classList.toggle('festive', lib.festive)
  $('logo').textContent = lib.festive ? 'Icetify 🎄' : 'Icetify'
  document.querySelectorAll('.flake').forEach(f => f.remove())
  if (lib.festive) for (let i = 0; i < 70; i++) {
    const flake = el('i', { className: 'flake' }), size = 3 + Math.random() * 5
    Object.assign(flake.style, { left: `${Math.random() * 100}vw`, width: `${size}px`, height: `${size}px`, opacity: .35 + Math.random() * .5,
      animationDuration: `${8 + Math.random() * 14}s`, animationDelay: `${-Math.random() * 20}s` })
    document.body.append(flake)
  }
}

document.querySelectorAll('.transport').forEach(buildTransport)
audio.ontimeupdate = () => {
  const time = s => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`
  const length = audio.duration || 0
  for (const box of document.querySelectorAll('.seek')) {
    const [from, seek, to] = box.children
    if (!seek.dragging) seek.value = length ? audio.currentTime / length * 1000 : 0
    seek.style.setProperty('--p', `${seek.value / 10}%`)
    from.textContent = time(audio.currentTime); to.textContent = time(length)
  }
}
audio.onplay = audio.onpause = renderPlayer
audio.onplaying = () => { failures = 0 }
audio.onended = () => next(false)
audio.onerror = () => { if (loaded) failed() }
navigator.mediaSession.setActionHandler('play', toggle_play)
navigator.mediaSession.setActionHandler('pause', () => audio.pause())
navigator.mediaSession.setActionHandler('nexttrack', () => next(true))
navigator.mediaSession.setActionHandler('previoustrack', previous)

let typing
$('search').oninput = () => {
  clearTimeout(typing); searchRun++
  typing = setTimeout(() => $('search').value.trim() || tab === 'Browse' ? find() : render(), 400)
}
$('import').onclick = importDialog
$('npHeart').onclick = () => current() && toggle(current())
$('lyricsBtn').onclick = () => { if (current()) { $('lyrics').hidden = false; wordsFor = null; renderStyles(); loadLyrics() } }
$('closeLyrics').onclick = () => { $('lyrics').hidden = true }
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
setInterval(() => { if (!audio.paused) persist() }, 5000)
let taps = 0, tapTimer
$('logo').onclick = () => {
  clearTimeout(tapTimer); tapTimer = setTimeout(() => taps = 0, 500)
  if (++taps === 3) { taps = 0; lib.festive = !lib.festive; persist(); christmas(); toast(lib.festive ? 'Merry Christmas! 🎄' : 'Christmas mode off') }
}
document.onkeydown = e => {
  if (e.key === 'Escape' && !$('modal').open) $('lyrics').hidden = true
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
  christmas(); animateLyrics(); find()
})
