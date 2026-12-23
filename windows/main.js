const { app, BrowserWindow, ipcMain, session, shell } = require('electron')
const { execFile } = require('child_process')
const fs = require('fs')
const path = require('path')

const AGENT = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0'

// yt-dlp goes out of date quickly, so it runs from a writable copy that can update itself
const bundled = app.isPackaged ? path.join(process.resourcesPath, 'bin') : path.join(__dirname, 'bin')
let ytdlp, deno

function setupTools() {
  const dir = path.join(app.getPath('userData'), 'bin')
  fs.mkdirSync(dir, { recursive: true })
  ytdlp = path.join(dir, 'yt-dlp.exe')
  deno = path.join(bundled, 'deno.exe')
  const marker = path.join(dir, 'version')
  const old = fs.existsSync(marker) ? fs.readFileSync(marker, 'utf8') : ''
  if (!fs.existsSync(ytdlp) || old !== app.getVersion()) {
    fs.copyFileSync(path.join(bundled, 'yt-dlp.exe'), ytdlp)
    fs.writeFileSync(marker, app.getVersion())
  }
  execFile(ytdlp, ['-U'], { windowsHide: true }, () => {})
}

const run = args => new Promise((resolve, reject) => {
  execFile(ytdlp, ['--js-runtimes', `deno:${deno}`, '--no-warnings', ...args],
    { windowsHide: true, maxBuffer: 64 * 1024 * 1024, timeout: 90000, encoding: 'utf8',
      env: { ...process.env, PYTHONIOENCODING: 'utf-8' } },
    (error, out, err) => error ? reject(new Error(err || error.message)) : resolve(JSON.parse(out)))
})

async function get(url, options = {}) {
  const response = await fetch(url, { ...options, signal: AbortSignal.timeout(15000),
    headers: { 'User-Agent': AGENT, ...options.headers } })
  if (!response.ok) throw new Error(`${response.status} from ${new URL(url).host}`)
  return response
}

/** Searches the Songs section of YouTube Music. */
async function search(query) {
  const response = await get('https://music.youtube.com/youtubei/v1/search?prettyPrint=false', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Origin: 'https://music.youtube.com' },
    body: JSON.stringify({ context: { client: { clientName: 'WEB_REMIX', clientVersion: '1.20260101.01.00', hl: 'en' } },
      query, params: 'EgWKAQIIAWoMEA4QChADEAQQCRAF' })
  })
  const found = new Map()
  const walk = node => {
    if (!node || typeof node !== 'object') return
    const row = node.musicResponsiveListItemRenderer
    if (!row) return Object.values(node).forEach(walk)
    const id = row.playlistItemData?.videoId
    const column = i => row.flexColumns?.[i]?.musicResponsiveListItemFlexColumnRenderer?.text?.runs?.map(r => r.text).join('') || ''
    const art = row.thumbnail?.musicThumbnailRenderer?.thumbnail?.thumbnails?.at(-1)?.url || ''
    if (id && column(0)) found.set(id, { id, title: column(0), artist: column(1).split(' • ')[0],
      art: art.replace(/=w\d+-h\d+/, '=w544-h544'), explicit: JSON.stringify(row).includes('MUSIC_EXPLICIT_BADGE') })
  }
  walk(await response.json())
  return [...found.values()]
}

const streams = new Map()
let streamAgent = AGENT

async function stream(track, fresh) {
  const cached = streams.get(track.id)
  if (!fresh && cached && Date.now() - cached.at < 3600000) return cached.url
  // Spotify songs have no video id: find them by name
  let video = track.id
  if (!/^[A-Za-z0-9_-]{11}$/.test(video)) video = (await search(`${track.title} ${track.artist}`))[0]?.id
  if (!video) throw new Error('Song not found')
  const info = await run(['-f', 'bestaudio/best', '--no-playlist', '-J', `https://www.youtube.com/watch?v=${video}`])
  streamAgent = info.http_headers?.['User-Agent'] || AGENT
  streams.set(track.id, { url: info.url, at: Date.now() })
  return info.url
}

async function spotifyCover(track) {
  if (track.art || !track.id.startsWith('spotify:track:')) return track
  try {
    const url = `https://open.spotify.com/oembed?url=https://open.spotify.com/track/${track.id.split(':').pop()}`
    return { ...track, art: (await (await get(url)).json()).thumbnail_url || '' }
  } catch { return track }
}

async function covers(tracks) {
  const out = []
  for (let i = 0; i < tracks.length; i += 8) out.push(...await Promise.all(tracks.slice(i, i + 8).map(spotifyCover)))
  return out
}

async function fromSpotify(type, id) {
  const html = await (await get(`https://open.spotify.com/embed/${type}/${id}`)).text()
  const json = html.match(/<script id="__NEXT_DATA__"[^>]*>([\s\S]*?)<\/script>/)?.[1]
  if (!json) throw new Error('Spotify changed its page')
  const entity = JSON.parse(json).props.pageProps.state.data.entity
  const tracks = entity.trackList.map(t => ({ id: t.uri, title: t.title,
    artist: (t.subtitle || '').replace(/\u00a0/g, ' '), art: '', explicit: !!t.isExplicit }))
  return { name: entity.name || 'Spotify playlist', art: entity.coverArt?.sources?.[0]?.url || '', tracks: await covers(tracks) }
}

async function fromYouTube(id) {
  const list = await run(['--flat-playlist', '--playlist-end', '500', '-J', `https://www.youtube.com/playlist?list=${id}`])
  const tracks = (list.entries || []).filter(e => e.id && !/^\[(Private|Deleted) video\]$/.test(e.title)).map(e => ({
    id: e.id, title: e.title, artist: (e.uploader || e.channel || '').replace(/ - Topic$/, ''),
    art: `https://i.ytimg.com/vi/${e.id}/hqdefault.jpg`, explicit: false }))
  return { name: list.title || 'YouTube playlist', art: list.thumbnails?.at(-1)?.url || '', tracks }
}

async function importPlaylist(link) {
  const spotify = link.match(/(?:open\.spotify\.com\/(?:intl-[\w-]+\/)?(?:embed\/)?|spotify:)(playlist|album)[/:]([A-Za-z0-9]+)/)
  const youtube = link.match(/(?:youtube\.com|youtu\.be)\/\S*[?&]list=([A-Za-z0-9_-]+)/)
  if (!spotify && !youtube) throw new Error('Paste a Spotify or YouTube playlist link')
  return spotify ? fromSpotify(spotify[1], spotify[2]) : fromYouTube(youtube[1])
}

async function lyrics(track, seconds) {
  const title = track.title.replace(/\s*[([].*?[)\]]/g, '') || track.title
  const artist = track.artist.replace(/ - Topic$/, '')
  const ask = async params => (await get(`https://lrclib.net/api/search?${new URLSearchParams(params)}`,
    { headers: { 'User-Agent': 'Icetify (https://github.com/cloxyowo/icetify)' } })).json()
  let found = await ask({ track_name: title, artist_name: artist })
  if (!found.length) found = await ask({ q: `${artist} ${title}` })
  const gap = x => seconds > 0 ? Math.abs((x.duration || 0) - seconds) : 0
  const synced = found.filter(x => x.syncedLyrics && gap(x) <= 8).sort((a, b) => gap(a) - gap(b))[0]
  if (synced) return synced.syncedLyrics.split('\n').flatMap(row => {
    const m = row.match(/\[(\d+):(\d+(?:\.\d+)?)\](.*)/)
    return m ? [{ time: m[1] * 60 + +m[2], text: m[3].trim() }] : []
  })
  return (found.find(x => x.plainLyrics)?.plainLyrics.split('\n') || []).map(text => ({ time: -1, text }))
}

const file = () => path.join(app.getPath('userData'), 'library.json')
const place = () => path.join(app.getPath('userData'), 'position')
function load() {
  try {
    const data = JSON.parse(fs.readFileSync(file(), 'utf8'))
    if (fs.existsSync(place())) data.at = +fs.readFileSync(place(), 'utf8') || 0
    return data
  } catch {
    // Keep a damaged library instead of overwriting it
    if (fs.existsSync(file())) fs.copyFileSync(file(), file() + '.damaged')
    return {}
  }
}
function save(data) {
  fs.writeFileSync(file() + '.tmp', JSON.stringify(data))
  fs.renameSync(file() + '.tmp', file())
  saveAt(data.at)
}
/** The position changes all the time, so it is kept apart from the library. */
function saveAt(at) { fs.writeFileSync(place(), String(at || 0)) }

if (!app.requestSingleInstanceLock()) app.quit()
else app.whenReady().then(() => {
  setupTools()
  const handlers = { load, save, saveAt, search, stream, covers, lyrics, import: importPlaylist }
  for (const [name, fn] of Object.entries(handlers)) ipcMain.handle(name, (_, ...args) => fn(...args))
  session.defaultSession.webRequest.onBeforeSendHeaders({ urls: ['https://*.googlevideo.com/*'] },
    (details, done) => done({ requestHeaders: { ...details.requestHeaders, 'User-Agent': streamAgent } }))
  const window = new BrowserWindow({
    width: 1280, height: 820, minWidth: 940, minHeight: 620, backgroundColor: '#070A14',
    titleBarStyle: 'hidden', titleBarOverlay: { color: '#00000000', symbolColor: '#ffffff', height: 36 },
    webPreferences: { preload: path.join(__dirname, 'preload.js'), spellcheck: false }
  })
  window.removeMenu()
  window.webContents.setWindowOpenHandler(({ url }) => { if (url.startsWith('https:')) shell.openExternal(url); return { action: 'deny' } })
  window.webContents.on('will-navigate', e => e.preventDefault())
  window.loadFile(path.join(__dirname, 'app', 'index.html'))
  app.on('second-instance', () => { if (window.isMinimized()) window.restore(); window.focus() })
})
app.on('window-all-closed', () => app.quit())
