import zoey from './zoey.wav?url'
import harper from './harper.wav?url'

const select = (selector) => document.querySelector(selector)
const header = select('header')
function updateHeader() {
  header.classList.toggle('floating', window.scrollY > 16)
}
updateHeader()
window.addEventListener('scroll', updateHeader, { passive: true })

const play = select('#play')
const listen = select('#listen')
const status = select('#listen-status')
listen.hidden = false
const voices = select('#voices')
const choices = select('#choices')
const caption = select('#caption')
const note = caption.textContent
const audio = new Audio()
audio.preload = 'none'
audio.src = zoey
let voice = 'Zoey'

const platforms = document.querySelectorAll('.platform')
function updateCaption() {
  const selected = select('.platform[aria-pressed="true"] img')
  caption.textContent = selected ? 'Flash isn’t available for ' + selected.alt + '.' : note
}
function selectPlatform(button) {
  for (const item of platforms) {
    item.setAttribute(
      'aria-pressed',
      String(item === button && item.getAttribute('aria-pressed') !== 'true'),
    )
  }
  updateCaption()
}
for (const button of platforms) button.onclick = () => selectPlatform(button)

const bars = listen.querySelectorAll('i')
const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)')
audio.ontimeupdate = () => {
  bars.forEach((bar, i) => {
    bar.style.transform = audio.paused || reducedMotion.matches ? '' :
      'scaleY(' + (0.75 + 0.36 * Math.sin(audio.currentTime * 11 + i * 2)) + ')'
  })
}

const speech = select('#speech')
function update() {
  listen.classList.toggle('speaking', !audio.paused)
  listen.querySelector('strong').textContent = audio.paused ? 'Hear Flash' : 'Pause Flash'
  listen.querySelector('small').textContent = audio.paused ? 'Play a voice sample' : voice + ' is speaking'
  play.classList.toggle('playing', !audio.paused)
  select('#play span').textContent = (audio.paused ? 'Hear ' : 'Pause ') + voice
  speech.textContent = audio.paused
    ? ''
    : '“Hi, I’m Flash. Tell me what you need, and I’ll help you get it done.”'
}
play.closest('details').ontoggle = (event) => {
  if (!event.target.open) audio.pause()
}
async function start() {
  status.textContent = ''
  try {
    await audio.play()
  } catch (error) {
    if (error.name !== 'AbortError') {
      update()
      status.textContent = speech.textContent = 'Couldn’t play this sample. Try again.'
    }
  }
}
audio.onplaying = audio.onpause = audio.onended = update

listen.onclick = play.onclick = () => (audio.paused ? start() : audio.pause())

function showChoices(open) {
  choices.hidden = !open
  voices.setAttribute('aria-expanded', String(open))
  if (open) choices.querySelector('[aria-pressed="true"]').focus()
}
voices.onclick = () => showChoices(choices.hidden)
document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape' && !choices.hidden) {
    showChoices(false)
    voices.focus()
  }
})
for (const event of ['click', 'focusin']) {
  document.addEventListener(event, (e) => {
    if (!choices.hidden && !e.target.closest('#voices,#choices')) showChoices(false)
  })
}
function exclusive(selector, change) {
  const buttons = document.querySelectorAll(selector)
  buttons.forEach((button, index) => {
    button.onclick = () => {
      for (const other of buttons) other.setAttribute('aria-pressed', String(button === other))
      change(button, index)
    }
  })
}
exclusive('#choices button', (button) => {
  showChoices(false)
  play.focus()
  if (voice === button.textContent) return
  const resume = !audio.paused
  audio.pause()
  voice = button.textContent
  audio.src = voice === 'Zoey' ? zoey : harper
  update()
  if (resume) start()
})

const mainControl = select('.demo .playback')

function attachDemo(video) {
  video.defaultPlaybackRate = 2
  video.playbackRate = video.defaultPlaybackRate
  const feature = video.closest('.feature')
  const button = feature ? mainControl.cloneNode(true) : mainControl
  if (feature) {
    button.setAttribute('aria-describedby', feature.querySelector('h3').id)
    video.after(button)
  }
  let paused = reducedMotion.matches
  function sync() {
    button.hidden = false
    button.setAttribute('aria-label', video.paused ? 'Play demo' : 'Pause demo')
  }
  function play() {
    video.play().catch(sync)
  }
  video.onplay = video.onpause = sync
  button.onclick = () => {
    paused = !video.paused
    if (paused) video.pause()
    else play()
  }
  reducedMotion.addEventListener('change', () => {
    if (reducedMotion.matches) {
      paused = true
      video.pause()
    }
  })
  sync()
  const observer = new IntersectionObserver(([entry]) => {
    if (!entry.isIntersecting) video.pause()
    else if (!paused) play()
    else if (feature && video.readyState === 0) {
      video.preload = 'auto'
      video.currentTime = 8.9
    }
  })
  observer.observe(video)
}
document.querySelectorAll('video').forEach(attachDemo)

const copy = select('#copy')
let restore
copy.onclick = async () => {
  const code = select('code')
  try {
    await navigator.clipboard.writeText(code.textContent)
    copy.textContent = 'Copied'
  } catch {
    const range = document.createRange()
    range.selectNodeContents(code)
    const selection = window.getSelection()
    selection.removeAllRanges()
    selection.addRange(range)
    copy.textContent = 'Selected'
  }
  clearTimeout(restore)
  restore = setTimeout(() => (copy.textContent = 'Copy'), 2200)
}
